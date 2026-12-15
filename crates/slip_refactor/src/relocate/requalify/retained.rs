//! A retained declarator query over W1's opening segments and U1's added directives.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl_extents::DeclExtent;
use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::ns_lookup::{
    NamespaceLookupAt, NsRef, SplitNomineeEmptiness, SplitSegment,
};
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole, WrittenRef, WrittenRefId};
use slip_kiln::kiln::requal::{
    AddedUsingDirective, BoundarySide, OpeningWrapSegment, RequalReason, RequalSession,
    SplitSegmentRefusal, SplitSide, UnplacedMember, respell_admissible,
};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::kiln::source::{FileId, Loc};
use slip_kiln::ranges::{FileRange, Tier, token_range_or_why};
use slip_model::migrate::MigrateRule;

use super::rows::{Proposal, Row, Site};
use super::udir::{AfterImage, PAIR_ORDER, UdirEdit};
use super::world::World;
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

/// Certifies a macro-opened root before the mapper publishes any cuts.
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
    let session = RequalSession::with_split_segments_options(
        ast,
        unit.sm(),
        pp,
        &projection.edited,
        &projection.segments,
        ast.symbols().intern(name),
        &[],
        unit.placement_options(),
    )
    .map_err(|refusal| format!("split_projection:{:?}", refusal.reason))?;
    require_placed_members(session.unplaced_members())
        .map_err(|refusal| format!("split_projection:{:?}", refusal.reason))?;
    if !certify_session(unit, &session, &projection.segments, &[]) {
        return Err("split_projection:NoEvidence".to_owned());
    }
    Ok(())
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
    let session = RequalSession::with_split_segments_options(
        ast,
        unit.sm(),
        record,
        &projection.edited,
        &projection.segments,
        ast.symbols().intern(path),
        &[],
        unit.placement_options(),
    )?;
    require_placed_members(session.unplaced_members())?;
    if !certify_session(unit, &session, &projection.segments, &[]) {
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

type Proof<'u> = Result<RequalSession<'u, 'static>, SplitSegmentRefusal>;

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

/// Sets up the plan's exact projection for retained declarator queries. Directive
/// or alias replacements are outside the added-directive API. An incomplete
/// payload is a map error; a Kiln refusal leaves the existing cure available.
pub(super) fn session<'u>(
    unit: &'u Unit<'u>,
    rule: &MigrateRule,
    world: &World<'u>,
    rows: &[Row],
    (after_image, kept_rooted): (&AfterImage, &[(DeclId, Vec<DeclId>)]),
    allow_covered_nominations: bool,
) -> Result<Option<Proof<'u>>, String> {
    let ([_], [new_root]) = (rule.from.as_slice(), rule.to.as_slice()) else {
        return Ok(None);
    };
    let (Some(openings), Some(pp), Ok(new_root)) =
        (world.retained_openings(), unit.pp_record(), std::str::from_utf8(new_root))
    else {
        return Ok(None);
    };
    let ast = unit.ast();
    let sm = unit.sm();
    if rows.iter().any(|row| {
        matches!(row.proposal, Proposal::Reroot | Proposal::Spell { .. })
            && ast.written_refs.get(row.terminal).role == RefRole::NamespaceAlias
    }) {
        return Ok(None);
    }
    let new_root = ast.symbols().intern(new_root);
    let projection = if world.has_wrapped_openings() {
        match Projection::from_openings(unit, &openings) {
            Ok(projection) => {
                check_coverage(&projection.edited, &projection.segments)?;
                Some(projection)
            }
            Err(refusal) => return Ok(Some(Err(refusal))),
        }
    } else {
        None
    };
    let boundaries = projection.as_ref().map(|p| &p.pair_boundaries);
    let mut additions = Vec::new();
    for (&decl, applied) in after_image {
        let UdirEdit::Pair { file, at, path, .. } = &applied.edit else { return Ok(None) };
        let directive = match added_directive(unit, decl, *file, *at, path, boundaries) {
            Ok(directive) => directive,
            Err(refusal) => return Ok(Some(Err(refusal))),
        };
        additions.push((decl, directive));
    }
    // Same insertion order as `claims::write_directive_edits` at one position.
    additions.sort_unstable_by_key(|(decl, _)| *decl);
    let additions: Vec<_> = additions.into_iter().map(|(_, directive)| directive).collect();
    let options = unit.placement_options();
    let result = if let Some(projection) = &projection {
        RequalSession::with_split_segments_options(
            ast,
            sm,
            pp,
            &projection.edited,
            &projection.segments,
            new_root,
            &additions,
            options,
        )
    } else {
        let mut roots: Vec<_> = openings.into_iter().map(|(root, _)| root).collect();
        roots.sort_unstable();
        RequalSession::with_retained_openings_options(
            ast, sm, pp, &roots, new_root, &additions, options,
        )
        .map_err(|reason| SplitSegmentRefusal {
            segment: None,
            opening: None,
            boundary: None,
            decl: None,
            reason,
        })
    };
    // A split projection may assume that an existing nomination is rooted.
    // An active rooted pair or a rooted follower can supply that edit. The
    // caller checks its exact replacement claim before using this pass's
    // declarator spellings.
    if let Ok(session) = &result
        && let Some(directive) = session.respelled_directives().into_iter().find(|&id| {
            !allow_covered_nominations
                || required_nomination(unit, session, after_image, kept_rooted, id).is_none()
        })
    {
        return Ok(Some(Err(SplitSegmentRefusal {
            segment: None,
            opening: None,
            boundary: None,
            decl: ast.written_refs.get(directive).enclosing,
            reason: RequalReason::DirectiveNomination,
        })));
    }
    if let Ok(session) = &result {
        let segments = projection.as_ref().map_or(&[][..], |p| p.segments.as_slice());
        if !certify_session(unit, session, segments, &additions) {
            return Ok(Some(Err(SplitSegmentRefusal {
                segment: None,
                opening: None,
                boundary: None,
                decl: None,
                reason: RequalReason::NoEvidence,
            })));
        }
    }
    Ok(Some(result))
}

fn certify_session(
    unit: &Unit<'_>,
    session: &RequalSession<'_, '_>,
    segments: &[OpeningWrapSegment],
    additions: &[AddedUsingDirective<'_>],
) -> bool {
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
    let ast = unit.ast();
    let row = ast.written_refs.get(id);
    let decl = row.enclosing?;
    let (file, lo, hi) = plain_nomination_site(unit, row)?;
    let target = ast.using_target(decl)?;
    match image.get(&decl).map(|a| &a.edit) {
        Some(UdirEdit::Pair { file: pair_file, rooted: true, old_site: None, .. })
            if *pair_file == file => {}
        // A follower has no second leg. Its retained spelling must keep all
        // contents the directive nominated before the split.
        None if kept_rooted.iter().any(|(directive, _)| *directive == decl)
            && matches!(
                session.split_nominee_emptiness(target),
                Ok(SplitNomineeEmptiness::Empty)
            ) => {}
        _ => return None,
    }
    let path = respell_admissible(session, id, 1, NsRef::Real(target), true).ok()?;
    if path.is_empty() {
        return None;
    }
    let mut spelling = Vec::new();
    for component in path {
        spelling.extend_from_slice(b"::");
        spelling.extend_from_slice(component.as_str(ast.symbols()).as_bytes());
    }
    Some(((file, lo, hi), spelling))
}

#[cfg(test)]
mod tests {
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
                segments.first_cut =
                    Some(MacroRootCut { at: sm.loc(file, at), openings: vec![root, inner] });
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

    fn with_a5_unit(name: &str, body: &str, check: impl Fn(&Unit<'_>, &str, bool) + Sync) {
        use slip_kiln::openings::PlacementOptions;

        let source = format!(
            "#ifndef UINT64_MAX\n#define UINT64_MAX 0xffffffffffffffffULL\n#endif\n\
             constexpr unsigned long long capacity = UINT64_MAX;\n{body}"
        );
        let scratch = Scratch::in_test_root_or_temp(name).unwrap();
        let tree = Tree::new(&scratch, "a5", &[("a.cpp", source.as_bytes())]).unwrap();
        let observer = tree.observer("a.cpp", "c++17", &[]);
        for (options, allowed) in [
            (PlacementOptions::with_a5_allowlist(["UINT64_MAX"]), true),
            (PlacementOptions::off(), false),
        ] {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            opts.placement = Some(&options);
            let (_, ran) = tree
                .parse(&observer, &opts, |unit| {
                    assert_eq!(unit.errors(), 0);
                    check(unit, &source, allowed);
                })
                .unwrap();
            ran.expect("Kiln parsed the A5 fixture");
        }
    }

    /// Spec/migrate.md §11.3: the Rule M first cut uses the closed A5 policy.
    #[test]
    fn wp217_a5_reaches_macro_root_cut() {
        use crate::relocate::blocks::RootSegment;
        use crate::relocate::requalify::Side;

        with_a5_unit(
            "wp217-root-cut",
            "#define OPEN namespace legacy {\n#define CLOSE }\n\
             OPEN\nint move_me;\nCLOSE\n",
            |unit, source, allowed| {
                let root = unit.ast().namespace_defs().next().unwrap();
                assert!(root.namespace_kw.is_macro());
                let file = unit.main_file().unwrap();
                let at = source.find("int move_me").unwrap() as u32;
                let end = source.rfind("CLOSE").unwrap() as u64;
                let mut segments = build_root_segments(file, u64::from(at), end, vec![]).unwrap();
                segments
                    .segments
                    .insert(0, RootSegment { lo: u64::from(at), hi: u64::from(at), side: Side::S });
                segments.first_cut =
                    Some(MacroRootCut { at: unit.sm().loc(file, at), openings: vec![root.decl] });
                let proof = check_root_cut(unit, root.decl, &segments, b"mason");
                assert_eq!(proof.is_ok(), allowed, "{proof:?}");
            },
        );
    }

    /// Spec/migrate.md §11.4: a named wrap's retained query needs A5 at its cuts.
    #[test]
    fn wp217_a5_reaches_split_retained_session() {
        check_a5_retained_session(true);
    }

    /// Spec/migrate.md §11.4: a whole-opening retained query needs A5 at the added directive.
    #[test]
    fn wp217_a5_reaches_whole_opening_retained_session() {
        check_a5_retained_session(false);
    }

    fn check_a5_retained_session(split: bool) {
        with_a5_unit(
            if split { "wp217-split" } else { "wp217-whole-opening" },
            "namespace legacy { int old(); }\n\
             namespace legacy {\nusing namespace legacy;\nint move_me();\nint stay();\n}\n",
            |unit, source, allowed| {
                let ast = unit.ast();
                let sm = unit.sm();
                let file = unit.main_file().unwrap();
                let offset = |at| u64::from(sm.offset_of(at).unwrap().1);
                let root = ast.namespace_defs().nth(1).unwrap();
                let name = root.name.unwrap();
                let mut builder = MigrateClaimBuilder::new();
                let input = unit
                    .inputs()
                    .iter()
                    .find(|input| Some(input.path.as_slice()) == unit.real_path(file))
                    .unwrap();
                let own = Ownership {
                    owned: vec![input.path.clone()],
                    readonly: vec![],
                    rebuilt: vec![],
                };
                builder
                    .push_replace(
                        file,
                        offset(name.lo),
                        offset(name.hi),
                        vec![Piece::Literal(b"mason".to_vec())],
                        vec![],
                        tiers::T0,
                        None,
                        &|id| (id == file).then(|| input.clone()),
                    )
                    .unwrap();
                if split {
                    let stayer = ast
                        .decls
                        .members(root.decl)
                        .find(|&decl| {
                            ast.decls.get(decl).name().as_ident()
                                == Some(ast.symbols().intern("stay"))
                        })
                        .unwrap();
                    let extent = ast.decl_extents.get(stayer).unwrap().full;
                    let run = WrapRun {
                        lo: offset(extent.lo),
                        hi: offset(extent.hi),
                        extent,
                        openings: vec![root.decl],
                    };
                    builder.set_root_segments(
                        root.decl,
                        build_root_segments(
                            file,
                            offset(unit.token_end(root.lbrace).unwrap()),
                            offset(root.rbrace.unwrap()),
                            vec![run],
                        )
                        .unwrap(),
                    );
                }
                let rule = MigrateRule::parse("legacy", "mason").unwrap();
                let world = World::build(unit, &rule, &own, &builder).unwrap();
                let image = if split {
                    AfterImage::new()
                } else {
                    a5_directive_pair(unit, root.decl, source)
                };
                let proof = session(unit, &rule, &world, &[], (&image, &[]), true)
                    .unwrap()
                    .expect("fixture reaches the retained session");
                if allowed {
                    let proof = proof.unwrap();
                    let receipt = if split {
                        proof.split_cut_assumed_external_macros()
                    } else {
                        proof.directive_assumed_external_macros()
                    };
                    assert_eq!(
                        receipt,
                        &slip_kiln::openings::AssumedExternalMacros::Known(BTreeSet::from([
                            "UINT64_MAX".to_owned()
                        ]),)
                    );
                } else {
                    assert!(proof.is_err(), "the strict session accepted an open macro");
                }
            },
        );
    }

    fn a5_directive_pair(unit: &Unit<'_>, root: DeclId, source: &str) -> AfterImage {
        let ast = unit.ast();
        let directive = ast
            .decls
            .members(root)
            .find(|&decl| ast.decls.get(decl).kind() == DeclKind::UsingDirective)
            .unwrap();
        let semi = ast.decl_extents.get(directive).unwrap().semi().unwrap();
        let (file, lo) = unit.sm().offset_of(semi.lo).unwrap();
        let (_, hi) = unit.sm().offset_of(semi.hi).unwrap();
        assert_eq!(&source[lo as usize..hi as usize], ";");
        let mut image = AfterImage::new();
        image.insert(
            directive,
            Applied {
                after: DirectiveAfter::Pair,
                edit: UdirEdit::Pair {
                    file,
                    at: u64::from(hi),
                    semi_lo: u64::from(lo),
                    path: vec![ast.symbols().intern("mason")],
                    pieces: vec![],
                    subjects: vec![],
                    rooted: false,
                    old_site: None,
                },
            },
        );
        image
    }

    fn with_renamed_second_root(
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
            assert!(unpaired.unwrap().unwrap().is_ok());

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
            let refusal =
                session(unit, rule, world, &[], (&image, &[]), true).unwrap().unwrap().unwrap_err();
            assert_eq!(refusal.reason, RequalReason::DirectiveNomination);
            assert_eq!(refusal.decl, Some(follower));

            let rooted_followers = [(follower, vec![first])];
            let session = session(unit, rule, world, &[], (&image, &rooted_followers), true)
                .unwrap()
                .unwrap()
                .unwrap();
            let range = (file, offset(row.range.lo), offset(row.range.hi));
            assert_eq!(plain_nomination_site(unit, row), Some(range));
            assert!(plain_nomination_site(unit, qualified).is_none());
            assert_eq!(
                required_nomination(unit, &session, &image, &rooted_followers, second),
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
                let covered = required_nomination(unit, &session, &image, &[], second);
                assert_eq!(covered.is_some(), expected, "rooted={rooted}, old site {old_site:?}");
            }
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
}
