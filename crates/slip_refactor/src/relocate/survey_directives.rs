//! Directives (`FACT_KIND_DIRECTIVES`, kind 21), one-pass per-TU directive token table
//! (`FACT_KIND_DIRECTIVE_TABLE`, kind 22), and namespace aliases (`FACT_KIND_ALIASES`,
//! kind 24) raw fact writers (`09` §3.3, §7 U1/U3, §14.3; WP-192).
//!
//! Pure functions of one translation unit, the migration rule, and the file
//! ownership classes: never reads a stay set, policy, or basis.
//!
//! **Scale invariant (`09` §14.3):** the directive token table is built in
//! **one single pass** over the translation unit's tokens, verified by
//! `directive_table_passes == 1` (`m4.s0.directive_table_passes`). Each directive's
//! `unit_pos` is resolved by binary search against that single-pass table.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole, RefUdirPath, WrittenRefId};
use slip_kiln::kiln::directive_witnesses::{
    MovedDeclarations, UsingDirectiveWitnessIndex, UsingDirectiveWitnesses,
};
use slip_kiln::kiln::pp::{Origin, PpRecord};
use slip_kiln::kiln::source::{Loc, SourceManager};
use slip_kiln::ranges::unit_order;
use slip_kiln::written::{DetailedRef, DirectivePath, Lookup, all_dependent_names, decl_names};
use slip_model::Digest;
use slip_model::migrate::{
    AliasEntry, AliasesFact, DIRECTIVE_BEFORE_SAMPLE_MAX, DirectiveEntry, DirectiveScope,
    DirectiveTableFact, DirectiveTokenClass, DirectiveTokenEntry, DirectiveWitnessRecord,
    DirectivesFact, MigrateRule, TokenTier,
};
use slip_model::transform::FileClass;

use super::holder::{Holder, HolderCache, unit_holding};
use super::survey_names::{first_ident_at, immediate_namespace};
use super::{
    AliasRedecls, FileCache, NsCache, alias_scope, is_synthetic_or_invalid, unit_key, unit_key_why,
};

pub(super) struct DirectivesSurveyOutput {
    pub directives: BTreeMap<Vec<u8>, DirectivesFact>,
    /// Stored in the TU's main file `FactBlob` when non-empty.
    pub directive_table: Option<(Vec<u8>, DirectiveTableFact)>,
    pub aliases: BTreeMap<Vec<u8>, AliasesFact>,
    /// Number of token-table passes made for this translation unit (must always be 1).
    pub directive_table_passes: u64,
    /// WP-255: the recorded directives by Kiln's witness answer, `exact` or
    /// `unknown`, and the unknown ones by each reason of their gaps
    /// (`m4.survey.udir_witness.*`).
    pub witness_counts: BTreeMap<String, u64>,
}

/// WP-255: the moved set of Kiln's witness index, every declaration under `--from`,
/// namespaces included (Kiln compares by first declaration); empty when the unit
/// records no directive.
fn witness_moved_set(
    ast: &Ast,
    udir_decls: &[UdirDeclEntry],
    ns_cache: &mut NsCache<'_>,
) -> Vec<DeclId> {
    if udir_decls.is_empty() {
        return Vec::new();
    }
    ast.decls
        .ids()
        .filter(|&d| {
            ast.decls.get(d).kind() != DeclKind::TranslationUnit && ns_cache.under_from(ast, d)
        })
        .collect()
}

/// Kiln's answer for directive `d` (WP-255), each witness by the unit key or the
/// canonical namespace path of the moved declaration it denotes (`unkeyed` for
/// neither).
fn witness_record(
    index: &mut UsingDirectiveWitnessIndex<'_>,
    unit: &Unit<'_>,
    d: DeclId,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> DirectiveWitnessRecord {
    match index.query(d) {
        UsingDirectiveWitnesses::Exact(list) => exact_witness_record(
            list.iter().map(|w| w.moved),
            unit.ast(),
            unit.sm(),
            keys,
            params,
            ns_cache,
            file_cache,
        ),
        unknown @ UsingDirectiveWitnesses::Unknown(_) => {
            let reasons = slip_kiln::directive_witnesses::gap_reasons(&unknown);
            DirectiveWitnessRecord::Unknown { reasons }
        }
    }
}

/// An exact answer's record (WP-255): each moved declaration a witness denotes, by
/// its unit key or canonical namespace path. A namespace alias, a declaration whose
/// unit has no key, and one whose text no unit holds are `unkeyed`.
fn exact_witness_record(
    moved: impl IntoIterator<Item = DeclId>,
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> DirectiveWitnessRecord {
    let mut found_keys: BTreeSet<Digest> = BTreeSet::new();
    let mut namespaces: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();
    let mut unkeyed = false;
    for m in moved {
        match ast.decls.get(m).kind() {
            DeclKind::Namespace => {
                let path = ns_cache
                    .canonical_path(ast, m)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, m));
                if path.is_empty() {
                    unkeyed = true;
                } else {
                    namespaces.insert(path);
                }
            }
            DeclKind::NamespaceAlias => unkeyed = true,
            _ => match unit_holding(ast, keys, params, m) {
                Holder::Unit(u) => match unit_key_why(ast, sm, keys, file_cache, u) {
                    Ok(key) => {
                        found_keys.insert(key);
                    }
                    Err(_) => unkeyed = true,
                },
                Holder::Text | Holder::Outside => unkeyed = true,
            },
        }
    }
    DirectiveWitnessRecord::Exact {
        keys: found_keys.into_iter().collect(),
        namespaces: namespaces.into_iter().collect(),
        unkeyed,
    }
}

/// `m4.survey.udir_witness.{exact,unknown}` and `m4.survey.udir_witness.gap.<reason>`.
fn count_witnesses(record: &DirectiveWitnessRecord, counts: &mut BTreeMap<String, u64>) {
    let mut bump = |name: String| *counts.entry(name).or_default() += 1;
    match record {
        DirectiveWitnessRecord::Exact { .. } => bump("m4.survey.udir_witness.exact".to_owned()),
        DirectiveWitnessRecord::Unknown { reasons } => {
            bump("m4.survey.udir_witness.unknown".to_owned());
            for r in reasons {
                bump(format!("m4.survey.udir_witness.gap.{}", r.name()));
            }
        }
    }
}

/// The first row whose directive path Kiln could not verify (`FailClosed`, Kiln
/// `spec/ast.md` §18.16.4), kept while crediting reach: it fails the extract closed when
/// the unit writes a directive this fact records (WP-245).
#[derive(Default)]
struct PathUnknown {
    first: Option<String>,
    count: u64,
}

impl PathUnknown {
    fn note(&mut self, ast: &Ast, referent: DeclId) {
        self.count += 1;
        if self.first.is_none() {
            self.first = Some(slip_digest::display_name(ast, referent));
        }
    }
}

struct RawTableToken {
    loc: Loc,
    file: Vec<u8>,
    lo: u64,
    hi: u64,
    ident: Vec<u8>,
    tier: TokenTier,
    class: DirectiveTokenClass,
}

type PerFileAliasMap = BTreeMap<Vec<u8>, BTreeMap<(u64, u64, Vec<u8>), AliasEntry>>;
type UdirDeclEntry = (DeclId, Vec<Vec<u8>>, Vec<u8>, u64);

struct DirectiveTableBuild {
    table_locs: Vec<Loc>,
    directive_table: Option<(Vec<u8>, DirectiveTableFact)>,
}

/// Reach recorded for one `UsingDirective` or `NamespaceAlias` (WP-192 WA3/WA4).
#[derive(Default)]
struct ReachAcc {
    keys: BTreeSet<Digest>,
    unkeyed: bool,
}

impl ReachAcc {
    fn record(&mut self, unit: Option<Digest>) {
        match unit {
            Some(k) => {
                self.keys.insert(k);
            }
            None => {
                self.unkeyed = true;
            }
        }
    }

    fn merge_from(&mut self, other: &ReachAcc) {
        self.keys.extend(other.keys.iter().copied());
        self.unkeyed |= other.unkeyed;
    }
}

#[derive(Default)]
struct PriorMembers {
    keyed: Vec<(Loc, Digest)>,
    earliest_unkeyed: Option<Loc>,
    /// WP-266: the last keyless member, for [`NamespacePriorMembers::after`].
    latest_unkeyed: Option<Loc>,
}

impl PriorMembers {
    fn record(&mut self, sm: &SourceManager, loc: Loc, key: Option<Digest>) {
        if let Some(key) = key {
            self.keyed.push((loc, key));
        } else if loc.is_valid() {
            if self.earliest_unkeyed.is_none_or(|first| unit_order(sm, loc, first).is_lt()) {
                self.earliest_unkeyed = Some(loc);
            }
            if self.latest_unkeyed.is_none_or(|last| unit_order(sm, last, loc).is_lt()) {
                self.latest_unkeyed = Some(loc);
            }
        }
    }

    /// The keyed members declared after `loc`, and whether a keyless one is.
    fn after<'a>(&'a self, sm: &SourceManager, loc: Loc) -> (&'a [(Loc, Digest)], bool) {
        let cut = self.keyed.partition_point(|(mloc, _)| unit_order(sm, *mloc, loc).is_le());
        let unkeyed = self.latest_unkeyed.is_some_and(|last| unit_order(sm, loc, last).is_lt());
        (&self.keyed[cut..], unkeyed)
    }

    fn sort(&mut self, sm: &SourceManager) {
        self.keyed.sort_by(|(a, ka), (b, kb)| unit_order(sm, *a, *b).then_with(|| ka.cmp(kb)));
    }

    fn before(&self, sm: &SourceManager, loc: Loc) -> (Vec<Digest>, bool, bool) {
        let cut = self.keyed.partition_point(|(mloc, _)| unit_order(sm, *mloc, loc).is_lt());
        let mut keys = BTreeSet::new();
        let mut has_more = false;
        for &(_, key) in &self.keyed[..cut] {
            if keys.len() == DIRECTIVE_BEFORE_SAMPLE_MAX && !keys.contains(&key) {
                has_more = true;
                break;
            }
            keys.insert(key);
        }
        let unkeyed = self.earliest_unkeyed.is_some_and(|first| unit_order(sm, first, loc).is_lt());
        (keys.into_iter().collect(), has_more, unkeyed)
    }
}

#[derive(Default)]
struct NamespacePriorMembers {
    direct: PriorMembers,
    nested: PriorMembers,
}

impl NamespacePriorMembers {
    /// WP-266: the first eight distinct keys, in translation-unit order, of the
    /// members in or below the namespace declared after `loc` (ascending), whether
    /// there are more, and whether a keyless one is declared after it.
    fn after(&self, sm: &SourceManager, loc: Loc) -> (Vec<Digest>, bool, bool) {
        let (direct, direct_unkeyed) = self.direct.after(sm, loc);
        let (nested, nested_unkeyed) = self.nested.after(sm, loc);
        let mut later: Vec<(Loc, Digest)> = direct.iter().chain(nested).copied().collect();
        later.sort_by(|(a, ka), (b, kb)| unit_order(sm, *a, *b).then_with(|| ka.cmp(kb)));
        let mut keys = BTreeSet::new();
        let mut has_more = false;
        for (_, key) in later {
            if keys.len() == DIRECTIVE_BEFORE_SAMPLE_MAX && !keys.contains(&key) {
                has_more = true;
                break;
            }
            keys.insert(key);
        }
        (keys.into_iter().collect(), has_more, direct_unkeyed || nested_unkeyed)
    }
}

/// # Errors
///
/// `lookup_unknown` when the unit writes an owned using-directive nominating a namespace
/// under `--from` and a reference's directive path is `FailClosed` (Kiln could not
/// verify which directives found it, so which directives it reaches is unknown; WP-245).
#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "single-pass directive table build plus O(D log T) directive and alias fact extraction, \
              with the shared extract caches and the hold writer's paired reach"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    paired_reach: &[(DeclId, Option<Digest>)],
    dest_closure_idents: &HashSet<Vec<u8>>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> Result<DirectivesSurveyOutput, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let pp = unit.pp_record();
    let mut params = HolderCache::default();

    // 1. Build the ONE per-TU directive token table in ONE SINGLE PASS (`09` §3.3, §14.3).
    //    `directive_table_passes` counts actual invocations of `build_directive_table_one_pass`
    //    (MF2: real counter, not a literal).
    let mut directive_table_passes: u64 = 0;
    let DirectiveTableBuild { table_locs, directive_table } = build_directive_table_one_pass(
        unit,
        all_refs,
        dest_closure_idents,
        pp,
        keys,
        &mut params,
        file_cache,
        &mut directive_table_passes,
    );

    // 2a. Build the transitive alias-parent map (WA4): for every `NamespaceAlias` `A`, record
    //     every alias `P` that `A`'s target names directly (`namespace A = P;`) or in its
    //     qualifier (`namespace A = P::sub;`), keyed by the representative of the alias's
    //     re-declarations (WB2).
    //     Also index `RefRole::UsingDirective` written-ref entries by `range.hi` so directives
    //     written through an alias (`using namespace GL;` / `using namespace GL::sub;`) credit
    //     their reached units to that alias's chain.
    let wr_table = &ast.written_refs;
    // WB2 (fix round 2): an alias is keyed by its re-declarations' representative, not by
    // `ast.first` (Kiln chains no alias re-declarations; `AliasRedecls`).
    let redecls = AliasRedecls::build(ast);
    let mut alias_parents: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
    let mut udir_refs_by_hi: HashMap<Loc, Vec<WrittenRefId>> = HashMap::new();

    for (id, e) in wr_table.iter() {
        match e.role {
            RefRole::NamespaceAlias => {
                if let Some(enc) = super::holder::namespace_alias_of(ast, id) {
                    let child = redecls.canon(enc);
                    if let Some(ent) = e.entity
                        && ast.decls.get(ent).kind() == DeclKind::NamespaceAlias
                    {
                        push_unique(&mut alias_parents, child, redecls.canon(ent));
                    }
                    collect_qual_aliases(ast, &redecls, id, &mut |parent_alias| {
                        push_unique(&mut alias_parents, child, parent_alias);
                    });
                }
            }
            RefRole::UsingDirective => {
                if e.range.hi.is_valid() {
                    udir_refs_by_hi.entry(e.range.hi).or_default().push(id);
                }
            }
            _ => {}
        }
    }

    // Also include `ast.using_target` edges for aliases (covers aliases even when written-ref
    // enclosing was not set or for aliases in headers/macros).
    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() == DeclKind::NamespaceAlias
            && let Some(target) = ast.using_target(d)
            && ast.decls.get(target).kind() == DeclKind::NamespaceAlias
        {
            push_unique(&mut alias_parents, redecls.canon(d), redecls.canon(target));
        }
    }

    // 2b. Index references reached through each `UsingDirective` and through each
    //     `NamespaceAlias` (credited transitively along `alias_parents`, WA4; tracking
    //     keyless/unkeyed reached units, WA3; routing closures through `unit_holding`, SF2).
    let mut reached_by_udir: HashMap<DeclId, ReachAcc> = HashMap::new();
    let mut reached_by_alias: HashMap<DeclId, ReachAcc> = HashMap::new();
    let mut path_unknown = PathUnknown::default();
    // WP-305 (U1): a namespace or alias row that qualifies another row is reached
    // through its directives by what that row's name reaches (credited along the
    // chain below), not as an unkeyed unit of its own.
    let is_qualifier: HashSet<WrittenRefId> = wr_table
        .iter()
        .filter_map(|(_, e)| match e.qualifier.link() {
            QualLink::Entry(q) => Some(q),
            QualLink::None | QualLink::Global | QualLink::Specifier => None,
        })
        .collect();
    // WP-305 (U1): a using-directive's or alias's own target name found through
    // directives (`using namespace sys;` through `using namespace llvm;`): every unit
    // reached through the directive or alias is reached through them too.
    let mut udir_edges: Vec<(DeclId, Vec<DeclId>)> = Vec::new();
    let mut alias_edges: Vec<(DeclId, Vec<DeclId>)> = Vec::new();

    // Helper: resolve a non-namespace/non-alias referent to `Some(key)` or `None` (unkeyed).
    // WP-245: a namespace or alias found through a directive path (`inner` in
    // `inner::D`, through `using namespace hub;`) is reached through every directive of
    // its path: it has no unit key, so it is credited as an unkeyed reach (U1 reads it as
    // a reached stayer, `spec/migrate.md` §2.2); with no path it is skipped as before
    // (its members are credited by their own rows).
    let resolve_reached = |keys: &mut Keys<'_>,
                           params: &mut HolderCache,
                           file_cache: &mut FileCache<'_>,
                           referent: DeclId,
                           has_path: bool|
     -> Option<Option<Digest>> {
        if matches!(
            ast.decls.get(referent).kind(),
            DeclKind::Namespace | DeclKind::NamespaceAlias | DeclKind::TranslationUnit
        ) {
            return has_path.then_some(None);
        }
        let unit_opt = match unit_holding(ast, keys, params, referent) {
            Holder::Unit(u) => unit_key(ast, sm, keys, file_cache, u),
            Holder::Text | Holder::Outside => None,
        };
        Some(unit_opt)
    };

    for r in all_refs {
        // WP-245 (DU-1): every directive of Kiln's path reached the referent, not only
        // its innermost link; a path Kiln could not verify is noted (fails closed below).
        let path = r.udir_path.directives(ast);
        let has_path = !path.is_empty() || r.udir_path.is_fail_closed();
        if is_namespace_like(ast, r.referent) && !is_qualifier.contains(&r.id) {
            // WP-305 (U1): the directives that found this name or any of its qualifiers
            // (`deep` in `using namespace deep::in;`); a qualifier row itself is
            // credited by the name it qualifies (`credit_qualifier_paths`).
            let mut links = path.to_vec();
            credit_qualifier_paths(ast, r.id, &mut |udir| links.push(udir));
            if !links.is_empty()
                && !route_namespace_target(
                    ast,
                    &redecls,
                    r.id,
                    &links,
                    &mut udir_edges,
                    &mut alias_edges,
                )
            {
                for &udir in &links {
                    reached_by_udir.entry(udir).or_default().record(None);
                }
            }
        }
        let Some(unit_opt) = resolve_reached(keys, &mut params, file_cache, r.referent, has_path)
        else {
            continue;
        };
        if r.udir_path.is_fail_closed() {
            path_unknown.note(ast, r.referent);
        }
        if !is_namespace_like(ast, r.referent) {
            for &udir in path {
                reached_by_udir.entry(udir).or_default().record(unit_opt);
            }
            credit_qualifier_paths(ast, r.id, &mut |udir| {
                reached_by_udir.entry(udir).or_default().record(unit_opt);
            });
        }
        // Walk the qualifier link chain to see if this reference passed through any NamespaceAlias.
        collect_qual_aliases(ast, &redecls, r.id, &mut |q_alias| {
            credit_alias_chain(q_alias, &alias_parents, &mut |a| {
                reached_by_alias.entry(a).or_default().record(unit_opt);
            });
        });
    }

    // Also inspect per-specialisation rows (`ast.written_refs.specs()`) so dependent calls
    // resolved inside template instantiations (`GL::rf(t)`, `rf(t)` via directive) are credited.
    for (_, inst) in wr_table.specs() {
        let Some(referent) = inst.entity else { continue };
        let status = ast.spec_udir_path_status(inst);
        let fail_closed = status == RefUdirPath::FailClosed;
        let path = ast.spec_udir_path(inst);
        let has_path = !path.is_empty() || fail_closed;
        let Some(unit_opt) = resolve_reached(keys, &mut params, file_cache, referent, has_path)
        else {
            continue;
        };
        if fail_closed {
            path_unknown.note(ast, referent);
        }
        for &udir in path {
            reached_by_udir.entry(udir).or_default().record(unit_opt);
        }
        if !is_namespace_like(ast, referent) {
            credit_qualifier_paths(ast, inst.entry, &mut |udir| {
                reached_by_udir.entry(udir).or_default().record(unit_opt);
            });
        }
        collect_qual_aliases(ast, &redecls, inst.entry, &mut |q_alias| {
            credit_alias_chain(q_alias, &alias_parents, &mut |a| {
                reached_by_alias.entry(a).or_default().record(unit_opt);
            });
        });
    }

    // WP-406: the definition-time candidates the hold writer left to U1 (a route
    // through directives U1 pairs ties nothing), credited to every directive of
    // the route so U1 serves them.
    for &(udir, unit_opt) in paired_reach {
        reached_by_udir.entry(udir).or_default().record(unit_opt);
    }

    // WP-305: before and after 2c (which credits a directive's reach to the aliases its
    // nominee is written through), so that reach flows both ways along the chains.
    propagate_target_reach(&udir_edges, &alias_edges, &mut reached_by_udir, &reached_by_alias);

    // 2c. WA4: for EVERY `UsingDirective` `d` in the TU that reached anything (keyed or unkeyed),
    //     if `d`'s nominated name is written through a `NamespaceAlias` (`using namespace GL;` or
    //     `using namespace GL::sub;`), credit `d`'s reached units (keys + unkeyed flag) to every
    //     alias on that alias's transitive chain!
    for (&udir, udir_reach) in &reached_by_udir {
        if udir_reach.keys.is_empty() && !udir_reach.unkeyed {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(udir) else { continue };
        let Some(ref_ids) = udir_refs_by_hi.get(&ext.name.hi) else { continue };
        for &ref_id in ref_ids {
            let e = wr_table.get(ref_id);
            if ext.name.lo.is_valid()
                && e.range.lo.is_valid()
                && unit_order(sm, e.range.lo, ext.name.lo).is_lt()
            {
                continue;
            }
            if let Some(ent) = e.entity
                && ast.decls.get(ent).kind() == DeclKind::NamespaceAlias
            {
                credit_alias_chain(redecls.canon(ent), &alias_parents, &mut |a| {
                    reached_by_alias.entry(a).or_default().merge_from(udir_reach);
                });
            }
            collect_qual_aliases(ast, &redecls, ref_id, &mut |q_alias| {
                credit_alias_chain(q_alias, &alias_parents, &mut |a| {
                    reached_by_alias.entry(a).or_default().merge_from(udir_reach);
                });
            });
        }
    }

    propagate_target_reach(&udir_edges, &alias_edges, &mut reached_by_udir, &reached_by_alias);

    // 3a. Collect all owned `using namespace` directives under `--from` and owned
    //     `NamespaceAlias` declarations targeting `--from`.
    let mut udir_decls: Vec<UdirDeclEntry> = Vec::new();
    let mut alias_decls: Vec<(DeclId, DeclId, Vec<u8>)> = Vec::new();
    let mut prior_members: HashMap<Vec<Vec<u8>>, NamespacePriorMembers> = HashMap::new();

    for d in ast.decls.ids() {
        if is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let node = ast.decls.get(d);
        match node.kind() {
            DeclKind::UsingDirective => {
                if let Some(target) = ast.using_target(d)
                    && ast.decls.get(target).kind() == DeclKind::Namespace
                    && ns_cache.under_from(ast, target)
                    && let Some((file, class)) = file_cache.expansion_file(sm, node.loc())
                    && class == FileClass::Owned
                {
                    let exp = if node.loc().is_macro() {
                        sm.expansion_loc(node.loc())
                    } else {
                        node.loc()
                    };
                    let off = sm.offset_of(exp).map_or(0, |(_, o)| u64::from(o));
                    let target_path = ns_cache
                        .canonical_path(ast, target)
                        .unwrap_or_else(|| ns_cache.path_with_anon(ast, target));
                    prior_members.entry(target_path.clone()).or_default();
                    udir_decls.push((d, target_path, file, off));
                }
            }
            DeclKind::NamespaceAlias => {
                let resolved = ast.resolve_alias(d);
                if ast.decls.get(resolved).kind() == DeclKind::Namespace
                    && ns_cache.under_from(ast, resolved)
                    && let Some((file, class)) = file_cache.expansion_file(sm, node.loc())
                    && class == FileClass::Owned
                {
                    alias_decls.push((d, ast.primary_context(resolved), file));
                }
            }
            _ => {}
        }
    }

    // 3b. Use Kiln's canonical namespace paths and unit order for the members
    //     directly in and strictly below each nominee. Keep their samples separate
    //     so nested members cannot displace a direct mover in the existing view.
    //     `immediate_namespace` walks through LinkageSpec/Export (WA2).
    if !udir_decls.is_empty() {
        for d in ast.decls.ids() {
            if is_synthetic_or_invalid(ast, d) {
                continue;
            }
            if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
                continue;
            }
            let node = ast.decls.get(d);
            if matches!(
                node.kind(),
                DeclKind::UsingDirective
                    | DeclKind::NamespaceAlias
                    | DeclKind::Namespace
                    | DeclKind::LinkageSpec
                    | DeclKind::Export
                    | DeclKind::AccessSpec
                    | DeclKind::StaticAssert
                    | DeclKind::Empty
                    | DeclKind::Friend
                    | DeclKind::Using
                    | DeclKind::UsingEnum
                    | DeclKind::UsingShadow
                    | DeclKind::ConstructorUsingShadow
            ) {
                continue;
            }
            if ast.closure_lambda(d).is_some() {
                continue;
            }
            let Some(ctx) = immediate_namespace(ast, node.ctx()) else { continue };
            if !ns_cache.under_from(ast, ctx) {
                continue;
            }
            let ctx_path = ns_cache
                .canonical_path(ast, ctx)
                .unwrap_or_else(|| ns_cache.path_with_anon(ast, ctx));
            if !(1..=ctx_path.len()).any(|depth| prior_members.contains_key(&ctx_path[..depth])) {
                continue;
            }
            let key = match unit_holding(ast, keys, &mut params, d) {
                Holder::Unit(u) => match unit_key_why(ast, sm, keys, file_cache, u) {
                    Ok(key) => Some(key),
                    Err(Some(_)) => None,
                    Err(None) => continue,
                },
                Holder::Text | Holder::Outside => None,
            };
            for depth in 1..=ctx_path.len() {
                let Some(prior) = prior_members.get_mut(&ctx_path[..depth]) else { continue };
                let members =
                    if depth == ctx_path.len() { &mut prior.direct } else { &mut prior.nested };
                members.record(sm, node.loc(), key);
            }
        }
        for prior in prior_members.values_mut() {
            prior.direct.sort(sm);
            prior.nested.sort(sm);
        }
    }

    // WP-245: a `FailClosed` path may run through any directive this fact records, so
    // its reach is unknown. Only a unit that writes such a directive fails (no fact is
    // written otherwise, and nothing reads the reach).
    if !udir_decls.is_empty()
        && let Some(first) = path_unknown.first
    {
        return Err(format!(
            "lookup_unknown: {} reference(s) found through a using-directive path Kiln could \
             not verify (`FailClosed`, first: {first}), in a unit that writes a using-directive \
             under --from: which directives they reach is unknown (`spec/migrate.md` §2.2, \
             kind 21)",
            path_unknown.count
        ));
    }

    // 3c. WP-255: Kiln's witnesses of each recorded directive, with every declaration
    //     under `--from` as the moved set: U1 reads which of them move once the stay
    //     set has converged.
    let mut witness_counts: BTreeMap<String, u64> = BTreeMap::new();
    let moved = witness_moved_set(ast, &udir_decls, ns_cache);
    let mut witness_index = (!udir_decls.is_empty())
        .then(|| UsingDirectiveWitnessIndex::new(ast, sm, MovedDeclarations::Decls(&moved)));

    // 4. Build `DirectivesFact` per owned file (O(D_dir log T) via binary search on `table_locs`).
    let mut dirs_by_file: BTreeMap<Vec<u8>, BTreeMap<(u64, u64), DirectiveEntry>> = BTreeMap::new();
    for (d, target_path, file, file_offset) in udir_decls {
        let Some(index) = witness_index.as_mut() else { break };
        let witnesses = witness_record(index, unit, d, keys, &mut params, ns_cache, file_cache);
        count_witnesses(&witnesses, &mut witness_counts);
        let loc = ast.decls.get(d).loc();
        let unit_pos = table_locs.partition_point(|&tl| unit_order(sm, tl, loc).is_lt()) as u64;
        let nominated =
            if target_path.is_empty() { rule.from.clone() } else { target_path.clone() };

        let scope = classify_directive_scope(ast, sm, d, unit_pos, &table_locs, ns_cache);
        let (reached, reached_unkeyed) = match reached_by_udir.get(&d) {
            Some(acc) => (acc.keys.iter().copied().collect(), acc.unkeyed),
            None => (Vec::new(), false),
        };

        let prior = &prior_members[&target_path];
        let (before_sample, has_more_before, before_unkeyed) = prior.direct.before(sm, loc);
        let (before_nested_sample, has_more_before_nested, before_nested_unkeyed) =
            prior.nested.before(sm, loc);
        let (after_sample, has_more_after, after_unkeyed) = prior.after(sm, loc);
        let block_end = matches!(scope, DirectiveScope::Block { .. })
            .then(|| written_end(unit, d, file_offset))
            .flatten();

        dirs_by_file.entry(file).or_default().entry((file_offset, unit_pos)).or_insert(
            DirectiveEntry {
                file_offset,
                unit_pos,
                scope,
                nominated,
                reached,
                before_sample,
                has_more_before,
                reached_unkeyed,
                before_unkeyed,
                before_nested_sample,
                has_more_before_nested,
                before_nested_unkeyed,
                witnesses,
                after_sample,
                has_more_after,
                after_unkeyed,
                block_end,
            },
        );
    }

    // 5. Build `AliasesFact` per owned file.
    let mut aliases_by_file: PerFileAliasMap = BTreeMap::new();
    for (d, target_ns, file) in alias_decls {
        let mut name_s = String::new();
        ast.write_decl_name(d, false, &mut name_s);
        let name = name_s.into_bytes();
        if name.is_empty() || name.contains(&0) {
            continue;
        }
        let target = ns_cache
            .canonical_path(ast, target_ns)
            .unwrap_or_else(|| ns_cache.path_with_anon(ast, target_ns));
        let target = if target.is_empty() { rule.from.clone() } else { target };

        let (lo, hi) = alias_span_offsets(ast, sm, d, name.len() as u64);
        // WB2: every re-declaration of the alias carries the alias's reach.
        let (reached, reached_unkeyed) = match reached_by_alias.get(&redecls.canon(d)) {
            Some(acc) => (acc.keys.iter().copied().collect(), acc.unkeyed),
            None => (Vec::new(), false),
        };

        // WB2: the declaring scope. With `name` it is shared by the alias's re-declarations,
        // but not its identity across translation units (an alias has no linkage; SF-c1).
        let context = alias_scope(ast, d).and_then(|sc| match ast.decls.get(sc).kind() {
            DeclKind::TranslationUnit => Some(Vec::new()),
            DeclKind::Namespace => Some(
                ns_cache
                    .canonical_path(ast, sc)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, sc)),
            ),
            _ => None,
        });

        aliases_by_file
            .entry(file)
            .or_default()
            .entry((lo, hi, name.clone()))
            .or_insert(AliasEntry { name, lo, hi, target, reached, reached_unkeyed, context });
    }

    let directives = dirs_by_file
        .into_iter()
        .filter_map(|(file, map)| {
            if map.is_empty() {
                None
            } else {
                Some((file, DirectivesFact { entries: map.into_values().collect() }))
            }
        })
        .collect();

    let aliases = aliases_by_file
        .into_iter()
        .filter_map(|(file, map)| {
            if map.is_empty() {
                None
            } else {
                Some((file, AliasesFact { aliases: map.into_values().collect() }))
            }
        })
        .collect();

    Ok(DirectivesSurveyOutput {
        directives,
        directive_table,
        aliases,
        directive_table_passes,
        witness_counts,
    })
}

fn push_unique(map: &mut HashMap<DeclId, Vec<DeclId>>, key: DeclId, val: DeclId) {
    if key == val {
        return;
    }
    let list = map.entry(key).or_default();
    if !list.contains(&val) {
        list.push(val);
    }
}

/// Walks the qualifier chain of `start_id` and invokes `on_alias(redecls.canon(alias))`
/// for every `NamespaceAlias` component on it.
fn collect_qual_aliases(
    ast: &Ast,
    redecls: &AliasRedecls,
    start_id: WrittenRefId,
    on_alias: &mut impl FnMut(DeclId),
) {
    let wr_table = &ast.written_refs;
    let mut cur_id = start_id;
    for _ in 0..64 {
        let entry = wr_table.get(cur_id);
        match entry.qualifier.link() {
            QualLink::Entry(qid) => {
                if let Some(qent) = wr_table.get(qid).entity
                    && ast.decls.get(qent).kind() == DeclKind::NamespaceAlias
                {
                    on_alias(redecls.canon(qent));
                }
                cur_id = qid;
            }
            QualLink::None | QualLink::Global | QualLink::Specifier => break,
        }
    }
}

/// Whether `d` is a namespace, a namespace alias or the translation unit: a referent
/// with no unit of its own (`resolve_reached` credits it as unkeyed).
fn is_namespace_like(ast: &Ast, d: DeclId) -> bool {
    matches!(
        ast.decls.get(d).kind(),
        DeclKind::Namespace | DeclKind::NamespaceAlias | DeclKind::TranslationUnit
    )
}

/// WP-305 (U1): where the reach of a namespace or alias row that qualifies no
/// other row goes, when the directives `links` found it or one of its qualifiers.
/// A using-directive's or namespace alias's own target name: an edge from it to
/// `links` (its reach is theirs, [`propagate_target_reach`]), `true`. Any other
/// row is not routed (`false`): it is an unkeyed reach of `links`, as WP-245
/// credits it.
fn route_namespace_target(
    ast: &Ast,
    redecls: &AliasRedecls,
    id: WrittenRefId,
    links: &[DeclId],
    udir_edges: &mut Vec<(DeclId, Vec<DeclId>)>,
    alias_edges: &mut Vec<(DeclId, Vec<DeclId>)>,
) -> bool {
    if let Some(enc) = super::holder::using_directive_of(ast, id) {
        udir_edges.push((enc, links.to_vec()));
        true
    } else if let Some(enc) = super::holder::namespace_alias_of(ast, id) {
        alias_edges.push((redecls.canon(enc), links.to_vec()));
        true
    } else {
        false
    }
}

/// WP-305 (U1): calls `credit` with every directive on Kiln's path (`udir_path`) of
/// every qualifier component of the name ending at `start` (`sys` in `sys::fs::X`,
/// found through `using namespace llvm;`): the name's referent is reached through
/// them. A component whose path Kiln could not verify is noted by its own row.
fn credit_qualifier_paths(ast: &Ast, start: WrittenRefId, credit: &mut impl FnMut(DeclId)) {
    let wr_table = &ast.written_refs;
    let mut cur = start;
    for _ in 0..64 {
        match wr_table.get(cur).qualifier.link() {
            QualLink::Entry(q) => {
                let path = DirectivePath::from_kiln(ast.udir_path_status(q));
                for &udir in path.directives(ast) {
                    credit(udir);
                }
                cur = q;
            }
            QualLink::None | QualLink::Global | QualLink::Specifier => break,
        }
    }
}

/// WP-305 (U1): to a fixed point, credits the reach of each directive and alias
/// whose own target name was found through directives (`udir_edges`, `alias_edges`)
/// to those directives. Monotone (a union), so it ends.
fn propagate_target_reach(
    udir_edges: &[(DeclId, Vec<DeclId>)],
    alias_edges: &[(DeclId, Vec<DeclId>)],
    reached_by_udir: &mut HashMap<DeclId, ReachAcc>,
    reached_by_alias: &HashMap<DeclId, ReachAcc>,
) {
    if udir_edges.is_empty() && alias_edges.is_empty() {
        return;
    }
    let size = |acc: &ReachAcc| (acc.keys.len(), acc.unkeyed);
    for _ in 0..=udir_edges.len() + alias_edges.len() {
        let mut changed = false;
        for (src, dirs, alias) in udir_edges
            .iter()
            .map(|(s, d)| (s, d, false))
            .chain(alias_edges.iter().map(|(s, d)| (s, d, true)))
        {
            let from = if alias { reached_by_alias.get(src) } else { reached_by_udir.get(src) };
            let Some(from) = from else { continue };
            let from = ReachAcc { keys: from.keys.clone(), unkeyed: from.unkeyed };
            for d in dirs {
                let acc = reached_by_udir.entry(*d).or_default();
                let before = size(acc);
                acc.merge_from(&from);
                changed |= size(acc) != before;
            }
        }
        if !changed {
            return;
        }
    }
}

/// Visits `start_alias` and every ancestor alias reachable along `alias_parents`
/// (WA4: transitive alias-of-alias and qualified-alias chains).
fn credit_alias_chain(
    start_alias: DeclId,
    alias_parents: &HashMap<DeclId, Vec<DeclId>>,
    visit: &mut impl FnMut(DeclId),
) {
    let mut seen: HashSet<DeclId> = HashSet::new();
    let mut stack = vec![start_alias];
    while let Some(a) = stack.pop() {
        if !seen.insert(a) {
            continue;
        }
        visit(a);
        if let Some(parents) = alias_parents.get(&a) {
            for &p in parents {
                if !seen.contains(&p) {
                    stack.push(p);
                }
            }
        }
    }
}

/// Builds the ONE per-TU directive token table in ONE SINGLE PASS (`09` §3.3, §14.3).
///
/// Increments `*passes` once per invocation so `m4.s0.directive_table_passes` records
/// the real number of table builds performed for this translation unit (MF2).
#[allow(clippy::too_many_arguments, reason = "shared TU extraction caches plus real pass counter")]
fn build_directive_table_one_pass(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    dest_closure_idents: &HashSet<Vec<u8>>,
    pp: Option<&PpRecord>,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    file_cache: &mut FileCache<'_>,
    passes: &mut u64,
) -> DirectiveTableBuild {
    let sm = unit.sm();
    *passes = passes.saturating_add(1);

    if dest_closure_idents.is_empty() {
        return DirectiveTableBuild { table_locs: Vec::new(), directive_table: None };
    }

    let mut raw_tokens = collect_raw_directive_tokens(
        unit,
        all_refs,
        dest_closure_idents,
        pp,
        keys,
        params,
        file_cache,
    );
    if raw_tokens.is_empty() {
        return DirectiveTableBuild { table_locs: Vec::new(), directive_table: None };
    }

    // Sort once in unit order (tie-breaking deterministically by file, lo, hi, ident).
    raw_tokens.sort_by(|a, b| {
        unit_order(sm, a.loc, b.loc)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.lo.cmp(&b.lo))
            .then_with(|| a.hi.cmp(&b.hi))
            .then_with(|| a.ident.cmp(&b.ident))
    });

    // Intern files and identifiers; deduplicate identical `(file, lo, hi, ident)` at the same loc.
    let mut file_map: HashMap<Vec<u8>, u64> = HashMap::new();
    let mut files: Vec<Vec<u8>> = Vec::new();
    let mut ident_map: HashMap<Vec<u8>, u64> = HashMap::new();
    let mut idents: Vec<Vec<u8>> = Vec::new();
    let mut table_locs: Vec<Loc> = Vec::with_capacity(raw_tokens.len());
    let mut entries: Vec<DirectiveTokenEntry> = Vec::with_capacity(raw_tokens.len());

    for tok in raw_tokens {
        let file_idx = if let Some(&idx) = file_map.get(&tok.file) {
            idx
        } else {
            let idx = files.len() as u64;
            files.push(tok.file.clone());
            file_map.insert(tok.file, idx);
            idx
        };
        let ident_idx = if let Some(&idx) = ident_map.get(&tok.ident) {
            idx
        } else {
            let idx = idents.len() as u64;
            idents.push(tok.ident.clone());
            ident_map.insert(tok.ident, idx);
            idx
        };
        // Skip exact duplicate at the same location.
        if let Some(last) = entries.last()
            && last.file_idx == file_idx
            && last.lo == tok.lo
            && last.hi == tok.hi
            && last.ident_idx == ident_idx
        {
            continue;
        }
        let unit_pos = entries.len() as u64;
        table_locs.push(tok.loc);
        entries.push(DirectiveTokenEntry {
            unit_pos,
            file_idx,
            lo: tok.lo,
            hi: tok.hi,
            ident_idx,
            tier: tok.tier,
            class: tok.class,
        });
    }

    let main_file = unit.main_file().and_then(|f| file_cache.path(f).map(<[u8]>::to_vec));
    let directive_table = main_file.map(|mf| (mf, DirectiveTableFact { files, idents, entries }));
    DirectiveTableBuild { table_locs, directive_table }
}

fn collect_raw_directive_tokens(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    dest_closure_idents: &HashSet<Vec<u8>>,
    pp: Option<&PpRecord>,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    file_cache: &mut FileCache<'_>,
) -> Vec<RawTableToken> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut raw_tokens: Vec<RawTableToken> = Vec::new();

    // Declaring names (`decl_names`).
    for dn in decl_names(unit) {
        let Some(ident) = first_ident_at(sm, dn.name.lo) else { continue };
        if !dest_closure_idents.contains(&ident) {
            continue;
        }
        let Some((file, lo, hi)) = loc_file_span(sm, dn.name.lo, ident.len() as u64, file_cache)
        else {
            continue;
        };
        let tier = classify_token_tier(sm, pp, dn.name.lo, file_cache);
        raw_tokens.push(RawTableToken {
            loc: dn.name.lo,
            file,
            lo,
            hi,
            ident,
            tier,
            class: DirectiveTokenClass::DeclaringName,
        });
    }

    // Resolved written references (`all_refs`).
    for r in all_refs {
        let Some(ident) = first_ident_at(sm, r.name.lo) else { continue };
        if !dest_closure_idents.contains(&ident) {
            continue;
        }
        let Some((file, lo, hi)) = loc_file_span(sm, r.name.lo, ident.len() as u64, file_cache)
        else {
            continue;
        };
        let tier = classify_token_tier(sm, pp, r.name.lo, file_cache);
        let class = if r.how == Lookup::Member {
            DirectiveTokenClass::MemberAccess
        } else if r.found_in.is_local() {
            DirectiveTokenClass::LocalScope
        } else {
            let key_opt = match unit_holding(ast, keys, params, r.referent) {
                Holder::Unit(u) => unit_key(ast, sm, keys, file_cache, u),
                Holder::Text | Holder::Outside => None,
            };
            match key_opt {
                Some(k) => DirectiveTokenClass::Reference(k),
                None => DirectiveTokenClass::Dependent,
            }
        };
        raw_tokens.push(RawTableToken { loc: r.name.lo, file, lo, hi, ident, tier, class });
    }

    // Dependent / unresolved names (`all_dependent_names`).
    for dep in all_dependent_names(unit) {
        let Some(ident) = first_ident_at(sm, dep.name.lo) else { continue };
        if !dest_closure_idents.contains(&ident) {
            continue;
        }
        let Some((file, lo, hi)) = loc_file_span(sm, dep.name.lo, ident.len() as u64, file_cache)
        else {
            continue;
        };
        let tier = classify_token_tier(sm, pp, dep.name.lo, file_cache);
        raw_tokens.push(RawTableToken {
            loc: dep.name.lo,
            file,
            lo,
            hi,
            ident,
            tier,
            class: DirectiveTokenClass::Dependent,
        });
    }

    raw_tokens
}

/// The offset past the `;` of a directive written at `lo` in its file.
fn written_end(unit: &Unit<'_>, d: DeclId, lo: u64) -> Option<u64> {
    let (extent, sm) = (unit.ast().decl_extents.get(d)?, unit.sm());
    let semi = extent.semi()?.lo;
    if extent.full.lo.is_macro() || semi.is_macro() {
        return None;
    }
    let (file, start) = sm.offset_of(extent.full.lo)?;
    let (last, end) = sm.offset_of(semi)?;
    (file == last && u64::from(start) == lo && start < end).then_some(u64::from(end) + 1)
}

/// Classifies the scope of a `UsingDirective`, walking through transparent
/// `LinkageSpec` (`extern "C"` / `extern "C++"`) and `Export` blocks (WA2).
fn classify_directive_scope(
    ast: &Ast,
    sm: &SourceManager,
    d: DeclId,
    unit_pos: u64,
    table_locs: &[Loc],
    ns_cache: &mut NsCache<'_>,
) -> DirectiveScope {
    let mut cur = ast.decls.get(d).ctx();
    for _ in 0..64 {
        let Some(ctx) = cur else {
            return DirectiveScope::Namespace(Vec::new());
        };
        match ast.decls.get(ctx).kind() {
            DeclKind::LinkageSpec | DeclKind::Export => {
                cur = ast.decls.get(ctx).ctx();
            }
            DeclKind::TranslationUnit => return DirectiveScope::Namespace(Vec::new()),
            DeclKind::Namespace => {
                let p = ns_cache
                    .canonical_path(ast, ctx)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, ctx));
                return DirectiveScope::Namespace(p);
            }
            _ => {
                // Block scope: find end of the enclosing function/block extent if available.
                let end_pos = ast
                    .decl_extents
                    .get(ctx)
                    .map_or(table_locs.len() as u64, |ext| {
                        let end_loc = ext.full.hi;
                        table_locs.partition_point(|&tl| unit_order(sm, tl, end_loc).is_le()) as u64
                    })
                    .max(unit_pos);
                return DirectiveScope::Block { end_unit_pos: end_pos };
            }
        }
    }
    DirectiveScope::Namespace(Vec::new())
}

fn alias_span_offsets(ast: &Ast, sm: &SourceManager, d: DeclId, name_len: u64) -> (u64, u64) {
    if let Some(ext) = ast.decl_extents.get(d) {
        let lo_loc =
            if ext.full.lo.is_macro() { sm.expansion_loc(ext.full.lo) } else { ext.full.lo };
        let hi_loc =
            if ext.full.hi.is_macro() { sm.expansion_loc(ext.full.hi) } else { ext.full.hi };
        if let (Some((f1, o1)), Some((f2, o2))) = (sm.offset_of(lo_loc), sm.offset_of(hi_loc))
            && f1 == f2
            && o1 < o2
        {
            return (u64::from(o1), u64::from(o2));
        }
    }
    let loc = ast.decls.get(d).loc();
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    let lo = sm.offset_of(exp).map_or(0, |(_, o)| u64::from(o));
    (lo, lo.saturating_add(name_len.max(1)))
}

fn loc_file_span(
    sm: &SourceManager,
    loc: Loc,
    len: u64,
    file_cache: &mut FileCache<'_>,
) -> Option<(Vec<u8>, u64, u64)> {
    if !loc.is_valid() {
        return None;
    }
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    let (fid, off) = sm.offset_of(exp)?;
    let file = file_cache.path(fid)?.to_vec();
    let lo = u64::from(off);
    let hi = lo.saturating_add(len.max(1));
    Some((file, lo, hi))
}

fn classify_token_tier(
    sm: &SourceManager,
    pp: Option<&PpRecord>,
    loc: Loc,
    file_cache: &mut FileCache<'_>,
) -> TokenTier {
    let Some(pp) = pp else {
        return if loc.is_macro() { TokenTier::Tier3OrX } else { TokenTier::Tier0 };
    };
    match pp.origin(sm, loc) {
        Origin::File(_) => TokenTier::Tier0,
        Origin::Arg { .. } => TokenTier::Tier1,
        Origin::Body { exp, .. } => {
            let def_ix = pp.exp(exp).def;
            let def_loc = pp.def(def_ix).hash;
            match file_cache.expansion_file(sm, def_loc) {
                Some((_, FileClass::Owned)) => TokenTier::Tier2Owned,
                _ => TokenTier::Tier2ReadOnly,
            }
        }
        Origin::Imported { .. } => TokenTier::Tier2ReadOnly,
        Origin::Made { .. } | Origin::Unknown => TokenTier::Tier3OrX,
    }
}

#[cfg(test)]
mod tests {
    use slip_digest::query::{NoKey, NoUnitId};
    use slip_kiln::ParseOptions;
    use slip_kiln::kiln::source::FileId;
    use slip_kiln::tree::Tree;
    use slip_model::transform::Ownership;

    use super::*;

    /// Parses `src` as `main.cpp` (C++20, written references kept) and runs `f` on it
    /// with the survey's caches under `legacy => acme`; `f` gets the record of an
    /// exact answer whose moved declarations are the ones given.
    fn with_records<R: Send>(
        tag: &str,
        src: &str,
        f: impl FnOnce(
            &Ast,
            &mut Keys<'_>,
            &mut HolderCache,
            &mut dyn FnMut(&[DeclId], &mut Keys<'_>) -> DirectiveWitnessRecord,
        ) -> R
        + Send,
    ) -> R {
        let exe = std::env::current_exe().unwrap();
        let tree = Tree::new(exe.parent().unwrap(), tag, &[("main.cpp", src.as_bytes())]).unwrap();
        let obs = tree.observer("main.cpp", "c++20", &[]);
        let mut o = ParseOptions::default();
        o.written = true;
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let (_, got) = tree
            .parse(&obs, &o, |unit| {
                assert_eq!(unit.errors(), 0, "{tag}: parse errors");
                let ast = unit.ast();
                let sm = unit.sm();
                let sp = |_: FileId| Vec::new();
                let input = slip_digest::Input { ast, sm, subject_path: &sp, inclusions: None };
                let mut keys = Keys::new(&input);
                let mut params = HolderCache::default();
                let mut ns_cache = NsCache::new(&rule);
                let ownership =
                    Ownership { owned: Vec::new(), readonly: Vec::new(), rebuilt: Vec::new() };
                let mut file_cache = FileCache::new(&ownership, &sp);
                let mut record_params = HolderCache::default();
                let mut record = |moved: &[DeclId], keys: &mut Keys<'_>| {
                    exact_witness_record(
                        moved.iter().copied(),
                        ast,
                        sm,
                        keys,
                        &mut record_params,
                        &mut ns_cache,
                        &mut file_cache,
                    )
                };
                f(ast, &mut keys, &mut params, &mut record)
            })
            .unwrap();
        got.unwrap()
    }

    /// The first declaration of kind `kind` whose display name is `name`.
    fn named(ast: &Ast, kind: DeclKind, name: &str) -> DeclId {
        ast.decls
            .ids()
            .find(|&d| ast.decls.get(d).kind() == kind && slip_digest::display_name(ast, d) == name)
            .unwrap_or_else(|| panic!("no {kind:?} {name}"))
    }

    fn exact(
        keys: usize,
        namespaces: &[&[&str]],
        unkeyed: bool,
    ) -> (usize, Vec<Vec<Vec<u8>>>, bool) {
        let namespaces =
            namespaces.iter().map(|p| p.iter().map(|c| c.as_bytes().to_vec()).collect()).collect();
        (keys, namespaces, unkeyed)
    }

    /// A record's shape: the number of keys, the namespaces, `unkeyed`.
    fn shape(r: &DirectiveWitnessRecord) -> (usize, Vec<Vec<Vec<u8>>>, bool) {
        match r {
            DirectiveWitnessRecord::Exact { keys, namespaces, unkeyed } => {
                (keys.len(), namespaces.clone(), *unkeyed)
            }
            DirectiveWitnessRecord::Unknown { .. } => panic!("an exact answer's record: {r:?}"),
        }
    }

    /// WP-255 (`spec/migrate.md` kind 21, `witnesses`): a witness whose moved
    /// declaration no unit's text holds (a closure of a namespace's own text,
    /// [`Holder::Text`]) or only the translation unit's text holds
    /// ([`Holder::Outside`]) is recorded `unkeyed`, never dropped, so U1 keeps its
    /// refusal. No fixture reaches these arms: a lookup through a directive finds a
    /// namespace member, whose unit is never a closure. The record is built here from
    /// the closures themselves, with a namespace witness as the keyed control.
    #[test]
    fn wp255_text_and_outside_witnesses_are_unkeyed() {
        let src = "namespace legacy {
namespace sub { int g(); }
static_assert([] { return true; }());
}
static_assert([] { return true; }());
";
        let got =
            with_records("wp255_text_and_outside_witnesses", src, |ast, keys, params, record| {
                let (mut text, mut outside) = (None, None);
                for c in ast.decls.ids().filter(|&d| ast.closure_lambda(d).is_some()) {
                    match unit_holding(ast, keys, params, c) {
                        Holder::Text => text = text.or(Some(c)),
                        Holder::Outside => outside = outside.or(Some(c)),
                        Holder::Unit(_) => {}
                    }
                }
                let sub = named(ast, DeclKind::Namespace, "legacy::sub");
                let text = text.expect("a closure of the namespace's text");
                let outside = outside.expect("a closure of the translation unit's text");
                [vec![sub], vec![text], vec![outside], vec![sub, text]]
                    .map(|m| shape(&record(&m, keys)))
            });
        let sub: &[&str] = &["legacy", "sub"];
        assert_eq!(got[0], exact(0, &[sub], false), "the keyed control");
        assert_eq!(got[1], exact(0, &[], true), "Holder::Text");
        assert_eq!(got[2], exact(0, &[], true), "Holder::Outside");
        assert_eq!(got[3], exact(0, &[sub], true), "Holder::Text beside a namespace");
    }

    /// WP-255 review finding: a witness whose unit has no unit key (here a
    /// content-keyed unit, a `static_assert` under `--from`; an indeterminate key
    /// takes the same arm) is recorded `unkeyed`, never dropped. The test first
    /// asserts that the unit really has no key; a function with a key is the control.
    #[test]
    fn wp255_a_witness_unit_without_a_key_is_unkeyed() {
        let src = "namespace legacy {
int g();
static_assert(sizeof(int) > 0);
}
";
        let got = with_records("wp255_unit_without_a_key", src, |ast, keys, params, record| {
            let g = named(ast, DeclKind::Function, "legacy::g()");
            let sa = ast
                .decls
                .ids()
                .find(|&d| ast.decls.get(d).kind() == DeclKind::StaticAssert)
                .expect("the static_assert");
            for (d, keyed) in [(g, true), (sa, false)] {
                let Holder::Unit(u) = unit_holding(ast, keys, params, d) else {
                    panic!("{d:?} is held by a unit")
                };
                let id = keys.unit_id(u);
                if keyed {
                    assert!(id.is_ok(), "{id:?}");
                } else {
                    assert_eq!(id, Err(NoUnitId::Key(NoKey::ContentKeyed)));
                }
            }
            [vec![g], vec![sa], vec![g, sa]].map(|m| shape(&record(&m, keys)))
        });
        assert_eq!(got[0], exact(1, &[], false), "the keyed control");
        assert_eq!(got[1], exact(0, &[], true), "a content-keyed unit");
        assert_eq!(got[2], exact(1, &[], true), "beside a keyed unit");
    }
}
