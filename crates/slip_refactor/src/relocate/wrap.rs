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
use slip_kiln::openings::{self, MacroClear, PlacementReason};
use slip_model::Digest;
use slip_model::edits::{InsertClaim, InsertStance, Piece, Reason, Side, TokenRange, tiers};
use slip_model::migrate::{
    BASIS_FILE_EXT_ROOT_MOVERS, BasisLookup, BasisPartLoader, MacroRootCut as BasisMacroRootCut,
    RootMoverSet, RootMovers,
};

use super::blocks::{MacroRootCut, opening_start};
use super::is_synthetic_or_invalid;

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
pub(super) fn plan_root_wraps<L: BasisPartLoader>(
    unit: &Unit<'_>,
    openings_at: &OpeningsAt,
    root: &WrapRoot<'_>,
    names: (&[u8], &[u8]),
    macro_cut: Option<&BasisMacroRootCut>,
    basis: &mut BasisLookup<'_, L>,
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
    let trace = first_mover.is_some()
        && std::env::var_os("SLIP_DEMANGLE_CUT_TRACE").is_some()
        && [b"ItaniumDemangle.h".as_slice(), b"StringViewExtras.h", b"Utility.h"]
            .iter()
            .any(|suffix| root.path.ends_with(suffix));

    let mut halves = Vec::new();
    let mut runs = Vec::new();
    let first_cut = if let Some(cut) = first_mover {
        match leading_cut(unit, root, offset32(cut)?, to_ident, &pins) {
            Ok((cut, half)) => {
                halves.push((root.file, half));
                Some(cut)
            }
            Err(note) => {
                if trace {
                    trace_demangle_cut(unit, root, "leading", cut, None, &note, pins.len());
                }
                return refuse(note);
            }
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
        // Rule M uses Kiln's declaration names for a checked macro cut.
        let chain = if first_cut.is_some() {
            openings::reopen_chain(unit, root.decl, inner)
        } else {
            openings::plain_chain(unit, root.decl, inner)
                .map(|openings| openings.into_iter().map(|opening| opening.def).collect())
        };
        let chain = match chain {
            Ok(chain) => chain,
            Err(at) => return refuse(at.why.note()),
        };
        let groups = brace_groups(unit, &chain, root.decl);
        if let Err(note) = check_macro_names(unit, &groups, &[from_ident, to_ident]) {
            return refuse(note);
        }
        let lead_pieces = half_pieces(&groups, from_ident);
        let trail_pieces = half_pieces(&groups, to_ident);
        let openings: Vec<_> = chain.iter().map(|def| def.decl).collect();
        for run in &decision.runs {
            if let Some(cut) = first_mover {
                if run.hi <= cut {
                    continue;
                }
                if run.lo <= cut {
                    return refuse("placement:stayer_crosses_first_cut".to_owned());
                }
            }
            let cert = match certify_run(unit, root.file, inner, run.lo, run.hi)? {
                Ok(c) => c,
                Err(note) => {
                    if trace {
                        trace_demangle_cut(
                            unit,
                            root,
                            "stayer",
                            run.lo,
                            Some(run.hi),
                            &note,
                            pins.len(),
                        );
                    }
                    return refuse(note);
                }
            };
            halves.push((
                root.file,
                insert_claim(run.lo, LEAD_ORDER, cert.lead, &lead_pieces, &pins),
            ));
            halves.push((
                root.file,
                insert_claim(run.hi, TRAIL_ORDER, cert.trail, &trail_pieces, &pins),
            ));
            runs.push(WrapRun {
                lo: run.lo,
                hi: run.hi,
                extent: cert.extent,
                openings: openings.clone(),
            });
        }
    }
    Ok(WrapPlan::Wrap { halves, runs, pins, first_cut })
}

fn trace_demangle_cut(
    unit: &Unit<'_>,
    root: &WrapRoot<'_>,
    stage: &str,
    lo: u64,
    hi: Option<u64>,
    note: &str,
    pins: usize,
) {
    let ast = unit.ast();
    let sm = unit.sm();
    let file = String::from_utf8_lossy(root.path);
    let short = file.rsplit('/').next().unwrap_or(&file);
    let mut trace = format!(
        "demangle-cut {short} root={} stage={stage} lo={lo} hi={hi:?} pins={pins} note={note}",
        root.open_offset,
    );
    for (edge, offset) in [("lo", Some(lo)), ("hi", hi)] {
        let Some(offset) = offset.and_then(|offset| u32::try_from(offset).ok()) else { continue };
        let at = sm.loc(root.file, offset);
        let placement = unit.placement_admissible(root.file, offset);
        trace.push_str(&format!(
            " {edge}:at={at:?}:placement={placement:?}:token_end={:?}",
            unit.token_end(at).and_then(|end| sm.offset_of(end))
        ));
        if let Ok(placement) = placement {
            for (side, decl) in [("prev", placement.prev), ("next", placement.next)] {
                let Some(decl) = decl else { continue };
                let name =
                    ast.decls.get(decl).name().as_ident().map(|name| ast.symbols().as_str(name));
                let rows: Vec<_> = ast
                    .decl_extents
                    .rows_of(decl)
                    .map(|extent| {
                        let opening = extent.full.lo;
                        let ending = extent.full.hi;
                        (
                            opening == at,
                            sm.offset_of(opening),
                            sm.offset_of(sm.expansion_span(opening).lo),
                            sm.offset_of(ending),
                            sm.offset_of(sm.expansion_span(ending).hi),
                        )
                    })
                    .collect();
                trace.push_str(&format!(" {side}:{name:?}:{decl:?}:rows={rows:?}"));
            }
        }
    }
    eprintln!("{trace}");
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
) -> Result<(MacroRootCut, InsertClaim), String> {
    let placement = unit.placement_admissible(root.file, offset).map_err(placement_note)?;
    let ast = unit.ast();
    let sm = unit.sm();
    let at = sm.loc(root.file, offset);
    let next = placement.next.and_then(|decl| ast.decl_extents.get(decl));
    let end = next
        .filter(|extent| extent.full.lo == at)
        .and_then(|_| unit.token_end(at))
        .and_then(|end| sm.offset_of(end))
        .filter(|&(file, hi)| file == root.file && hi > offset)
        .map(|(_, end)| end)
        .ok_or_else(|| "placement:bound_token".to_owned())?;
    let chain =
        openings::reopen_chain(unit, root.decl, placement.opening).map_err(|at| at.why.note())?;
    let groups = brace_groups(unit, &chain, root.decl);
    check_macro_names(unit, &groups, &[to])?;
    let pieces = half_pieces(&groups, to);
    let lo = u64::from(offset);
    let half = insert_claim(lo, LEAD_ORDER, TokenRange { lo, hi: u64::from(end) }, &pieces, pins);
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

/// The bound tokens of a certified run.
struct Certified {
    lead: TokenRange,
    trail: TokenRange,
    extent: Span,
}

/// P-place and P-cond for one run `[lo, hi)` of `inner` in `file`; `Ok(Err(note))`
/// on the first failure.
fn certify_run(
    unit: &Unit<'_>,
    file: FileId,
    inner: DeclId,
    lo: u64,
    hi: u64,
) -> Result<Result<Certified, String>, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    // P-place, at both ends, in the run's innermost opening.
    let mut ends = Vec::with_capacity(2);
    for at in [lo, hi] {
        match unit.placement_admissible(file, offset32(at)?) {
            Ok(p) if p.opening == inner => ends.push(p),
            Ok(_) => return Ok(Err("placement:opening_mismatch".to_owned())),
            Err(why) => return Ok(Err(placement_note(why))),
        }
    }
    let bound = || Ok(Err("placement:bound_token".to_owned()));
    // The leading half binds before the run's first token: the start of the first
    // member after the paste, which must be the run's first row.
    let Some(next) = ends[0].next.and_then(|d| ast.decl_extents.get(d)) else { return bound() };
    if sm.offset_of(next.full.lo) != Some((file, offset32(lo)?)) {
        return bound();
    }
    let Some(lead_hi) = unit.token_end(next.full.lo).and_then(|l| sm.offset_of(l)) else {
        return bound();
    };
    if lead_hi.0 != file || u64::from(lead_hi.1) <= lo {
        return bound();
    }
    // The trailing half binds after the run's last token: the `;` or `}` that ends
    // the last member before the paste, which must be the run's last row.
    let Some(prev) = ends[1].prev.and_then(|d| ast.decl_extents.get(d)) else { return bound() };
    if sm.offset_of(prev.full.hi) != Some((file, offset32(hi)?)) || hi == 0 {
        return bound();
    }
    let last = Loc::from_raw(prev.full.hi.to_raw() - 1);
    let last_ok = match prev.end {
        DeclEnd::Semi => true,
        DeclEnd::Brace => unit.token_end(last) == Some(prev.full.hi),
        DeclEnd::Other => false,
    };
    if !last_ok {
        return bound();
    }
    // P-cond: every conditional with a directive in the run has its whole chain in it.
    let extent = Span::new(next.full.lo, prev.full.hi);
    if !conds_balanced(unit, extent) {
        return Ok(Err("cond_imbalance".to_owned()));
    }
    Ok(Ok(Certified {
        lead: TokenRange { lo, hi: u64::from(lead_hi.1) },
        trail: TokenRange { lo: hi - 1, hi },
        extent,
    }))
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
) -> InsertClaim {
    InsertClaim {
        file: 0,
        at,
        side,
        rank,
        stance: InsertStance::Insert,
        token: Some(token),
        pieces: pieces.to_vec(),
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
        PlacementReason::NoRecord => "no_record",
    };
    format!("placement:{name}")
}
