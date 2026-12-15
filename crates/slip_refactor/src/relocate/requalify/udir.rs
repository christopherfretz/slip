//! U1 at P0 (WP-305, design `09` §7 U1, `docs/design/notes/conv-plan-2.md` §3 step
//! 1): the after-image directive set of one unit, and the directive edits.
//!
//! The fold decides each owned `using namespace` directive under `--from`
//! (`slip_reduce::directives`, basis extension 21). Here that decision becomes the
//! after-image fact P0 walks with ([`super::rows`]), for a directive whose edit Slip
//! can write; any other directive is `keep` (P0's per-use behaviour, Scope 5):
//!
//! - written in a macro body or outside an owned file: `keep`;
//! - `retarget`: the components of its target name that name the root (`llvm` in
//!   `using namespace llvm::sys;`, found as the root namespace itself) are replaced by
//!   `--to`. A target whose root is not spelled (`using namespace sys;`) is `keep`:
//!   its view follows the directives it is found through;
//! - `pair`: the image directive `using namespace ::<to>::<rest>;` is inserted after
//!   the directive's `;` (an insertion bound to that token, rank 2, design 09 §7).
//!   A target whose root is not spelled (`using namespace sys;`, found through
//!   `using namespace llvm;`) is written from the global namespace (`using namespace
//!   ::llvm::sys;`, WP-351): kept as written it would follow the other directive's
//!   image. Its last component must name the nominee itself (no alias); P0 writes it
//!   as the name's `spell` ([`super::rows`]), and keeps the directive when it cannot.
//! - `pair_guarded` (WP-343): a `pair` whose image directive is preceded by its
//!   guard, the empty opening `namespace <to> { namespace <rest> {} }`, in the same
//!   insertion. Written only for a directive whose semantic context is the
//!   translation unit (through linkage specifications and `export`), and only when
//!   no namespace of the nominee's path under `--from` is inline (an empty first
//!   opening would make a later `inline` opening ill-formed): else `keep`.
//! - `refuse_visibility`: retain the refusal and its pins unless Kiln's exact
//!   projection certifies a whole rename and the new spelling (WP-458).
//!   Only the certified replacement participates in the after-image walk.
//! - `refuse_resident`: keep only when the original nomination is preserved.
//!   Never offer a destination import to the whole-rename planner (WP-460).
//!
//! Every place is Kiln's: the target name's components and their tokens (written
//! references and `token_range_or_why`), the directive's `;` (its declaration
//! extent), and the namespace names (Kiln's interner through `NsCache`). No byte of
//! the directive is read.

use std::collections::{HashMap, HashSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::lookup::LookupKind;
use slip_kiln::kiln::ast::names::DeclName;
use slip_kiln::kiln::ast::ns_lookup::{NamespaceLookupAt, NsRef};
use slip_kiln::kiln::ast::written_refs::{
    QualLink, QualStep, REF_INEXACT, REF_UNRESOLVED, RefRole, WrittenRefId,
};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::kiln::source::{FileId, Loc};
use slip_kiln::ranges::{FileRange, Tier, file_range, token_range_or_why};
use slip_kiln::sites::{Located, Sites};
use slip_model::edits::{Piece, Reason, Side as InsertSide, Stance, tiers};
use slip_model::migrate::{
    BASIS_EXT_DIRECTIVE_FALLBACK, BASIS_EXT_DIRECTIVES, BasisLookup, BasisPartLoader,
    DirectiveAfter, DirectiveDecisions, DirectiveFallback, MigrateRule,
};
use slip_model::transform::FileClass;
use slip_model::{Digest, FileRef};

use super::retained::namespace_projection;
use super::rows::{Classifier, RowsOut};
use super::rows_error;
use super::world::{Side, World};
use crate::relocate::blocks::MigrateClaimBuilder;
use crate::relocate::{FileCache, NsCache, is_synthetic_or_invalid};

/// Bound on a target name's length.
const MAX_CHAIN: usize = 256;

/// Pairs bind after the original directive's semicolon at rank 2.
pub(super) const PAIR_ORDER: (InsertSide, u32) = (InsertSide::After, 2);

/// The edit that writes one directive's decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum UdirEdit {
    /// Replace `[lo, hi)` of `file` (the root's components of the target name).
    Retarget {
        file: FileId,
        lo: u64,
        hi: u64,
        pieces: Vec<Piece>,
        /// Original pair subjects when exact visibility converts it to a retarget.
        pair: Option<PairRetarget>,
    },
    /// Refuse on the recorded directive token and pin its reached movers.
    RefuseVisibility { file: FileId, lo: u64, hi: u64, subjects: Vec<(Digest, String)> },
    /// Insert after the directive's `;` (`[semi_lo, at)`); apply writes it as its own line.
    Pair {
        file: FileId,
        at: u64,
        semi_lo: u64,
        pieces: Vec<Piece>,
        path: Vec<Symbol>,
        subjects: Vec<(Digest, String)>,
        /// WP-351: the kept directive's target is written from the global namespace.
        rooted: bool,
        /// The common nomination range where paired observers oppose a new-only retarget.
        old_site: Option<FileRange>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PairRetarget {
    pub(super) subjects: Vec<(Digest, String)>,
    pub(super) fallback: bool,
}

/// One directive of the after-image: the fold's decision and its edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Applied {
    pub(super) after: DirectiveAfter,
    pub(super) edit: UdirEdit,
}

/// The after-image directive set of a unit: every directive whose decision is not
/// `keep` and whose edit Slip writes, by declaration.
pub(super) type AfterImage = HashMap<DeclId, Applied>;

/// Each owned namespace-scope using-directive under `--from` of a unit, by its
/// place as the survey records it: its file and the offset of its expansion
/// location (kind 21's `file_offset`; WP-361, the key of the plan's directive
/// fallback set, [`DirectiveFallback`]).
pub(super) type DirectiveSites = HashMap<DeclId, (Vec<u8>, u64)>;

/// What [`classify`] walked with: the after-image set (whose edits the claims
/// write), the pairs withheld from it (WP-351's `unpaired` and WP-361's fallback
/// set, whose insertion sites the claims keep), the pairs the walks demoted (whose
/// insertion sites the claims keep too, WP-361), and every directive's place.
pub(super) struct Image {
    pub(super) set: AfterImage,
    pub(super) withheld: AfterImage,
    pub(super) demoted: AfterImage,
    pub(super) sites: DirectiveSites,
    pub(super) resident_checks: HashSet<DeclId>,
}

/// A fold refusal still in force until Kiln certifies its replacement.
/// Keep the original token and subjects if a later walk demotes the edit.
#[derive(Clone, Debug)]
struct CheckedNomination {
    path: Vec<Symbol>,
    refusal: Applied,
}

/// Decisions read by [`after_image`] and the fold refusals eligible for projection.
#[derive(Clone, Debug, Default)]
pub(super) struct Read {
    /// Directives given a retarget, pair or refusal by the fold.
    pub(super) decided: u64,
    /// Of those, the ones whose edit Slip cannot write (kept, per-use fallback).
    pub(super) unwritable: u64,
    candidates: HashMap<DeclId, CheckedNomination>,
    resident_checks: HashSet<DeclId>,
}

fn visibility_refusal(
    unit: &Unit<'_>,
    at: Loc,
    (path, offset): (&[u8], u32),
    subjects: &[(Digest, String)],
) -> Result<UdirEdit, String> {
    let range = visibility_site(unit, at, path, u64::from(offset))?;
    Ok(UdirEdit::RefuseVisibility {
        file: range.file,
        lo: u64::from(range.lo),
        hi: u64::from(range.hi),
        subjects: subjects.to_vec(),
    })
}

fn visibility_site(
    unit: &Unit<'_>,
    at: Loc,
    path: &[u8],
    offset: u64,
) -> Result<FileRange, String> {
    file_range(unit, at, at).filter(|range| range.tier == Tier::File).ok_or_else(|| {
        let path = String::from_utf8_lossy(path);
        format!("directive_visibility_unknown: no file token at {path}+{offset}")
    })
}

/// A directive carried into the new root can lose the lexical path to a
/// retained nominee even when U1 has no moved nomination to emit. Unless the
/// plan writes its target or Kiln proves the written target still binds, pin
/// the movers responsible for renaming its opening.
pub(super) fn refuse_unwritten_moved_targets(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    world: &mut World<'_>,
    image: (&AfterImage, &DirectiveSites),
    sites: &Sites<'_, '_>,
    builder: &mut MigrateClaimBuilder,
    files: &dyn Fn(FileId) -> Option<FileRef>,
) -> Result<(), String> {
    let (after_image, directive_sites) = image;
    if directive_sites.is_empty() {
        return Ok(());
    }
    let ast = unit.ast();
    let sm = unit.sm();
    let terminals = std::cell::OnceCell::new();
    let projection = std::cell::OnceCell::new();
    let old_root = rule.from.last().ok_or("migrate rule `from` is empty")?;
    for (&d, (path, off)) in directive_sites {
        if world.side(d) != Side::M
            || after_image.get(&d).is_some_and(|a| {
                matches!(a.after, DirectiveAfter::Retarget | DirectiveAfter::RefuseVisibility)
            })
        {
            continue;
        }
        let Some(nominee) = ast.using_target(d) else { continue };
        let primary = ast.primary_context(nominee);
        if ast.redecls_of(primary).any(|opening| world.opening_sides(opening).1) {
            continue;
        }
        let terminals = terminals.get_or_init(|| directive_targets(unit));
        if let Some((written, rooted, range)) =
            terminals.get(&d).and_then(|&id| written_nomination(unit, id))
        {
            if rooted
                || builder
                    .stances_at(range.file, u64::from(range.lo), u64::from(range.hi))
                    .iter()
                    .any(|s| matches!(s, Stance::Replace | Stance::Refuse))
            {
                continue;
            }
            let view = projection.get_or_init(|| {
                let [new_root] = rule.to.as_slice() else { return None };
                let new_root = std::str::from_utf8(new_root).ok()?;
                namespace_projection(unit, world, ast.symbols().intern(new_root))
            });
            if view.as_ref().is_some_and(|v| {
                v.split_directive_respelling(d, &written, false).ok().flatten()
                    == Some(NsRef::Real(primary))
            }) {
                continue;
            }
        }

        let root = world.root_of(d).ok_or("moved directive has no root opening")?;
        let name = ast.decl_extent(root).ok_or("moved directive root has no extent")?.name;
        let Located::At { file, lo, hi, .. } = sites.name_token(name, old_root) else {
            return Err("moved directive root has no rename token".to_owned());
        };
        let pins = builder
            .replace_subjects_at(file, lo, hi)
            .ok_or("moved directive root has no replacement claim")?
            .to_vec();
        let loc = ast.decls.get(d).loc();
        let at = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
        let FileRange { file, lo, hi, .. } = visibility_site(unit, at, path, *off)?;
        let reason = Reason::DirectiveVisibilityUnknown;
        builder.push_refuse(
            file,
            u64::from(lo),
            u64::from(hi),
            reason,
            pins.clone(),
            pins,
            tiers::T0,
            None,
            files,
        )?;
        builder.add_counter("m4.rq.refused.directive_visibility_unknown", 1);
    }
    Ok(())
}

/// The after-image directive set of `unit` from the basis (module docs).
///
/// # Errors
///
/// A basis part that fails to load, or an extension row that does not decode.
pub(super) fn after_image<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    basis: &mut BasisLookup<'_, L>,
    file_cache: &mut FileCache<'_>,
    ns_cache: &mut NsCache<'_>,
) -> Result<(AfterImage, Read, DirectiveSites), String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut out = AfterImage::new();
    let mut sites = DirectiveSites::new();
    let mut read = Read::default();
    let mut by_file: HashMap<Vec<u8>, Option<DirectiveDecisions>> = HashMap::new();
    let mut targets: Option<HashMap<DeclId, WrittenRefId>> = None;
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if node.kind() != DeclKind::UsingDirective || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let Some(target) = ast.using_target(d) else { continue };
        if ast.decls.get(target).kind() != DeclKind::Namespace || !ns_cache.under_from(ast, target)
        {
            continue;
        }
        // The directive's place as the survey records it (kind 21's `file_offset`).
        let loc = node.loc();
        let Some((path, class)) = file_cache.expansion_file(sm, loc) else { continue };
        if class != FileClass::Owned {
            continue;
        }
        let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
        let Some((_, off)) = sm.offset_of(exp) else { continue };
        sites.insert(d, (path.clone(), u64::from(off)));
        if !by_file.contains_key(&path) {
            let row = basis.file_extension(&path, BASIS_EXT_DIRECTIVES)?;
            let dec = row
                .map(|b| DirectiveDecisions::from_bytes(&b))
                .transpose()
                .map_err(|e| format!("basis extension 21 of a file: {e}"))?;
            by_file.insert(path.clone(), dec);
        }
        let decisions = &by_file[&path];
        let Some(decision) = decisions.as_ref().and_then(|x| x.at(u64::from(off))) else {
            continue;
        };
        // Keep is an absent entry. The decoder rejects explicit Keep rows.
        let after = decision.after;
        read.decided += 1;
        if matches!(after, DirectiveAfter::RefuseVisibility | DirectiveAfter::RefuseResident) {
            let edit = visibility_refusal(unit, exp, (&path, off), &decision.subjects)?;
            let refusal = Applied { after: DirectiveAfter::RefuseVisibility, edit };
            if after == DirectiveAfter::RefuseResident {
                read.resident_checks.insert(d);
            } else if !loc.is_macro()
                && non_inline_nominee(unit, rule, target)
                && let Some(path) = image_nominee(unit, rule, target, ns_cache)
            {
                read.candidates.insert(d, CheckedNomination { path, refusal: refusal.clone() });
            }
            out.insert(d, refusal);
            continue;
        }
        let targets = targets.get_or_insert_with(|| directive_targets(unit));
        let mut edit = if loc.is_macro() {
            None
        } else {
            match after {
                DirectiveAfter::Retarget => {
                    targets.get(&d).and_then(|&t| retarget_edit(unit, rule, t, ns_cache))
                }
                DirectiveAfter::Pair | DirectiveAfter::PairGuarded => {
                    // The kept directive keeps the stayers' view only when its own name
                    // does not follow another directive's image: its root is spelled,
                    // or (WP-351) it is written from the global namespace toward the
                    // nominee. Whether the written target names the nominee itself (not
                    // an alias) is the rows' check (`rooted_view`): a target that does
                    // not is not written, which demotes the pair.
                    let guard = after == DirectiveAfter::PairGuarded;
                    targets
                        .get(&d)
                        .map(|&t| retarget_edit(unit, rule, t, ns_cache).is_none())
                        .filter(|_| !guard || guardable(unit, rule, d, target))
                        .and_then(|rooted| {
                            let (subjects, how) = (&decision.subjects, (guard, rooted));
                            pair_edit(unit, rule, d, target, subjects, how, ns_cache)
                        })
                }
                DirectiveAfter::Keep
                | DirectiveAfter::RefuseVisibility
                | DirectiveAfter::RefuseResident => None,
            }
        };
        if let Some(UdirEdit::Pair { rooted: false, old_site, .. }) = &mut edit {
            *old_site = targets
                .get(&d)
                .and_then(|&terminal| written_nomination(unit, terminal))
                .map(|(_, _, range)| range);
        }
        if let Some(edit) = edit {
            out.insert(d, Applied { after, edit });
        } else {
            read.unwritable += 1;
            // Veto a shared new-only edit only if another reader could write
            // over this nomination. Macro spellings keep per-use fallback.
            if decision.shared_pair
                && rule.from.len() == 1
                && rule.to.len() == 1
                && targets.get(&d).is_some_and(|&t| written_nomination(unit, t).is_some())
            {
                let edit = visibility_refusal(unit, exp, (&path, off), &decision.subjects)?;
                out.insert(d, Applied { after: DirectiveAfter::RefuseVisibility, edit });
            }
        }
    }
    Ok((out, read, sites))
}

/// The plan's directive fallback set (WP-361, basis root extension 33): empty
/// when the basis has none.
///
/// # Errors
///
/// An extension row that does not decode.
pub(super) fn fallback_set<L: BasisPartLoader>(
    basis: &mut BasisLookup<'_, L>,
) -> Result<DirectiveFallback, String> {
    basis
        .root_extension(BASIS_EXT_DIRECTIVE_FALLBACK)
        .map(DirectiveFallback::from_bytes)
        .transpose()
        .map(Option::unwrap_or_default)
        .map_err(|e| format!("basis extension 33: {e}"))
}

/// Each written using-directive's target name: the terminal row of role
/// `using-directive` it holds (`enclosing`, Kiln §18.3).
pub(super) fn directive_targets(unit: &Unit<'_>) -> HashMap<DeclId, WrittenRefId> {
    let ast = unit.ast();
    let mut out = HashMap::new();
    for (id, r) in ast.written_refs.iter() {
        if r.role == RefRole::UsingDirective
            && let Some(h) = r.enclosing
            && ast.decls.get(h).kind() == DeclKind::UsingDirective
        {
            out.insert(h, id);
        }
    }
    out
}

/// The `retarget` edit of a directive whose target name ends at `terminal`: its
/// leading components that name the root (`from[..j + 1]` written as components
/// `0..=j`, the last one found as the root namespace itself, none an alias), each one
/// plain tier-0 text of one file and separated by exactly a `::`'s two bytes, are
/// replaced by `--to` (relative as written, or with `::` when `--to` is not under
/// the components above the root). `None` when the root is not spelled so.
fn retarget_edit(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    terminal: WrittenRefId,
    ns_cache: &mut NsCache<'_>,
) -> Option<UdirEdit> {
    let ast = unit.ast();
    let wr = &ast.written_refs;
    // The chain, leader first.
    let mut chain = vec![terminal];
    let mut global = false;
    for _ in 0..MAX_CHAIN {
        match wr.get(chain[chain.len() - 1]).qualifier.link() {
            QualLink::Entry(q) => chain.push(q),
            QualLink::None => break,
            QualLink::Global => {
                global = true;
                break;
            }
            QualLink::Specifier => return None,
        }
    }
    chain.reverse();
    let from = &rule.from;
    // Component `j` names the root; each earlier one names its prefix.
    let mut j = None;
    for (i, &c) in chain.iter().enumerate() {
        let r = wr.get(c);
        let ns = r.found.or(r.entity)?;
        if ast.decls.get(ns).kind() != DeclKind::Namespace {
            return None;
        }
        let path = ns_cache.path_with_anon(ast, ns);
        if path == *from {
            j = Some(i);
            break;
        }
        if !from.starts_with(&path) || path.is_empty() {
            return None;
        }
    }
    let j = j?;
    let base = &from[..from.len().checked_sub(j + 1)?];
    if global && !base.is_empty() {
        return None;
    }
    for (i, &c) in chain[..=j].iter().enumerate() {
        let r = wr.get(c);
        let path = ns_cache.path_with_anon(ast, r.found.or(r.entity)?);
        if path.len() != base.len() + i + 1 || !from.starts_with(&path) {
            return None;
        }
    }
    let mut file = None;
    let mut lo = 0u64;
    let mut at = 0u64;
    for (i, &c) in chain[..=j].iter().enumerate() {
        let range = token_range_or_why(unit, wr.get(c).range).ok()?;
        if range.tier != Tier::File || file.is_some_and(|f| f != range.file) {
            return None;
        }
        if i == 0 {
            file = Some(range.file);
            lo = u64::from(range.lo);
        } else if u64::from(range.lo) != at + 2 {
            // Anything but a `::`'s two bytes between components (ledger row 110).
            return None;
        }
        at = u64::from(range.hi);
    }
    let lead = !global && !rule.to.starts_with(base);
    let path: Vec<Vec<u8>> =
        if global || lead { rule.to.clone() } else { rule.to[base.len()..].to_vec() };
    if path.is_empty() {
        return None;
    }
    let mut pieces = Vec::with_capacity(path.len() * 2 + 1);
    if lead {
        pieces.push(Piece::Literal(b"::".to_vec()));
    }
    for (i, comp) in path.into_iter().enumerate() {
        if i > 0 {
            pieces.push(Piece::Literal(b"::".to_vec()));
        }
        pieces.push(Piece::Identifier { text: comp, key: None });
    }
    Some(UdirEdit::Retarget { file: file?, lo, hi: at, pieces, pair: None })
}

/// Whether directive `d` nominating `target` can carry its guard (WP-343): its
/// semantic context is the translation unit (Kiln's `ctx` links, through linkage
/// specifications and `export`), and no namespace from `target` up to the `--from`
/// root is inline (Kiln's first declaration of each).
fn guardable(unit: &Unit<'_>, rule: &MigrateRule, d: DeclId, target: DeclId) -> bool {
    let ast = unit.ast();
    let mut cur = ast.decls.get(d).ctx();
    let mut at_tu = false;
    for _ in 0..MAX_CHAIN {
        let Some(c) = cur else { break };
        match ast.decls.get(c).kind() {
            DeclKind::TranslationUnit => {
                at_tu = true;
                break;
            }
            DeclKind::LinkageSpec | DeclKind::Export => cur = ast.decls.get(c).ctx(),
            _ => break,
        }
    }
    at_tu && non_inline_nominee(unit, rule, target)
}

fn non_inline_nominee(unit: &Unit<'_>, rule: &MigrateRule, target: DeclId) -> bool {
    let ast = unit.ast();
    let mut ns = Some(target);
    for _ in 0..=rule.from.len().max(MAX_CHAIN) {
        let Some(n) = ns else { return false };
        let node = ast.decls.get(n);
        match node.kind() {
            DeclKind::TranslationUnit => return true,
            DeclKind::Namespace => {
                if ast.decls.namespace(ast.first(n)).is_some_and(NamespaceData::is_inline) {
                    return false;
                }
            }
            _ => return false,
        }
        ns = node.ctx();
    }
    false
}

/// WP-460. The only alternative to a resident veto is the original
/// directive, unchanged. Its exact written nomination must still resolve
/// to the original namespace. Never ask for a destination import here.
fn check_resident_keeps(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    world: &World<'_>,
    checks: &HashSet<DeclId>,
    set: &mut AfterImage,
) {
    if checks.is_empty() {
        return;
    }
    if !world.has_refused_openings() && world.retained_openings().is_none() {
        // No opening edit in this reader.
        set.retain(|d, _| !checks.contains(d));
        return;
    }
    let ([_], [new_root]) = (rule.from.as_slice(), rule.to.as_slice()) else { return };
    let Ok(new_root) = std::str::from_utf8(new_root) else { return };
    let ast = unit.ast();
    let Some(view) = namespace_projection(unit, world, ast.symbols().intern(new_root)) else {
        return;
    };
    let targets = directive_targets(unit);
    for &d in checks {
        let Some(target) = ast.using_target(d) else { continue };
        let Some((path, rooted, _)) = targets.get(&d).and_then(|&t| written_nomination(unit, t))
        else {
            continue;
        };
        if view.split_directive_respelling(d, &path, rooted).ok().flatten()
            == Some(NsRef::Real(ast.primary_context(target)))
        {
            set.remove(&d);
        }
    }
}

/// Name the projected nominee using the canonical namespace path from Kiln.
/// This is only a proposed spelling. Its binding needs a separate exact-site query.
fn image_nominee(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    target: DeclId,
    ns_cache: &mut NsCache<'_>,
) -> Option<Vec<Symbol>> {
    let ast = unit.ast();
    let path = ns_cache.canonical_path(ast, target)?;
    let rest = path.strip_prefix(rule.from.as_slice())?;
    rule.to
        .iter()
        .chain(rest)
        .map(|name| Some(ast.symbols().intern(std::str::from_utf8(name).ok()?)))
        .collect()
}

/// The `pair` edit of directive `d` nominating `target`: `using namespace
/// ::<to>::<rest>;` inserted after its `;`, where `<rest>` is the target's path
/// under `--from` (Kiln's namespace names); with `guard`, preceded by the empty
/// opening `namespace <to> { namespace <rest> {} }` (WP-343). `rooted` (WP-351): the
/// kept directive's target is written from the global namespace, so the nominee is
/// not the root. `None` when the `;` is not plain tier-0 text or the path has an
/// unnamed component.
fn pair_edit(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    d: DeclId,
    target: DeclId,
    subjects: &[(Digest, String)],
    (guard, rooted): (bool, bool),
    ns_cache: &mut NsCache<'_>,
) -> Option<UdirEdit> {
    let ast = unit.ast();
    let semi = ast.decl_extents.get(d)?.semi()?;
    let range = token_range_or_why(unit, semi).ok()?;
    if range.tier != Tier::File {
        return None;
    }
    let path = ns_cache.canonical_path(ast, target)?;
    let rest = path.strip_prefix(rule.from.as_slice())?;
    if rooted && rest.is_empty() {
        return None;
    }
    // Literal and identifier pieces alternate (two literals are never adjacent).
    let comps: Vec<&Vec<u8>> = rule.to.iter().chain(rest).collect();
    if comps.is_empty() || comps.iter().any(|c| c.is_empty()) {
        return None;
    }
    let mut pieces = Vec::new();
    let mut path = Vec::new();
    if guard {
        // `namespace a { namespace b {} } ` then the directive: the closing braces
        // and the directive's lead are one literal.
        for comp in &comps {
            let lead: &[u8] = if pieces.is_empty() { b"namespace " } else { b" { namespace " };
            pieces.push(Piece::Literal(lead.to_vec()));
            pieces.push(Piece::Identifier { text: (*comp).clone(), key: None });
        }
        let mut close = b" {".to_vec();
        close.extend(std::iter::repeat_n(b" }".as_slice(), comps.len()).flatten());
        close.extend_from_slice(b" using namespace ::");
        pieces.push(Piece::Literal(close));
    }
    for (i, comp) in comps.iter().enumerate() {
        path.push(ast.symbols().intern(std::str::from_utf8(comp).ok()?));
        if !(guard && i == 0) {
            let lead: &[u8] = if i == 0 { b"using namespace ::" } else { b"::" };
            pieces.push(Piece::Literal(lead.to_vec()));
        }
        pieces.push(Piece::Identifier { text: (*comp).clone(), key: None });
    }
    pieces.push(Piece::Literal(b";".to_vec()));
    Some(UdirEdit::Pair {
        file: range.file,
        at: u64::from(range.hi),
        semi_lo: u64::from(range.lo),
        pieces,
        path,
        subjects: subjects.to_vec(),
        rooted,
        old_site: None,
    })
}

/// The written path and its common tier-0 edit range. Contiguous names can
/// be replaced without removing text such as comments between components.
fn written_nomination(
    unit: &Unit<'_>,
    terminal: WrittenRefId,
) -> Option<(Vec<Symbol>, bool, FileRange)> {
    let ast = unit.ast();
    let refs = &ast.written_refs;
    let mut current = terminal;
    let mut names = Vec::new();
    let mut ranges = Vec::new();
    let rooted = loop {
        let row = refs.get(current);
        if row.flags & (REF_INEXACT | REF_UNRESOLVED) != 0 || names.len() == MAX_CHAIN {
            return None;
        }
        let target = row.found.or(row.entity)?;
        names.push(ast.decls.get(target).name().as_ident()?);
        let range = token_range_or_why(unit, row.range).ok()?;
        if range.tier != Tier::File {
            return None;
        }
        ranges.push(range);
        match row.qualifier.link() {
            QualLink::None => break false,
            QualLink::Global => break true,
            QualLink::Entry(previous) => current = previous,
            QualLink::Specifier => return None,
        }
    };
    let first = *ranges.last()?;
    let last = ranges[0];
    if ranges.windows(2).any(|r| r[0].file != r[1].file || r[1].hi + 2 != r[0].lo) {
        return None;
    }
    let lo = if rooted {
        let colon = refs.global_colon(current)?;
        let leading = file_range(unit, colon, colon)?;
        if leading.tier != Tier::File || leading.file != first.file || leading.hi != first.lo {
            return None;
        }
        leading.lo
    } else {
        first.lo
    };
    names.reverse();
    Some((names, rooted, FileRange { lo, hi: last.hi, ..first }))
}

/// Distinguish a missing component from ambiguity or a different binding.
/// Kiln's resolve query alone uses `None` for both missing and ambiguous paths.
fn absent_nomination(
    view: &NamespaceLookupAt<'_, '_>,
    directive: DeclId,
    at: Loc,
    path: &[Symbol],
    rooted: bool,
) -> bool {
    for (i, &name) in path.iter().enumerate() {
        let kind = if i + 1 == path.len() { LookupKind::Namespace } else { LookupKind::Nested };
        let Ok(Some(answer)) =
            view.lookup(at, directive, &path[..i], rooted, DeclName::ident(name), kind)
        else {
            return false;
        };
        if answer.found.is_not_found() {
            return true;
        }
        if !answer.found.is_found() {
            return false;
        }
    }
    false
}

fn new_nomination(unit: &Unit<'_>, path: &[Symbol]) -> Vec<Piece> {
    let ast = unit.ast();
    path.iter()
        .flat_map(|&name| {
            [
                Piece::Literal(b"::".to_vec()),
                Piece::Identifier {
                    text: ast.symbols().as_str(name).as_bytes().to_vec(),
                    key: None,
                },
            ]
        })
        .collect()
}

/// Follow Kiln's recorded directive routes for the target name, including
/// its written qualifiers. Stop when the visitor finds the requested route.
fn nomination_routes(
    unit: &Unit<'_>,
    terminal: WrittenRefId,
    mut visit: impl FnMut(DeclId) -> bool,
) -> bool {
    let ast = unit.ast();
    let refs = &ast.written_refs;
    let mut row = terminal;
    for _ in 0..MAX_CHAIN {
        if refs.using_directive(row).is_some_and(&mut visit)
            || ast.udir_path(row).iter().copied().any(&mut visit)
            || refs.routes(row).iter().any(|r| {
                ast.qual_steps(r).iter().any(|step| matches!(step, QualStep::Udir(d) if visit(*d)))
            })
        {
            return true;
        }
        let QualLink::Entry(prior) = refs.get(row).qualifier.link() else { break };
        row = prior;
    }
    false
}

/// Whether another written directive names its nominee through this one.
fn has_follower(
    unit: &Unit<'_>,
    directive: DeclId,
    terminals: &HashMap<DeclId, WrittenRefId>,
) -> bool {
    terminals.iter().any(|(&other, &terminal)| {
        other != directive && nomination_routes(unit, terminal, |d| d == directive)
    })
}

/// WP-460. Verify accounts for a namespace-scope import's whole nomination.
/// Include each owned import used to name a refused follower. A block-scope
/// import is part of its function body and carries only the fold's subjects.
pub(super) fn resident_nominees(
    unit: &Unit<'_>,
    sites: &DirectiveSites,
    directive: DeclId,
    terminals: &HashMap<DeclId, WrittenRefId>,
) -> HashSet<DeclId> {
    let ast = unit.ast();
    let mut stack = vec![directive];
    let mut seen = HashSet::new();
    let mut nominees = HashSet::new();
    while let Some(d) = stack.pop() {
        if !sites.contains_key(&d) || !seen.insert(d) {
            continue;
        }
        let mut ctx = ast.decls.get(d).ctx();
        for _ in 0..MAX_CHAIN {
            let Some(c) = ctx else { break };
            match ast.decls.get(c).kind() {
                DeclKind::LinkageSpec | DeclKind::Export => ctx = ast.decls.get(c).ctx(),
                DeclKind::TranslationUnit | DeclKind::Namespace => {
                    if let Some(target) = ast.using_target(d) {
                        nominees.insert(ast.primary_context(target));
                    }
                    break;
                }
                _ => break,
            }
        }
        if let Some(&terminal) = terminals.get(&d) {
            nomination_routes(unit, terminal, |leader| {
                stack.push(leader);
                false
            });
        }
    }
    nominees
}

/// What the exact opening projection proves about the old nomination.
enum OldLeg {
    Visible,
    Absent { range: FileRange, renamed: NsRef },
}

/// Check both paths because the written path can lose an import or alias
/// while the canonical old namespace still exists at the site.
fn old_nomination_absent(
    view: &NamespaceLookupAt<'_, '_>,
    directive: DeclId,
    site: Loc,
    (written, rooted): (&[Symbol], bool),
    canonical: &[Symbol],
) -> bool {
    absent_nomination(view, directive, site, written, rooted)
        && (rooted && written == canonical
            || absent_nomination(view, directive, site, canonical, true))
}

fn prove_old_leg(
    unit: &Unit<'_>,
    view: &NamespaceLookupAt<'_, '_>,
    directive: DeclId,
    terminal: WrittenRefId,
    old_root: Symbol,
    new_path: &[Symbol],
) -> Option<OldLeg> {
    let ast = unit.ast();
    let (old, global, range) = written_nomination(unit, terminal)?;
    let nominee = ast.using_target(directive)?;
    let retained = view.split_directive_respelling(directive, &old, global).ok()?;
    if retained == Some(NsRef::Real(ast.first(nominee))) {
        return Some(OldLeg::Visible);
    }
    let site = ast.decl_extent(directive)?.name.lo;
    let mut canonical_old = new_path.to_vec();
    canonical_old[0] = old_root;
    if retained.is_some()
        || !old_nomination_absent(view, directive, site, (&old, global), &canonical_old)
    {
        return None;
    }
    // Kiln certifies a whole rename only when every opening and segment
    // moves, including openings after the directive's lookup point.
    let renamed = view.split_directive_renamed(directive).ok()??;
    Some(OldLeg::Absent { range, renamed })
}

/// Recheck pairs and the fold's candidate refusals against the same exact
/// opening projection. Only a certified whole rename can lift a refusal.
/// Check the replacement spelling at the original directive's lookup point.
fn project_nominations(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    world: &World<'_>,
    (set, withheld): (&mut AfterImage, &AfterImage),
    candidates: &HashMap<DeclId, CheckedNomination>,
    fallen: &HashSet<DeclId>,
    absent_fallen: &mut Vec<(DeclId, Vec<Vec<u8>>)>,
) -> bool {
    let ([old_root], [new_root]) = (rule.from.as_slice(), rule.to.as_slice()) else { return false };
    let (Ok(old_root), Ok(new_root)) =
        (std::str::from_utf8(old_root), std::str::from_utf8(new_root))
    else {
        return false;
    };
    // An untouched opening layout preserves the original nominee. A plan
    // with a refused opening gets a new projection in its next round.
    let check_pairs = set
        .values()
        .chain(withheld.values())
        .any(|a| matches!(a.edit, UdirEdit::Pair { rooted: false, .. }));
    if world.retained_openings().is_none() || (candidates.is_empty() && !check_pairs) {
        return false;
    }
    let ast = unit.ast();
    let old_root = ast.symbols().intern(old_root);
    let Some(view) = namespace_projection(unit, world, ast.symbols().intern(new_root)) else {
        // Keep the ordinary pair or the refusal when Kiln cannot project the full split.
        // Kiln WP-5219 covers semantic reopenings and exact-site answers
        // before a disjoint refusing opening.
        return false;
    };
    let terminals = directive_targets(unit);
    let prove_old = |directive, path: &[Symbol]| {
        let terminal = *terminals.get(&directive)?;
        prove_old_leg(unit, &view, directive, terminal, old_root, path)
    };

    for (&directive, applied) in withheld {
        // A refusal alone must not activate the pair fallback walk.
        if !check_pairs || !fallen.contains(&directive) {
            continue;
        }
        let UdirEdit::Pair { path, .. } = &applied.edit else { continue };
        if !matches!(prove_old(directive, path), Some(OldLeg::Visible)) {
            let nominee = std::iter::once(old_root).chain(path.iter().skip(1).copied());
            absent_fallen.push((
                directive,
                nominee.map(|s| ast.symbols().as_str(s).as_bytes().to_vec()).collect(),
            ));
        }
    }

    let mut changed = false;
    for (&directive, applied) in set {
        let (path, subjects) = match &applied.edit {
            UdirEdit::Pair { path, subjects, rooted: false, .. } => (path, subjects),
            UdirEdit::RefuseVisibility { subjects, .. } => {
                let Some(candidate) = candidates.get(&directive) else { continue };
                (&candidate.path, subjects)
            }
            _ => continue,
        };
        let known = prove_old(directive, path);
        if matches!(known, Some(OldLeg::Visible)) {
            continue;
        }
        let retarget = |range: FileRange, renamed| {
            let projected = view.split_directive_respelling(directive, path, true).ok()??;
            if projected != renamed
                || view.path(projected).ok()?.as_deref() != Some(path.as_slice())
            {
                return None;
            }
            Some(UdirEdit::Retarget {
                file: range.file,
                lo: u64::from(range.lo),
                hi: u64::from(range.hi),
                pieces: new_nomination(unit, path),
                pair: Some(PairRetarget {
                    subjects: subjects.clone(),
                    fallback: has_follower(unit, directive, &terminals),
                }),
            })
        };
        // A retained-part respelling (Real) cannot lift a fold refusal.
        // Leave the existing pair policy to its own projection checks.
        *applied = if let Some(OldLeg::Absent { range, renamed }) = known
            && (matches!(applied.edit, UdirEdit::Pair { .. }) || matches!(renamed, NsRef::New(_)))
            && let Some(edit) = retarget(range, renamed)
        {
            Applied { after: DirectiveAfter::Retarget, edit }
        } else if let UdirEdit::Pair { file, at, semi_lo, .. } = &applied.edit {
            let edit = UdirEdit::RefuseVisibility {
                file: *file,
                lo: *semi_lo,
                hi: *at,
                subjects: subjects.clone(),
            };
            Applied { after: DirectiveAfter::RefuseVisibility, edit }
        } else {
            continue;
        };
        changed = true;
    }
    changed
}

/// The counters `m4.rq.udir.*` of one unit's [`classify`].
pub(super) type UdirCounters = Vec<(&'static str, u64)>;

/// A unit's rows walked with its after-image directive set (WP-305): the set read
/// from the basis ([`after_image`]), less every directive a directive's or alias's
/// target could not be walked through in the image (each walk drops at least one,
/// so this ends), less `unpaired`, the pairs the claims found a declarator Kiln
/// does not certify through (WP-351, [`super::claims`]), and less the pairs of the
/// plan's directive fallback set (WP-361, [`fallback_set`]), whose followers in the
/// set are not written from the global namespace either. Returns the classifier,
/// its rows, the [`Image`] the rows were walked with, and the counters
/// `m4.rq.udir.*`.
///
/// # Errors
///
/// As [`after_image`] and [`fallback_set`], and a row that fits no class or has no
/// holder.
pub(super) fn classify<'u, 'c, L: BasisPartLoader>(
    unit: &'u Unit<'u>,
    rule: &'c MigrateRule,
    basis: &mut BasisLookup<'_, L>,
    world: &mut World<'_>,
    caches: (&mut FileCache<'_>, &mut NsCache<'_>),
    unpaired: &HashSet<DeclId>,
) -> Result<(Classifier<'u, 'c>, RowsOut, Image, UdirCounters), String> {
    let (file_cache, ns_cache) = caches;
    let (mut set, mut read, sites) = after_image(unit, rule, basis, file_cache, ns_cache)?;
    check_resident_keeps(unit, rule, world, &read.resident_checks, &mut set);
    let fallback = fallback_set(basis)?;
    let fallen: HashSet<DeclId> = sites
        .iter()
        .filter(|(_, (file, off))| fallback.contains(file, *off))
        .map(|(&d, _)| d)
        .collect();
    let withheld: AfterImage = unpaired
        .iter()
        .chain(&fallen)
        .filter_map(|d| {
            if set.get(d)?.after == DirectiveAfter::RefuseVisibility {
                return None;
            }
            Some((*d, set.remove(d)?))
        })
        .collect();
    read.candidates.retain(|d, _| !unpaired.contains(d) && !fallen.contains(d));
    let unpaired = unpaired.iter().filter(|d| withheld.contains_key(d)).count() as u64;
    let mut demoted = AfterImage::new();
    let mut projected = false;
    let mut absent_fallen = Vec::new();
    loop {
        let decisions = set
            .iter()
            .filter(|(_, a)| a.after != DirectiveAfter::RefuseVisibility)
            .map(|(&d, a)| (d, a.after))
            .collect();
        let rooted = set
            .iter()
            .filter(|(_, a)| matches!(a.edit, UdirEdit::Pair { rooted: true, .. }))
            .map(|(&d, _)| d)
            .collect();
        let classifier =
            Classifier::with_after_image(unit, rule, decisions, rooted, fallen.clone());
        let mut out = classifier.rows(world, file_cache, ns_cache).map_err(rows_error)?;
        let mut changed = false;
        for d in &out.demote {
            if let Some(applied) = set.remove(d) {
                if let Some(candidate) = read.candidates.remove(d) {
                    set.insert(*d, candidate.refusal);
                } else {
                    demoted.insert(*d, applied);
                }
                changed = true;
            }
        }
        if !changed {
            if !projected {
                projected = true;
                // First settle the existing pair demotions. The gate reads
                // the active pair set, and the rows then use its decisions.
                if project_nominations(
                    unit,
                    rule,
                    world,
                    (&mut set, &withheld),
                    &read.candidates,
                    &fallen,
                    &mut absent_fallen,
                ) {
                    continue;
                }
            }
            out.fallen_unseen.append(&mut absent_fallen);
            let count = |after| set.values().filter(|a| a.after == after).count() as u64;
            let counters = vec![
                ("m4.rq.udir.decided", read.decided),
                ("m4.rq.udir.unwritable", read.unwritable),
                ("m4.rq.udir.demoted", demoted.len() as u64),
                ("m4.rq.udir.unpaired", unpaired),
                ("m4.rq.udir.fallback", fallen.len() as u64),
                ("m4.rq.udir.kept_rooted", out.kept_rooted.len() as u64),
                ("m4.rq.udir.retarget", count(DirectiveAfter::Retarget)),
                ("m4.rq.udir.pair", count(DirectiveAfter::Pair)),
                ("m4.rq.udir.pair_guarded", count(DirectiveAfter::PairGuarded)),
                (
                    "m4.rq.udir.pair_rooted",
                    set.values()
                        .filter(|a| matches!(a.edit, UdirEdit::Pair { rooted: true, .. }))
                        .count() as u64,
                ),
            ];
            return Ok((
                classifier,
                out,
                Image { set, withheld, demoted, sites, resident_checks: read.resident_checks },
                counters,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_scratch::Scratch;
    use slip_kiln::{ParseOptions, tree::Tree};

    #[test]
    fn missing_written_alias_does_not_hide_the_canonical_nominee() {
        let source = b"namespace legacy { namespace inner { int stays(); } }\n\
                       namespace legacy { namespace route = inner; }\n\
                       using namespace legacy;\nusing namespace route;\n";
        let scratch = Scratch::in_test_root_or_temp("wp190-canonical-nominee").unwrap();
        let tree = Tree::new(&scratch, "projection", &[("main.cpp", source)]).unwrap();
        let observer = tree.observer("main.cpp", "c++20", &["-fclang-compat=19"]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let (_, result) = tree
            .parse(&observer, &opts, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let name = |ident| ast.symbols().intern(ident);
                let root = name("legacy");
                let inner = name("inner");
                let route = name("route");
                let moved_opening = ast.namespace_defs().last().unwrap().decl;
                let directive = ast
                    .written_refs
                    .iter()
                    .find_map(|(id, row)| {
                        (row.role == RefRole::UsingDirective
                            && written_nomination(unit, id)
                                .is_some_and(|(names, _, _)| names == [route]))
                        .then_some(row.enclosing)
                        .flatten()
                    })
                    .unwrap();
                let site = ast.decl_extent(directive).unwrap().name.lo;
                let view = NamespaceLookupAt::with_opening_split(
                    ast,
                    unit.sm(),
                    &HashSet::from([moved_opening]),
                    name("acme"),
                    &[],
                )
                .unwrap();
                assert!(absent_nomination(&view, directive, site, &[route], false));
                assert!(!absent_nomination(&view, directive, site, &[root, inner], true));
                assert!(!old_nomination_absent(
                    &view,
                    directive,
                    site,
                    (&[route], false),
                    &[root, inner]
                ));
            })
            .unwrap();
        result.unwrap();
    }
}
