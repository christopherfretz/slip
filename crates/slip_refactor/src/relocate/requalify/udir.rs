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
//! - `refuse_visibility`: decline the image at the directive's token, with its
//!   reached movers as pins. This is never a view in the after-image walk.
//!
//! Every place is Kiln's: the target name's components and their tokens (written
//! references and `token_range_or_why`), the directive's `;` (its declaration
//! extent), and the namespace names (Kiln's interner through `NsCache`). No byte of
//! the directive is read.

use std::collections::{HashMap, HashSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole, WrittenRefId};
use slip_kiln::kiln::source::FileId;
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::ranges::{Tier, file_range, token_range_or_why};
use slip_model::Digest;
use slip_model::edits::{Piece, Side as InsertSide};
use slip_model::migrate::{
    BASIS_EXT_DIRECTIVES, BasisLookup, BasisPartLoader, DirectiveAfter, DirectiveDecisions,
    MigrateRule,
};
use slip_model::transform::FileClass;

use super::rows::{Classifier, RowsOut};
use super::rows_error;
use super::world::World;
use crate::relocate::{FileCache, NsCache, is_synthetic_or_invalid};

/// Bound on a target name's length.
const MAX_CHAIN: usize = 256;

/// Pairs bind after the original directive's semicolon at rank 2.
pub(super) const PAIR_ORDER: (InsertSide, u32) = (InsertSide::After, 2);

/// The edit that writes one directive's decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum UdirEdit {
    /// Replace `[lo, hi)` of `file` (the root's components of the target name).
    Retarget { file: FileId, lo: u64, hi: u64, pieces: Vec<Piece> },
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
    },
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

/// What [`after_image`] read, for the counters.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Read {
    /// Directives given a retarget, pair or refusal by the fold.
    pub(super) decided: u64,
    /// Of those, the ones whose edit Slip cannot write (kept, per-use fallback).
    pub(super) unwritable: u64,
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
) -> Result<(AfterImage, Read), String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut out = AfterImage::new();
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
        let after = decision.after;
        if after == DirectiveAfter::Keep {
            continue;
        }
        read.decided += 1;
        if after == DirectiveAfter::RefuseVisibility {
            let range = file_range(unit, exp, exp)
                .filter(|range| range.tier == Tier::File)
                .ok_or_else(|| {
                    let path = String::from_utf8_lossy(&path);
                    format!("directive_visibility_unknown: no file token at {path}+{off}")
                })?;
            let edit = UdirEdit::RefuseVisibility {
                file: range.file,
                lo: u64::from(range.lo),
                hi: u64::from(range.hi),
                subjects: decision.subjects.clone(),
            };
            out.insert(d, Applied { after, edit });
            continue;
        }
        let targets = targets.get_or_insert_with(|| directive_targets(unit));
        let edit = if loc.is_macro() {
            None
        } else {
            match after {
                DirectiveAfter::Retarget => {
                    targets.get(&d).and_then(|&t| retarget_edit(unit, rule, t, ns_cache))
                }
                DirectiveAfter::Pair | DirectiveAfter::PairGuarded => {
                    // The kept directive keeps the stayers' view only when its own name
                    // does not follow another directive's image: its root is spelled,
                    // or (WP-351) it is written from the global namespace.
                    let guard = after == DirectiveAfter::PairGuarded;
                    targets
                        .get(&d)
                        .and_then(|&t| {
                            let rooted = retarget_edit(unit, rule, t, ns_cache).is_none();
                            (!rooted || names_nominee(unit, t, target)).then_some(rooted)
                        })
                        .filter(|_| !guard || guardable(unit, rule, d, target))
                        .and_then(|rooted| {
                            let (subjects, how) = (&decision.subjects, (guard, rooted));
                            pair_edit(unit, rule, d, target, subjects, how, ns_cache)
                        })
                }
                DirectiveAfter::Keep | DirectiveAfter::RefuseVisibility => None,
            }
        };
        match edit {
            Some(edit) => {
                out.insert(d, Applied { after, edit });
            }
            None => read.unwritable += 1,
        }
    }
    Ok((out, read))
}

/// Each written using-directive's target name: the terminal row of role
/// `using-directive` it holds (`enclosing`, Kiln §18.3).
fn directive_targets(unit: &Unit<'_>) -> HashMap<DeclId, WrittenRefId> {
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
    Some(UdirEdit::Retarget { file: file?, lo, hi: at, pieces })
}

/// WP-351: whether a target name ending at `terminal` names the nominee `target`
/// itself (Kiln's found declaration of the terminal row is a namespace with
/// `target`'s first declaration, not an alias), so its written last component is the
/// nominee's own name when the name is written from the global namespace.
fn names_nominee(unit: &Unit<'_>, terminal: WrittenRefId, target: DeclId) -> bool {
    let ast = unit.ast();
    let r = ast.written_refs.get(terminal);
    r.found.or(r.entity).is_some_and(|f| {
        ast.decls.get(f).kind() == DeclKind::Namespace && ast.first(f) == ast.first(target)
    })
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
    if !at_tu {
        return false;
    }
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
    })
}

/// The counters `m4.rq.udir.*` of one unit's [`classify`].
pub(super) type UdirCounters = Vec<(&'static str, u64)>;

/// A unit's rows walked with its after-image directive set (WP-305): the set read
/// from the basis ([`after_image`]), less every directive a directive's or alias's
/// target could not be walked through in the image (each walk drops at least one,
/// so this ends), and less `unpaired`, the pairs the claims found a declarator
/// Kiln does not certify through (WP-351, [`super::claims`]). Returns the
/// classifier, its rows, the set the rows were walked with (whose edits the
/// claims write) and the counters `m4.rq.udir.*`.
///
/// # Errors
///
/// As [`after_image`], and a row that fits no class or has no holder.
pub(super) fn classify<'u, 'c, L: BasisPartLoader>(
    unit: &'u Unit<'u>,
    rule: &'c MigrateRule,
    basis: &mut BasisLookup<'_, L>,
    world: &mut World<'_>,
    caches: (&mut FileCache<'_>, &mut NsCache<'_>),
    unpaired: &HashSet<DeclId>,
) -> Result<(Classifier<'u, 'c>, RowsOut, AfterImage, UdirCounters), String> {
    let (file_cache, ns_cache) = caches;
    let (mut set, read) = after_image(unit, rule, basis, file_cache, ns_cache)?;
    let before = set.len();
    set.retain(|d, _| !unpaired.contains(d));
    let unpaired = (before - set.len()) as u64;
    let mut demoted = 0u64;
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
        let classifier = Classifier::with_after_image(unit, rule, decisions, rooted);
        let out = classifier.rows(world, file_cache, ns_cache).map_err(rows_error)?;
        let before = set.len();
        for d in &out.demote {
            set.remove(d);
        }
        if set.len() == before {
            let count = |after| set.values().filter(|a| a.after == after).count() as u64;
            let counters = vec![
                ("m4.rq.udir.decided", read.decided),
                ("m4.rq.udir.unwritable", read.unwritable),
                ("m4.rq.udir.demoted", demoted),
                ("m4.rq.udir.unpaired", unpaired),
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
            return Ok((classifier, out, set, counters));
        }
        demoted += (before - set.len()) as u64;
    }
}
