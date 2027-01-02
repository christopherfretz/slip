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
use slip_kiln::kiln::ast::lookup::LookupKind;
use slip_kiln::kiln::ast::names::DeclName;
use slip_kiln::kiln::ast::ns_lookup::{NamespaceLookupAt, NsRef};
use slip_kiln::kiln::ast::written_refs::{
    QualLink, QualStep, REF_INEXACT, REF_UNRESOLVED, WrittenRefId,
};
use slip_kiln::kiln::requal::{RequalSession, respell_admissible_projected};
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

use super::nsalias::moved_aliases;
use super::retained::{namespace_projection, respelling_projection};
use super::rows::{Classifier, RowsOut};
use super::rows_error;
use super::world::{Side, World};
use crate::relocate::blocks::MigrateClaimBuilder;
use crate::relocate::{FileCache, NsCache, is_synthetic_or_invalid};

/// Bound on a target name's length.
const MAX_CHAIN: usize = 256;

/// Pairs bind after the original directive's semicolon at rank 2.
pub const PAIR_ORDER: (InsertSide, u32) = (InsertSide::After, 2);

/// The prefix of the note a `directive_visibility_unknown` refusal carries at its
/// site, followed by its [`VisibilityArm::name`] (diagnostic only).
pub const VISIBILITY_NOTE: &str = "directive_visibility_unknown: ";

/// Which rule refused a directive `directive_visibility_unknown` (the note's code).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisibilityArm {
    /// The fold's U1 decision `refuse_visibility` (`spec/migrate.md` §2.2 U1).
    U1Basis,
    /// A pair whose old leg Kiln's projected lookup does not answer.
    OldLegUnproved,
    /// A pair whose old leg the projection shows absent at the directive, with no
    /// whole rename of its nominee that Kiln certifies (an opening of it stays, or
    /// the projection cannot read the dangling directive).
    OldLegUnrenamed,
    /// A pair whose old leg the projection shows absent under a whole rename, with
    /// no certified new-only nomination.
    OldLegAbsent,
    /// A pair withheld for the fallback set whose nominee has no stayers' opening
    /// in the unit's image (WP-361).
    FallbackUnseen,
    /// A directive carried into the new root whose written target the plan neither
    /// writes nor Kiln proves still binds.
    MovedTarget,
}

impl VisibilityArm {
    /// The arm's name in the note.
    pub const fn name(self) -> &'static str {
        match self {
            Self::U1Basis => "u1_basis",
            Self::OldLegUnproved => "old_leg_unproved",
            Self::OldLegUnrenamed => "old_leg_unrenamed",
            Self::OldLegAbsent => "old_leg_absent",
            Self::FallbackUnseen => "fallback_unseen",
            Self::MovedTarget => "moved_target",
        }
    }

    /// The note `directive_visibility_unknown: <name>`.
    pub fn note(self) -> Vec<u8> {
        format!("{VISIBILITY_NOTE}{}", self.name()).into_bytes()
    }
}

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
    RefuseVisibility {
        file: FileId,
        lo: u64,
        hi: u64,
        subjects: Vec<(Digest, String)>,
        /// Which rule refused it (diagnostic only).
        arm: VisibilityArm,
    },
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
}

/// What [`after_image`] read, for the counters.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Read {
    /// Directives given a retarget, pair or refusal by the fold.
    pub(super) decided: u64,
    /// Of those, the ones whose edit Slip cannot write (kept, per-use fallback).
    pub(super) unwritable: u64,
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
        arm: VisibilityArm::U1Basis,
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
///
/// In a run that only proposes, such a target is written from the global namespace
/// instead (WP-1145), where the projection shows that the written name does not name the
/// nominee from its place in the image: as written it is no proposal, and the
/// judge reads what the full name finds.
#[allow(clippy::too_many_arguments)]
pub(super) fn settle_unwritten_moved_targets(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    world: &mut World<'_>,
    ns_cache: &mut NsCache<'_>,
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
    let proposes = builder.site_ladders;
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
        if let Some(WrittenNomination { names: written, rooted, whole: range, .. }) =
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
                let new_root = ast.symbols().intern(std::str::from_utf8(new_root).ok()?);
                if !proposes {
                    return namespace_projection(unit, world, new_root);
                }
                // No edit reaches these, so their text has to find what it can.
                let unwritten = directive_sites.keys().copied().filter(|d| {
                    terminals.get(d).is_none_or(|&id| written_nomination(unit, id).is_none())
                });
                respelling_projection(unit, world, new_root)
                    .map(|view| view.with_dangling_directives(unwritten))
            });
            let found = |names: &[Symbol], rooted| {
                view.as_ref()?.split_directive_respelling(d, names, rooted).ok()
            };
            let nominee = Some(NsRef::Real(primary));
            let as_written = found(&written, false);
            if as_written == Some(nominee) {
                continue;
            }
            if proposes
                && as_written.is_some()
                && let Some(full) = full_name(unit, ns_cache, primary)
                && found(&full, true) == Some(nominee)
            {
                push_full_name(unit, range, &full, builder, files)?;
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
        builder.push_note(file, u64::from(lo), u64::from(hi), VisibilityArm::MovedTarget.note());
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
        let after = decision.after;
        if after == DirectiveAfter::Keep {
            continue;
        }
        read.decided += 1;
        if after == DirectiveAfter::RefuseVisibility {
            let edit = visibility_refusal(unit, exp, (&path, off), &decision.subjects)?;
            out.insert(d, Applied { after, edit });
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
                DirectiveAfter::Keep | DirectiveAfter::RefuseVisibility => None,
            }
        };
        if let Some(UdirEdit::Pair { rooted: false, old_site, .. }) = &mut edit {
            *old_site = targets
                .get(&d)
                .and_then(|&terminal| written_nomination(unit, terminal))
                .map(|nomination| nomination.whole);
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
pub(in crate::relocate) fn directive_targets(unit: &Unit<'_>) -> HashMap<DeclId, WrittenRefId> {
    let ast = unit.ast();
    let mut out = HashMap::new();
    for (id, _) in ast.written_refs.iter() {
        if let Some(h) = super::super::holder::using_directive_of(ast, id) {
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
pub(in crate::relocate) fn guardable(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    d: DeclId,
    target: DeclId,
) -> bool {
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

/// Spell the same empty opening on either side of a split. The names
/// and permission to guard come from Kiln. This adds no using-directive
/// inside the opening.
fn guard_prefix(comps: &[&Vec<u8>]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for comp in comps {
        let lead: &[u8] = if pieces.is_empty() { b"namespace " } else { b" { namespace " };
        pieces.push(Piece::Literal(lead.to_vec()));
        pieces.push(Piece::Identifier { text: (*comp).clone(), key: None });
    }
    let mut close = b" {".to_vec();
    close.extend(std::iter::repeat_n(b" }".as_slice(), comps.len()).flatten());
    close.extend_from_slice(b" using namespace ::");
    pieces.push(Piece::Literal(close));
    pieces
}

/// The guarded part of a judge trial, including the path but not its semicolon.
pub fn guarded_nomination(path: &[Vec<u8>]) -> Option<Vec<u8>> {
    if path.is_empty() || path.iter().any(Vec::is_empty) {
        return None;
    }
    let mut text = Vec::new();
    for piece in guard_prefix(&path.iter().collect::<Vec<_>>()) {
        match piece {
            Piece::Literal(bytes) | Piece::Identifier { text: bytes, .. } => text.extend(bytes),
            _ => return None,
        }
    }
    text.extend(MigrateRule::format_path(path).as_bytes());
    Some(text)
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
        pieces = guard_prefix(&comps);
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

pub(in crate::relocate) struct WrittenNomination {
    pub(super) names: Vec<Symbol>,
    pub(super) rooted: bool,
    pub(in crate::relocate) whole: FileRange,
    leader: FileRange,
}

/// The written path and its common tier-0 edit range. Contiguous names can
/// be replaced without removing text such as comments between components.
pub(in crate::relocate) fn written_nomination(
    unit: &Unit<'_>,
    terminal: WrittenRefId,
) -> Option<WrittenNomination> {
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
    Some(WrittenNomination {
        names,
        rooted,
        whole: FileRange { lo, hi: last.hi, ..first },
        leader: first,
    })
}

/// The split already represents WP-5136 whole-renamed nominations. Use that
/// representation only when Kiln certifies the exact spelling this plan writes.
pub(super) fn certified_retargets(
    unit: &Unit<'_>,
    session: &RequalSession<'_, '_>,
    retargets: &[(DeclId, &UdirEdit)],
) -> Option<HashSet<WrittenRefId>> {
    if retargets.is_empty() {
        return Some(HashSet::new());
    }
    let targets = directive_targets(unit);
    retargets
        .iter()
        .map(|&(decl, edit)| {
            let terminal = *targets.get(&decl)?;
            retarget_matches_projection(unit, session, terminal, edit).then_some(terminal)
        })
        .collect()
}

fn retarget_matches_projection(
    unit: &Unit<'_>,
    session: &RequalSession<'_, '_>,
    terminal: WrittenRefId,
    edit: &UdirEdit,
) -> bool {
    let UdirEdit::Retarget { file, lo, hi, pieces, pair } = edit else { return false };
    let Some(WrittenNomination { names, rooted, whole, leader }) =
        written_nomination(unit, terminal)
    else {
        return false;
    };
    let Ok(replaced) = u8::try_from(names.len()) else { return false };
    let Ok(path) =
        respell_admissible_projected(session, terminal, replaced, pair.is_some() || rooted)
    else {
        return false;
    };
    if pair.is_some() {
        return (*file, *lo, *hi) == (whole.file, u64::from(whole.lo), u64::from(whole.hi))
            && *pieces == new_nomination(unit, &path);
    }
    // The retained session has a single-component root rule. This retarget
    // replaces one identifier and preserves the original rooting and suffix.
    let [Piece::Identifier { text, key: None }] = pieces.as_slice() else { return false };
    let ([first, suffix @ ..], [_, written_suffix @ ..]) = (path.as_slice(), names.as_slice())
    else {
        return false;
    };
    let symbols = unit.ast().symbols();
    (*file, *lo, *hi) == (leader.file, u64::from(leader.lo), u64::from(leader.hi))
        && symbols.as_str(*first).as_bytes() == text
        && suffix == written_suffix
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

/// Writes `full` from the global namespace over the nomination at `whole`.
fn push_full_name(
    unit: &Unit<'_>,
    whole: FileRange,
    full: &[Symbol],
    builder: &mut MigrateClaimBuilder,
    files: &dyn Fn(FileId) -> Option<FileRef>,
) -> Result<(), String> {
    let (lo, hi) = (u64::from(whole.lo), u64::from(whole.hi));
    let pieces = new_nomination(unit, full);
    builder.push_replace(whole.file, lo, hi, pieces, Vec::new(), tiers::T0, None, files)?;
    builder.add_counter("m4.rq.udir.edits.full_name", 1);
    Ok(())
}

/// The names from the global namespace to `namespace`, if each has one.
fn full_name(
    unit: &Unit<'_>,
    ns_cache: &mut NsCache<'_>,
    namespace: DeclId,
) -> Option<Vec<Symbol>> {
    let ast = unit.ast();
    let path = ns_cache.canonical_path(ast, namespace)?;
    path.iter().map(|name| Some(ast.symbols().intern(std::str::from_utf8(name).ok()?))).collect()
}

/// Whether another written directive names its nominee through this one.
fn has_follower(
    unit: &Unit<'_>,
    directive: DeclId,
    terminals: &HashMap<DeclId, WrittenRefId>,
) -> bool {
    let ast = unit.ast();
    let refs = &ast.written_refs;
    terminals.iter().any(|(&other, &terminal)| {
        if other == directive {
            return false;
        }
        let mut row = terminal;
        for _ in 0..MAX_CHAIN {
            if refs.using_directive(row) == Some(directive)
                || ast.udir_path(row).contains(&directive)
                || refs
                    .routes(row)
                    .iter()
                    .any(|r| ast.qual_steps(r).contains(&QualStep::Udir(directive)))
            {
                return true;
            }
            let QualLink::Entry(prior) = refs.get(row).qualifier.link() else { break };
            row = prior;
        }
        false
    })
}

/// What the exact opening projection proves about the old nomination.
enum OldLeg {
    Visible,
    Absent {
        range: FileRange,
        renamed: NsRef,
    },
    /// Absent at the directive, with no whole rename Kiln certifies
    /// (diagnostic: refused as if unproved).
    Unrenamed,
}

impl OldLeg {
    /// The rule that refuses a pair with no certified retarget, by what the
    /// projection proves about its old leg (`None`: nothing).
    const fn arm(known: Option<&Self>) -> VisibilityArm {
        match known {
            Some(Self::Unrenamed) => VisibilityArm::OldLegUnrenamed,
            Some(Self::Absent { .. }) => VisibilityArm::OldLegAbsent,
            Some(Self::Visible) | None => VisibilityArm::OldLegUnproved,
        }
    }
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
    let WrittenNomination { names: old, rooted: global, whole: range, .. } =
        written_nomination(unit, terminal)?;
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
    Some(match view.split_directive_renamed(directive) {
        Ok(Some(renamed)) => OldLeg::Absent { range, renamed },
        Ok(None) | Err(_) => OldLeg::Unrenamed,
    })
}

/// Rechecks the active pairs and the possible fallback refusals against the
/// same exact opening projection. The new-only retarget is also checked at
/// the written site.
fn projected_pairs(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    world: &World<'_>,
    set: &mut AfterImage,
    withheld: &AfterImage,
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
    if world.retained_openings().is_none()
        || !set
            .values()
            .chain(withheld.values())
            .any(|a| matches!(a.edit, UdirEdit::Pair { rooted: false, .. }))
    {
        return false;
    }
    let ast = unit.ast();
    let old_root = ast.symbols().intern(old_root);
    let Some(view) = namespace_projection(unit, world, ast.symbols().intern(new_root)) else {
        // Keep the ordinary pair when Kiln cannot project the full split.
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
        if !fallen.contains(&directive) {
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
        let UdirEdit::Pair { file, at, semi_lo, path, subjects, rooted: false, .. } = &applied.edit
        else {
            // WP-351 owns the target of a follower found through another
            // directive and checks that directive's after-image.
            continue;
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
        let arm = OldLeg::arm(known.as_ref());
        *applied = if let Some(OldLeg::Absent { range, renamed }) = known
            && let Some(edit) = retarget(range, renamed)
        {
            Applied { after: DirectiveAfter::Retarget, edit }
        } else {
            let edit = UdirEdit::RefuseVisibility {
                file: *file,
                lo: *semi_lo,
                hi: *at,
                subjects: subjects.clone(),
                arm,
            };
            Applied { after: DirectiveAfter::RefuseVisibility, edit }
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
#[allow(clippy::too_many_lines, reason = "one loop over the pairs that a row demotes")]
pub(super) fn classify<'u, 'c, L: BasisPartLoader>(
    unit: &'u Unit<'u>,
    rule: &'c MigrateRule,
    basis: &mut BasisLookup<'_, L>,
    world: &mut World<'_>,
    caches: (&mut FileCache<'_>, &mut NsCache<'_>),
    unpaired: &HashSet<DeclId>,
    bringer_holders: &HashSet<DeclId>,
) -> Result<(Classifier<'u, 'c>, RowsOut, Image, UdirCounters), String> {
    let (file_cache, ns_cache) = caches;
    let (mut set, read, sites) = after_image(unit, rule, basis, file_cache, ns_cache)?;
    let fallback = fallback_set(basis)?;
    let (aliases, split_aliases) = moved_aliases(unit, basis, file_cache, ns_cache)?;
    let fallen: HashSet<DeclId> = sites
        .iter()
        .filter(|(_, (file, off))| fallback.contains(file, *off))
        .map(|(&d, _)| d)
        .collect();
    let kept: HashSet<DeclId> = fallen.union(&split_aliases).copied().collect();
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
        let symbols = unit.ast().symbols();
        let pair_paths = set
            .values()
            .filter_map(|a| match &a.edit {
                UdirEdit::Pair { path, .. } if a.after == DirectiveAfter::PairGuarded => {
                    let rest = path.get(rule.to.len()..)?;
                    let mut p = rule.from.clone();
                    p.extend(rest.iter().map(|&s| symbols.as_str(s).as_bytes().to_vec()));
                    Some(p)
                }
                _ => None,
            })
            .collect();
        let classifier = Classifier::with_after_image(
            unit,
            rule,
            decisions,
            rooted,
            pair_paths,
            kept.clone(),
            bringer_holders.clone(),
            aliases.clone(),
            world.every_build,
        );
        let mut out = classifier.rows(world, file_cache, ns_cache).map_err(rows_error)?;
        let before = set.len();
        for d in &out.demote {
            if let Some(applied) = set.remove(d) {
                demoted.insert(*d, applied);
            }
        }
        if set.len() == before {
            if !projected {
                projected = true;
                // First settle the existing pair demotions. The gate reads
                // the active pair set, and the rows then use its decisions.
                if projected_pairs(
                    unit,
                    rule,
                    world,
                    &mut set,
                    &withheld,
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
            return Ok((classifier, out, Image { set, withheld, demoted, sites }, counters));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::case_scratch::Scratch;
    use slip_kiln::{ParseOptions, tree::Tree};

    #[test]
    fn a_planned_retarget_requires_the_exact_whole_renamed_nomination() {
        let source = b"namespace legacy { namespace inner { int moves(); } }\n\
                       namespace legacy { int stays(); }\n\
                       using namespace legacy;\nusing namespace legacy::inner;\n";
        let scratch = Scratch::in_test_root_or_temp("retarget-nomination").unwrap();
        let tree = Tree::new(&scratch, "projection", &[("main.cpp", source)]).unwrap();
        let observer = tree.observer("main.cpp", "c++20", &["-fclang-compat=19"]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let (_, result) = tree
            .parse(&observer, &opts, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let acme = ast.symbols().intern("acme");
                let root = ast.namespace_defs().find(|op| op.parent == ast.tu).unwrap();
                let session = RequalSession::with_retained_openings(
                    ast,
                    unit.sm(),
                    unit.pp_record().unwrap(),
                    &[root.decl],
                    acme,
                    &[],
                )
                .unwrap();
                let mut checks = Vec::new();
                for &terminal in directive_targets(unit).values() {
                    let site = written_nomination(unit, terminal).unwrap();
                    let (file, lo, hi) =
                        (site.leader.file, u64::from(site.leader.lo), u64::from(site.leader.hi));
                    let edit = |text: &[u8], hi| UdirEdit::Retarget {
                        file,
                        lo,
                        hi,
                        pieces: vec![Piece::Identifier { text: text.to_vec(), key: None }],
                        pair: None,
                    };
                    let matched =
                        |edit| retarget_matches_projection(unit, &session, terminal, &edit);
                    checks.push((site.names.len(), matched(edit(b"acme", hi))));
                    assert!(!matched(edit(b"other", hi)));
                    assert!(!matched(edit(b"acme", hi + 1)));
                }
                checks.sort_unstable();
                assert_eq!(checks, [(1, false), (2, true)]);
            })
            .unwrap();
        result.unwrap();
    }

    /// WP-266 review (F4): a refused pair's rule names what the projection proved
    /// about its old leg. `old_leg_absent` has no end-to-end fixture: it needs the
    /// whole rename Kiln reads the directive by and the rooted lookup of the pair's
    /// new path at the directive to disagree, and no fixture we tried does that.
    #[test]
    fn a_refused_pair_names_its_old_leg_rule() {
        let source = b"namespace legacy { int moves(); }\nusing namespace legacy;\n";
        let scratch = Scratch::in_test_root_or_temp("wp266-old-leg-arm").unwrap();
        let tree = Tree::new(&scratch, "projection", &[("main.cpp", source)]).unwrap();
        let observer = tree.observer("main.cpp", "c++20", &["-fclang-compat=19"]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let (_, result) = tree
            .parse(&observer, &opts, |unit| {
                let &terminal = directive_targets(unit).values().next().unwrap();
                let range = written_nomination(unit, terminal).unwrap().whole;
                let absent = OldLeg::Absent { range, renamed: NsRef::New(0) };
                let arms = [Some(&absent), Some(&OldLeg::Unrenamed), Some(&OldLeg::Visible), None]
                    .map(|known| OldLeg::arm(known).name());
                assert_eq!(
                    arms,
                    ["old_leg_absent", "old_leg_unrenamed", "old_leg_unproved", "old_leg_unproved"]
                );
            })
            .unwrap();
        result.unwrap();
    }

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
                    .find_map(|(id, _)| {
                        written_nomination(unit, id)
                            .is_some_and(|nomination| nomination.names == [route])
                            .then(|| crate::relocate::holder::using_directive_of(ast, id))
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
