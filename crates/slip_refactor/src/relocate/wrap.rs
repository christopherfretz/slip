//! W1, the plain wrap (`docs/design/notes/194r-plain-wrap.md` §2.4 to §2.6;
//! `spec/migrate.md` §9.2; WP-300).
//!
//! For a `Mixed` root opening the fold left to the map (no refusal; every stayer
//! of its subtree in a run of the basis), [`plan_root_wraps`] certifies every run
//! of the root's subtree for this observer, from Kiln records only, and writes the
//! two synthesized halves of each, or refuses the root once:
//!
//! - **P-open**: the chain from the root to the run's innermost opening is plain
//!   ([`openings::plain_chain`]);
//! - **P-name**: no macro of the unit is named `namespace`, a name a half writes, or
//!   the `--from` and `--to` root components ([`openings::macro_clear`]);
//! - **P-place**: Kiln certifies a paste at both ends of the run, in the run's
//!   innermost opening ([`Unit::placement_admissible`]);
//! - **P-cond**: every conditional directive inside the run has its whole chain
//!   inside it (`PpRecord::conds_in`).
//!
//! P-row (the observer's members of a run are the basis' stayers, H-M) is the
//! world's, which reads the segments the caller records ([`super::requalify`]).
//!
//! Any failure is the one refusal (§2.6): `stay_not_honoured` at the root's
//! anchor, pinning the basis' root movers (kind 41,
//! [`slip_model::migrate::RootMovers`]) and noting the cause. Nothing here reads a
//! byte of the source: offsets come from the basis and Kiln's extents, the
//! halves from the AST's names.

use std::collections::BTreeMap;

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::decl_extents::{DeclEnd, NamespaceDef};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::pp::CondKind;
use slip_kiln::kiln::source::{FileId, Loc, Span};
use slip_kiln::openings::{self, MacroClear, PlacementAssumptions, PlacementReason};
use slip_model::Digest;
use slip_model::edits::{InsertClaim, InsertStance, Piece, Reason, Side, TokenRange, tiers};
use slip_model::forwarders::{BASIS_FILE_EXT_FORWARDERS, FileForwarders, ForwarderHalf};
use slip_model::migrate::MigrateRule;
use slip_model::migrate::{
    BASIS_FILE_EXT_ROOT_MOVERS, BasisLookup, BasisPartLoader, MacroRootCut as BasisMacroRootCut,
    RootMoverSet, RootMovers, StayerRun,
};

use super::blocks::{MacroRootCut, opening_start};
use super::is_synthetic_or_invalid;
use super::requalify::retained::certify_anonymous_wraps;
use super::wrap_directives::{CutPurpose, checked_cuts, directives};

/// Bound on a walk along one conditional's chain of directives.
const MAX_COND_CHAIN: usize = 4096;

/// Insertion order of W1's leading and trailing close/reopen halves.
pub(super) const LEAD_ORDER: (Side, u32) = (Side::Before, 0);
pub(super) const TRAIL_ORDER: (Side, u32) = (Side::After, 0);

/// The namespace openings of a unit by where they start, `(file, offset)` of
/// their `ext.full` ([`opening_start`]): the key the basis' blocks are at.
pub(super) struct OpeningsAt {
    at: BTreeMap<(FileId, u64), Vec<DeclId>>,
}

impl OpeningsAt {
    /// Indexes every namespace opening of `unit` with an extent.
    pub(super) fn new(unit: &Unit<'_>) -> OpeningsAt {
        let ast = unit.ast();
        let sm = unit.sm();
        let mut at: BTreeMap<(FileId, u64), Vec<DeclId>> = BTreeMap::new();
        for d in ast.decls.ids() {
            if ast.decls.get(d).kind() != DeclKind::Namespace || is_synthetic_or_invalid(ast, d) {
                continue;
            }
            let Some(ext) = ast.decl_extents.get(d) else { continue };
            let Some(key) = opening_start(sm, ext.full) else { continue };
            at.entry(key).or_default().push(d);
        }
        OpeningsAt { at }
    }

    /// The innermost opening starting at `(file, offset)`: the last component of a
    /// nested-name definition (`namespace a::b {`, whose members are the block's).
    /// `Ok(None)` when this unit has none there; `Err(())` when it has two of one
    /// depth there (one text read twice).
    fn innermost(&self, unit: &Unit<'_>, file: FileId, offset: u64) -> Result<Option<DeclId>, ()> {
        let Some(cands) = self.at.get(&(file, offset)) else { return Ok(None) };
        let ast = unit.ast();
        let mut inner = cands[0];
        let ancestor = |outer, mut child| {
            for _ in 0..256 {
                if child == outer {
                    return true;
                }
                let Some(def) = ast.namespace_def(child) else { break };
                child = def.parent;
            }
            false
        };
        for &candidate in &cands[1..] {
            if ancestor(inner, candidate) {
                inner = candidate;
            } else if !ancestor(candidate, inner) {
                return Err(());
            }
        }
        Ok(Some(inner))
    }

    fn wrap_chain(
        &self,
        unit: &Unit<'_>,
        root: &WrapRoot<'_>,
        block: u64,
        first_run: u32,
        macro_opened: bool,
    ) -> Result<(DeclId, Vec<NamespaceDef>), String> {
        let inner = match self.innermost(unit, root.file, block) {
            Ok(Some(inner)) => inner,
            Ok(None) => {
                let note = match unit.placement_admissible(root.file, first_run) {
                    Err(why) => placement_note(why),
                    Ok(_) => "placement:opening_mismatch".to_owned(),
                };
                return Err(note);
            }
            Err(()) => return Err(placement_note(PlacementReason::MultipleInstances)),
        };
        let chain = if macro_opened {
            openings::reopen_chain(unit, root.decl, inner)
        } else {
            openings::plain_chain(unit, root.decl, inner)
                .map(|openings| openings.into_iter().map(|opening| opening.def).collect())
        };
        chain.map(|chain| (inner, chain)).map_err(|at| at.why.note())
    }
}

/// What [`plan_root_wraps`] decides for one root opening.
#[derive(Debug)]
pub(super) enum WrapPlan {
    /// Every run certified: the halves to insert (in `FileId` space, `file` 0) and
    /// the runs `[lo, hi)` they wrap, in the root's file.
    Wrap {
        halves: Vec<(FileId, InsertClaim)>,
        runs: Vec<WrapRun>,
        pins: Vec<Digest>,
        first_cut: Option<MacroRootCut>,
    },
    /// The one refusal (§2.6): its cause note and the basis' root movers.
    Refuse { note: String, pins: Vec<Digest> },
}

/// The certified member boundaries and physical opening chain of a W1 run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WrapRun {
    pub(super) lo: u64,
    pub(super) hi: u64,
    pub(super) extent: Span,
    pub(super) openings: Vec<DeclId>,
}

/// The root opening [`plan_root_wraps`] plans, as the caller found it.
pub(super) struct WrapRoot<'p> {
    /// The root opening (its path is `--from`).
    pub decl: DeclId,
    /// The file its `ext.full` starts in, and that file's basis path.
    pub file: FileId,
    pub path: &'p [u8],
    /// Its `open_offset` (the basis' block key).
    pub open_offset: u64,
}

/// Certifies and writes the wraps of `root`'s subtree, or refuses it (module doc).
///
/// # Errors
///
/// A broken basis: no kind 41 entry for the root, an empty pin set
/// (`wrap_pins_empty`), a listed block with no decision or no run, an offset past
/// `u32`; or a basis part that fails to load.
#[allow(clippy::too_many_lines, reason = "certifies all cuts before publishing any half")]
pub(super) fn plan_root_wraps<L: BasisPartLoader>(
    unit: &Unit<'_>,
    openings_at: &OpeningsAt,
    root: &WrapRoot<'_>,
    rule: &MigrateRule,
    macro_cut: Option<&BasisMacroRootCut>,
    basis: &mut BasisLookup<'_, L>,
    assumptions: &mut PlacementAssumptions,
) -> Result<WrapPlan, String> {
    let from_ident = rule.from.last().ok_or("wrap source is empty")?.as_slice();
    let to_ident = rule.to.last().ok_or("wrap destination is empty")?.as_slice();
    let site = || format!("{}+{}", String::from_utf8_lossy(root.path), root.open_offset);
    let first_mover = macro_cut.map(|cut| cut.first_mover);
    let wrapped_root;
    let set = if let Some(cut) = macro_cut {
        &cut.root
    } else {
        wrapped_root = read_root_movers(root, basis)?;
        &wrapped_root
    };
    if set.movers.is_empty() {
        return Err(format!(
            "wrap_pins_empty: the root movers of {} are empty; the one wrap refusal must pin \
             something (design 194r §2.6, never `pin none`)",
            site()
        ));
    }
    let pins = set.movers.clone();
    let refuse = |note: String| Ok(WrapPlan::Refuse { note, pins: pins.clone() });

    let forwarders = basis
        .file_extension(root.path, BASIS_FILE_EXT_FORWARDERS)?
        .map(|bytes| FileForwarders::from_bytes(&bytes).map_err(|error| error.to_string()))
        .transpose()?
        .unwrap_or_default();
    let mut halves = Vec::new();
    let mut runs: Vec<WrapRun> = Vec::new();
    let first_cut = if let Some(cut) = first_mover {
        match leading_cut(unit, root, offset32(cut)?, to_ident, &pins, assumptions) {
            Ok((cut, half)) => {
                halves.push((root.file, half));
                Some(cut)
            }
            Err(note) => return refuse(note),
        }
    } else {
        None
    };
    for &b in &set.blocks {
        let decision = basis.block_decision(root.path, b)?.ok_or_else(|| {
            format!("plan_wraps: root movers of {} list block {b}, which has no decision", site())
        })?;
        if decision.runs.is_empty() {
            return Err(format!(
                "plan_wraps: root movers of {} list block {b}, which has no run",
                site()
            ));
        }
        let first_lo = offset32(decision.runs[0].lo)?;
        let (inner, chain) =
            match openings_at.wrap_chain(unit, root, b, first_lo, first_cut.is_some()) {
                Ok(opening) => opening,
                Err(note) => return refuse(note),
            };
        let groups = brace_groups(unit, &chain, root.decl);
        if let Err(note) = check_macro_names(unit, &groups, &[from_ident, to_ident]) {
            return refuse(note);
        }
        let claims = WrapClaims::new(&groups, (from_ident, to_ident), &pins, &forwarders, rule);
        let openings: Vec<_> = chain.iter().map(|p| p.decl).collect();
        let mut previous_directive_trail = false;
        for run in &decision.runs {
            if let Some(cut) = first_mover {
                if run.hi <= cut {
                    continue;
                }
                if run.lo <= cut {
                    return refuse("placement:stayer_crosses_first_cut".to_owned());
                }
            }
            let cert = match certify_run(unit, root.file, inner, run.lo, run.hi, assumptions)? {
                Ok(c) => c,
                Err(note) => return refuse(note),
            };
            let extent = cert.extent;
            let directive = cert.directive;
            let (lead, trail, lead_has_forwarder) = claims.at_run(b, run, &cert)?;
            if previous_directive_trail
                && let Some(previous) = runs.last_mut().filter(|r| r.extent.hi == extent.lo)
                && let Some(last_half) = halves.last_mut()
            {
                // Both runs retain the same opening. The seam follows a complete
                // directive line, so no using-directive pair can attach to it.
                // Keep the scope open across the seam in both the text and the
                // split projection, which requires one transition per location.
                if lead_has_forwarder
                    || super::forwarders::at_half(&forwarders, b, previous.hi, ForwarderHalf::Trail)
                        .next()
                        .is_some()
                {
                    return refuse(format!("forwarder_cut_seam:{b}:{}", run.lo));
                }
                previous.hi = run.hi;
                previous.extent.hi = extent.hi;
                *last_half = (root.file, trail);
            } else {
                halves.extend([(root.file, lead), (root.file, trail)]);
                runs.push(WrapRun { lo: run.lo, hi: run.hi, extent, openings: openings.clone() });
            }
            previous_directive_trail = directive;
        }
    }
    if let Err(refusal) = certify_anonymous_wraps(unit, root.decl, to_ident, &runs) {
        return refuse(format!("anonymous_projection:{:?}", refusal.reason));
    }
    Ok(WrapPlan::Wrap { halves, runs, pins, first_cut })
}

/// Loads the shared pins and stayer runs for an ordinary file-written root.
fn read_root_movers<L: BasisPartLoader>(
    root: &WrapRoot<'_>,
    basis: &mut BasisLookup<'_, L>,
) -> Result<RootMoverSet, String> {
    let site = || format!("{}+{}", String::from_utf8_lossy(root.path), root.open_offset);
    let bytes = basis.file_extension(root.path, BASIS_FILE_EXT_ROOT_MOVERS)?.ok_or_else(|| {
        format!(
            "plan_wraps: the mixed root at {} has no root movers row (kind 41) in the basis",
            site()
        )
    })?;
    let rows = RootMovers::from_bytes(&bytes)
        .map_err(|e| format!("plan_wraps: root movers row (kind 41) of {}: {e}", site()))?;
    rows.roots.into_iter().find(|row| row.open_offset == root.open_offset).ok_or_else(|| {
        format!("plan_wraps: the mixed root at {} has no entry in its root movers row", site())
    })
}

/// The first Rule M transition, before the first mover's written token.
fn leading_cut(
    unit: &Unit<'_>,
    root: &WrapRoot<'_>,
    offset: u32,
    to: &[u8],
    pins: &[Digest],
    assumptions: &mut PlacementAssumptions,
) -> Result<(MacroRootCut, InsertClaim), String> {
    let evidence =
        unit.placement_admissible_with_evidence(root.file, offset).map_err(placement_note)?;
    let placement = evidence.placement;
    assumptions.insert(evidence.assumptions);
    let ast = unit.ast();
    let sm = unit.sm();
    // The extent belongs to the live entry Kiln certified. Its file position
    // can match the buffer offset while its location carries a different include stack.
    let bound = || "placement:bound_token".to_owned();
    let at = placement
        .next
        .and_then(|decl| ast.decl_extents.get(decl))
        .map(|extent| extent.full.lo)
        .filter(|&at| sm.offset_of(at) == Some((root.file, offset)))
        .ok_or_else(bound)?;
    let end = unit
        .token_end(at)
        .and_then(|end| sm.offset_of(end))
        .filter(|&(file, hi)| file == root.file && hi > offset)
        .map(|(_, end)| end)
        .ok_or_else(bound)?;
    let chain =
        openings::reopen_chain(unit, root.decl, placement.opening).map_err(|at| at.why.note())?;
    let groups = brace_groups(unit, &chain, root.decl);
    check_macro_names(unit, &groups, &[to])?;
    let pieces = half_pieces(&groups, to, Vec::new());
    let lo = u64::from(offset);
    let half =
        insert_claim(lo, LEAD_ORDER, TokenRange { lo, hi: u64::from(end) }, &pieces, pins, false);
    let cut = MacroRootCut { at, openings: chain.iter().map(|def| def.decl).collect() };
    Ok((cut, half))
}

/// Every identifier the inserted C++ spells must survive preprocessing (P-name).
fn check_macro_names(
    unit: &Unit<'_>,
    groups: &[Vec<Name>],
    root_names: &[&[u8]],
) -> Result<(), String> {
    let other = groups.iter().flatten().filter_map(|component| match component {
        Name::Root => None,
        Name::Other(name) => Some(name.as_slice()),
    });
    let written = std::iter::once(b"namespace".as_slice()).chain(root_names.iter().copied());
    for name in written.chain(other) {
        if !matches!(
            openings::macro_clear(unit.pp_record(), unit.ast().symbols(), name),
            MacroClear::Clear
        ) {
            return Err(format!("macro_name:{}", String::from_utf8_lossy(name)));
        }
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct ForwarderTails {
    pub claims: Vec<InsertClaim>,
    pub refused: Vec<(u64, u64, String)>,
    pub assumptions: PlacementAssumptions,
}

/// A closing cut after all members of a written namespace opening. Close the
/// current physical chain, emit the counterpart opening, then reopen the
/// current chain so the written closing braces and later siblings keep their
/// original scope.
pub(super) fn plan_forwarder_tails(
    unit: &Unit<'_>,
    openings: &OpeningsAt,
    root: &WrapRoot<'_>,
    root_end: u64,
    renamed: bool,
    planned: &FileForwarders,
    rule: &MigrateRule,
) -> Result<ForwarderTails, String> {
    let names = (
        rule.from.last().ok_or("forwarder source is empty")?.as_slice(),
        rule.to.last().ok_or("forwarder destination is empty")?.as_slice(),
    );
    let mut tails = ForwarderTails::default();
    let entries = planned.entries.iter().filter(|entry| {
        entry.half.at_end() && root.open_offset <= entry.opening && entry.at < root_end
    });
    for ((opening, at), group) in &group_tails(entries) {
        let cut = offset32(*at)?;
        let certificate = (|| {
            let inner = openings
                .innermost(unit, root.file, *opening)
                .map_err(|()| placement_note(PlacementReason::MultipleInstances))?
                .ok_or_else(|| "placement:opening_mismatch".to_owned())?;
            let chain: Vec<_> = openings::plain_chain(unit, root.decl, inner)
                .map(|openings| openings.into_iter().map(|opening| opening.def).collect())
                .map_err(|failure| failure.why.note())?;
            let groups = brace_groups(unit, &chain, root.decl);
            check_macro_names(unit, &groups, &[names.0, names.1])?;
            let evidence =
                unit.placement_admissible_with_evidence(root.file, cut).map_err(placement_note)?;
            if evidence.placement.opening != inner {
                return Err("placement:opening_mismatch".to_owned());
            }
            let sm = unit.sm();
            let hi = unit
                .ast()
                .namespace_def(inner)
                .and_then(|def| def.rbrace)
                .filter(|brace| !brace.is_macro() && sm.offset_of(*brace) == Some((root.file, cut)))
                .and_then(|brace| unit.token_end(brace))
                .and_then(|end| sm.offset_of(end))
                .filter(|&(file, hi)| file == root.file && cut < hi)
                .map(|(_, hi)| u64::from(hi))
                .ok_or_else(|| "placement:bound_token".to_owned())?;
            Ok((groups, hi, evidence.assumptions))
        })();
        let (groups, hi, assumptions) = match certificate {
            Ok(parts) => parts,
            Err(reason) => {
                tails.refused.push((*opening, *at, reason));
                continue;
            }
        };
        let (middle, units) = super::forwarders::render(group.iter().copied(), rule)?;
        let pieces = half_pieces(&groups, if renamed { names.1 } else { names.0 }, middle);
        let guard = TokenRange { lo: *at, hi };
        let subjects: Vec<_> = units.into_iter().collect();
        tails.claims.push(insert_claim(*at, LEAD_ORDER, guard, &pieces, &subjects, false));
        tails.assumptions.insert(assumptions);
    }
    Ok(tails)
}

fn group_tails<'a>(
    entries: impl Iterator<Item = &'a slip_model::forwarders::Forwarder>,
) -> BTreeMap<(u64, u64), Vec<&'a slip_model::forwarders::Forwarder>> {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for entry in entries {
        groups.entry((entry.opening, entry.at)).or_default().push(entry);
    }
    groups
}

/// The bound tokens of a certified run.
struct Certified {
    lead: TokenRange,
    trail: TokenRange,
    extent: Span,
    directive: bool,
}

/// P-place and P-cond for one run `[lo, hi)` of `inner` in `file`; `Ok(Err(note))`
/// on the first failure.
fn certify_run(
    unit: &Unit<'_>,
    file: FileId,
    inner: DeclId,
    lo: u64,
    hi: u64,
    assumptions: &mut PlacementAssumptions,
) -> Result<Result<Certified, String>, String> {
    Ok(match certify_member_run(unit, file, inner, lo, hi, assumptions)? {
        Ok(cert) => Ok(cert),
        Err(note) => certify_directive_run(unit, file, inner, lo, hi, assumptions).ok_or(note),
    })
}

fn certify_member_run(
    unit: &Unit<'_>,
    file: FileId,
    inner: DeclId,
    lo: u64,
    hi: u64,
    assumptions: &mut PlacementAssumptions,
) -> Result<Result<Certified, String>, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    // P-place, at both ends, in the run's innermost opening.
    let mut ends = Vec::with_capacity(2);
    for at in [lo, hi] {
        match unit.placement_admissible_with_evidence(file, offset32(at)?) {
            Ok(evidence) if evidence.placement.opening == inner => {
                assumptions.insert(evidence.assumptions);
                ends.push(evidence.placement);
            }
            Ok(_) => return Ok(Err("placement:opening_mismatch".to_owned())),
            Err(why) => return Ok(Err(placement_note(why))),
        }
    }
    let bound = || Ok(Err("placement:bound_token".to_owned()));
    // The adjacent declaration supplied by the paste query binds each half.
    // At a macro edge, the guard is a token of the written invocation.
    let (lo32, hi32) = (offset32(lo)?, offset32(hi)?);
    let Some(opening) = ends[0].next else { return bound() };
    let Some(closing) = ends[1].prev else { return bound() };
    let Some(start) = ast
        .decl_extents
        .rows_of(opening)
        .map(|extent| {
            let at = extent.full.lo;
            if at.is_macro() { sm.expansion_span(at).lo } else { at }
        })
        .find(|&at| sm.offset_of(at) == Some((file, lo32)))
    else {
        return bound();
    };
    let lead_hi = unit.token_end(start).and_then(|at| sm.offset_of(at));
    let Some((_, lead_hi)) = lead_hi.filter(|&(f, offset)| f == file && lo32 < offset) else {
        return bound();
    };
    let Some((end, trail)) = trailing_guard(unit, file, closing, hi32) else { return bound() };
    let extent = Span::new(start, end);
    if !conds_balanced(unit, extent) {
        return Ok(Err("cond_imbalance".to_owned()));
    }
    Ok(Ok(Certified {
        lead: TokenRange { lo, hi: u64::from(lead_hi) },
        trail,
        extent,
        directive: false,
    }))
}

fn certify_directive_run(
    unit: &Unit<'_>,
    file: FileId,
    inner: DeclId,
    lo: u64,
    hi: u64,
    assumptions: &mut PlacementAssumptions,
) -> Option<Certified> {
    let pp = unit.pp_record()?;
    let sm = unit.sm();
    let offset = |at| {
        let (f, offset) = sm.offset_of(at)?;
        (f == file).then_some(u64::from(offset))
    };
    let guard = |at| Some(TokenRange { lo: offset(at)?, hi: offset(unit.token_end(at)?)? });
    for wrap in directives(pp) {
        let Some(raw_lo) = offset(wrap.directive.lo) else { continue };
        if raw_lo < lo || raw_lo - lo > 1 {
            continue;
        }
        let Some((extent, evidence)) =
            checked_cuts(unit, file, inner, wrap.directive, CutPurpose::Edit)
        else {
            continue;
        };
        if offset(extent.lo) != Some(lo) || offset(extent.hi) != Some(hi) {
            continue;
        }
        if !conds_balanced(unit, extent) {
            continue;
        }
        let lead = guard(wrap.directive.lo)?;
        let last = unit.tokens().token_before(wrap.directive.hi)?;
        let trail = TokenRange { lo: offset(last.lo)?, hi: offset(last.hi)? };
        if wrap.last_hash <= last.lo && trail.hi <= hi {
            assumptions.insert(evidence);
            return Some(Certified { lead, trail, extent, directive: true });
        }
    }
    None
}

fn trailing_guard(
    unit: &Unit<'_>,
    file: FileId,
    decl: DeclId,
    hi: u32,
) -> Option<(Loc, TokenRange)> {
    let sm = unit.sm();
    for extent in unit.ast().decl_extents.rows_of(decl) {
        let raw_end = extent.full.hi;
        let invocation = raw_end.is_macro().then(|| sm.expansion_span(raw_end));
        let end = invocation.map_or(raw_end, |span| span.hi);
        if sm.offset_of(end) != Some((file, hi)) || hi == 0 {
            continue;
        }
        let last = Loc::from_raw(end.to_raw() - 1);
        let guard = if let Some(span) = invocation {
            if unit.token_end(span.lo) == Some(end) {
                span.lo
            } else if unit.token_end(last) == Some(end) {
                last
            } else {
                continue;
            }
        } else if extent.end == DeclEnd::Semi
            || (extent.end == DeclEnd::Brace && unit.token_end(last) == Some(end))
        {
            last
        } else {
            continue;
        };
        let (guard_file, lo) = sm.offset_of(guard)?;
        if guard_file == file && lo < hi {
            return Some((end, TokenRange { lo: u64::from(lo), hi: u64::from(hi) }));
        }
    }
    None
}

/// Whether every conditional directive whose `#` lies in `span` belongs to a
/// conditional whose opener and every later directive through its `#endif` lie in
/// `span` (P-cond, Kiln's record only). No record is a failure.
fn conds_balanced(unit: &Unit<'_>, span: Span) -> bool {
    let Some(pp) = unit.pp_record() else { return false };
    let inside = |l: Loc| span.lo <= l && l < span.hi;
    for c in pp.conds_in(span) {
        let Some(opener) = pp.cond(c).opener() else { return false };
        if pp.cond(opener).is_unterminated() {
            return false;
        }
        let mut cur = opener;
        let mut closed = false;
        for _ in 0..MAX_COND_CHAIN {
            let x = pp.cond(cur);
            if !inside(x.hash) {
                return false;
            }
            if x.kind() == CondKind::Endif {
                closed = true;
                break;
            }
            match x.next() {
                Some(n) => cur = n,
                None => return false,
            }
        }
        if !closed {
            return false;
        }
    }
    true
}

/// One component name a half writes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Name {
    /// The root component: `--from`'s or `--to`'s last component.
    Root,
    /// Any other component: its AST identifier.
    Other(Vec<u8>),
}

/// The brace openings of `chain` (root first), outermost first: the components
/// each brace opens, in order. A nested-name definition (`namespace a::b {`) is
/// one brace for all its components, those before the root included
/// (`namespace outer::legacy {` with `--from outer::legacy`).
fn brace_groups(unit: &Unit<'_>, chain: &[NamespaceDef], root: DeclId) -> Vec<Vec<Name>> {
    let ast = unit.ast();
    let mut groups: Vec<Vec<Name>> = Vec::new();
    let mut last_brace = None;
    for def in chain {
        let brace = def.lbrace;
        if last_brace == Some(brace) {
            continue;
        }
        last_brace = Some(brace);
        if def.name.is_none() {
            groups.push(Vec::new());
            continue;
        }
        let group = ast
            .decl_extents
            .namespace_openings(def.decl)
            .map(|c| {
                if c == root {
                    Name::Root
                } else {
                    let mut s = String::new();
                    ast.write_decl_name(c, false, &mut s);
                    Name::Other(s.into_bytes())
                }
            })
            .collect();
        groups.push(group);
    }
    groups
}

/// One half's pieces (§2.4): `}` per brace opening, then ` namespace <names> {` per
/// brace opening, outermost first, the root component spelled `root_ident`.
fn half_pieces(groups: &[Vec<Name>], root_ident: &[u8], middle: Vec<Piece>) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut lit: Vec<u8> = vec![b'}'; groups.len()];
    if !middle.is_empty() {
        pieces.push(Piece::Literal(std::mem::take(&mut lit)));
        pieces.extend(middle);
    }
    for g in groups {
        if g.is_empty() {
            lit.extend_from_slice(b" namespace {");
            continue;
        }
        lit.extend_from_slice(b" namespace ");
        for (i, c) in g.iter().enumerate() {
            if i > 0 {
                lit.extend_from_slice(b"::");
            }
            pieces.push(Piece::Literal(std::mem::take(&mut lit)));
            let text = match c {
                Name::Root => root_ident.to_vec(),
                Name::Other(n) => n.clone(),
            };
            pieces.push(Piece::Identifier { text, key: None });
        }
        lit.extend_from_slice(b" {");
    }
    pieces.push(Piece::Literal(lit));
    // A forwarder's opening and closing text can touch the wrap's text and
    // neighboring declarations. The claim format requires a single literal
    // for each contiguous run of generated bytes.
    let mut joined = Vec::with_capacity(pieces.len());
    for piece in pieces {
        match (joined.last_mut(), piece) {
            (Some(Piece::Literal(left)), Piece::Literal(right)) => left.extend(right),
            (_, piece) => joined.push(piece),
        }
    }
    joined
}

struct WrapClaims<'a> {
    groups: &'a [Vec<Name>],
    names: [&'a [u8]; 2],
    base: [Vec<Piece>; 2],
    pins: &'a [Digest],
    planned: &'a FileForwarders,
    rule: &'a MigrateRule,
}

impl<'a> WrapClaims<'a> {
    fn new(
        groups: &'a [Vec<Name>],
        names: (&'a [u8], &'a [u8]),
        pins: &'a [Digest],
        planned: &'a FileForwarders,
        rule: &'a MigrateRule,
    ) -> Self {
        let names = [names.0, names.1];
        let base = names.map(|name| half_pieces(groups, name, Vec::new()));
        Self { groups, names, base, pins, planned, rule }
    }

    fn at_run(
        &self,
        opening: u64,
        run: &StayerRun,
        cert: &Certified,
    ) -> Result<(InsertClaim, InsertClaim, bool), String> {
        let claim = |index: usize, half, at, order, token| -> Result<_, String> {
            let (middle, mut units) = super::forwarders::render(
                super::forwarders::at_half(self.planned, opening, at, half),
                self.rule,
            )?;
            if middle.is_empty() {
                return Ok((
                    insert_claim(at, order, token, &self.base[index], self.pins, cert.directive),
                    false,
                ));
            }
            units.extend(self.pins);
            let pieces = half_pieces(self.groups, self.names[index], middle);
            let subjects: Vec<_> = units.into_iter().collect();
            Ok((insert_claim(at, order, token, &pieces, &subjects, cert.directive), true))
        };
        let (lead, forwarded) = claim(0, ForwarderHalf::Lead, run.lo, LEAD_ORDER, cert.lead)?;
        let (trail, _) = claim(1, ForwarderHalf::Trail, run.hi, TRAIL_ORDER, cert.trail)?;
        Ok((lead, trail, forwarded))
    }
}

/// An `insert` claim of one half (`file` 0: the builder remaps it).
fn insert_claim(
    at: u64,
    (side, rank): (Side, u32),
    token: TokenRange,
    pieces: &[Piece],
    subjects: &[Digest],
    directive: bool,
) -> InsertClaim {
    let mut pieces = pieces.to_vec();
    if directive {
        // Keep the preprocessing directive on its own logical line.
        if let Some(Piece::Literal(first)) = pieces.first_mut() {
            first.insert(0, b'\n');
        }
        if let Some(Piece::Literal(last)) = pieces.last_mut() {
            last.push(b'\n');
        }
    }
    InsertClaim {
        file: 0,
        at,
        side,
        rank,
        stance: InsertStance::Insert,
        token: Some(token),
        pieces,
        subjects: subjects.to_vec(),
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: Vec::new(),
    }
}

/// A basis offset as Kiln's `u32`.
fn offset32(at: u64) -> Result<u32, String> {
    u32::try_from(at).map_err(|_| format!("plan_wraps: basis offset {at} is past u32"))
}

/// The cause note of a P-place failure (design 194r §2.6): `placement:<reason>`.
pub(super) fn placement_note(why: PlacementReason) -> String {
    let name = match why {
        PlacementReason::NotInUnit => "not_in_unit",
        PlacementReason::NotEditable => "not_editable",
        PlacementReason::MultipleInstances => "multiple_instances",
        PlacementReason::OutsideIncludeGuard => "outside_include_guard",
        PlacementReason::SkippedGroup => "skipped_group",
        PlacementReason::InsideMacroInvocation => "inside_macro_invocation",
        PlacementReason::InsideDirective => "inside_directive",
        PlacementReason::InsideComment => "inside_comment",
        PlacementReason::NotMemberBoundary => "not_member_boundary",
        PlacementReason::InsideLinkageOrExport => "inside_linkage_or_export",
        PlacementReason::OpeningSpansFiles => "opening_spans_files",
        PlacementReason::UnknownText => "unknown_text",
        PlacementReason::ConditionalArmChangesScope { .. } => "conditional_arm_changes_scope",
        PlacementReason::OuterNotEnclosing => "outer_not_enclosing",
        PlacementReason::ConditionalEntry { .. } => "conditional_entry",
        PlacementReason::SystemIncludesUserText => "system_includes_user_text",
        PlacementReason::NoRecord => "no_record",
    };
    format!("placement:{name}")
}

#[cfg(test)]
mod tests {
    use slip_kiln::{ParseOptions, tree::Tree};

    use super::*;
    use crate::case_scratch::Scratch;

    #[test]
    fn wp426_rule_m_leading_cut_keeps_the_live_header_location() {
        const HEADER: &[u8] = b"#pragma once
#define OPEN namespace legacy { namespace detail {
#define CLOSE } }
OPEN
int move_me() { return 1; }
CLOSE
";
        let scratch = Scratch::in_test_root_or_temp("wp426-leading-header-cut").unwrap();
        let tree =
            Tree::new(&scratch, "case", &[("a.cpp", b"#include \"body.h\"\n"), ("body.h", HEADER)])
                .unwrap();
        let observer = tree.observer("a.cpp", "c++20", &[]);
        let mut options = ParseOptions::default();
        options.pp_record = true;
        options.written = true;
        let (_, result) = tree
            .parse(&observer, &options, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let sm = unit.sm();
                let mut openings = ast.namespace_defs();
                let opening = openings.next().unwrap();
                let detail = openings.next().unwrap();
                let (file, open_offset) =
                    sm.offset_of(sm.expansion_loc(opening.namespace_kw)).unwrap();
                assert_ne!(unit.main_file(), Some(file));
                let member = ast.decls.members(detail.decl).next().unwrap();
                let at = ast.decl_extents.get(member).unwrap().full.lo;
                let (member_file, offset) = sm.offset_of(at).unwrap();
                assert_eq!(member_file, file);
                assert_ne!(at, sm.loc(file, offset));
                let placement = unit.placement_admissible(file, offset).unwrap();
                assert_eq!(placement.next, Some(member));

                let root = WrapRoot {
                    decl: opening.decl,
                    file,
                    path: b"body.h",
                    open_offset: u64::from(open_offset),
                };
                let (cut, claim) = leading_cut(
                    unit,
                    &root,
                    offset,
                    b"acme",
                    &[],
                    &mut PlacementAssumptions::default(),
                )
                .unwrap();
                assert_eq!(cut.at, at);
                assert_eq!(cut.openings, [opening.decl, placement.opening]);
                assert_eq!(
                    claim.token,
                    Some(TokenRange { lo: u64::from(offset), hi: u64::from(offset) + 3 })
                );
            })
            .unwrap();
        result.expect("Kiln parsed the macro-opened header");
    }
}
