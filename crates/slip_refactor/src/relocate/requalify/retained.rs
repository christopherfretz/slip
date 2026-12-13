//! A retained declarator query over W1's opening segments and U1's added directives.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl_extents::DeclExtent;
use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole, WrittenRefId};
use slip_kiln::kiln::ast::{Ast, NsCounterfactual, NsRef};
use slip_kiln::kiln::requal::{
    AddedUsingDirective, BoundarySide, OpeningWrapSegment, RequalReason, RequalSession,
    SplitSegmentRefusal, SplitSide, respell_admissible, respell_admissible_projected,
};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::kiln::source::{FileId, Loc};
use slip_model::migrate::MigrateRule;

use super::rejected::{SpellRejected, Why};
use super::rows::{Proposal, Row};
use super::udir::{AfterImage, Image, PAIR_ORDER, UdirEdit};
use super::world::World;
use crate::relocate::blocks::RootSegments;
use crate::relocate::wrap::{LEAD_ORDER, TRAIL_ORDER};

struct Projection {
    edited: Vec<DeclId>,
    segments: Vec<OpeningWrapSegment>,
    pair_boundaries: BTreeMap<Loc, BoundarySide>,
}

impl Projection {
    fn from_plan(
        unit: &Unit<'_>,
        openings: &[(DeclId, Option<&RootSegments>)],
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
        let mut pair_boundaries = BTreeMap::new();
        for &(root, wraps) in openings {
            edited.insert(root);
            cuts.entry(root).or_default();
            for run in wraps.into_iter().flat_map(|s| &s.wraps) {
                edited.extend(run.openings.iter().copied());
                for (at, side, order) in [
                    (run.extent.lo, SplitSide::Retained, LEAD_ORDER),
                    (run.extent.hi, SplitSide::Moved, TRAIL_ORDER),
                ] {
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
                    for &opening in &run.openings {
                        cuts.entry(opening).or_default().push((at, side));
                    }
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
            // W1 renames the original opening and reopens the same chain under the
            // old root exactly at the start of each stayer run.
            let mut start = None;
            let mut side = SplitSide::Moved;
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

/// Why the plan has no projection for Kiln to answer in: Kiln refused the
/// split, or the plan's edits are outside what the projection takes.
#[derive(Clone, Debug)]
pub(super) enum Unprojected {
    Split(SplitSegmentRefusal),
    Slip(SpellRejected),
}

impl Unprojected {
    /// The refusal of a spelling asked in no projection: Kiln's reason, or the
    /// code of the input Kiln's projection does not take.
    pub(super) fn why(&self) -> Why {
        match self {
            Unprojected::Split(refusal) => Why::Kiln(refusal.reason),
            Unprojected::Slip(code) => Why::Spell(*code),
        }
    }
}

pub(super) type Proof<'u> = Result<RequalSession<'u, 'static>, Unprojected>;

/// The constructor [`session`] builds the projection with, for the note beside a
/// refusal with Kiln's reason ([`super::rejected::SESSION_NOTE`]): `new` when the
/// plan renames no opening and adds no directive, `with_split_segments` when it
/// wraps, else `with_retained_openings`; `:refused` when Kiln refused to build it.
/// `None` for a plan the projection does not take (Slip's code).
pub(super) fn session_kind(
    world: &World<'_>,
    after_image: &AfterImage,
    proof: &Proof<'_>,
) -> Option<&'static str> {
    let identity =
        world.retained_openings().is_some_and(|o| o.is_empty()) && !adds_directives(after_image);
    let ctor = if identity {
        "new"
    } else if world.has_wrapped_openings() {
        "with_split_segments"
    } else {
        "with_retained_openings"
    };
    match proof {
        Ok(_) => Some(ctor),
        Err(Unprojected::Split(_)) => Some(match ctor {
            "with_split_segments" => "with_split_segments:refused",
            _ => "with_retained_openings:refused",
        }),
        Err(Unprojected::Slip(_)) => None,
    }
}

/// Whether the after-image adds a directive (a pair), the projection's only
/// directive input. A retargeted directive is read as written: Kiln's split
/// reads a written directive whose nominee it renames as nominating the
/// renamed namespace. A directive refused for its visibility is not edited.
fn adds_directives(after_image: &AfterImage) -> bool {
    after_image.values().any(|applied| matches!(applied.edit, UdirEdit::Pair { .. }))
}

/// Sets up the plan's exact projection (design 195-K §2.5; WP-405): Kiln
/// answers every spelling question of the walk in it. Alias replacements are
/// outside the projection's input. An incomplete payload is a
/// map error; a projection Kiln refuses, or one the plan's edits are outside
/// of, is `Err` in the proof, the refusal of every spelling asked in it.
pub(super) fn session<'u>(
    unit: &'u Unit<'u>,
    rule: &MigrateRule,
    world: &World<'u>,
    rows: &[Row],
    image: &Image,
) -> Result<Proof<'u>, String> {
    let after_image = &image.set;
    let no = |code| Ok(Err(Unprojected::Slip(code)));
    let ([_], [new_root]) = (rule.from.as_slice(), rule.to.as_slice()) else {
        return no(SpellRejected::ProjectionRuleNotSimple);
    };
    let Ok(new_root) = std::str::from_utf8(new_root) else {
        return no(SpellRejected::ProjectionRuleNotSimple);
    };
    let Some(openings) = world.retained_openings() else {
        return no(SpellRejected::ProjectionOpeningsRefused);
    };
    let Some(pp) = unit.pp_record() else { return no(SpellRejected::ProjectionNoPpRecord) };
    let ast = unit.ast();
    let sm = unit.sm();
    if rows.iter().any(|row| {
        matches!(row.proposal, Proposal::Reroot | Proposal::Spell { .. })
            && ast.written_refs.get(row.terminal).role == RefRole::NamespaceAlias
    }) {
        return no(SpellRejected::ProjectionAliasEdit);
    }
    if openings.is_empty() && !adds_directives(after_image) {
        // No opening is renamed this round (every one stays, or its block is
        // refused) and no directive is added: the projection is the unit, which
        // reads a retargeted directive as written.
        if after_image.values().any(|applied| matches!(applied.edit, UdirEdit::Retarget { .. })) {
            return no(SpellRejected::ProjectionDirectiveEdit);
        }
        return Ok(Ok(RequalSession::new(ast, sm, pp, &NsCounterfactual::NONE)));
    }
    let new_root = ast.symbols().intern(new_root);
    let projection = if world.has_wrapped_openings() {
        match Projection::from_plan(unit, &openings) {
            Ok(projection) => {
                check_coverage(&projection.edited, &projection.segments)?;
                Some(projection)
            }
            Err(refusal) => return Ok(Err(Unprojected::Split(refusal))),
        }
    } else {
        None
    };
    let boundaries = projection.as_ref().map(|p| &p.pair_boundaries);
    let mut additions = Vec::new();
    for (&decl, applied) in after_image {
        let UdirEdit::Pair { file, at, path, .. } = &applied.edit else {
            // Retarget or RefuseVisibility: the directive as written (above).
            continue;
        };
        let directive = match added_directive(unit, decl, *file, *at, path, boundaries) {
            Ok(directive) => directive,
            Err(refusal) => return Ok(Err(Unprojected::Split(refusal))),
        };
        additions.push((decl, directive));
    }
    // Same insertion order as `claims::write_directive_edits` at one position.
    additions.sort_unstable_by_key(|(decl, _)| *decl);
    let additions: Vec<_> = additions.into_iter().map(|(_, directive)| directive).collect();
    let result = if let Some(projection) = projection {
        RequalSession::with_split_segments(
            ast,
            sm,
            pp,
            &projection.edited,
            &projection.segments,
            new_root,
            &additions,
        )
    } else {
        let mut roots: Vec<_> = openings.into_iter().map(|(root, _)| root).collect();
        roots.sort_unstable();
        RequalSession::with_retained_openings(ast, sm, pp, &roots, new_root, &additions).map_err(
            |reason| SplitSegmentRefusal {
                segment: None,
                opening: None,
                boundary: None,
                decl: None,
                reason,
            },
        )
    };
    let session = match result {
        Ok(session) => session,
        Err(refusal) => return Ok(Err(Unprojected::Split(refusal))),
    };
    // The projection's input is what the claims write. Kiln's split reads a
    // written directive whose nominee it renames as nominating the renamed
    // namespace when the respelling of its whole nomination certifies, and has
    // no input for one that stays as written (K-1). A directive the claims
    // leave as written that Kiln reads so, and whose text as written Kiln does
    // not certify in the projection, refuses the unit. One whose whole
    // respelling Kiln does not certify is not read renamed (its lookups
    // refuse in Kiln).
    let targets = super::udir::directive_targets(unit);
    for d in image.as_written() {
        let Some(&row) = targets.get(&d) else {
            return no(SpellRejected::ProjectionDirectiveEdit);
        };
        let Some(whole) = whole_nomination(ast, row) else {
            return no(SpellRejected::ProjectionDirectiveEdit);
        };
        let renamed = [true, false]
            .into_iter()
            .any(|rooted| respell_admissible_projected(&session, row, whole, rooted).is_ok());
        if renamed && respell_admissible(&session, row, 0, NsRef::Real(ast.tu), false).is_err() {
            return no(SpellRejected::ProjectionDirectiveEdit);
        }
    }
    Ok(Ok(session))
}

/// The components a directive's whole nomination replaces: its named
/// qualifier components and its nominee's name (Kiln's written records).
fn whole_nomination(ast: &Ast, row: WrittenRefId) -> Option<u8> {
    let mut named = 1u8;
    let mut at = row;
    for _ in 0..u8::MAX {
        match ast.written_refs.get(at).qualifier.link() {
            QualLink::Entry(q) => {
                named = named.checked_add(1)?;
                at = q;
            }
            QualLink::None | QualLink::Global => return Some(named),
            QualLink::Specifier => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use slip_kiln::ParseOptions;
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_kiln::kiln::source::Span;
    use slip_kiln::tree::Tree;

    use super::*;
    use crate::case_scratch::Scratch;
    use crate::relocate::blocks::build_root_segments;
    use crate::relocate::wrap::WrapRun;
    use slip_kiln::kiln::requal::RequalReason;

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
                let projection = Projection::from_plan(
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
                for omitted in [root.decl, inner.decl] {
                    assert_omission(&projection, omitted, |segments| {
                        project(segments).unwrap_err()
                    });
                }
            })
            .unwrap();
        result.expect("Kiln parsed the projection fixture");
    }

    /// C-1's Kiln gate: the plan's exact split projection answers the
    /// spelling of a stayer's names for moved members of a namespace that
    /// also holds an `#if`-guarded declaration (never cut by the plan).
    #[test]
    fn c1_gate_split_session_respells_past_a_guarded_member() {
        const HEADER: &[u8] = b"#pragma once
namespace llvm {
namespace detail {
#ifndef NDEBUG
struct First { int a; };
#endif
inline unsigned combineHashValue(unsigned a, unsigned b) { return a * 31 + b; }
struct DenseSetEmpty {};
}
struct Stayer { static unsigned getHashValue(unsigned a, unsigned b) { detail::DenseSetEmpty Empty; (void)Empty; return detail::combineHashValue(a, b); } };
}
";
        const MAIN: &[u8] =
            b"#include \"dense.h\"\nunsigned use() { return llvm::Stayer::getHashValue(1, 2); }\n";
        let scratch = Scratch::in_test_root_or_temp("c1-gate").unwrap();
        let tree =
            Tree::new(&scratch, "c1gate", &[("main.cpp", MAIN), ("dense.h", HEADER)]).unwrap();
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
                let root = ast.namespace_defs().next().unwrap();
                let file = sm.offset_of(root.lbrace).unwrap().0;
                let stayer_sym = ast.symbols().intern("Stayer");
                let stayer = ast
                    .decls
                    .members(root.decl)
                    .find(|&d| ast.decls.get(d).name().as_ident() == Some(stayer_sym))
                    .unwrap();
                let range = ast.decl_extents.get(stayer).unwrap().full;
                let offset = |loc| u64::from(sm.offset_of(loc).unwrap().1);
                let run = WrapRun {
                    lo: offset(range.lo),
                    hi: offset(range.hi),
                    extent: range,
                    openings: vec![root.decl],
                };
                let root_segments = build_root_segments(
                    file,
                    offset(unit.token_end(root.lbrace).unwrap()),
                    offset(root.rbrace.unwrap()),
                    vec![run],
                )
                .unwrap();
                let projection =
                    Projection::from_plan(unit, &[(root.decl, Some(&root_segments))]).unwrap();
                let split = RequalSession::with_split_segments(
                    ast,
                    sm,
                    pp,
                    &projection.edited,
                    &projection.segments,
                    mason,
                    &[],
                );
                let session = match split {
                    Ok(session) => session,
                    Err(refusal) => panic!("C1 GATE: with_split_segments refused: {refusal:?}"),
                };
                let mut asked = 0;
                for (id, r) in ast.written_refs.iter() {
                    let Some(found) = r.found.or(r.entity) else { continue };
                    let Some(sym) = ast.decls.get(found).name().as_ident() else { continue };
                    let name = ast.symbols().as_str(sym);
                    if name != "combineHashValue" && name != "DenseSetEmpty" {
                        continue;
                    }
                    if r.role == RefRole::Redecl {
                        continue;
                    }
                    asked += 1;
                    assert!(session.projected_ref_owner(id).is_ok(), "{name}: owner");
                    // As written, `detail::` would name the retained view's
                    // `llvm::detail`, which no longer holds the member.
                    assert_eq!(
                        respell_admissible_projected(&session, id, 0, false),
                        Err(RequalReason::QualifierUnstable),
                        "{name}: as written"
                    );
                    for rooted in [false, true] {
                        let path = respell_admissible_projected(&session, id, 1, rooted)
                            .unwrap_or_else(|why| panic!("{name}: rooted {rooted}: {why:?}"));
                        let path: Vec<_> = path.iter().map(|&s| ast.symbols().as_str(s)).collect();
                        assert_eq!(path, ["mason", "detail"], "{name}: rooted {rooted}");
                    }
                }
                assert_eq!(asked, 2);
            })
            .unwrap();
        result.expect("Kiln parsed the gate fixture");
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
                boundary: None,
                decl: None,
                reason: RequalReason::UnsupportedForm,
            }
        );
    }
}
