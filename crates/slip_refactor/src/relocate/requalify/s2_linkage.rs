//! S2 linkage-identity guard for staying declared-only entities.
//!
//! When an external-linkage mangled entity stays because its definition is not
//! in the closed/rebuilt world (`StayReason::S2DeclaredOnly`), moving a type or
//! template argument that enters its Itanium linkage name breaks linking
//! against the unseen provider even though every per-TU reference stays valid.
//! Ask Kiln's `DeclIdentityMove::declaration_key` whether the planned movers
//! change any such declaration's identity, isolate the exact moving culprits,
//! and refuse with `Reason::LinkageIdentity` pinning them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use slip_digest::display_name;
use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::abi::mangle;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::linkage::Linkage;
use slip_kiln::kiln::definition_lookup::{
    DeclIdentityMove, DeclIdentityMoveError, NamespaceRename,
};
use slip_kiln::kiln::source::{FileId, SourceManager};
use slip_kiln::linkage_deps::{Asked, Named, NotAnswered};
use slip_model::FileRef;
use slip_model::edits::{Reason, tiers};
use slip_model::migrate::{BasisLookup, BasisPartLoader, MigrateRule, StayReason};

use super::super::blocks::{MigrateClaimBuilder, opening_anchor, opening_file_span, opening_start};
use super::super::chains::{Link, Step};
use super::super::defined;
use super::super::holder;
use super::super::{FileCache, is_synthetic_or_invalid, namespace_scope_unit};
use super::spell;
use super::world::{Side, World};

/// Refuse any staying `S2:declared_only` external-linkage mangled declaration
/// whose Kiln identity changes under `world`'s movers, pinning the moving
/// entities responsible.
#[allow(clippy::too_many_arguments, reason = "plan-time guard shares claims.rs context")]
pub(super) fn check<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    world: &mut World<'_>,
    basis: &mut BasisLookup<'_, L>,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    builder: &mut MigrateClaimBuilder,
    counters: &mut BTreeMap<String, u64>,
) -> Result<(), String> {
    let Some((from, to)) = spell::namespace_paths(rule) else { return Ok(()) };
    let (movers, retained) = world.mover_selections();
    if movers.is_empty() {
        return Ok(());
    }
    let mut compared = Compared::requested();
    let ast = unit.ast();
    let sm = unit.sm();
    let candidates = collect_s2_candidates(ast, sm, world, basis, keys, file_cache)?;
    if candidates.is_empty() {
        return Ok(());
    }
    let rename = NamespaceRename { from: &from, to: &to };
    let Ok(unmoved) = prepare(unit, rename, &[], &[]) else {
        return Ok(());
    };
    let mut search = Search::new(unit, rename, &movers, &retained);

    let mut rows = Vec::new();
    for (first, unit_decl) in candidates {
        let pre = unmoved.declaration_key(first);
        if pre.is_ok() && search.whole.as_ref().is_some_and(|w| w.declaration_key(first) == pre) {
            continue;
        }
        rows.push((first, unit_decl, pre));
    }
    search.name(rows.iter().filter(|(_, _, pre)| pre.is_ok()).map(|&(first, ..)| first));

    for (first, unit_decl, pre) in rows {
        let culprits = if let Ok(pre_bytes) = &pre {
            let found = match &mut compared {
                Some(compared) => compared.culprits(&mut search, first, pre_bytes),
                None => search.culprits(first, pre_bytes),
            };
            if found.is_empty() {
                if search.whole.is_none() {
                    // Unrelated destination collision prevented the whole move and no
                    // single mover changed this declaration's identity.
                    continue;
                }
                moving_written_targets(ast, world, first)
            } else {
                found
            }
        } else {
            let found = moving_written_targets(ast, world, first);
            if found.is_empty() {
                continue;
            }
            found
        };

        let mut seen_keys = HashSet::new();
        let mut pinned = Vec::new();
        for m in culprits {
            let entity = keys.entity(m);
            if let Ok(key) = keys.key_id(entity)
                && seen_keys.insert(key)
            {
                let disp = display_name(ast, entity);
                builder.ensure_subject(key, disp);
                pinned.push(key);
            }
        }
        let Some((file, lo, hi)) = anchor_of_decl(unit, first, unit_decl, files) else {
            continue;
        };
        if pinned.is_empty() {
            *counters.entry("m4.rq.pin_none".to_owned()).or_default() += 1;
        }
        builder.push_refuse(
            file,
            lo,
            hi,
            Reason::LinkageIdentity,
            pinned.clone(),
            pinned,
            tiers::T0,
            None,
            files,
        )?;
        if builder.census() {
            let link = linkage_link(pre.is_ok(), search.whole.is_some());
            builder.record_chain((file, lo, hi), display_name(ast, first), vec![link], files);
        }
        *counters
            .entry(format!("m4.rq.refused.{}", Reason::LinkageIdentity.name()))
            .or_default() += 1;
    }
    match compared {
        Some(compared) => compared.write(unit, &search),
        None => Ok(()),
    }
}

#[cfg(test)]
thread_local! {
    /// The moves that [`prepare`] was asked for on this thread.
    pub(in crate::relocate) static PREPARED: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// One move, which the front end checks against every declaration of the unit.
fn prepare<'a>(
    unit: &'a Unit<'a>,
    rename: NamespaceRename<'a>,
    movers: &[DeclId],
    retained: &[DeclId],
) -> Result<DeclIdentityMove<'a>, DeclIdentityMoveError> {
    #[cfg(test)]
    PREPARED.set(PREPARED.get() + 1);
    DeclIdentityMove::new(unit.ast(), unit.sm(), rename, movers, retained)
}

/// The refusal-chain census's link for a linkage refusal (`spec/harness.md`
/// §6.6), from Kiln's declaration key before and after the move: unknown before
/// it, no identity plan for the whole move, or a key that changes.
fn linkage_link(key_known: bool, move_planned: bool) -> Link {
    let cause = match (key_known, move_planned) {
        (false, _) => "key_unknown",
        (true, false) => "move_refused",
        (true, true) => "key_changed",
    };
    Link::refused(Step::Linkage, format!("{}:{cause}", Reason::LinkageIdentity.name()))
}

/// External-linkage mangled staying functions and variables in this TU whose
/// unit has `StayReason::S2DeclaredOnly` and whose definition is not emitted here.
fn collect_s2_candidates<L: BasisPartLoader>(
    ast: &Ast,
    sm: &SourceManager,
    world: &mut World<'_>,
    basis: &mut BasisLookup<'_, L>,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
) -> Result<Vec<(DeclId, DeclId)>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if is_synthetic_or_invalid(ast, d) || node.has(DeclFlags::DEPENDENT_CTX) {
            continue;
        }
        let kind = node.kind();
        let is_func = matches!(
            kind,
            DeclKind::Function
                | DeclKind::CXXMethod
                | DeclKind::CXXConstructor
                | DeclKind::CXXDestructor
                | DeclKind::CXXConversion
        );
        let is_var = matches!(kind, DeclKind::Var | DeclKind::VarTemplateSpecialization);
        if (!is_func && !is_var) || ast.decls.builtin_id(d).is_some() {
            continue;
        }
        let first = ast.first(d);
        if !seen.insert(first) || world.side(first) == Side::M {
            continue;
        }
        if ast.linkage(first) != Linkage::External
            || mangle::has_internal_linkage(ast, first)
            || mangle::is_unmangled(ast, first)
        {
            continue;
        }
        if is_func {
            if defined::emitted_where_used(ast, sm, file_cache, first)? {
                continue;
            }
            let mut defined_here = false;
            for r in ast.redecls_of(first) {
                if defined::is_func_defined_here(ast, r)? {
                    defined_here = true;
                    break;
                }
            }
            if defined_here {
                continue;
            }
        } else if ast.redecls_of(first).any(|r| defined::is_var_definition(ast, r)) {
            continue;
        }
        let e = keys.entity(first);
        let unit_decl = s2_unit_of(ast, keys, first, e);
        if !is_s2_stay(basis, keys, e)? && !is_s2_stay(basis, keys, unit_decl)? {
            continue;
        }
        out.push((first, unit_decl));
    }
    Ok(out)
}

fn s2_unit_of(ast: &Ast, keys: &Keys<'_>, d: DeclId, e: DeclId) -> DeclId {
    let is_func = ast.decls.get(d).kind().is_function();
    let mut unit_decl = if is_func && defined::is_hidden_friend(ast, d, e) {
        let lex = ast.decls.lexical_ctx(d).expect("hidden friend has lexical record");
        namespace_scope_unit(ast, keys, lex)
    } else {
        namespace_scope_unit(ast, keys, d)
    };
    if is_func
        && unit_decl != e
        && let Some(class) = defined::hidden_friend_template_class(ast, unit_decl)
    {
        unit_decl = namespace_scope_unit(ast, keys, class);
    }
    unit_decl
}

fn is_s2_stay<L: BasisPartLoader>(
    basis: &mut BasisLookup<'_, L>,
    keys: &mut Keys<'_>,
    decl: DeclId,
) -> Result<bool, String> {
    let Ok(key) = keys.key_id(decl) else { return Ok(false) };
    Ok(basis
        .stay_reasons(&key)?
        .is_some_and(|reasons| reasons.contains(&StayReason::S2DeclaredOnly)))
}

/// The search for the movers that change the identity of a staying declaration
/// (WP-1004). The front end says which declarations a linkage name is written with
/// ([`NameDependencies`](slip_kiln::linkage_deps::NameDependencies)), once for the
/// unit. The moves that are prepared are the whole one, that of the movers in no name
/// and one for each mover in a name. A row that the record leaves open is searched
/// among all movers.
struct Search<'a> {
    unit: &'a Unit<'a>,
    rename: NamespaceRename<'a>,
    movers: &'a [DeclId],
    retained: &'a [DeclId],
    /// The whole move, unless the front end refuses it.
    whole: Option<DeclIdentityMove<'a>>,
    /// What the record says of each row.
    named: HashMap<DeclId, Result<Named, &'static str>>,
    /// Every mover in the name of some row, in their order.
    in_names: Vec<DeclId>,
    /// The move of the movers that are in no name of a row. A key that it changes
    /// holds more than the linkage name.
    others: Option<DeclIdentityMove<'a>>,
    /// The move of one mover alone, by mover; `None` where the front end refuses it.
    alone: HashMap<DeclId, Option<DeclIdentityMove<'a>>>,
    tally: Tally,
}

/// How the rows of one unit were answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Tally {
    /// Rows that needed the names of the movers in them.
    asked: usize,
    /// Rows left to trial moves of all movers, by cause.
    open: BTreeMap<&'static str, usize>,
    /// Rows with a mover that only the search for ABI tags reached.
    tag_only: usize,
    /// Moves prepared over the whole unit.
    plans: usize,
}

impl<'a> Search<'a> {
    fn new(
        unit: &'a Unit<'a>,
        rename: NamespaceRename<'a>,
        movers: &'a [DeclId],
        retained: &'a [DeclId],
    ) -> Self {
        let mut search = Self {
            unit,
            rename,
            movers,
            retained,
            whole: None,
            named: HashMap::new(),
            in_names: Vec::new(),
            others: None,
            alone: HashMap::new(),
            tally: Tally::default(),
        };
        search.whole = search.moving(movers).ok();
        search
    }

    fn moving(&mut self, movers: &[DeclId]) -> Result<DeclIdentityMove<'a>, DeclIdentityMoveError> {
        self.tally.plans += 1;
        prepare(self.unit, self.rename, movers, self.retained)
    }

    /// Asks the front end's record for the movers in the name of each of `rows`.
    fn name(&mut self, rows: impl Iterator<Item = DeclId>) {
        let mut rows = rows.peekable();
        if rows.peek().is_none() {
            return;
        }
        let unit = self.unit;
        let record = unit.name_dependencies();
        let asked = Asked::new(unit.ast(), unit.sm(), self.movers);
        let mut in_names = BTreeSet::new();
        for first in rows {
            let named = record.ok_or("no_front_end").and_then(|record| {
                record.named(first, &asked).map_err(|why| match why {
                    NotAnswered::NoRow => "no_row",
                    NotAnswered::Symbols => "symbols",
                    NotAnswered::Attribution => "attribution",
                })
            });
            if let Ok(named) = &named {
                in_names.extend(named.spelled.iter().chain(&named.tag_only).copied());
            }
            self.named.insert(first, named);
        }
        self.others = self.moving_others(&in_names);
        self.in_names = in_names.into_iter().collect();
    }

    /// The move of every mover outside `in_names`, less those that the front end
    /// does not even let move alone: they are no culprits.
    fn moving_others(&mut self, in_names: &BTreeSet<DeclId>) -> Option<DeclIdentityMove<'a>> {
        let ast = self.unit.ast();
        let mut others: Vec<DeclId> =
            self.movers.iter().copied().filter(|m| !in_names.contains(m)).collect();
        loop {
            let incoming = match self.moving(&others) {
                Ok(plan) => return Some(plan),
                Err(DeclIdentityMoveError::DestinationCollision { incoming, .. }) => incoming,
                Err(_) => return None,
            };
            let mover = ast.entity_key(ast.described_template(incoming).unwrap_or(incoming));
            let at = others.binary_search(&mover).ok()?;
            if self.alone(mover).is_some() {
                return None;
            }
            others.remove(at);
        }
    }

    /// The movers that change the key `pre` of `first`, in their order.
    fn culprits(&mut self, first: DeclId, pre: &[u8]) -> Vec<DeclId> {
        self.tally.asked += 1;
        match self.by_name(first, pre) {
            Ok(found) => found,
            Err(cause) => {
                *self.tally.open.entry(cause).or_default() += 1;
                self.tried(first, pre)
            }
        }
    }

    /// The culprits from the front end's record, or why it does not decide them. The
    /// record says which movers can be one, the key of `first` under the move of each
    /// alone says which are: all in the name of any row are tried, since a key also
    /// holds constraints that its name does not.
    fn by_name(&mut self, first: DeclId, pre: &[u8]) -> Result<Vec<DeclId>, &'static str> {
        let named = self.named.get(&first).ok_or("no_row")?.as_ref().map_err(|&why| why)?;
        self.tally.tag_only += usize::from(!named.tag_only.is_empty());
        let others = self.others.as_ref().ok_or("others_refused")?;
        if others.declaration_key(first).as_deref() != Ok(pre) {
            return Err("not_in_name");
        }
        let mut found = Vec::new();
        for i in 0..self.in_names.len() {
            let mover = self.in_names[i];
            if self.changes_alone(mover, first, pre) {
                found.push(mover);
            }
        }
        if found.is_empty() && self.whole.is_some() {
            return Err("only_together");
        }
        Ok(found)
    }

    fn alone(&mut self, mover: DeclId) -> Option<&DeclIdentityMove<'a>> {
        if !self.alone.contains_key(&mover) {
            let plan = self.moving(&[mover]).ok();
            self.alone.insert(mover, plan);
        }
        self.alone[&mover].as_ref()
    }

    fn changes_alone(&mut self, mover: DeclId, first: DeclId, pre: &[u8]) -> bool {
        self.alone(mover).is_some_and(|plan| plan.declaration_key(first).as_deref() != Ok(pre))
    }

    /// The culprits by trial moves of all movers.
    fn tried(&mut self, first: DeclId, pre: &[u8]) -> Vec<DeclId> {
        let mut found = Vec::new();
        if self.whole.is_none() || !self.halve(first, pre, self.movers, &mut found) {
            found.clear();
            for &mover in self.movers {
                if self.changes_alone(mover, first, pre) {
                    found.push(mover);
                }
            }
        }
        found
    }

    fn halve(
        &mut self,
        first: DeclId,
        pre: &[u8],
        slice: &[DeclId],
        out: &mut Vec<DeclId>,
    ) -> bool {
        if slice.is_empty() {
            return true;
        }
        let Ok(plan) = self.moving(slice) else { return false };
        let Ok(key) = plan.declaration_key(first) else { return false };
        if key.as_ref() == pre {
            return true;
        }
        if slice.len() == 1 {
            out.push(slice[0]);
            return true;
        }
        let (low, high) = slice.split_at(slice.len() / 2);
        self.halve(first, pre, low, out) && self.halve(first, pre, high, out)
    }
}

/// The cross-check of [`Search`], for tests and measurements: with
/// `SLIP_S2_LINKAGE_CHECK` naming a file, both searches run for every row, the
/// trial's answer is kept, and one line per unit (with the time of the check without
/// the trials, and theirs) and per disagreement is added to the file.
struct Compared {
    /// When [`check`] began, and the time of the trials since.
    began: Instant,
    trials: Duration,
    rows: usize,
    differ: Vec<Difference>,
    file: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
struct Difference {
    first: DeclId,
    named: Vec<DeclId>,
    tried: Vec<DeclId>,
}

impl Compared {
    const ENV: &str = "SLIP_S2_LINKAGE_CHECK";

    fn requested() -> Option<Self> {
        std::env::var_os(Self::ENV).map(|file| Self::with_file(file.into()))
    }

    fn with_file(file: PathBuf) -> Self {
        let (began, trials) = (Instant::now(), Duration::ZERO);
        Self { began, trials, rows: 0, differ: Vec::new(), file }
    }

    fn culprits(&mut self, search: &mut Search<'_>, first: DeclId, pre: &[u8]) -> Vec<DeclId> {
        self.rows += 1;
        let named = search.culprits(first, pre);
        // The trials of the check are not part of what the search costs.
        let tally = search.tally.clone();
        let trial = Instant::now();
        let tried = search.tried(first, pre);
        self.trials += trial.elapsed();
        search.tally = tally;
        if named != tried {
            self.differ.push(Difference { first, named, tried: tried.clone() });
        }
        tried
    }

    fn write(&self, unit: &Unit<'_>, search: &Search<'_>) -> Result<(), String> {
        let ast = unit.ast();
        let names = |list: &[DeclId]| {
            list.iter().map(|&d| display_name(ast, d)).collect::<Vec<_>>().join(" | ")
        };
        let main = unit.main_file().map_or("?", |f| unit.sm().file_name(f));
        let Tally { asked, open, tag_only, plans } = &search.tally;
        let mut text = format!(
            "unit\t{main}\twhole={}\tmovers={}\tin_names={}\tothers={}\trows={}\tasked={asked}\topen={open:?}\ttag_only={tag_only}\t\
             plans={plans}\tdiffer={}\tcheck_ms={}\ttrial_ms={}\n",
            search.whole.is_some(),
            search.movers.len(),
            search.in_names.len(),
            search.others.is_some(),
            self.rows,
            self.differ.len(),
            self.began.elapsed().saturating_sub(self.trials).as_millis(),
            self.trials.as_millis(),
        );
        for Difference { first, named, tried } in &self.differ {
            let _ = writeln!(
                text,
                "differ\t{main}\t{}\tnamed: {}\ttried: {}",
                display_name(ast, *first),
                names(named),
                names(tried)
            );
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)
            .and_then(|mut file| std::io::Write::write_all(&mut file, text.as_bytes()))
            .map_err(|e| format!("{}: {}: {e}", Self::ENV, self.file.display()))
    }
}

fn moving_written_targets(ast: &Ast, world: &mut World<'_>, first: DeclId) -> Vec<DeclId> {
    let redecls: HashSet<DeclId> = ast.redecls_of(first).collect();
    let mut holders = holder::HolderCache::default();
    let mut out = Vec::new();
    for (id, row) in ast.written_refs.iter() {
        let Some(writer) = holder::writer_of(ast, id, &mut holders) else { continue };
        if !redecls.contains(&writer) {
            continue;
        }
        let Some(target) = row.found.or(row.entity) else { continue };
        let stripped = ast.strip_shadow(target);
        if world.side(stripped) == Side::M {
            out.push(ast.entity_key(ast.described_template(stripped).unwrap_or(stripped)));
        }
    }
    out
}

fn anchor_of_decl(
    unit: &Unit<'_>,
    first: DeclId,
    unit_decl: DeclId,
    files: &dyn Fn(FileId) -> Option<FileRef>,
) -> Option<(FileId, u64, u64)> {
    let ast = unit.ast();
    let sm = unit.sm();
    for r in ast.redecls_of(first).chain(ast.redecls_of(unit_decl)) {
        let Some(ext) = ast.decl_extents.get(r) else { continue };
        for span in [ext.name, ext.full] {
            if let (Some((f1, lo)), Some((f2, hi))) = (sm.offset_of(span.lo), sm.offset_of(span.hi))
                && f1 == f2
                && lo <= hi
                && files(f1).is_some()
            {
                return Some((f1, u64::from(lo), u64::from(hi)));
            }
            if let Some((f, off)) = opening_start(sm, span) {
                let close = opening_file_span(sm, span).map(|(_, _, hi)| hi);
                let (at_file, lo, hi, _, _) = opening_anchor(unit, span.lo, f, off, close);
                if lo <= hi && files(at_file).is_some() {
                    return Some((at_file, lo, hi));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod search_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_scratch::Scratch;
    use slip_kiln::{ParseOptions, tree::Tree};
    use slip_model::{edits::Piece, transform::Ownership};

    #[test]
    fn wp484_linkage_fallback_reads_a_prototype_in_a_redeclaration() {
        // Only the second declaration of take spells Tag directly. A callback
        // under a different declaration must not leak into the fallback.
        let source = "namespace legacy {
            struct Tag {}; struct Other {};
            using Callback = void (*)(Tag);
            void take(Callback);
            void take(void (*)(Tag));
            void unrelated(void (*)(Other));
        }";
        let scratch = Scratch::in_test_root_or_temp("wp484-linkage").unwrap();
        let tree = Tree::new(&scratch, "roots", &[("a.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("a.cpp", "c++17", &[]);
        let mut options = ParseOptions::default();
        options.written = true;
        options.pp_record = true;
        let (_, ran) = tree
            .parse(&observer, &options, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let file = unit.main_file().unwrap();
                let input = &unit.inputs()[0];
                let own = Ownership {
                    owned: vec![input.path.clone()],
                    readonly: vec![],
                    rebuilt: vec![],
                };
                let rule = MigrateRule::parse("legacy", "acme").unwrap();
                let mut builder = MigrateClaimBuilder::new();
                let lo = source.find("legacy").unwrap() as u64;
                builder
                    .push_replace(
                        file,
                        lo,
                        lo + 6,
                        vec![Piece::Literal(b"acme".to_vec())],
                        Vec::new(),
                        tiers::T0,
                        None,
                        &|id| (id == file).then(|| input.clone()),
                    )
                    .unwrap();
                let mut world = World::build(unit, &rule, &own, &builder).unwrap();
                let first = ast
                    .decls
                    .ids()
                    .find(|&d| {
                        ast.decls.get(d).kind().is_function()
                            && display_name(ast, d).starts_with("legacy::take(")
                    })
                    .map(|d| ast.first(d))
                    .unwrap();
                assert_eq!(ast.redecls_of(first).count(), 2);
                let moving = moving_written_targets(ast, &mut world, first);
                let names: Vec<_> = moving.into_iter().map(|d| display_name(ast, d)).collect();
                assert!(names.iter().any(|name| name == "legacy::Tag"), "{names:?}");
                assert!(!names.iter().any(|name| name == "legacy::Other"), "{names:?}");
            })
            .unwrap();
        ran.unwrap();
    }

    #[test]
    fn wp484_linkage_fallback_reads_direct_and_nested_parameter_types() {
        let cases = [
            ("direct_val", "namespace legacy { struct Tag {}; void take(Tag); }"),
            ("direct_ref", "namespace legacy { struct Tag {}; void take(const Tag &); }"),
            ("nested_proto", "namespace legacy { struct Tag {}; void take(void (*)(Tag)); }"),
            ("return_type", "namespace legacy { struct Tag {}; Tag take(int); }"),
        ];
        for (label, source) in cases {
            let scratch = Scratch::in_test_root_or_temp(&format!("wp484-f2-{label}")).unwrap();
            let tree = Tree::new(&scratch, "roots", &[("a.cpp", source.as_bytes())]).unwrap();
            let observer = tree.observer("a.cpp", "c++17", &[]);
            let mut options = ParseOptions::default();
            options.written = true;
            options.pp_record = true;
            let mut names = Vec::new();
            let (_, ran) = tree
                .parse(&observer, &options, |unit| {
                    assert_eq!(unit.errors(), 0, "{label}");
                    let ast = unit.ast();
                    let file = unit.main_file().unwrap();
                    let input = &unit.inputs()[0];
                    let own = Ownership {
                        owned: vec![input.path.clone()],
                        readonly: vec![],
                        rebuilt: vec![],
                    };
                    let rule = MigrateRule::parse("legacy", "acme").unwrap();
                    let mut builder = MigrateClaimBuilder::new();
                    let lo = source.find("legacy").unwrap() as u64;
                    builder
                        .push_replace(
                            file,
                            lo,
                            lo + 6,
                            vec![Piece::Literal(b"acme".to_vec())],
                            Vec::new(),
                            tiers::T0,
                            None,
                            &|id| (id == file).then(|| input.clone()),
                        )
                        .unwrap();
                    let mut world = World::build(unit, &rule, &own, &builder).unwrap();
                    let first = ast
                        .decls
                        .ids()
                        .find(|&d| {
                            ast.decls.get(d).kind().is_function()
                                && display_name(ast, d).starts_with("legacy::take(")
                        })
                        .map(|d| ast.first(d))
                        .unwrap();
                    names = moving_written_targets(ast, &mut world, first)
                        .into_iter()
                        .map(|d| display_name(ast, d))
                        .collect();
                })
                .unwrap();
            ran.unwrap();
            assert!(
                names.iter().any(|n| n == "legacy::Tag"),
                "{label}: expected legacy::Tag in moving_written_targets, got {names:?}"
            );
        }
    }
}
