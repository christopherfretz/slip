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
//!   innermost opening ([`Unit::placement_admissible`]). An observer skips
//!   the run if both ends and the span between them are in one inactive branch;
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
use slip_kiln::kiln::ast::decl_extents::DeclEnd;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::pp::{CondKind, CondOutcome, IncOutcome};
use slip_kiln::kiln::source::{FileId, Loc, Span};
use slip_kiln::openings::{self, MacroClear, Placement, PlacementReason, PlainOpening};
use slip_model::Digest;
use slip_model::edits::{InsertClaim, InsertStance, Piece, Reason, Side, TokenRange, tiers};
use slip_model::migrate::{
    BASIS_FILE_EXT_ROOT_MOVERS, BasisLookup, BasisPartLoader, RootMovers, StayerRun, StayerRunEdge,
};

use super::blocks::opening_start;
use super::is_synthetic_or_invalid;
use super::requalify::retained::certify_anonymous_wraps;
use super::wrap_directives::{checked_cuts, directives};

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
        let depth = |d: DeclId| unit.ast().namespace_def(d).map_or(0, |def| def.component_index);
        let deepest = cands.iter().map(|&d| depth(d)).max().unwrap_or(0);
        let mut it = cands.iter().copied().filter(|&d| depth(d) == deepest);
        let first = it.next();
        if it.next().is_some() {
            return Err(());
        }
        Ok(first)
    }
}

/// What [`plan_root_wraps`] decides for one root opening.
#[derive(Debug)]
pub(super) enum WrapPlan {
    /// Every run certified: the halves to insert (in `FileId` space, `file` 0) and
    /// the runs `[lo, hi)` they wrap, in the root's file.
    Wrap { halves: Vec<(FileId, InsertClaim)>, runs: Vec<WrapRun>, pins: Vec<Digest> },
    /// The one refusal (§2.6): its cause note and the basis' root movers.
    Refuse { note: String, pins: Vec<Digest> },
}

/// The certified member boundaries and physical opening chain of a W1 run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WrapRun {
    pub(super) lo: u64,
    pub(super) hi: u64,
    pub(super) extent: Span,
    pub(super) orders: [(Side, u32); 2],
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
pub(super) fn plan_root_wraps<L: BasisPartLoader>(
    unit: &Unit<'_>,
    openings_at: &OpeningsAt,
    root: &WrapRoot<'_>,
    names: (&[u8], &[u8]),
    basis: &mut BasisLookup<'_, L>,
) -> Result<WrapPlan, String> {
    let (from_ident, to_ident) = names;
    let site = || format!("{}+{}", String::from_utf8_lossy(root.path), root.open_offset);
    let bytes = basis.file_extension(root.path, BASIS_FILE_EXT_ROOT_MOVERS)?.ok_or_else(|| {
        format!(
            "plan_wraps: the mixed root at {} has no root movers row (kind 41) in the basis",
            site()
        )
    })?;
    let rows = RootMovers::from_bytes(&bytes)
        .map_err(|e| format!("plan_wraps: root movers row (kind 41) of {}: {e}", site()))?;
    let set = rows.root(root.open_offset).ok_or_else(|| {
        format!("plan_wraps: the mixed root at {} has no entry in its root movers row", site())
    })?;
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
        let inner = match openings_at.innermost(unit, root.file, b) {
            Ok(Some(d)) => d,
            // This observer reads the file and has no opening there: P-place says why.
            Ok(None) => {
                return refuse(match unit.placement_admissible(root.file, first_lo) {
                    Err(why) => placement_note(why),
                    Ok(_) => "placement:opening_mismatch".to_owned(),
                });
            }
            Err(()) => return refuse(placement_note(PlacementReason::MultipleInstances)),
        };
        // P-open.
        let chain = match openings::plain_chain(unit, root.decl, inner) {
            Ok(c) => c,
            Err(at) => return refuse(at.why.note()),
        };
        let groups = brace_groups(unit, &chain, root.decl);
        if let Some(name) = reopen_macro(unit, &groups, names) {
            return refuse(format!("macro_name:{}", String::from_utf8_lossy(name)));
        }
        let lead_pieces = half_pieces(&groups, from_ident);
        let trail_pieces = half_pieces(&groups, to_ident);
        let openings: Vec<_> = chain.iter().map(|p| p.def.decl).collect();
        let inner_opening = chain.last().expect("plain chain includes its innermost opening");
        let mut previous_directive_trail = false;
        for run in &decision.runs {
            let cert = match certify_run(unit, root.decl, inner_opening, run)? {
                Ok(Some(cert)) => cert,
                Ok(None) => continue,
                Err(note) if run.edges == [StayerRunEdge::Row; 2] => {
                    match certify_directive_run(unit, root.file, inner, run.lo, run.hi) {
                        Some(cert) => cert,
                        None => return refuse(note),
                    }
                }
                Err(note) => return refuse(note),
            };
            let [lead, trail] = cert.claims(run, [&lead_pieces, &trail_pieces], &pins);
            if previous_directive_trail
                && let Some(previous) = runs.last_mut().filter(|r| r.extent.hi == cert.extent.lo)
                && let Some(last_half) = halves.last_mut()
            {
                // Both runs retain the same opening. The seam follows a complete
                // directive line, so no using-directive pair can attach to it.
                // Keep the scope open across the seam in both the text and the
                // split projection, which requires one transition per location.
                previous.hi = run.hi;
                previous.extent.hi = cert.extent.hi;
                previous.orders[1] = cert.orders[1];
                *last_half = (root.file, trail);
            } else {
                halves.extend([(root.file, lead), (root.file, trail)]);
                runs.push(WrapRun {
                    lo: run.lo,
                    hi: run.hi,
                    extent: cert.extent,
                    orders: cert.orders,
                    openings: openings.clone(),
                });
            }
            previous_directive_trail = cert.directive;
        }
    }
    let anonymous = runs
        .iter()
        .flat_map(|run| &run.openings)
        .any(|&opening| unit.ast().namespace_def(opening).is_some_and(|def| def.name.is_none()));
    if anonymous && let Err(refusal) = certify_anonymous_wraps(unit, root.decl, to_ident, &runs) {
        return refuse(format!("anonymous_projection:{:?}", refusal.reason));
    }
    Ok(WrapPlan::Wrap { halves, runs, pins })
}

/// The bound tokens of a certified run.
struct Certified {
    lead: TokenRange,
    trail: TokenRange,
    extent: Span,
    directive: bool,
    orders: [(Side, u32); 2],
}

impl Certified {
    fn claims(&self, run: &StayerRun, pieces: [&[Piece]; 2], pins: &[Digest]) -> [InsertClaim; 2] {
        [
            insert_claim(run.lo, self.orders[0], self.lead, pieces[0], pins, self.directive),
            insert_claim(run.hi, self.orders[1], self.trail, pieces[1], pins, self.directive),
        ]
    }
}

/// P-place and P-cond for one run in its innermost opening. An observer where
/// both halves are skipped has no wrap to emit or project.
fn certify_run(
    unit: &Unit<'_>,
    outer: DeclId,
    inner: &PlainOpening,
    run: &StayerRun,
) -> Result<Result<Option<Certified>, String>, String> {
    let file = inner.file;
    let (lo, hi) = (offset32(run.lo)?, offset32(run.hi)?);
    let ends = [lo, hi].map(|at| unit.placement_admissible_in(file, at, outer));
    if ends == [Err(PlacementReason::SkippedGroup); 2]
        && run.edges == [StayerRunEdge::Row; 2]
        && skipped_branch(unit, inner, lo, hi)
    {
        return Ok(Ok(None));
    }
    let checked = |end: Result<Placement, PlacementReason>| match end {
        Ok(placement) if placement.opening == inner.def.decl => Ok(placement),
        Ok(_) => Err("placement:opening_mismatch".to_owned()),
        Err(why) => Err(placement_note(why)),
    };
    let (lead, trail) = match (checked(ends[0]), checked(ends[1])) {
        (Ok(lead), Ok(trail)) => (lead, trail),
        (Err(note), _) | (_, Err(note)) => return Ok(Err(note)),
    };
    let bound = || Ok(Err("placement:bound_token".to_owned()));
    let sm = unit.sm();
    let brace = |token, at, side| {
        let end = unit.token_end(token)?;
        let ((f, lo), (end_file, hi)) = (sm.offset_of(token)?, sm.offset_of(end)?);
        let cut = match side {
            Side::Before => lo,
            Side::After => hi,
        };
        (f == file && end_file == file && lo < hi && cut == at).then_some((
            match side {
                Side::Before => token,
                Side::After => end,
            },
            TokenRange { lo: u64::from(lo), hi: u64::from(hi) },
        ))
    };
    let left = match run.edges[0] {
        StayerRunEdge::Row => lead.next.and_then(|d| leading_guard(unit, file, d, lo)),
        StayerRunEdge::Neighbour => lead.prev.and_then(|d| trailing_guard(unit, file, d, lo)),
        StayerRunEdge::Brace => brace(inner.def.lbrace, lo, Side::After),
    };
    let right = match run.edges[1] {
        StayerRunEdge::Row => trail.prev.and_then(|d| trailing_guard(unit, file, d, hi)),
        StayerRunEdge::Neighbour => trail.next.and_then(|d| leading_guard(unit, file, d, hi)),
        StayerRunEdge::Brace => inner.def.rbrace.and_then(|token| brace(token, hi, Side::Before)),
    };
    let (Some((start, lead)), Some((end, trail))) = (left, right) else { return bound() };
    let extent = Span::new(start, end);
    if !conds_balanced(unit, extent) {
        return Ok(Err("cond_imbalance".to_owned()));
    }
    let orders = [
        if run.edges[0] == StayerRunEdge::Row { LEAD_ORDER } else { TRAIL_ORDER },
        if run.edges[1] == StayerRunEdge::Row { TRAIL_ORDER } else { LEAD_ORDER },
    ];
    Ok(Ok(Some(Certified { lead, trail, extent, directive: false, orders })))
}

fn leading_guard(
    unit: &Unit<'_>,
    file: FileId,
    decl: DeclId,
    lo: u32,
) -> Option<(Loc, TokenRange)> {
    let sm = unit.sm();
    let start = unit
        .ast()
        .decl_extents
        .rows_of(decl)
        .map(|extent| {
            let at = extent.full.lo;
            if at.is_macro() { sm.expansion_span(at).lo } else { at }
        })
        .find(|&at| sm.offset_of(at) == Some((file, lo)))?;
    let (end_file, hi) = sm.offset_of(unit.token_end(start)?)?;
    (end_file == file && lo < hi)
        .then_some((start, TokenRange { lo: u64::from(lo), hi: u64::from(hi) }))
}

fn certify_directive_run(
    unit: &Unit<'_>,
    file: FileId,
    inner: DeclId,
    lo: u64,
    hi: u64,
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
        let Some(extent) = checked_cuts(unit, file, inner, wrap.directive) else { continue };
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
            return Some(Certified {
                lead,
                trail,
                extent,
                directive: true,
                orders: [LEAD_ORDER, TRAIL_ORDER],
            });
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

/// A skipped pair of endpoints may disappear from this observer's plan only
/// when one complete inactive branch of this opening also contains the whole
/// interval between them. Two different inactive branches are insufficient.
fn skipped_branch(unit: &Unit<'_>, inner: &PlainOpening, lo: u32, hi: u32) -> bool {
    let sm = unit.sm();
    let (Some(pp), Some((base, _)), Some(rbrace)) =
        (unit.pp_record(), sm.entry_bounds(inner.def.lbrace), inner.def.rbrace)
    else {
        return false;
    };
    if !(inner.lbrace < lo && lo < hi && hi <= inner.rbrace) {
        return false;
    }
    // In another reading, both endpoints could be skipped while part of the
    // intervening text is live. This certificate covers just this entry.
    if (pp.main_file() == Some(inner.file) && sm.loc(inner.file, 0) != base)
        || pp.incs().iter().any(|inc| {
            inc.file == Some(inner.file)
                && match inc.outcome {
                    IncOutcome::Entered { base: entry } => entry != base,
                    IncOutcome::Imported => true,
                    _ => false,
                }
        })
    {
        return false;
    }
    let (Some(lo), Some(hi)) = (sm.loc_in_range_of(base, lo), sm.loc_in_range_of(base, hi)) else {
        return false;
    };
    std::iter::successors(pp.cond_at(sm, lo), |&c| pp.enclosing(c)).any(|c| {
        let row = pp.cond(c);
        matches!(row.outcome(), CondOutcome::NotTaken | CondOutcome::NotEvaluated)
            && row.opener().is_some_and(|o| !pp.cond(o).is_unterminated())
            && row.next().is_some()
            && pp.group(sm, c).is_some_and(|span| {
                inner.def.lbrace < span.lo && span.lo < lo && hi < span.hi && span.hi <= rbrace
            })
    })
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

/// P-name: the first spelling of a reopened namespace or keyword whose macro
/// state does not certify that it can be written.
fn reopen_macro<'a>(
    unit: &Unit<'_>,
    groups: &'a [Vec<Name>],
    (from, to): (&'a [u8], &'a [u8]),
) -> Option<&'a [u8]> {
    let nested = groups.iter().flatten().filter_map(|name| match name {
        Name::Root => None,
        Name::Other(name) => Some(name.as_slice()),
    });
    [b"namespace".as_slice(), from, to].into_iter().chain(nested).find(|name| {
        !matches!(
            openings::macro_clear(unit.pp_record(), unit.ast().symbols(), name),
            MacroClear::Clear
        )
    })
}

/// The brace openings of `chain` (root first), outermost first: the components
/// each brace opens, in order. A nested-name definition (`namespace a::b {`) is
/// one brace for all its components, those before the root included
/// (`namespace outer::legacy {` with `--from outer::legacy`).
fn brace_groups(unit: &Unit<'_>, chain: &[PlainOpening], root: DeclId) -> Vec<Vec<Name>> {
    let ast = unit.ast();
    let mut groups: Vec<Vec<Name>> = Vec::new();
    let mut last_brace: Option<(FileId, u32)> = None;
    for p in chain {
        let brace = (p.file, p.lbrace);
        if last_brace == Some(brace) {
            continue;
        }
        last_brace = Some(brace);
        if p.def.name.is_none() {
            groups.push(Vec::new());
            continue;
        }
        let group = ast
            .decl_extents
            .namespace_openings(p.def.decl)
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
