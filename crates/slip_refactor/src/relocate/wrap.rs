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
use slip_kiln::openings::{
    self, MacroClear, PlacementAssumptions, PlacementReason, PlacementRefusal,
};
use slip_model::Digest;
use slip_model::edits::{InsertClaim, InsertStance, Piece, Reason, Side, TokenRange, tiers};
use slip_model::migrate::{
    BASIS_FILE_EXT_ROOT_MOVERS, BasisLookup, BasisPartLoader, MacroRootCut as BasisMacroRootCut,
    RootMoverSet, RootMovers,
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
            Err(()) => return Err(placement_note(PlacementReason::MultipleInstances.into())),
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
    /// A single leading cut may be proposed for the ladder judge instead
    /// of pre-certified. Never set in the ordinary planner or the census.
    pub propose_leading: bool,
}

/// Certifies and writes the wraps of `root`'s subtree, or refuses it (module doc).
///
/// # Errors
///
/// A broken basis: no kind 41 entry for the root, an empty pin set
/// (`wrap_pins_empty`), a listed block with no decision or no run, an offset past
/// `u32`; or a basis part that fails to load.
pub(super) fn plan_root_wraps<L: BasisPartLoader>(
    unit: &Unit<'_>,
    openings_at: &OpeningsAt,
    root: &WrapRoot<'_>,
    names: (&[u8], &[u8]),
    macro_cut: Option<&BasisMacroRootCut>,
    basis: &mut BasisLookup<'_, L>,
    assumptions: &mut PlacementAssumptions,
) -> Result<WrapPlan, String> {
    let (from_ident, to_ident) = names;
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

    let mut halves = Vec::new();
    let mut runs: Vec<WrapRun> = Vec::new();
    // Every cut Kiln certified for this wrap: one edit (rule C5).
    let mut cuts = Vec::new();
    let first_cut = if let Some(cut) = first_mover {
        let at = offset32(cut)?;
        match leading_cut(unit, root, at, to_ident, &pins, assumptions) {
            Ok((cut, half)) => {
                cuts.push(at);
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
        let lead_pieces = half_pieces(&groups, from_ident);
        let trail_pieces = half_pieces(&groups, to_ident);
        let openings: Vec<_> = chain.iter().map(|def| def.decl).collect();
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
            cuts.extend([offset32(run.lo)?, offset32(run.hi)?]);
            let Certified { lead, trail, extent, directive } = cert;
            let trail = insert_claim(run.hi, TRAIL_ORDER, trail, &trail_pieces, &pins, directive);
            if previous_directive_trail
                && let Some(previous) = runs.last_mut().filter(|r| r.extent.hi == extent.lo)
                && let Some(last_half) = halves.last_mut()
            {
                // Both runs retain the same opening. The seam follows a complete
                // directive line, so no using-directive pair can attach to it.
                // Keep the scope open across the seam in both the text and the
                // split projection, which requires one transition per location.
                previous.hi = run.hi;
                previous.extent.hi = extent.hi;
                *last_half = (root.file, trail);
            } else {
                let lead = insert_claim(run.lo, LEAD_ORDER, lead, &lead_pieces, &pins, directive);
                halves.extend([(root.file, lead), (root.file, trail)]);
                runs.push(WrapRun { lo: run.lo, hi: run.hi, extent, openings: openings.clone() });
            }
            previous_directive_trail = directive;
        }
    }
    if let Err(refusal) = certify_anonymous_wraps(unit, root.decl, to_ident, &runs) {
        return refuse(format!("anonymous_projection:{:?}", refusal.reason));
    }
    // A cut admitted on Kiln's observed-unit claim (A8) holds only together
    // with the database's agreement on every cut of the wrap (rule C5).
    let observed = assumptions.contains(PlacementAssumptions::A8_OBSERVED_UNIT);
    if !unit.certify_cut_group(root.file, &cuts, observed) {
        return refuse("placement:observed_group".to_owned());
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
    let (placement, proposed) = match unit.placement_admissible_with_evidence(root.file, offset) {
        Ok(evidence) => {
            assumptions.insert(evidence.assumptions);
            (evidence.placement, false)
        }
        Err(
            reason @ PlacementRefusal::Kiln(PlacementReason::ConditionalArmChangesScope { .. }),
        ) if root.propose_leading => {
            let candidate = openings::proposed_cut(unit, root.file, offset)
                .ok_or_else(|| placement_note(reason))?;
            (candidate, true)
        }
        Err(reason) => return Err(placement_note(reason)),
    };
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
    let pieces = half_pieces(&groups, to);
    let lo = u64::from(offset);
    let half =
        insert_claim(lo, LEAD_ORDER, TokenRange { lo, hi: u64::from(end) }, &pieces, pins, false);
    let cut = MacroRootCut { at, proposed, openings: chain.iter().map(|def| def.decl).collect() };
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
fn half_pieces(groups: &[Vec<Name>], root_ident: &[u8]) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut lit: Vec<u8> = vec![b'}'; groups.len()];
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
    pieces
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
/// A Kiln reason is Kiln's answer; `arms_unclosed` is Slip's arm policy
/// refusing a position Kiln admitted.
pub(super) fn placement_note(why: PlacementRefusal) -> String {
    let why = match why {
        PlacementRefusal::Kiln(why) => why,
        PlacementRefusal::ArmsUnclosed => return "placement:arms_unclosed".to_owned(),
    };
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

/// Per-written-declaration evidence for ladder repairs and the independent
/// census. Kiln gives both ends of every declaration and its bound tokens.
/// A missing guard prevents a wrap proposal, never a move.
pub(super) fn written_declarations(
    unit: &Unit<'_>,
    keys: &mut slip_digest::query::Keys<'_>,
    ns: &mut super::NsCache<'_>,
    ownership: &slip_model::transform::Ownership,
    path_of: &dyn Fn(FileId) -> Vec<u8>,
) -> Vec<u8> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut rows = std::collections::BTreeSet::new();
    let mut members = BTreeMap::<_, std::collections::BTreeSet<Digest>>::new();
    for d in ast.decls.ids() {
        if is_synthetic_or_invalid(ast, d)
            || !ns.under_from(ast, d)
            || ast.decls.get(d).kind() == DeclKind::Namespace
        {
            continue;
        }
        // A member defined out of line has a block row owned by its class.
        // Keep the member's token guards without giving it a second vote
        // in the independent census, or manufacturing a tag site for it.
        let key = if super::namespace_scope_unit(ast, keys, d) == keys.entity(d) {
            let Ok(key) = keys.unit_id(d) else { continue };
            // Keep lexical opening identities. Redeclarations of the
            // same namespace need not all precede a particular directive.
            let mut outer = ast.decls.lexical_ctx(d);
            while let Some(parent) = outer {
                if ast.decls.get(parent).kind() == DeclKind::Namespace {
                    members.entry(parent).or_default().insert(key);
                }
                outer = ast.decls.lexical_ctx(parent);
            }
            Some(key)
        } else if ast
            .decls
            .lexical_ctx(d)
            .is_some_and(|p| ast.decls.get(p).kind() == DeclKind::Namespace)
        {
            None
        } else {
            continue;
        };
        for e in ast.decl_extents.rows_of(d) {
            let begin = e.full.lo;
            let end = e.full.hi;
            let start = if begin.is_macro() { sm.expansion_span(begin).lo } else { begin };
            let finish = if end.is_macro() { sm.expansion_span(end).hi } else { end };
            let Some((file, lo)) = sm.offset_of(start) else { continue };
            let Some((last, hi)) = sm.offset_of(finish) else { continue };
            if file != last || lo >= hi {
                continue;
            }
            let path = path_of(file);
            if ownership.class(&path) == slip_model::transform::FileClass::ReadOnly {
                continue;
            }
            let anchors = (!begin.is_macro() && !end.is_macro() && ownership.is_owned(&path))
                .then(|| {
                    let (f, after) = sm.offset_of(unit.token_end(start)?)?;
                    let (_, before) = trailing_guard(unit, file, d, hi)?;
                    (f == file && lo < after && after <= hi)
                        .then_some((u64::from(after), before.lo))
                })
                .flatten()
                .unwrap_or_default();
            // A tag can collide in the new namespace even when its name
            // needed no spelling proposal. Retain its exact written token
            // for an eventual diagnostic, without making an edit claim.
            let node = ast.decls.get(d);
            let tag = (matches!(node.kind(), DeclKind::CXXRecord | DeclKind::Enum)
                && !node.loc().is_macro()
                && anchors != (0, 0))
                .then(|| {
                    let (f, a) = sm.offset_of(node.loc())?;
                    let (g, b) = sm.offset_of(unit.token_end(node.loc())?)?;
                    (f == file && g == file && lo <= a && a < b && b <= hi)
                        .then_some((u64::from(a), u64::from(b)))
                })
                .flatten()
                .unwrap_or_default();
            rows.insert((path, u64::from(lo), u64::from(hi), key, anchors, tag));
        }
    }
    let mut e = slip_model::wire::Encoder::new();
    e.count(rows.len());
    for (file, lo, hi, key, (after, before), (a, b)) in rows {
        e.bytes(&file).uv(lo).uv(hi).uv(after).uv(before).bool(key.is_some());
        if let Some(key) = key {
            e.digest(&key).uv(a).uv(b);
        }
    }
    write_directives(&mut e, unit, keys, ns, ownership, path_of);
    nominees::write(&mut e, unit, ns, ownership, path_of, &members);
    e.into_bytes()
}

mod nominees;

fn write_directives(
    e: &mut slip_model::wire::Encoder,
    unit: &Unit<'_>,
    keys: &mut slip_digest::query::Keys<'_>,
    ns: &super::NsCache<'_>,
    ownership: &slip_model::transform::Ownership,
    path_of: &dyn Fn(FileId) -> Vec<u8>,
) {
    let ast = unit.ast();
    let sm = unit.sm();
    // File-written directives outside --from can name a moving
    // namespace. Keep the complete declaration and the independently
    // writable nomination separate from the declaration-mover census.
    let mut directives = std::collections::BTreeSet::new();
    for (d, terminal) in super::requalify::udir::directive_targets(unit) {
        let Some(extent) = ast.decl_extents.get(d) else { continue };
        let Some(semi) = extent.semi() else { continue };
        if extent.full.lo.is_macro() || semi.lo.is_macro() {
            continue;
        }
        let Some((file, lo)) = sm.offset_of(extent.full.lo) else { continue };
        let Some((last, hi)) = sm.offset_of(semi.lo) else { continue };
        let Some(name) = super::requalify::udir::written_nomination(unit, terminal) else {
            continue;
        };
        let name = name.whole;
        if file != last || file != name.file || lo >= name.lo || name.lo >= name.hi || name.hi > hi
        {
            continue;
        }
        let path = path_of(file);
        if !ownership.is_owned(&path) {
            continue;
        }
        // A block directive is compared inside its function and has no
        // independent content key. Its bound namespace identifies the
        // spelling trial only. Opening members supply any later pin.
        let key = match keys.content_key_id(d) {
            Ok(key) => key,
            Err(_) => {
                let Some(target) = ast.using_target(d) else { continue };
                let Ok(key) = keys.key_id(target) else { continue };
                key
            }
        };
        let guard = ast
            .using_target(d)
            .is_some_and(|target| super::requalify::udir::guardable(unit, ns.rule, d, target));
        directives.insert((path, lo, hi, name.lo, name.hi, key, guard));
    }
    e.count(directives.len());
    for (file, lo, hi, a, b, key, guard) in directives {
        e.bytes(&file)
            .uv(u64::from(lo))
            .uv(u64::from(hi) + 1)
            .uv(u64::from(a))
            .uv(u64::from(b))
            .digest(&key)
            .bool(guard);
    }
}

#[cfg(test)]
mod tests {
    use slip_kiln::{ParseOptions, tree::Tree};

    use super::*;
    use crate::case_scratch::Scratch;

    /// A Kiln reason is Kiln's answer; Slip's arm policy refusing a position
    /// Kiln admitted is a cause of its own.
    #[test]
    fn unclosed_arms_are_their_own_cause() {
        assert_eq!(placement_note(PlacementRefusal::ArmsUnclosed), "placement:arms_unclosed");
        assert_eq!(placement_note(PlacementReason::UnknownText.into()), "placement:unknown_text");
    }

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
                    propose_leading: false,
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
