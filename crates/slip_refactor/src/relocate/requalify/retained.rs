//! A retained declarator query over W1's opening segments and U1's added directives.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl_extents::DeclExtent;
use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::ns_lookup::{
    NamespaceLookupAt, NsRef, SplitDirectivePair, SplitGuardedImport, SplitNomineeEmptiness,
    SplitSegment,
};
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole, WrittenRef, WrittenRefId};
use slip_kiln::kiln::pp::PpRecord;
use slip_kiln::kiln::requal::{
    AddedUsingDirective, BoundarySide, OpeningWrapSegment, RequalReason, RequalSession,
    SplitSegmentRefusal, SplitSide, UnplacedMember, respell_admissible,
    respell_admissible_projected,
};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::kiln::source::{FileId, Loc};
use slip_kiln::openings::{AssumedExternalMacros, AssumedObservedArms, PlacementOptions};
use slip_kiln::ranges::{FileRange, Tier, token_range_or_why};
use slip_model::migrate::{DirectiveAfter, MigrateRule};

use super::rows::{Proposal, Row, Site};
use super::spell;
use super::udir::{self, AfterImage, PAIR_ORDER, UdirEdit};
use super::world::{Side, World};
use crate::relocate::blocks::{MacroRootCut, RootSegments};
use crate::relocate::wrap::{LEAD_ORDER, TRAIL_ORDER, WrapRun};

struct Projection {
    edited: Vec<DeclId>,
    segments: Vec<OpeningWrapSegment>,
    pair_boundaries: BTreeMap<Loc, BoundarySide>,
}

impl Projection {
    fn from_openings(
        unit: &Unit<'_>,
        openings: &[(DeclId, Option<&RootSegments>)],
    ) -> Result<Self, SplitSegmentRefusal> {
        Self::from_plan(
            unit,
            openings.iter().map(|&(root, segments)| {
                let (runs, first_cut) = segments.map_or((&[][..], None), |segments| {
                    (segments.wraps.as_slice(), segments.first_cut.as_ref())
                });
                (root, runs, first_cut)
            }),
        )
    }

    fn from_plan<'a>(
        unit: &Unit<'_>,
        openings: impl IntoIterator<Item = (DeclId, &'a [WrapRun], Option<&'a MacroRootCut>)>,
    ) -> Result<Self, SplitSegmentRefusal> {
        let ast = unit.ast();
        let sm = unit.sm();
        let loc_order = |a, b| {
            if a == b {
                Ordering::Equal
            } else if is_before_in_tu(sm, a, b) {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        };
        let mut cuts: BTreeMap<DeclId, Vec<(Loc, SplitSide)>> = BTreeMap::new();
        let mut edited = BTreeSet::new();
        let mut retained_first = BTreeSet::new();
        let mut pair_boundaries = BTreeMap::new();
        for (root, runs, first_cut) in openings {
            edited.insert(root);
            cuts.entry(root).or_default();
            let leading = first_cut.map(|lead| {
                retained_first.extend(lead.openings.iter().copied());
                (lead.at, SplitSide::Moved, LEAD_ORDER, lead.openings.as_slice())
            });
            let transitions = runs.iter().flat_map(|run| {
                let openings = run.openings.as_slice();
                [
                    (run.extent.lo, SplitSide::Retained, LEAD_ORDER, openings),
                    (run.extent.hi, SplitSide::Moved, TRAIL_ORDER, openings),
                ]
            });
            for (at, side, order, openings) in leading.into_iter().chain(transitions) {
                // A pair attaches to the side of the exact W1 insertion order.
                let boundary = if PAIR_ORDER < order {
                    BoundarySide::EndsSegment
                } else {
                    BoundarySide::StartsSegment
                };
                if pair_boundaries.insert(at, boundary).is_some() {
                    // The API represents a single transition at one location.
                    return Err(SplitSegmentRefusal {
                        segment: None,
                        opening: Some(root),
                        boundary: Some(at),
                        decl: None,
                        reason: RequalReason::UnsupportedForm,
                    });
                }
                edited.extend(openings.iter().copied());
                for &opening in openings {
                    cuts.entry(opening).or_default().push((at, side));
                }
            }
        }

        let mut positioned = Vec::new();
        for (opening, mut cuts) in cuts {
            let Some(keyword) = ast
                .namespace_def(opening)
                .map(|def| sm.expansion_loc(def.namespace_kw))
                .filter(|loc| loc.is_file())
            else {
                return Err(SplitSegmentRefusal {
                    segment: None,
                    opening: Some(opening),
                    boundary: None,
                    decl: None,
                    reason: RequalReason::NoEvidence,
                });
            };
            cuts.sort_unstable_by(|a, b| loc_order(a.0, b.0));
            let mut start = None;
            let mut side = if retained_first.contains(&opening) {
                SplitSide::Retained
            } else {
                SplitSide::Moved
            };
            for (at, next) in cuts {
                positioned.push((
                    start.unwrap_or(keyword),
                    OpeningWrapSegment { opening, start, end: Some(at), side },
                ));
                start = Some(at);
                side = next;
            }
            positioned.push((
                start.unwrap_or(keyword),
                OpeningWrapSegment { opening, start, end: None, side },
            ));
        }
        positioned.sort_unstable_by(|(a, sa), (b, sb)| {
            loc_order(*a, *b).then_with(|| sa.opening.cmp(&sb.opening))
        });
        let segments = positioned.into_iter().map(|(_, segment)| segment).collect();
        Ok(Self { edited: edited.into_iter().collect(), segments, pair_boundaries })
    }
}

/// Check a macro-opened root. Unproved ladder candidates need a complete
/// projection too. They confer no certification on retained references.
pub(in crate::relocate) fn check_root_cut(
    unit: &Unit<'_>,
    root: DeclId,
    segments: &RootSegments,
    new_root: &[u8],
) -> Result<(), String> {
    let ast = unit.ast();
    let pp = unit.pp_record().ok_or("macro cut has no preprocessing record")?;
    let name = std::str::from_utf8(new_root).map_err(|err| err.to_string())?;
    let projection = Projection::from_openings(unit, &[(root, Some(segments))])
        .map_err(|refusal| format!("split_projection:{:?}", refusal.reason))?;
    check_coverage(&projection.edited, &projection.segments)?;
    let new_root = ast.symbols().intern(name);
    let build = |options: &PlacementOptions| {
        let session = RequalSession::with_split_segments_options(
            ast,
            unit.sm(),
            pp,
            &projection.edited,
            &projection.segments,
            new_root,
            &[],
            options,
        )?;
        require_placed_members(session.unplaced_members())?;
        Ok(session)
    };
    if segments.first_cut.as_ref().is_some_and(|cut| cut.proposed) {
        // Construct the same projection under which Kiln supplied the
        // proposed cut. Keep this session local: a retained spelling must
        // still obtain its own proof or be compared in the new image.
        return build(&PlacementOptions::with_a5_discover_all()).map(|_| ()).map_err(
            |refusal: SplitSegmentRefusal| format!("split_projection:{:?}", refusal.reason),
        );
    }
    let certify =
        |session: &RequalSession<'_, '_>| certify_session(unit, session, &projection.segments, &[]);
    let (session, observed) = scoped_session(unit, build, certify);
    let session = session
        .map_err(|refusal: SplitSegmentRefusal| format!("split_projection:{:?}", refusal.reason))?;
    if !certify_scoped(unit, &session, observed, certify) {
        return Err("split_projection:NoEvidence".to_owned());
    }
    Ok(())
}

/// A requalification session on the unit's fleet claim, or on Kiln's
/// observed-unit claim (A8) where the run can close one (Kiln design 1.3):
/// in a checked plan, when the fleet session is refused or not certified;
/// in discovery, the fleet session stays the answer, and an A8 session is
/// also built and its observations recorded when the fleet session is
/// refused or rests on A5 or A6 assumptions. `true` with an A8 session,
/// which [`certify_scoped`] certifies by its observations only.
fn scoped_session<'s, 'a, E>(
    unit: &Unit<'_>,
    build: impl Fn(&PlacementOptions) -> Result<RequalSession<'s, 'a>, E>,
    certified: impl Fn(&RequalSession<'s, 'a>) -> bool,
) -> (Result<RequalSession<'s, 'a>, E>, bool) {
    let fleet = build(unit.placement_options());
    let Some((options, discover)) = unit.observed_session_options() else {
        return (fleet, false);
    };
    if discover {
        let assumed = fleet.as_ref().map_or(true, |session| {
            !matches!(session.assumed_observed_arms(), AssumedObservedArms::None)
                || !matches!(session.assumed_external_macros(), AssumedExternalMacros::None)
        });
        if !assumed {
            return (fleet, false);
        }
        return match (fleet, build(&options)) {
            (Ok(fleet), Ok(observed)) => {
                unit.certify_observed_session(&observed);
                (Ok(fleet), false)
            }
            (Err(_), Ok(observed)) => (Ok(observed), true),
            (fleet, Err(_)) => (fleet, false),
        };
    }
    if fleet.as_ref().is_ok_and(&certified) {
        return (fleet, false);
    }
    match build(&options) {
        Ok(observed) => (Ok(observed), true),
        Err(_) => (fleet, false),
    }
}

/// Certifies a session from [`scoped_session`]: an A8 session by the
/// database's closure of its observations (`Unit::certify_observed_session`),
/// a fleet session by `certified`.
fn certify_scoped<'s, 'a>(
    unit: &Unit<'_>,
    session: &RequalSession<'s, 'a>,
    observed: bool,
    certified: impl Fn(&RequalSession<'s, 'a>) -> bool,
) -> bool {
    if observed { unit.certify_observed_session(session) } else { certified(session) }
}

/// Certifies the placement of all runs of a root with an anonymous wrap.
pub(in crate::relocate) fn certify_anonymous_wraps(
    unit: &Unit<'_>,
    root: DeclId,
    new_root: &[u8],
    runs: &[WrapRun],
) -> Result<(), SplitSegmentRefusal> {
    let ast = unit.ast();
    let anonymous = runs
        .iter()
        .flat_map(|run| &run.openings)
        .any(|&opening| ast.namespace_def(opening).is_some_and(|def| def.name.is_none()));
    if !anonymous {
        return Ok(());
    }
    let missing = || SplitSegmentRefusal {
        segment: None,
        opening: Some(root),
        boundary: None,
        decl: None,
        reason: RequalReason::NoEvidence,
    };
    let path = std::str::from_utf8(new_root).map_err(|_| missing())?;
    let record = unit.pp_record().ok_or_else(missing)?;
    let projection = Projection::from_plan(unit, [(root, runs, None)])?;
    let new_root = ast.symbols().intern(path);
    let build = |options: &PlacementOptions| {
        let session = RequalSession::with_split_segments_options(
            ast,
            unit.sm(),
            record,
            &projection.edited,
            &projection.segments,
            new_root,
            &[],
            options,
        )?;
        require_placed_members(session.unplaced_members())?;
        Ok(session)
    };
    let certify =
        |session: &RequalSession<'_, '_>| certify_session(unit, session, &projection.segments, &[]);
    let (session, observed) = scoped_session(unit, build, certify);
    if !certify_scoped(unit, &session?, observed, certify) {
        return Err(missing());
    }
    Ok(())
}

fn require_placed_members(unplaced: &[UnplacedMember]) -> Result<(), SplitSegmentRefusal> {
    // A query can use a partial session. An anonymous wrap certifies all its cuts.
    if let Some(member) = unplaced.first() {
        return Err(SplitSegmentRefusal {
            segment: None,
            opening: Some(member.opening),
            boundary: None,
            decl: Some(member.decl),
            reason: RequalReason::NoEvidence,
        });
    }
    Ok(())
}

/// Check that Slip's payload covers the planned edits before asking Kiln to
/// validate their semantic projection.
fn check_coverage(edited: &[DeclId], segments: &[OpeningWrapSegment]) -> Result<(), String> {
    let supplied: BTreeSet<_> = segments.iter().map(|segment| segment.opening).collect();
    if let Some(missing) = edited.iter().find(|&&opening| !supplied.contains(&opening)) {
        return Err(format!("split projection omits edited opening {missing:?}"));
    }
    if let Some(extra) = supplied.iter().find(|&&opening| edited.binary_search(&opening).is_err()) {
        return Err(format!("split projection supplies unedited opening {extra:?}"));
    }
    Ok(())
}

/// Exact-site namespace lookup over the same written opening segments as W1.
/// Each placement is an actual, independently authorized block-plan edit.
pub(super) fn namespace_projection<'u>(
    unit: &'u Unit<'u>,
    world: &World<'_>,
    new_root: Symbol,
) -> Option<NamespaceLookupAt<'u, 'static>> {
    let openings = world.retained_openings()?;
    let projection = Projection::from_openings(unit, &openings).ok()?;
    check_coverage(&projection.edited, &projection.segments).ok()?;
    let segments: Vec<_> = projection
        .segments
        .into_iter()
        .map(|s| SplitSegment { opening: s.opening, start: s.start, end: s.end, side: s.side })
        .collect();
    let view =
        NamespaceLookupAt::with_split_segments(unit.ast(), unit.sm(), &segments, new_root, &[])
            .ok()?;
    // WP-5160 can assume a retained nomination has been respelled. The pair
    // planner does not write that edit, so it cannot use this projection.
    if view.split_renamed_directive_candidates().into_iter().any(|(_, directive)| {
        matches!(view.split_directive_renamed(directive), Ok(Some(NsRef::Real(_))))
    }) {
        return None;
    }
    Some(view)
}

fn added_directive<'a>(
    unit: &Unit<'_>,
    decl: DeclId,
    file: FileId,
    at: u64,
    path: &'a [Symbol],
    boundaries: Option<&BTreeMap<Loc, BoundarySide>>,
) -> Result<AddedUsingDirective<'a>, SplitSegmentRefusal> {
    let site = unit.ast().decl_extents.get(decl).and_then(DeclExtent::semi).map(|semi| semi.hi);
    let loc = site.filter(|&loc| {
        unit.sm().offset_of(loc).is_some_and(|(f, offset)| f == file && u64::from(offset) == at)
    });
    let Some(at) = loc else {
        return Err(SplitSegmentRefusal {
            segment: None,
            opening: None,
            boundary: site,
            decl: Some(decl),
            reason: RequalReason::DirectiveSite,
        });
    };
    Ok(AddedUsingDirective {
        at,
        written: path,
        rooted: true,
        target: path,
        at_boundary: boundaries.and_then(|cuts| cuts.get(&at).copied()),
    })
}

fn directive_semi_loc(unit: &Unit<'_>, decl: DeclId, file: FileId, at: u64) -> Option<Loc> {
    unit.ast().decl_extents.get(decl).and_then(DeclExtent::semi).map(|semi| semi.hi).filter(
        |&loc| {
            unit.sm().offset_of(loc).is_some_and(|(f, offset)| f == file && u64::from(offset) == at)
        },
    )
}

type GuardedPair<'a> = (DeclId, WrittenRefId, Site, Loc, &'a [Symbol]);

fn single_nested_guarded_pair<'a>(
    unit: &Unit<'_>,
    after_image: &'a AfterImage,
) -> Option<GuardedPair<'a>> {
    let ast = unit.ast();
    let mut found = None;
    for (&decl, applied) in after_image {
        if applied.after != DirectiveAfter::PairGuarded {
            continue;
        }
        let UdirEdit::Pair { file, at, path, rooted: true, old_site: None, .. } = &applied.edit
        else {
            continue;
        };
        if path.len() <= 1 {
            continue;
        }
        if found.is_some() {
            return None;
        }
        let loc = directive_semi_loc(unit, decl, *file, *at)?;
        let (row, wr) = ast
            .written_refs
            .iter()
            .find(|&(id, _)| super::super::holder::using_directive_of(ast, id) == Some(decl))?;
        let site = plain_nomination_site(unit, wr)?;
        if site.0 != *file {
            return None;
        }
        found = Some((decl, row, site, loc, path.as_slice()));
    }
    found
}

fn guarded_pair_session<'u>(
    unit: &'u Unit<'u>,
    projection: &Projection,
    roots: (Symbol, Symbol),
    additions: &[AddedUsingDirective<'_>],
    (guard_decl, guard_row, guard_site, guard_at, guard_path): GuardedPair<'_>,
    options: &PlacementOptions,
) -> (Result<RequalSession<'u, 'static>, SplitSegmentRefusal>, (WrittenRefId, Site, Vec<u8>)) {
    let ast = unit.ast();
    let (old_root, new_root) = roots;
    let retained_path: Vec<Symbol> =
        std::iter::once(old_root).chain(guard_path[1..].iter().copied()).collect();
    let mut spelling = Vec::new();
    for &component in &retained_path {
        spelling.extend_from_slice(b"::");
        spelling.extend_from_slice(component.as_str(ast.symbols()).as_bytes());
    }
    let pair = SplitDirectivePair {
        retained_directive: guard_decl,
        retained: &retained_path,
        guard: Some(SplitGuardedImport {
            at: guard_at,
            target: guard_path,
            id: u64::from(guard_decl.index()),
        }),
    };
    let result = RequalSession::with_split_directive_pair_options(
        ast,
        unit.sm(),
        unit.pp_record().expect("guarded pair caller checked pp_record"),
        (&projection.edited, &projection.segments),
        new_root,
        additions,
        pair,
        options,
    );
    (result, (guard_row, guard_site, spelling))
}

fn added_directives<'a>(
    unit: &Unit<'_>,
    image: &'a AfterImage,
    boundaries: Option<&BTreeMap<Loc, BoundarySide>>,
    skip_decl: Option<DeclId>,
) -> Result<Vec<AddedUsingDirective<'a>>, SplitSegmentRefusal> {
    let mut additions = Vec::new();
    for (&decl, applied) in image {
        if skip_decl == Some(decl) {
            continue;
        }
        let UdirEdit::Pair { file, at, path, .. } = &applied.edit else { continue };
        let directive = added_directive(unit, decl, *file, *at, path, boundaries)?;
        additions.push((decl, directive));
    }
    // Same insertion order as `claims::write_directive_edits` at one position.
    additions.sort_unstable_by_key(|(decl, _)| *decl);
    Ok(additions.into_iter().map(|(_, directive)| directive).collect())
}

fn project<'u>(
    unit: &'u Unit<'u>,
    openings: &[(DeclId, Option<&RootSegments>)],
    pp: &'u PpRecord,
    new_root: Symbol,
    projection: Option<&Projection>,
    additions: &[AddedUsingDirective<'_>],
    options: &PlacementOptions,
) -> Result<RequalSession<'u, 'static>, SplitSegmentRefusal> {
    let ast = unit.ast();
    let sm = unit.sm();
    if let Some(projection) = projection {
        return RequalSession::with_split_segments_options(
            ast,
            sm,
            pp,
            &projection.edited,
            &projection.segments,
            new_root,
            additions,
            options,
        );
    }
    let mut roots: Vec<_> = openings.iter().map(|&(root, _)| root).collect();
    roots.sort_unstable();
    RequalSession::with_retained_openings_options(ast, sm, pp, &roots, new_root, additions, options)
        .map_err(|reason| SplitSegmentRefusal {
            segment: None,
            opening: None,
            boundary: None,
            decl: None,
            reason,
        })
}

pub(super) struct PlanSession<'u> {
    proof: Result<RequalSession<'u, 'static>, SplitSegmentRefusal>,
    using_only: bool,
    pub(super) retained_nominations: Vec<WrittenRefId>,
    pub(super) guarded_pair: Option<(WrittenRefId, Site, Vec<u8>)>,
}

impl<'u> PlanSession<'u> {
    pub(super) fn for_spelling(
        &self,
        checked_using: bool,
    ) -> Option<Result<&RequalSession<'u, 'static>, &SplitSegmentRefusal>> {
        (!self.using_only || checked_using).then_some(self.proof.as_ref())
    }

    /// The projection a retained declarator asks for Kiln's keep-as-written
    /// verdict alone (WP-252): one with directive retargets, which
    /// [`Self::for_spelling`] gives a using-declarator only.
    pub(super) fn for_keep_verdict(&self) -> Option<&RequalSession<'u, 'static>> {
        self.proof.as_ref().ok().filter(|_| self.using_only)
    }
}

/// A replacement of one unqualified nomination identifier must cover its
/// exact tier-zero token. A qualified spelling would need a different claim.
fn plain_nomination_site(unit: &Unit<'_>, row: &WrittenRef) -> Option<Site> {
    if row.role != RefRole::UsingDirective || row.qualifier.link() != QualLink::None {
        return None;
    }
    let FileRange { file, lo, hi, tier: Tier::File } = token_range_or_why(unit, row.range).ok()?
    else {
        return None;
    };
    Some((file, lo, hi))
}

fn collect_retargets<'a>(
    unit: &Unit<'_>,
    rows: &[Row],
    after_image: &'a AfterImage,
) -> Option<(Vec<(DeclId, &'a UdirEdit)>, bool)> {
    let ast = unit.ast();
    let mut retargets = Vec::new();
    for (&decl, applied) in after_image {
        match &applied.edit {
            edit @ UdirEdit::Retarget { .. } => retargets.push((decl, edit)),
            UdirEdit::RefuseVisibility { .. } => return None,
            UdirEdit::Pair { .. } => {}
        }
    }
    let using_only = !retargets.is_empty();
    if using_only
        && !rows.iter().any(|row| {
            (row.id == row.terminal
                && spell::checked_using(ast, ast.written_refs.get(row.id), row.body.is_some()))
                || (matches!(row.proposal, Proposal::Spell { side: Side::S, .. })
                    && spell::function_or_variable_declarator(ast, row.terminal))
        })
    {
        return None;
    }
    Some((retargets, using_only))
}

/// Sets up the plan's exact projection for retained spelling queries. With
/// certified retargets the projection is available to checked using-declarators.
/// An incomplete payload is a map error; a refusal leaves the existing cure.
type PlanProof<'u> = (
    Result<RequalSession<'u, 'static>, SplitSegmentRefusal>,
    bool,
    Option<(WrittenRefId, Site, Vec<u8>)>,
);

/// The plan's session on the claim [`scoped_session`] picks, whether it is
/// on A8, and the guarded pair's required nomination.
fn plan_session<'u>(
    unit: &'u Unit<'u>,
    (openings, pp): (&[(DeclId, Option<&RootSegments>)], &'u PpRecord),
    (old_root, new_root): (Symbol, Symbol),
    projection: Option<&Projection>,
    additions: &[AddedUsingDirective<'_>],
    guarded: Option<GuardedPair<'_>>,
) -> PlanProof<'u> {
    let required = std::cell::RefCell::new(None);
    let build = |options: &PlacementOptions| {
        if let Some(guard) = guarded {
            let projection = projection.expect("guarded pair built projection");
            let roots = (old_root, new_root);
            let (session, pair) =
                guarded_pair_session(unit, projection, roots, additions, guard, options);
            *required.borrow_mut() = Some(pair);
            session
        } else {
            project(unit, openings, pp, new_root, projection, additions, options)
        }
    };
    let segments = projection.map_or(&[][..], |p| p.segments.as_slice());
    let certify =
        |session: &RequalSession<'_, '_>| certify_session(unit, session, segments, additions);
    let (session, observed) = scoped_session(unit, build, certify);
    (session, observed, required.into_inner())
}

thread_local! {
    // Throwaway: why the last asked session does not exist.
    pub(super) static NO_SESSION: std::cell::Cell<&'static str> = const { std::cell::Cell::new("-") };
}

fn none_786<T>(why: &'static str) -> Option<T> {
    NO_SESSION.with(|l| l.set(why));
    None
}

pub(super) fn session<'u>(
    unit: &'u Unit<'u>,
    rule: &MigrateRule,
    world: &World<'u>,
    rows: &[Row],
    (after_image, kept_rooted): (&AfterImage, &[(DeclId, Vec<DeclId>)]),
    allow_covered_nominations: bool,
) -> Result<Option<PlanSession<'u>>, String> {
    let ([old_root], [new_root]) = (rule.from.as_slice(), rule.to.as_slice()) else {
        return Ok(none_786("several_components"));
    };
    let (Some(openings), Some(pp), Ok(old_root), Ok(new_root)) = (
        world.retained_openings(),
        unit.pp_record(),
        std::str::from_utf8(old_root),
        std::str::from_utf8(new_root),
    ) else {
        return Ok(none_786("no_openings_or_record"));
    };
    let ast = unit.ast();
    if rows.iter().any(|row| {
        matches!(row.proposal, Proposal::Reroot | Proposal::Spell { .. })
            && ast.written_refs.get(row.terminal).role == RefRole::NamespaceAlias
    }) {
        return Ok(none_786("row_is_an_alias"));
    }
    let old_root = ast.symbols().intern(old_root);
    let Some((retargets, using_only)) = collect_retargets(unit, rows, after_image) else {
        return Ok(none_786("retargets_unknown"));
    };
    NO_SESSION.with(|l| l.set(if using_only { "directive_retargets" } else { "-" }));
    let refuse = |reason| {
        (!using_only).then_some(PlanSession {
            proof: Err(reason),
            using_only,
            retained_nominations: Vec::new(),
            guarded_pair: None,
        })
    };
    let new_root = ast.symbols().intern(new_root);
    let guarded =
        allow_covered_nominations.then(|| single_nested_guarded_pair(unit, after_image)).flatten();
    let projection = if world.has_wrapped_openings() || guarded.is_some() {
        match Projection::from_openings(unit, &openings) {
            Ok(projection) => {
                check_coverage(&projection.edited, &projection.segments)?;
                Some(projection)
            }
            Err(refusal) => return Ok(refuse(refusal)),
        }
    } else {
        None
    };
    let boundaries = projection.as_ref().map(|p| &p.pair_boundaries);
    let additions = match added_directives(
        unit,
        after_image,
        boundaries,
        guarded.map(|(guard_decl, _, _, _, _)| guard_decl),
    ) {
        Ok(additions) => additions,
        Err(refusal) => return Ok(refuse(refusal)),
    };
    let roots = (old_root, new_root);
    let (session, observed, guarded_pair) =
        plan_session(unit, (&openings, pp), roots, projection.as_ref(), &additions, guarded);
    let segments = projection.as_ref().map_or(&[][..], |p| p.segments.as_slice());
    let certify =
        |session: &RequalSession<'_, '_>| certify_session(unit, session, segments, &additions);
    let session = match session {
        Ok(session) => session,
        Err(refusal) => return Ok(refuse(refusal)),
    };
    let Some(retargeted) = udir::certified_retargets(unit, &session, &retargets) else {
        return Ok(none_786("retargets_not_certified"));
    };
    // The directive writer emits certified retargets directly from this image.
    // The remaining rows depend on exact replacement claims from the caller.
    let retained_nominations: Vec<_> = session
        .respelled_directives()
        .into_iter()
        .filter(|id| {
            !retargeted.contains(id) && guarded_pair.as_ref().is_none_or(|(row, _, _)| row != id)
        })
        .collect();
    // A split projection may assume that an existing nomination is rooted.
    // An active rooted pair, a rooted follower, or the whole respelling of a
    // wholly moved nominee (WP-263) can supply that edit. The
    // caller checks its exact replacement claim before using this pass's
    // declarator spellings.
    if let Some(directive) = retained_nominations.iter().copied().find(|&id| {
        !allow_covered_nominations
            || required_nomination(unit, &session, after_image, kept_rooted, id).is_none()
    }) {
        return Ok(refuse(SplitSegmentRefusal {
            segment: None,
            opening: None,
            boundary: None,
            decl: super::super::holder::using_directive_of(ast, directive),
            reason: RequalReason::DirectiveNomination,
        }));
    }
    if !certify_scoped(unit, &session, observed, certify) {
        return Ok(refuse(SplitSegmentRefusal {
            segment: None,
            opening: None,
            boundary: None,
            decl: None,
            reason: RequalReason::NoEvidence,
        }));
    }
    Ok(Some(PlanSession { proof: Ok(session), using_only, retained_nominations, guarded_pair }))
}

fn certify_session(
    unit: &Unit<'_>,
    session: &RequalSession<'_, '_>,
    segments: &[OpeningWrapSegment],
    additions: &[AddedUsingDirective<'_>],
) -> bool {
    if (!session.split_cut_assumed_external_macros().is_none()
        || !session.split_cut_assumed_observed_arms().is_none())
        && segments
            .iter()
            .flat_map(|s| [s.start, s.end])
            .flatten()
            .any(|at| unit.placement_withheld(at))
    {
        return false;
    }
    if (!session.directive_assumed_external_macros().is_none()
        || !session.directive_assumed_observed_arms().is_none())
        && additions.iter().any(|d| unit.placement_withheld(d.at))
    {
        return false;
    }
    let split_closed = unit.certify_placement(
        || {
            segments
                .iter()
                .map(|segment| split_cut_keys(unit, segment))
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default()
                .into_iter()
                .flatten()
                .collect()
        },
        session.split_cut_assumed_external_macros(),
        session.split_cut_assumed_observed_arms(),
    );
    let directives_closed = unit.certify_placement(
        || {
            additions
                .iter()
                .map(|directive| directive_key(unit, directive))
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default()
        },
        session.directive_assumed_external_macros(),
        session.directive_assumed_observed_arms(),
    );
    split_closed && directives_closed
}

fn split_cut_keys(
    unit: &Unit<'_>,
    segment: &OpeningWrapSegment,
) -> Option<Vec<slip_model::Digest>> {
    use slip_kiln::placement_checks::location;
    use slip_model::{hash::content_digest, wire::Encoder};

    let open = unit.ast().decl_extents.get(segment.opening)?.full.lo;
    [segment.start, segment.end]
        .into_iter()
        .enumerate()
        .filter_map(|(edge, at)| {
            at.map(|at| {
                let mut enc = Encoder::new();
                enc.u8(1);
                location(unit, &mut enc, open)?;
                location(unit, &mut enc, at)?;
                enc.bool(edge == 0);
                enc.bool(segment.side == SplitSide::Moved);
                Some(content_digest(&enc.into_bytes()))
            })
        })
        .collect()
}

fn directive_key(
    unit: &Unit<'_>,
    directive: &AddedUsingDirective<'_>,
) -> Option<slip_model::Digest> {
    use slip_kiln::placement_checks::location;
    use slip_model::{hash::content_digest, wire::Encoder};

    let mut enc = Encoder::new();
    enc.u8(2);
    location(unit, &mut enc, directive.at)?;
    enc.bool(directive.rooted);
    enc.u8(match directive.at_boundary {
        None => 0,
        Some(BoundarySide::EndsSegment) => 1,
        Some(BoundarySide::StartsSegment) => 2,
    });
    for path in [directive.written, directive.target] {
        enc.count(path.len());
        for &name in path {
            enc.str(unit.ast().symbols().as_str(name));
        }
    }
    Some(content_digest(&enc.into_bytes()))
}

/// The exact tier-zero edit the plan must emit to cover a Kiln assumption.
pub(super) fn required_nomination(
    unit: &Unit<'_>,
    session: &RequalSession<'_, '_>,
    image: &AfterImage,
    kept_rooted: &[(DeclId, Vec<DeclId>)],
    id: WrittenRefId,
) -> Option<(Site, Vec<u8>)> {
    if let Some((site, path)) = moved_nomination(unit, session, image, kept_rooted, id) {
        return Some((site, rooted_spelling(unit, &path)?));
    }
    let ast = unit.ast();
    let row = ast.written_refs.get(id);
    let decl = super::super::holder::using_directive_of(ast, id)?;
    let target = ast.using_target(decl)?;
    match image.get(&decl).map(|a| &a.edit) {
        Some(UdirEdit::Pair { file: pair_file, rooted: true, old_site: None, .. })
            if plain_nomination_site(unit, row).is_some_and(|(file, ..)| file == *pair_file) => {}
        None if rooted_follower(session, kept_rooted, decl, target) => {}
        _ => return None,
    }
    let site = plain_nomination_site(unit, row)?;
    // One replaced component: Kiln's keep-as-written verdict (WP-5408) is
    // given only for `replaced == 0`, so every `Err` is no nomination.
    let path = respell_admissible(session, id, 1, NsRef::Real(target), true).ok()?;
    Some((site, rooted_spelling(unit, &path)?))
}

/// A follower has no second leg. Its retained spelling must keep all
/// contents the directive nominated before the split.
fn rooted_follower(
    session: &RequalSession<'_, '_>,
    kept_rooted: &[(DeclId, Vec<DeclId>)],
    decl: DeclId,
    target: DeclId,
) -> bool {
    kept_rooted.iter().any(|(directive, _)| *directive == decl)
        && matches!(session.split_nominee_emptiness(target), Ok(SplitNomineeEmptiness::Empty))
}

/// WP-263: a written directive with no edit in the plan (neither a pair nor
/// a rooted follower) whose nominee moves whole. The session reads it as
/// nominating the moved namespace, so its required edit is the whole written
/// nomination respelled to that namespace (`using namespace sys::fs;` to
/// `using namespace ::acme::sys::fs;`). Only Kiln's proof that nothing of the
/// nominee stays in the retained part (`split_retained_emptiness` is
/// `Ok(Empty)`) admits it, and only Kiln's certified spelling of the whole
/// nomination is written. A nomination not written as contiguous tier-0 file
/// text ([`udir::written_nomination`]) has no such edit. Answers the edit's
/// site and the rooted path; the claim for the site writes the same path
/// ([`super::spell::moved_nomination_spelling`]).
pub(super) fn moved_nomination(
    unit: &Unit<'_>,
    session: &RequalSession<'_, '_>,
    image: &AfterImage,
    kept_rooted: &[(DeclId, Vec<DeclId>)],
    id: WrittenRefId,
) -> Option<(Site, Vec<Symbol>)> {
    let ast = unit.ast();
    let decl = super::super::holder::using_directive_of(ast, id)?;
    let nominee = ast.using_target(decl)?;
    if image.contains_key(&decl)
        || rooted_follower(session, kept_rooted, decl, nominee)
        || !matches!(session.split_retained_emptiness(nominee), Ok(SplitNomineeEmptiness::Empty))
    {
        return None;
    }
    // Every written component is replaced (at least one), so Kiln's
    // keep-as-written verdict (`replaced == 0`) cannot answer here.
    let written = udir::written_nomination(unit, id)?;
    let replaced = u8::try_from(written.names.len()).ok()?;
    let path = respell_admissible_projected(session, id, replaced, true).ok()?;
    let FileRange { file, lo, hi, .. } = written.whole;
    (!path.is_empty()).then_some(((file, lo, hi), path))
}

/// `::a::b` for a non-empty path.
fn rooted_spelling(unit: &Unit<'_>, path: &[Symbol]) -> Option<Vec<u8>> {
    if path.is_empty() {
        return None;
    }
    let mut spelling = Vec::new();
    for component in path {
        spelling.extend_from_slice(b"::");
        spelling.extend_from_slice(component.as_str(unit.ast().symbols()).as_bytes());
    }
    Some(spelling)
}

#[cfg(test)]
pub(super) mod tests {
    use slip_kiln::ParseOptions;
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::source::Span;
    use slip_kiln::tree::Tree;
    use slip_model::edits::tiers;
    use slip_model::hash::content_digest;
    use slip_model::migrate_survey::DirectiveAfter;
    use slip_model::transform::Ownership;
    use slip_model::{FileRef, Piece};

    use super::*;
    use crate::case_scratch::Scratch;
    use crate::relocate::blocks::{MigrateClaimBuilder, build_root_segments};
    use crate::relocate::requalify::udir::Applied;
    use crate::relocate::wrap::WrapRun;

    #[test]
    fn wp499_withheld_file_refuses_a5_split_and_directive_sessions() {
        check_withheld_sessions(
            "#ifndef PATH_MAX\n#define PATH_MAX 4096\n#endif\nconstexpr int size = PATH_MAX;\n",
            &PlacementOptions::with_a5_allowlist(["PATH_MAX"]),
            false,
        );
    }

    #[test]
    fn wp499_withheld_file_refuses_a6_split_and_directive_sessions() {
        check_withheld_sessions(
            "#include \"before.h\"\n",
            &PlacementOptions::default().with_a6_observed_configurations(true),
            true,
        );
    }

    fn check_withheld_sessions(prefix: &str, placement: &PlacementOptions, a6: bool) {
        use slip_kiln::placement_checks::{Closed, Policy};

        let source = format!("{prefix}namespace legacy {{\nint move();\nint stay();\n}}\n");
        let header = b"#ifdef A6_SCOPE\n#define WRAP namespace hidden {\nWRAP\n#undef WRAP\n\
            #define WRAP }\nWRAP\n#undef WRAP\n#endif\n";
        let scratch = Scratch::in_test_root_or_temp("wp499-session").unwrap();
        let tree =
            Tree::new(&scratch, "case", &[("main.cpp", source.as_bytes()), ("before.h", header)])
                .unwrap();
        let observer = tree.observer("main.cpp", "c++20", &[]);
        let query = |policy: Policy<'_>, expected: bool| {
            let mut opts = ParseOptions::default();
            opts.written = true;
            opts.pp_record = true;
            opts.placement = Some(placement);
            opts.placement_checks = Some(&policy);
            let (_, result) = tree
                .parse(&observer, &opts, |unit| {
                    let ast = unit.ast();
                    let sm = unit.sm();
                    let pp = unit.pp_record().unwrap();
                    let opening = ast.namespace_defs().next().unwrap().decl;
                    let acme = ast.symbols().intern("acme");
                    let at = |decl| {
                        sm.loc(
                            unit.main_file().unwrap(),
                            u32::try_from(source.find(decl).unwrap()).unwrap(),
                        )
                    };
                    let cut = at("int stay");
                    let segments = [
                        OpeningWrapSegment {
                            opening,
                            start: None,
                            end: Some(cut),
                            side: SplitSide::Moved,
                        },
                        OpeningWrapSegment {
                            opening,
                            start: Some(cut),
                            end: None,
                            side: SplitSide::Retained,
                        },
                    ];
                    let split = RequalSession::with_split_segments_options(
                        ast,
                        sm,
                        pp,
                        &[opening],
                        &segments,
                        acme,
                        &[],
                        placement,
                    )
                    .unwrap();
                    assert_eq!(split.split_cut_assumed_external_macros().is_none(), a6);
                    assert_eq!(split.split_cut_assumed_observed_arms().is_none(), !a6);
                    assert_eq!(certify_session(unit, &split, &segments, &[]), expected);

                    // No split here, so the directive must independently check its file.
                    let additions = [AddedUsingDirective {
                        at: at("int move"),
                        written: &[acme],
                        rooted: true,
                        target: &[acme],
                        at_boundary: None,
                    }];
                    let directive = RequalSession::with_retained_openings_options(
                        ast,
                        sm,
                        pp,
                        &[opening],
                        acme,
                        &additions,
                        placement,
                    )
                    .unwrap();
                    assert_eq!(directive.directive_assumed_external_macros().is_none(), a6);
                    assert_eq!(directive.directive_assumed_observed_arms().is_none(), !a6);
                    assert_eq!(certify_session(unit, &directive, &[], &additions), expected);
                    unit.take_placement_discovery().checks
                })
                .unwrap();
            result.unwrap()
        };
        let mut closed = Closed::default();
        if a6 {
            // Close only arms from the earlier header. The excluded reader
            // ties the cut's own file, leaving all these waivers available.
            let checks = query(Policy::Discover, true);
            assert!(!checks.is_empty());
            for (key, check) in checks {
                assert!(check.names.is_empty() && !check.arms.is_empty());
                assert!(check.arms.iter().all(|arm| arm.file.ends_with("/before.h")));
                closed.arms.insert(key, check.arms);
            }
        }
        query(Policy::Checked(&closed), true);
        closed.withheld_files.insert(observer.main.path.clone());
        query(Policy::Checked(&closed), false);
    }

    #[test]
    fn wp426_rule_m_projects_an_empty_retained_header() {
        use crate::relocate::blocks::{MacroRootCut, RootSegment};
        use crate::relocate::requalify::Side;

        const SOURCE: &str = "#define OPEN namespace legacy { namespace detail {\n\
            #define CLOSE } }\n\
            OPEN\nint move_me;\nCLOSE\n";
        let scratch = Scratch::in_test_root_or_temp("wp426-cut-plan").unwrap();
        let tree = Tree::new(&scratch, "case", &[("a.cpp", SOURCE.as_bytes())]).unwrap();
        let observer = tree.observer("a.cpp", "c++20", &[]);
        let mut opts = ParseOptions::default();
        opts.written = true;
        opts.pp_record = true;
        let (_, result) = tree
            .parse(&observer, &opts, |unit| {
                let ast = unit.ast();
                let sm = unit.sm();
                let mut defs = ast.namespace_defs();
                let root = defs.next().unwrap().decl;
                let inner = defs.next().unwrap().decl;
                let chain = slip_kiln::openings::reopen_chain(unit, root, inner).unwrap();
                assert_ne!(chain[0].lbrace, chain[1].lbrace);
                let file = unit.main_file().unwrap();
                let at = SOURCE.find("int move_me").unwrap() as u32;
                let end = SOURCE.rfind("CLOSE").unwrap() as u32;
                let placement = unit.placement_admissible(file, at).unwrap();
                assert_eq!(placement.opening, inner);
                let mut segments =
                    build_root_segments(file, u64::from(at), u64::from(end), vec![]).unwrap();
                segments
                    .segments
                    .insert(0, RootSegment { lo: u64::from(at), hi: u64::from(at), side: Side::S });
                segments.first_cut = Some(MacroRootCut {
                    at: sm.loc(file, at),
                    proposed: false,
                    openings: vec![root, inner],
                });
                let projection =
                    Projection::from_openings(unit, &[(root, Some(&segments))]).unwrap();
                assert_eq!(projection.edited, [root, inner]);
                let acme = ast.symbols().intern("acme");
                RequalSession::with_split_segments(
                    ast,
                    sm,
                    unit.pp_record().unwrap(),
                    &projection.edited,
                    &projection.segments,
                    acme,
                    &[],
                )
                .unwrap();
            })
            .unwrap();
        result.expect("Kiln parsed the macro cut fixture");
    }

    #[test]
    fn wp446_anonymous_wrap_refuses_an_unplaced_member() {
        let member = UnplacedMember { opening: DeclId::new(1), decl: DeclId::new(2) };
        assert_eq!(
            require_placed_members(&[member]),
            Err(SplitSegmentRefusal {
                segment: None,
                opening: Some(member.opening),
                boundary: None,
                decl: Some(member.decl),
                reason: RequalReason::NoEvidence,
            })
        );
        assert_eq!(require_placed_members(&[]), Ok(()));
    }

    pub(in crate::relocate::requalify) fn with_renamed_second_root(
        name: &str,
        source: &[u8],
        check: impl FnOnce(&Unit<'_>, &MigrateRule, &World<'_>, DeclId) + Send,
    ) {
        let scratch = Scratch::in_test_root_or_temp(name).unwrap();
        let tree = Tree::new(&scratch, "projection", &[("main.cpp", source)]).unwrap();
        let observer = tree.observer("main.cpp", "c++17", &[]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let (_, ran) = tree
            .parse(&observer, &opts, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let sm = unit.sm();
                let file = unit.main_file().unwrap();
                let source = FileRef {
                    path: unit.real_path(file).unwrap().to_vec(),
                    size: source.len() as u64,
                    content: content_digest(source),
                };
                let own = Ownership {
                    owned: vec![source.path.clone()],
                    readonly: vec![],
                    rebuilt: vec![],
                };
                let root = ast.namespace_defs().filter(|def| def.parent == ast.tu).nth(1).unwrap();
                let name = root.name.unwrap();
                let offset = |at| u64::from(sm.offset_of(at).unwrap().1);
                let mut builder = MigrateClaimBuilder::new();
                builder
                    .push_replace(
                        file,
                        offset(name.lo),
                        offset(name.hi),
                        vec![Piece::Literal(b"mason".to_vec())],
                        vec![],
                        tiers::T0,
                        None,
                        &|id| (id == file).then(|| source.clone()),
                    )
                    .unwrap();
                let rule = MigrateRule::parse("legacy", "mason").unwrap();
                let world = World::build(unit, &rule, &own, &builder).unwrap();
                check(unit, &rule, &world, root.decl);
            })
            .unwrap();
        ran.expect("Kiln parsed the directive fixture");
    }

    /// WP-5160 and `spec/migrate.md` §11.4: the retained declarator proof
    /// needs the directive's certified respelling in the plan payload.
    #[test]
    fn wp448_refuses_a_projection_requiring_a_written_directive_edit() {
        const SOURCE: &[u8] = b"namespace legacy { namespace sys { int stays(); } }
namespace legacy { namespace sys { } }
using namespace legacy;
using namespace sys;
using namespace legacy::sys;
";
        with_renamed_second_root("wp448-retained-directive", SOURCE, |unit, rule, world, root| {
            let ast = unit.ast();
            let sm = unit.sm();
            let file = unit.main_file().unwrap();
            let offset = |at| sm.offset_of(at).unwrap().1;
            let unpaired = session(unit, rule, world, &[], (&AfterImage::new(), &[]), true);
            assert!(unpaired.unwrap().unwrap().for_spelling(false).unwrap().is_ok());

            let mut directives = ast
                .written_refs
                .iter()
                .filter_map(|(id, row)| (row.role == RefRole::UsingDirective).then_some(id));
            let first = ast.written_refs.get(directives.next().unwrap()).enclosing.unwrap();
            let second = directives.next().unwrap();
            let row = ast.written_refs.get(second);
            let follower = row.enclosing.unwrap();
            let qualified = ast.written_refs.get(directives.next().unwrap());
            let semi = ast.decl_extents.get(first).unwrap().semi().unwrap();
            let path = vec![ast.symbols().intern("mason")];
            let added = added_directive(unit, first, file, u64::from(offset(semi.hi)), &path, None)
                .unwrap();
            let proof = RequalSession::with_retained_openings(
                ast,
                sm,
                unit.pp_record().unwrap(),
                &[root],
                path[0],
                &[added],
            )
            .unwrap();
            assert_eq!(proof.respelled_directives(), [second]);
            let root_pair = Applied {
                after: DirectiveAfter::Pair,
                edit: UdirEdit::Pair {
                    file,
                    at: u64::from(offset(semi.hi)),
                    semi_lo: u64::from(offset(semi.lo)),
                    path,
                    pieces: vec![],
                    subjects: vec![],
                    rooted: false,
                    old_site: None,
                },
            };
            let mut image = AfterImage::from([(first, root_pair.clone())]);
            let plan = session(unit, rule, world, &[], (&image, &[]), true).unwrap().unwrap();
            let refusal = plan.for_spelling(false).unwrap().unwrap_err();
            assert_eq!(refusal.reason, RequalReason::DirectiveNomination);
            assert_eq!(refusal.decl, Some(follower));

            let rooted_followers = [(follower, vec![first])];
            let plan = session(unit, rule, world, &[], (&image, &rooted_followers), true)
                .unwrap()
                .unwrap();
            let session = plan.for_spelling(false).unwrap().unwrap();
            let range = (file, offset(row.range.lo), offset(row.range.hi));
            assert_eq!(plain_nomination_site(unit, row), Some(range));
            assert!(plain_nomination_site(unit, qualified).is_none());
            assert_eq!(
                required_nomination(unit, session, &image, &rooted_followers, second),
                Some((range, b"::legacy::sys".to_vec()))
            );

            let old_site = FileRange { file, lo: range.1, hi: range.2, tier: Tier::File };
            for (rooted, old_site, expected) in
                [(true, None, true), (false, None, false), (true, Some(old_site), false)]
            {
                let mut pair = root_pair.clone();
                let UdirEdit::Pair { rooted: actual, old_site: site, .. } = &mut pair.edit else {
                    unreachable!("fixture constructs a directive pair")
                };
                *actual = rooted;
                *site = old_site;
                image.insert(follower, pair);
                let covered = required_nomination(unit, session, &image, &[], second);
                assert_eq!(covered.is_some(), expected, "rooted={rooted}, old site {old_site:?}");
            }
        });
    }

    /// WP-263 and `spec/migrate.md` §11.5: a directive whose nominee moves
    /// whole is respelled whole only while the plan has no edit of its own
    /// for it. A directive the plan pairs keeps the pair's requirement.
    #[test]
    fn wp263_moved_nomination_needs_a_directive_the_plan_leaves_alone() {
        const SOURCE: &[u8] = b"namespace legacy { int stays(); }
namespace legacy { namespace fs { int h(); } }
using namespace legacy::fs;
";
        with_renamed_second_root("wp263-moved-nomination", SOURCE, |unit, rule, world, _| {
            let ast = unit.ast();
            let plan =
                session(unit, rule, world, &[], (&AfterImage::new(), &[]), true).unwrap().unwrap();
            let session = plan.for_spelling(false).unwrap().unwrap();
            let [id] = plan.retained_nominations[..] else {
                panic!("one respelled directive: {:?}", plan.retained_nominations)
            };
            let directive = ast.written_refs.get(id).enclosing.unwrap();
            let fs = ast.using_target(directive).unwrap();
            assert_eq!(session.split_retained_emptiness(fs), Ok(SplitNomineeEmptiness::Empty));
            let (_, path) = moved_nomination(unit, session, &AfterImage::new(), &[], id).unwrap();
            let path: Vec<_> = path.iter().map(|part| part.as_str(ast.symbols())).collect();
            assert_eq!(path, ["mason", "fs"]);

            let file = unit.main_file().unwrap();
            let pair = Applied {
                after: DirectiveAfter::Pair,
                edit: UdirEdit::Pair {
                    file,
                    at: 0,
                    semi_lo: 0,
                    path: vec![ast.symbols().intern("mason")],
                    pieces: vec![],
                    subjects: vec![],
                    rooted: false,
                    old_site: None,
                },
            };
            let image = AfterImage::from([(directive, pair)]);
            assert_eq!(moved_nomination(unit, session, &image, &[], id), None);
            assert_eq!(required_nomination(unit, session, &image, &[], id), None);
        });
    }

    /// WP-448 and `spec/migrate.md` §11.4: the pair planner's exact-site
    /// projection supplies no edits to existing directives. Kiln can only
    /// project `sys` here by giving it a rooted nomination, so leave the
    /// pair on the ordinary fallback path.
    #[test]
    fn wp448_pair_projection_refuses_an_unwritten_retained_nomination() {
        const SOURCE: &[u8] = b"namespace legacy { namespace sys { int stays(); } }
namespace legacy {
using namespace sys;
namespace sys { int moves(); }
}
";
        with_renamed_second_root("wp448-pair-projection", SOURCE, |unit, _rule, world, _root| {
            let new_root = unit.ast().symbols().intern("mason");
            assert!(namespace_projection(unit, world, new_root).is_none());
        });
    }

    #[test]
    fn m4_retarget_session_is_scoped_to_checked_using() {
        use crate::relocate::requalify::rows::RowClass;

        const SOURCE: &[u8] = b"namespace legacy {
namespace keep { int stays(); }
}
namespace legacy {
namespace detail {
enum class E { One = 1 };
constexpr E operator~(E value) { return value; }
}
namespace moving { int marker() { return 0; } }
}
using namespace legacy::moving;
namespace api { using ::legacy::detail::operator~; }
";
        with_renamed_second_root("m4-retarget-using-only", SOURCE, |unit, rule, world, _root| {
            let ast = unit.ast();
            let sm = unit.sm();
            let file = unit.main_file().unwrap();
            let offset = |at| u64::from(sm.offset_of(at).unwrap().1);
            let dir_ref = ast
                .written_refs
                .iter()
                .find_map(|(id, row)| (row.role == RefRole::UsingDirective).then_some(id))
                .unwrap();
            let dir_decl = ast.written_refs.get(dir_ref).enclosing.unwrap();
            let QualLink::Entry(leader) = ast.written_refs.get(dir_ref).qualifier.link() else {
                panic!("expected qualified directive legacy::moving");
            };
            let leader_range = ast.written_refs.get(leader).range;
            let retarget = Applied {
                after: DirectiveAfter::Retarget,
                edit: UdirEdit::Retarget {
                    file,
                    lo: offset(leader_range.lo),
                    hi: offset(leader_range.hi),
                    pieces: vec![Piece::Identifier { text: b"mason".to_vec(), key: None }],
                    pair: None,
                },
            };
            let image = AfterImage::from([(dir_decl, retarget)]);

            // Without a checked using-declarator row, a retarget-bearing image
            // supplies no retained session.
            assert!(session(unit, rule, world, &[], (&image, &[]), true).unwrap().is_none());

            let using_id = ast
                .written_refs
                .iter()
                .find_map(|(id, row)| (row.role == RefRole::UsingDecl).then_some(id))
                .unwrap();
            let using_row = Row {
                id: using_id,
                terminal: using_id,
                class: RowClass::D,
                proposal: Proposal::Prefix,
                at: None,
                site: None,
                landing: None,
                body: None,
                head: None,
                demanded: vec![],
                unseen: None,
                through: vec![],
                route_decls: vec![],
                bringers: vec![],
                past_bringer: false,
                definition_only: None,
            };
            let plan =
                session(unit, rule, world, &[using_row], (&image, &[]), true).unwrap().unwrap();
            assert!(plan.for_spelling(true).unwrap().is_ok());
            assert!(
                plan.for_spelling(false).is_none(),
                "retarget-built projection must serve only checked using-declarators"
            );
        });
    }

    /// Use the same projection and directive conversion as the renderer.
    /// Both the lead's insertion order and the edited-opening set matter.
    #[test]
    fn wp329_projection_has_the_complete_openings_and_boundary_side() {
        const HEADER: &[u8] = b"#pragma once
namespace legacy {
namespace vfs {
int moving() { return 0; }
using namespace legacy;int read() { return 0; }
int last() { return 0; }
}
}
";
        const MAIN: &[u8] =
            b"#include \"lookup.h\"\nnamespace legacy { int another() { return 0; } }\n";
        let scratch = Scratch::in_test_root_or_temp("wp329-projection").unwrap();
        let tree =
            Tree::new(&scratch, "projection", &[("main.cpp", MAIN), ("lookup.h", HEADER)]).unwrap();
        let observer = tree.observer("main.cpp", "c++17", &["-fclang-compat=19"]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let (_, result) = tree
            .parse(&observer, &opts, |unit| {
                assert_eq!(unit.errors(), 0);
                let ast = unit.ast();
                let sm = unit.sm();
                let pp = unit.pp_record().unwrap();
                let mason = ast.symbols().intern("mason");
                let mut defs = ast.namespace_defs();
                let root = defs.next().unwrap();
                let inner = defs.next().unwrap();
                let other = defs.next().unwrap();
                assert!(defs.next().is_none());
                assert_eq!(inner.parent, root.decl);
                let file = sm.offset_of(root.lbrace).unwrap().0;
                assert_ne!(unit.main_file(), Some(file));

                let members = || ast.decls.members(inner.decl);
                let read = ast.symbols().intern("read");
                let member = members().find(|&d| ast.decls.get(d).name().as_ident() == Some(read));
                let range = ast.decl_extents.get(member.unwrap()).unwrap().full;
                let offset = |loc| u64::from(sm.offset_of(loc).unwrap().1);
                let run = WrapRun {
                    lo: offset(range.lo),
                    hi: offset(range.hi),
                    extent: range,
                    openings: vec![root.decl, inner.decl],
                };
                let root_segments = build_root_segments(
                    file,
                    offset(unit.token_end(root.lbrace).unwrap()),
                    offset(root.rbrace.unwrap()),
                    vec![run],
                )
                .unwrap();
                let projection = Projection::from_openings(
                    unit,
                    &[(other.decl, None), (root.decl, Some(&root_segments))],
                )
                .unwrap();
                assert_tiling(&projection, [root.decl, inner.decl, other.decl], range);
                let decl = members().find(|&d| ast.decls.get(d).kind() == DeclKind::UsingDirective);
                let path = [mason];
                let pair = added_directive(
                    unit,
                    decl.unwrap(),
                    file,
                    offset(range.lo),
                    &path,
                    Some(&projection.pair_boundaries),
                )
                .unwrap();
                assert_eq!(pair.at_boundary, Some(BoundarySide::EndsSegment));
                assert_eq!(projection.pair_boundaries[&range.hi], BoundarySide::StartsSegment);

                let project = |segments: &[OpeningWrapSegment]| {
                    RequalSession::with_split_segments(
                        ast,
                        sm,
                        pp,
                        &projection.edited,
                        segments,
                        mason,
                        &[pair],
                    )
                };
                check_coverage(&projection.edited, &projection.segments).unwrap();
                project(&projection.segments).unwrap();
                for omitted in [root, inner] {
                    let boundary = sm.expansion_loc(omitted.namespace_kw);
                    assert_omission(&projection, omitted.decl, boundary, |segments| {
                        project(segments).unwrap_err()
                    });
                }
            })
            .unwrap();
        result.expect("Kiln parsed the projection fixture");
    }

    fn assert_tiling(projection: &Projection, [root, inner, other]: [DeclId; 3], range: Span) {
        assert_eq!(projection.edited, [root, inner, other]);
        let mut expected = Vec::new();
        for (start, end, side) in [
            (None, Some(range.lo), SplitSide::Moved),
            (Some(range.lo), Some(range.hi), SplitSide::Retained),
            (Some(range.hi), None, SplitSide::Moved),
        ] {
            for opening in [root, inner] {
                expected.push(OpeningWrapSegment { opening, start, end, side });
            }
        }
        expected.push(OpeningWrapSegment {
            opening: other,
            start: None,
            end: None,
            side: SplitSide::Moved,
        });
        assert_eq!(projection.segments, expected);
    }

    fn assert_omission(
        projection: &Projection,
        omitted: DeclId,
        boundary: Loc,
        kiln_refusal: impl FnOnce(&[OpeningWrapSegment]) -> SplitSegmentRefusal,
    ) {
        let mut missing = projection.segments.clone();
        missing.retain(|s| s.opening != omitted);
        assert_eq!(
            check_coverage(&projection.edited, &missing),
            Err(format!("split projection omits edited opening {omitted:?}"))
        );
        assert_eq!(
            kiln_refusal(&missing),
            SplitSegmentRefusal {
                segment: None,
                opening: Some(omitted),
                boundary: Some(boundary),
                decl: None,
                reason: RequalReason::UnsupportedForm,
            }
        );
    }

    #[test]
    fn guarded_pair_session_certifies_retained_declarator() {
        const SOURCE: &[u8] = b"namespace legacy { namespace detail { struct Slow { int v; }; int hash_value(Slow); Slow floorDiv(Slow, Slow); } }
namespace legacy { int moved(); }
using namespace legacy;
using namespace detail;
int detail::hash_value(Slow x) { return x.v; }
Slow detail::floorDiv(Slow a, Slow b) { return a; }
";
        with_renamed_second_root("guarded-pair-declarator", SOURCE, |unit, rule, world, _| {
            let ast = unit.ast();
            let sm = unit.sm();
            let file = unit.main_file().unwrap();
            let offset = |at| u64::from(sm.offset_of(at).unwrap().1);
            let mut directives = ast
                .written_refs
                .iter()
                .filter_map(|(id, row)| (row.role == RefRole::UsingDirective).then_some(id));
            let first = ast.written_refs.get(directives.next().unwrap()).enclosing.unwrap();
            let second_ref = directives.next().unwrap();
            let second = ast.written_refs.get(second_ref).enclosing.unwrap();
            let semi1 = ast.decl_extents.get(first).unwrap().semi().unwrap();
            let semi2 = ast.decl_extents.get(second).unwrap().semi().unwrap();
            let mason = ast.symbols().intern("mason");
            let detail = ast.symbols().intern("detail");
            let image = AfterImage::from([
                (
                    first,
                    Applied {
                        after: DirectiveAfter::Pair,
                        edit: UdirEdit::Pair {
                            file,
                            at: offset(semi1.hi),
                            semi_lo: offset(semi1.lo),
                            path: vec![mason],
                            pieces: vec![],
                            subjects: vec![],
                            rooted: false,
                            old_site: None,
                        },
                    },
                ),
                (
                    second,
                    Applied {
                        after: DirectiveAfter::PairGuarded,
                        edit: UdirEdit::Pair {
                            file,
                            at: offset(semi2.hi),
                            semi_lo: offset(semi2.lo),
                            path: vec![mason, detail],
                            pieces: vec![],
                            subjects: vec![],
                            rooted: true,
                            old_site: None,
                        },
                    },
                ),
            ]);
            let split = session(unit, rule, world, &[], (&image, &[]), true).unwrap().unwrap();
            assert!(
                split.for_spelling(false).unwrap().is_ok(),
                "guarded pair session refused: {:?}",
                split.for_spelling(false)
            );
            let (row, _, spelling) = split.guarded_pair.unwrap();
            assert_eq!(row, second_ref);
            assert_eq!(spelling, b"::legacy::detail");
        });
    }
}
