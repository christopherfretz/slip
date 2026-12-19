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
//! - `pair_stubbed` (WP-267): a `pair` whose old nominee the movers' openings
//!   leave undeclared at the directive (its stayers' part is declared only after
//!   it). Its old-root stub, the empty opening `namespace <from> { namespace <rest>
//!   {} }` of the old nominee, is inserted before the token that starts the
//!   directive's outermost declaration at file scope (the directive itself at
//!   translation-unit scope). The pair is written only when Kiln certifies the stub
//!   in the projection the pair proofs read (WP-5433, WP-5435) and the kept
//!   directive's old leg is visible there; otherwise, or when the pair cannot be
//!   written as an unrooted pair, the directive is refused.
//! - `refuse_visibility`: decline the image at the directive's token, with its
//!   reached movers as pins. This is never a view in the after-image walk.
//! - `refuse_dropped` (WP-267): the same refusal, arm `dropped_nomination`, with
//!   the movers' part the directive's retarget would name as pins: the retarget
//!   would write a new nominee while a stayers' part of the old one is declared
//!   after the directive, a dropped nomination verify cannot pair.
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
use slip_kiln::kiln::ast::ns_lookup::{
    NamespaceLookupAt, NsRef, NsViewError, SplitDirectivePair, SplitDirectiveRespelling,
    SplitRetainedStub, SplitSegment,
};
use slip_kiln::kiln::ast::written_refs::{
    QualLink, QualStep, REF_INEXACT, REF_UNRESOLVED, RefRole, WrittenRefId,
};
use slip_kiln::kiln::requal::{RequalSession, respell_admissible_projected};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::kiln::source::{FileId, Loc};
use slip_kiln::ranges::{FileRange, Tier, file_range, token_range_or_why};
use slip_kiln::sites::{Located, Sites};
use slip_model::edits::{Piece, Reason, Side as InsertSide, Stance, tiers};
use slip_model::migrate::{
    BASIS_EXT_DIRECTIVE_FALLBACK, BASIS_EXT_DIRECTIVES, BasisLookup, BasisPartLoader,
    DirectiveAfter, DirectiveDecision, DirectiveDecisions, DirectiveFallback, MigrateRule,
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

/// The prefix of the note a `directive_visibility_unknown` refusal carries at its
/// site, followed by its [`VisibilityArm::name`] (diagnostic only: the run's pin
/// explanation reads it, `spec/harness.md` §6.6).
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
    /// A `pair_stubbed` directive whose old-root stub Kiln does not certify, whose
    /// split Kiln cannot project, or whose pair is withheld or demoted (WP-267).
    StubUnproved,
    /// A `refuse_dropped` directive (WP-267): its retarget, to a new nominee, would
    /// drop the stayers' part declared after it, a nomination verify cannot pair.
    DroppedNomination,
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
            Self::StubUnproved => "stub_unproved",
            Self::DroppedNomination => "dropped_nomination",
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
        /// WP-267: the old-root stub of a `pair_stubbed` directive, once Kiln
        /// certifies it (set by the pair proofs, [`projected_pairs`]).
        stub: Option<StubEdit>,
    },
}

/// An old-root stub (WP-267): `pieces` inserted before the token `[at, hi)` of
/// `file`, the first token of the directive's outermost declaration at file scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StubEdit {
    pub(super) file: FileId,
    pub(super) at: u64,
    pub(super) hi: u64,
    pub(super) pieces: Vec<Piece>,
}

/// Stubs bind before the first token of the directive's outermost declaration at
/// rank 0.
pub(super) const STUB_ORDER: (InsertSide, u32) = (InsertSide::Before, 0);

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

/// The fold's refusal of a directive (`refuse_visibility`, arm `u1_basis`; WP-267
/// `refuse_dropped`, arm `dropped_nomination`: its retarget would drop the later
/// stayers' part).
fn decided_refusal(
    unit: &Unit<'_>,
    at: Loc,
    site: (&[u8], u32),
    decision: &DirectiveDecision,
) -> Result<Applied, String> {
    let mut edit = visibility_refusal(unit, at, site, &decision.subjects)?;
    if decision.after == DirectiveAfter::RefuseDropped
        && let UdirEdit::RefuseVisibility { arm, .. } = &mut edit
    {
        *arm = VisibilityArm::DroppedNomination;
    }
    Ok(Applied { after: DirectiveAfter::RefuseVisibility, edit })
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
                let new_root = std::str::from_utf8(new_root).ok()?;
                let planned = PlannedSplit::default();
                namespace_projection(unit, world, ast.symbols().intern(new_root), &planned)
            });
            if view.as_ref().is_some_and(|(v, _)| {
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
        if matches!(after, DirectiveAfter::RefuseVisibility | DirectiveAfter::RefuseDropped) {
            out.insert(d, decided_refusal(unit, exp, (&path, off), decision)?);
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
                DirectiveAfter::Pair
                | DirectiveAfter::PairGuarded
                | DirectiveAfter::PairStubbed => {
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
                        // A stub serves the kept directive as written: an unrooted pair.
                        .filter(|&rooted| !(rooted && after == DirectiveAfter::PairStubbed))
                        .and_then(|rooted| {
                            let (subjects, how) = (&decision.subjects, (guard, rooted));
                            pair_edit(unit, rule, d, target, subjects, how, ns_cache)
                        })
                }
                _ => None,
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
        } else if after == DirectiveAfter::PairStubbed {
            // Kept as written, its old nominee is undeclared at it: refused (WP-267,
            // `stub_unproved`: no stub can serve a pair that is not written).
            read.unwritable += 1;
            let mut edit = visibility_refusal(unit, exp, (&path, off), &decision.subjects)?;
            if let UdirEdit::RefuseVisibility { arm, .. } = &mut edit {
                *arm = VisibilityArm::StubUnproved;
            }
            out.insert(d, Applied { after: DirectiveAfter::RefuseVisibility, edit });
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
        old_site: None,
        stub: None,
    })
}

struct WrittenNomination {
    names: Vec<Symbol>,
    /// Each name's token, as `names`.
    parts: Vec<FileRange>,
    rooted: bool,
    whole: FileRange,
    leader: FileRange,
}

/// The written path and its common tier-0 edit range. Contiguous names can
/// be replaced without removing text such as comments between components.
fn written_nomination(unit: &Unit<'_>, terminal: WrittenRefId) -> Option<WrittenNomination> {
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
    ranges.reverse();
    Some(WrittenNomination {
        names,
        parts: ranges,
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
    let Some(WrittenNomination { names, rooted, whole, leader, .. }) =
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

/// One written directive the plan retargets, as the split projection reads it
/// (Kiln WP-5432): its nomination as the plan writes it, and the canonical path
/// of the moved part it must nominate.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PlannedRespelling {
    directive: DeclId,
    written: Vec<Symbol>,
    rooted: bool,
    target: Vec<Symbol>,
}

/// The plan's edits of written directives that the pair proofs' split
/// projection reads (`spec/migrate.md` §2.2 U1, Kiln `spec/ast.md` "Client
/// respellings of written directives"): each directive of the after-image set
/// that the plan retargets, respelled as the plan writes it. Without them, a
/// lookup through a retargeted directive whose old nominee the split leaves
/// undeclared there is unanswerable, and a later pair's old leg is unproved.
/// Kiln resolves each respelling at its directive and refuses one it cannot
/// certify. That directive is then read by its text, as in a projection
/// without respellings.
///
/// WP-267: with the old-root stub of each `pair_stubbed` directive of the set, in
/// one Kiln session with the respellings (WP-5435). Kiln certifies each stub (its
/// site, its path, no conflicting declaration) and refuses one it cannot by name;
/// that stub is dropped and its pair is refused.
#[derive(Clone, Debug, Default)]
pub(super) struct PlannedSplit {
    respellings: Vec<PlannedRespelling>,
    stubs: Vec<PlannedStub>,
}

/// One `pair_stubbed` directive's old-root stub, as Kiln reads it (a
/// `SplitRetainedStub` of the pair whose retained leg is the old nominee's
/// absolute path) and as the plan writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PlannedStub {
    directive: DeclId,
    at: Loc,
    path: Vec<Symbol>,
    edit: StubEdit,
}

/// The old-root stub of `directive` (module docs, `pair_stubbed`): its site, the
/// first token of the directive's outermost declaration whose context is the
/// translation unit, plain file text; its path, the nominee's canonical path. `None`
/// when either is missing or a component is unnamed. Kiln decides whether the site
/// is a file-scope declaration boundary and the stub is sound.
fn planned_stub(
    unit: &Unit<'_>,
    directive: DeclId,
    ns_cache: &mut NsCache<'_>,
) -> Option<PlannedStub> {
    let ast = unit.ast();
    let mut outer = directive;
    for _ in 0..MAX_CHAIN {
        let parent = ast.decls.get(outer).ctx()?;
        if matches!(ast.decls.get(parent).kind(), DeclKind::TranslationUnit) {
            let at = ast.decl_extent(outer)?.full.lo;
            let site = file_range(unit, at, at).filter(|r| r.tier == Tier::File)?;
            let names = ns_cache.canonical_path(ast, ast.using_target(directive)?)?;
            if names.is_empty() || names.iter().any(Vec::is_empty) {
                return None;
            }
            let path = names
                .iter()
                .map(|c| Some(ast.symbols().intern(std::str::from_utf8(c).ok()?)))
                .collect::<Option<Vec<_>>>()?;
            // `namespace a { namespace b { } }`: literal and identifier pieces alternate.
            let mut pieces = Vec::new();
            for (i, name) in names.iter().enumerate() {
                let lead: &[u8] = if i == 0 { b"namespace " } else { b" { namespace " };
                pieces.push(Piece::Literal(lead.to_vec()));
                pieces.push(Piece::Identifier { text: name.clone(), key: None });
            }
            let mut close = b" {".to_vec();
            close.extend(std::iter::repeat_n(b" }".as_slice(), names.len()).flatten());
            pieces.push(Piece::Literal(close));
            let edit = StubEdit {
                file: site.file,
                at: u64::from(site.lo),
                hi: u64::from(site.hi),
                pieces,
            };
            return Some(PlannedStub { directive, at, path, edit });
        }
        outer = parent;
    }
    None
}

impl PlannedSplit {
    /// The respellings of `set`'s retargets (the directives whose edit is a
    /// [`UdirEdit::Retarget`]) whose edit Kiln's records place on the
    /// directive's written nomination.
    fn of(
        unit: &Unit<'_>,
        rule: &MigrateRule,
        set: &AfterImage,
        ns_cache: &mut NsCache<'_>,
    ) -> Self {
        let ast = unit.ast();
        let terminals = directive_targets(unit);
        let mut respellings: Vec<_> = set
            .iter()
            .filter_map(|(&directive, applied)| {
                let nomination = written_nomination(unit, *terminals.get(&directive)?)?;
                let (written, rooted) = respelled_nomination(unit, &nomination, &applied.edit)?;
                let path = ns_cache.canonical_path(ast, ast.using_target(directive)?)?;
                let rest = path.strip_prefix(rule.from.as_slice())?;
                let target = rule
                    .to
                    .iter()
                    .chain(rest)
                    .map(|c| Some(ast.symbols().intern(std::str::from_utf8(c).ok()?)))
                    .collect::<Option<Vec<_>>>()?;
                Some(PlannedRespelling { directive, written, rooted, target })
            })
            .collect();
        respellings.sort_unstable_by_key(|r| r.directive);
        let mut stubs: Vec<_> = set
            .iter()
            .filter(|(_, a)| a.after == DirectiveAfter::PairStubbed)
            .filter(|(_, a)| matches!(a.edit, UdirEdit::Pair { rooted: false, .. }))
            .filter_map(|(&d, _)| planned_stub(unit, d, ns_cache))
            .collect();
        stubs.sort_unstable_by_key(|s| s.directive);
        Self { respellings, stubs }
    }

    /// These respellings and stubs, less the stubs of `dropped`.
    fn without_stubs(&self, dropped: &[DeclId]) -> Self {
        let mut out = self.clone();
        out.stubs.retain(|s| !dropped.contains(&s.directive));
        out
    }

    /// The stub edit of `directive`, if it has one.
    fn stub_edit(&self, directive: DeclId) -> Option<StubEdit> {
        self.stubs.iter().find(|s| s.directive == directive).map(|s| s.edit.clone())
    }

    /// The split projection over `segments` with these respellings and stubs, and
    /// the directives whose stub Kiln certified in it. A respelling Kiln refuses
    /// is dropped and the projection is asked again (all of them, when the refusal
    /// names a directive not listed, such as an unlisted copy of the same text);
    /// so is a stub Kiln refuses (all of them, when the refusal names none, or Kiln
    /// cannot project the split with them). `None` when Kiln cannot project the
    /// split at all.
    pub(super) fn projection<'u>(
        &self,
        unit: &'u Unit<'u>,
        segments: &[SplitSegment],
        new_root: Symbol,
    ) -> Option<(NamespaceLookupAt<'u, 'static>, Vec<DeclId>)> {
        let mut listed: Vec<&PlannedRespelling> = self.respellings.iter().collect();
        let mut stubbed: Vec<&PlannedStub> = self.stubs.iter().collect();
        loop {
            let respellings: Vec<_> = listed
                .iter()
                .map(|r| SplitDirectiveRespelling {
                    directive: r.directive,
                    written: &r.written,
                    rooted: r.rooted,
                    target: &r.target,
                })
                .collect();
            let view = if stubbed.is_empty() {
                NamespaceLookupAt::with_respelled_split_segments(
                    unit.ast(),
                    unit.sm(),
                    None,
                    segments,
                    new_root,
                    &[],
                    &respellings,
                )
            } else {
                // Each stub serves the pair whose retained leg is the directive's own
                // nominee: the kept directive, read at its place.
                let pairs: Vec<_> = stubbed
                    .iter()
                    .map(|s| SplitDirectivePair {
                        retained_directive: s.directive,
                        retained: &s.path,
                        guard: None,
                    })
                    .collect();
                let stubs: Vec<_> = stubbed
                    .iter()
                    .zip(1..)
                    .map(|(s, id)| SplitRetainedStub {
                        directive: s.directive,
                        at: s.at,
                        path: &s.path,
                        id,
                    })
                    .collect();
                NamespaceLookupAt::with_respelled_split_directive_pairs_and_stubs(
                    unit.ast(),
                    unit.sm(),
                    segments,
                    new_root,
                    &[],
                    &pairs,
                    &stubs,
                    &respellings,
                )
            };
            match view {
                Ok(view) => return Some((view, stubbed.iter().map(|s| s.directive).collect())),
                Err(NsViewError::InvalidDirectiveRespelling(conflict)) if !listed.is_empty() => {
                    let before = listed.len();
                    listed.retain(|r| r.directive != conflict.decl());
                    if listed.len() == before {
                        listed.clear();
                    }
                }
                Err(NsViewError::InvalidDirectivePairs(conflict)) if !stubbed.is_empty() => {
                    let before = stubbed.len();
                    stubbed.retain(|s| Some(s.directive) != conflict.decl());
                    if stubbed.len() == before {
                        stubbed.clear();
                    }
                }
                Err(_) if !stubbed.is_empty() => stubbed.clear(),
                Err(_) => return None,
            }
        }
    }
}

/// The nomination `nomination` reads after `edit`, a retarget that replaces a
/// leading part of it (its `::` and first names), from the plan's pieces: an
/// optional leading `::`, then names separated by `::`. `None` for another edit.
fn respelled_nomination(
    unit: &Unit<'_>,
    nomination: &WrittenNomination,
    edit: &UdirEdit,
) -> Option<(Vec<Symbol>, bool)> {
    let UdirEdit::Retarget { file, lo, hi, pieces, .. } = edit else { return None };
    let (lo, hi) = (u32::try_from(*lo).ok()?, u32::try_from(*hi).ok()?);
    let whole = nomination.whole;
    let first = nomination.parts.first()?;
    let replaced = nomination.parts.iter().position(|part| part.hi == hi)? + 1;
    let keeps_root = nomination.rooted && lo != whole.lo;
    if *file != whole.file || (lo != whole.lo && lo != first.lo) {
        return None;
    }
    let mut lead = false;
    let mut written = Vec::new();
    let mut after_name = false;
    for (i, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Literal(text) if text.as_slice() == b"::" && (after_name || i == 0) => {
                lead |= i == 0;
                after_name = false;
            }
            Piece::Identifier { text, .. } if !after_name => {
                written.push(unit.ast().symbols().intern(std::str::from_utf8(text).ok()?));
                after_name = true;
            }
            _ => return None,
        }
    }
    if !after_name || (lead && keeps_root) {
        return None;
    }
    written.extend_from_slice(&nomination.names[replaced..]);
    Some((written, lead || keeps_root))
}

/// Rechecks the active pairs and the possible fallback refusals against the
/// same exact opening projection, which reads the plan's retargets of written
/// directives and the old-root stubs of its `pair_stubbed` directives
/// (`planned`). The new-only retarget is also checked at the written site. A
/// `pair_stubbed` directive keeps its pair, with its stub, only when Kiln
/// certifies the stub and the kept directive's old leg is visible in that
/// projection; a stub whose pair fails is dropped and the projection asked again,
/// so no proof reads a stub the plan does not write. Otherwise it is refused
/// (`stub_unproved`).
fn projected_pairs(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    world: &World<'_>,
    (set, planned): (&mut AfterImage, &PlannedSplit),
    withheld: &AfterImage,
    fallen: &HashSet<DeclId>,
    absent_fallen: &mut Vec<(DeclId, Vec<Vec<u8>>)>,
) -> bool {
    let terminals = directive_targets(unit);
    let prove_old = |view: &NamespaceLookupAt<'_, '_>, old_root, directive, path: &[Symbol]| {
        let terminal = *terminals.get(&directive)?;
        prove_old_leg(unit, view, directive, terminal, old_root, path)
    };
    let mut planned = std::borrow::Cow::Borrowed(planned);
    let projected = loop {
        let Some((view, stubbed, old_root)) =
            pair_projection(unit, rule, world, (set, withheld), &planned)
        else {
            break None;
        };
        let failed: Vec<DeclId> = stubbed
            .iter()
            .copied()
            .filter(|d| {
                let Some(Applied { edit: UdirEdit::Pair { path, .. }, .. }) = set.get(d) else {
                    return true;
                };
                !matches!(prove_old(&view, old_root, *d, path), Some(OldLeg::Visible))
            })
            .collect();
        if failed.is_empty() {
            break Some((view, stubbed, old_root));
        }
        planned = std::borrow::Cow::Owned(planned.without_stubs(&failed));
    };

    let stubbed = projected.as_ref().map_or(&[][..], |(_, stubbed, _)| stubbed.as_slice());
    let mut changed = settle_stubs(set, &planned, stubbed);
    // Keep the ordinary pair when Kiln cannot project the full split.
    let Some((view, _, old_root)) = projected else { return changed };
    let ast = unit.ast();

    for (&directive, applied) in withheld {
        if !fallen.contains(&directive) {
            continue;
        }
        let UdirEdit::Pair { path, .. } = &applied.edit else { continue };
        if !matches!(prove_old(&view, old_root, directive, path), Some(OldLeg::Visible)) {
            let nominee = std::iter::once(old_root).chain(path.iter().skip(1).copied());
            absent_fallen.push((
                directive,
                nominee.map(|s| ast.symbols().as_str(s).as_bytes().to_vec()).collect(),
            ));
        }
    }

    for (&directive, applied) in set {
        let UdirEdit::Pair { file, at, semi_lo, path, subjects, rooted: false, .. } = &applied.edit
        else {
            // WP-351 owns the target of a follower found through another
            // directive and checks that directive's after-image.
            continue;
        };
        if applied.after == DirectiveAfter::PairStubbed {
            // Its old leg is visible behind its certified stub (above).
            continue;
        }
        let known = prove_old(&view, old_root, directive, path);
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

/// The exact opening projection the pair proofs read, with the plan's respellings
/// and stubs (`planned`), the directives whose stub Kiln certified in it, and the
/// old root's symbol. `None` for a rule that is not single-component, without
/// retained openings, without an unrooted pair, or when Kiln cannot project it.
fn pair_projection<'u>(
    unit: &'u Unit<'u>,
    rule: &MigrateRule,
    world: &World<'_>,
    (set, withheld): (&AfterImage, &AfterImage),
    planned: &PlannedSplit,
) -> Option<(NamespaceLookupAt<'u, 'static>, Vec<DeclId>, Symbol)> {
    let ([old_root], [new_root]) = (rule.from.as_slice(), rule.to.as_slice()) else {
        return None;
    };
    let (old_root, new_root) =
        (std::str::from_utf8(old_root).ok()?, std::str::from_utf8(new_root).ok()?);
    // An untouched opening layout preserves the original nominee. A plan
    // with a refused opening gets a new projection in its next round.
    if world.retained_openings().is_none()
        || !set
            .values()
            .chain(withheld.values())
            .any(|a| matches!(a.edit, UdirEdit::Pair { rooted: false, .. }))
    {
        return None;
    }
    let ast = unit.ast();
    // Kiln WP-5219 covers semantic reopenings and exact-site answers before a
    // disjoint refusing opening.
    let (view, stubbed) =
        namespace_projection(unit, world, ast.symbols().intern(new_root), planned)?;
    Some((view, stubbed, ast.symbols().intern(old_root)))
}

/// The pairs P0 withholds from `set` (the unpaired directives and the fallen
/// ones), less those already refused. WP-267: a `pair_stubbed` directive kept as
/// written leaves its old nominee undeclared there; withheld from its pair, it is
/// refused in `set` instead.
fn withhold(
    set: &mut AfterImage,
    unpaired: &HashSet<DeclId>,
    fallen: &HashSet<DeclId>,
) -> AfterImage {
    let mut withheld: AfterImage = unpaired
        .iter()
        .chain(fallen)
        .filter_map(|d| {
            if set.get(d)?.after == DirectiveAfter::RefuseVisibility {
                return None;
            }
            Some((*d, set.remove(d)?))
        })
        .collect();
    withheld.retain(|&d, a| {
        if a.after != DirectiveAfter::PairStubbed {
            return true;
        }
        set.insert(d, stub_unproved(a.clone()));
        false
    });
    withheld
}

/// Gives each `pair_stubbed` pair of `set` whose stub Kiln certified (`stubbed`)
/// its stub edit from `planned`, and refuses the others (`stub_unproved`). Whether
/// any was refused.
fn settle_stubs(set: &mut AfterImage, planned: &PlannedSplit, stubbed: &[DeclId]) -> bool {
    let mut changed = false;
    for (directive, applied) in set.iter_mut() {
        if applied.after != DirectiveAfter::PairStubbed {
            continue;
        }
        if stubbed.contains(directive)
            && let Some(edit) = planned.stub_edit(*directive)
            && let UdirEdit::Pair { stub, .. } = &mut applied.edit
        {
            *stub = Some(edit);
            continue;
        }
        *applied = stub_unproved(applied.clone());
        changed = true;
    }
    changed
}

/// `applied`, a `pair_stubbed` directive's pair, refused at its `;` (WP-267).
fn stub_unproved(applied: Applied) -> Applied {
    let UdirEdit::Pair { file, at, semi_lo, subjects, .. } = applied.edit else { return applied };
    let edit = UdirEdit::RefuseVisibility {
        file,
        lo: semi_lo,
        hi: at,
        subjects,
        arm: VisibilityArm::StubUnproved,
    };
    Applied { after: DirectiveAfter::RefuseVisibility, edit }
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
    let (mut set, read, sites) = after_image(unit, rule, basis, file_cache, ns_cache)?;
    let fallback = fallback_set(basis)?;
    let fallen: HashSet<DeclId> = sites
        .iter()
        .filter(|(_, (file, off))| fallback.contains(file, *off))
        .map(|(&d, _)| d)
        .collect();
    let withheld = withhold(&mut set, unpaired, &fallen);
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
        let classifier =
            Classifier::with_after_image(unit, rule, decisions, rooted, pair_paths, fallen.clone());
        let mut out = classifier.rows(world, file_cache, ns_cache).map_err(rows_error)?;
        let before = set.len();
        let mut refused = false;
        for d in &out.demote {
            if let Some(applied) = set.remove(d) {
                if applied.after == DirectiveAfter::PairStubbed {
                    // WP-267: demoted, it would be kept as written: refused instead.
                    set.insert(*d, stub_unproved(applied));
                    refused = true;
                } else {
                    demoted.insert(*d, applied);
                }
            }
        }
        if set.len() == before && !refused {
            if !projected {
                projected = true;
                // First settle the existing pair demotions. The gate reads
                // the active pair set, and the rows then use its decisions.
                let planned = PlannedSplit::of(unit, rule, &set, ns_cache);
                if projected_pairs(
                    unit,
                    rule,
                    world,
                    (&mut set, &planned),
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
                ("m4.rq.udir.pair_stubbed", count(DirectiveAfter::PairStubbed)),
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

    /// Parses `files` (the first is the observer's main file) and runs `check`
    /// on the unit, which must have no errors.
    fn parsed(tag: &str, files: &[(&str, &[u8])], check: impl FnOnce(&Unit<'_>) + Send) {
        let scratch = Scratch::in_test_root_or_temp(tag).unwrap();
        let tree = Tree::new(&scratch, "projection", files).unwrap();
        let observer = tree.observer(files[0].0, "c++20", &["-fclang-compat=19"]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let (_, result) = tree
            .parse(&observer, &opts, |unit| {
                assert_eq!(unit.errors(), 0);
                check(unit);
            })
            .unwrap();
        result.unwrap();
    }

    /// The unit's written using-directives with their written nominations, in
    /// file order, then by offset, then by declaration.
    fn written_directives(unit: &Unit<'_>) -> Vec<(DeclId, WrittenNomination)> {
        let mut out: Vec<_> = directive_targets(unit)
            .into_iter()
            .map(|(d, terminal)| (d, written_nomination(unit, terminal).unwrap()))
            .collect();
        out.sort_by_key(|(d, n)| (n.whole.file.index(), n.whole.lo, *d));
        out
    }

    /// The moved split of the unit's first opening of `legacy`, whole.
    fn first_legacy_moved(unit: &Unit<'_>) -> [SplitSegment; 1] {
        use slip_kiln::kiln::ast::ns_lookup::SplitSide;
        let ast = unit.ast();
        let legacy = ast.symbols().intern("legacy");
        let opening = ast
            .namespace_defs()
            .find(|op| {
                op.parent == ast.tu && ast.decls.get(op.decl).name().as_ident() == Some(legacy)
            })
            .unwrap()
            .decl;
        [SplitSegment { opening, start: None, end: None, side: SplitSide::Moved }]
    }

    fn respelling(directive: DeclId, written: &[Symbol], rooted: bool) -> PlannedRespelling {
        PlannedRespelling { directive, written: written.to_vec(), rooted, target: written.to_vec() }
    }

    /// WP-267 (Kiln WP-5432): the projection reads the plan's respelling of a
    /// written directive whose old nominee the split leaves undeclared there, so
    /// a later lookup through it is answered. A respelling Kiln refuses (here a
    /// relative `acme` that finds `tools::acme` at the directive, or a
    /// declaration that is no directive) is dropped alone, and that directive is
    /// read by its text.
    #[test]
    fn planned_respellings_answer_through_a_retargeted_directive() {
        let source = b"namespace legacy { int moves(); }\n\
                       namespace tools { namespace acme {} using namespace legacy; }\n\
                       namespace legacy { int stays(); }\n\
                       using namespace tools;\nusing namespace legacy;\n";
        parsed("wp267-planned-respellings", &[("main.cpp", source)], |unit| {
            let ast = unit.ast();
            let [acme, legacy] = ["acme", "legacy"].map(|s| ast.symbols().intern(s));
            let directives = written_directives(unit);
            let [(in_tools, _), _, (pair, _)] = directives.as_slice() else {
                panic!("{} directives", directives.len())
            };
            let (in_tools, pair) = (*in_tools, *pair);
            let segments = first_legacy_moved(unit);
            let old_leg = Some(NsRef::Real(ast.first(ast.using_target(pair).unwrap())));
            let view = |respellings| {
                PlannedSplit { respellings, stubs: Vec::new() }
                    .projection(unit, &segments, acme)
                    .unwrap()
                    .0
            };
            let plain = view(vec![]);
            assert!(plain.split_directive_respelling(pair, &[legacy], false).is_err());

            let rooted = view(vec![respelling(in_tools, &[acme], true)]);
            assert!(rooted.split_directive_respelled(in_tools));
            assert_eq!(rooted.split_directive_respelling(pair, &[legacy], false), Ok(old_leg));

            let shadowed = view(vec![respelling(in_tools, &[acme], false)]);
            assert!(!shadowed.split_directive_respelled(in_tools));
            assert!(shadowed.split_directive_respelling(pair, &[legacy], false).is_err());

            let not_a_directive = segments[0].opening;
            let mixed = view(vec![
                respelling(not_a_directive, &[acme], true),
                respelling(in_tools, &[acme], true),
            ]);
            assert!(mixed.split_directive_respelled(in_tools));
            assert_eq!(mixed.split_directive_respelling(pair, &[legacy], false), Ok(old_leg));
        });
    }

    /// WP-267: one directive text included twice declares two directives, which
    /// Kiln respells only alike. A plan that lists one copy is refused for the
    /// other, which is not listed: every respelling is dropped and the
    /// projection reads the text.
    #[test]
    fn an_unlisted_copy_drops_the_planned_respellings() {
        let source = b"namespace legacy { int moves(); }\n\
                       #include \"d.h\"\n#include \"d.h\"\n\
                       namespace legacy { int stays(); }\nusing namespace legacy;\n";
        let header = b"namespace { using namespace legacy; }\n";
        parsed("wp267-unlisted-copy", &[("main.cpp", source), ("d.h", header)], |unit| {
            let ast = unit.ast();
            let [acme, legacy] = ["acme", "legacy"].map(|s| ast.symbols().intern(s));
            let directives = written_directives(unit);
            let [(pair, _), (first, _), (second, _)] = directives.as_slice() else {
                panic!("{} directives", directives.len())
            };
            let (pair, first, second) = (*pair, *first, *second);
            let segments = first_legacy_moved(unit);
            let old_leg = Some(NsRef::Real(ast.first(ast.using_target(pair).unwrap())));
            let view = |respellings| {
                PlannedSplit { respellings, stubs: Vec::new() }
                    .projection(unit, &segments, acme)
                    .unwrap()
                    .0
            };
            let one = view(vec![respelling(first, &[acme], true)]);
            assert!(!one.split_directive_respelled(first));
            assert!(one.split_directive_respelling(pair, &[legacy], false).is_err());

            let both =
                view(vec![respelling(first, &[acme], true), respelling(second, &[acme], true)]);
            assert!(
                both.split_directive_respelled(first) && both.split_directive_respelled(second)
            );
            assert_eq!(both.split_directive_respelling(pair, &[legacy], false), Ok(old_leg));
        });
    }

    /// WP-267: the nomination a retarget leaves, read from the plan's pieces over
    /// the written names it replaces; `None` for an edit that is not a leading
    /// part of the nomination or pieces that are not a nomination.
    #[test]
    fn a_retarget_respells_the_leading_names_it_replaces() {
        let source = b"namespace legacy { namespace inner { int x(); } }\n\
                       #include \"h.h\"\nusing namespace legacy::inner;\n";
        let header = b"using namespace ::legacy;\n";
        parsed("wp267-respelled-nomination", &[("main.cpp", source), ("h.h", header)], |unit| {
            let symbols = unit.ast().symbols();
            let [acme, deep, inner] = ["acme", "deep", "inner"].map(|s| symbols.intern(s));
            let directives = written_directives(unit);
            let [(_, relative), (_, rooted)] = directives.as_slice() else {
                panic!("{} directives", directives.len())
            };
            let colons = || Piece::Literal(b"::".to_vec());
            let name = |text: &[u8]| Piece::Identifier { text: text.to_vec(), key: None };
            let edit = |at: &FileRange, (lo, hi): (u32, u32), pieces: Vec<Piece>| {
                let (lo, hi) = (u64::from(lo), u64::from(hi));
                UdirEdit::Retarget { file: at.file, lo, hi, pieces, pair: None }
            };
            let respell = |n: &WrittenNomination, edit| respelled_nomination(unit, n, &edit);

            // `legacy::inner`: the leading name, with or without a leading `::`.
            let (r, [p0, p1]) = (relative, relative.parts.as_slice()) else { panic!() };
            let lead = (p0.lo, p0.hi);
            assert_eq!(
                respell(r, edit(p0, lead, vec![name(b"acme")])),
                Some((vec![acme, inner], false))
            );
            let ok = respell(r, edit(p0, lead, vec![colons(), name(b"acme")]));
            assert_eq!(ok, Some((vec![acme, inner], true)));
            // The whole nomination.
            let whole = (p0.lo, p1.hi);
            let pieces = vec![name(b"acme"), colons(), name(b"deep")];
            assert_eq!(respell(r, edit(p0, whole, pieces)), Some((vec![acme, deep], false)));
            // Not a leading part, another file, or not a nomination.
            assert_eq!(respell(r, edit(p0, (p0.lo + 1, p0.hi), vec![name(b"acme")])), None);
            assert_eq!(respell(r, edit(p0, (p0.lo, p0.hi + 1), vec![name(b"acme")])), None);
            assert_eq!(respell(r, edit(&rooted.whole, lead, vec![name(b"acme")])), None);
            for pieces in [
                vec![name(b"acme"), name(b"deep")],
                vec![colons()],
                vec![name(b"acme"), colons()],
                vec![name(b"acme"), colons(), colons(), name(b"deep")],
                vec![Piece::Literal(b"acme".to_vec())],
            ] {
                assert_eq!(respell(r, edit(p0, lead, pieces.clone())), None, "{pieces:?}");
            }

            // `::legacy`: replacing the name keeps the `::`; replacing both may
            // write it again or drop it.
            let (g, [p]) = (rooted, rooted.parts.as_slice()) else { panic!() };
            let name_only = (p.lo, p.hi);
            assert_eq!(
                respell(g, edit(p, name_only, vec![name(b"acme")])),
                Some((vec![acme], true))
            );
            assert_eq!(respell(g, edit(p, name_only, vec![colons(), name(b"acme")])), None);
            let all = (g.whole.lo, p.hi);
            assert_eq!(
                respell(g, edit(p, all, vec![colons(), name(b"acme")])),
                Some((vec![acme], true))
            );
            assert_eq!(respell(g, edit(p, all, vec![name(b"acme")])), Some((vec![acme], false)));
        });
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
                    .find_map(|(id, row)| {
                        (row.role == RefRole::UsingDirective
                            && written_nomination(unit, id)
                                .is_some_and(|nomination| nomination.names == [route]))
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
