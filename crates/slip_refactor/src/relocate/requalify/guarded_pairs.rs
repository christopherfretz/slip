//! A nested guarded pair can change lookup at a retained namespace head.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::ns_lookup::{
    NamespaceLookupAt, NsRef, SplitDirectivePair, SplitGuardedImport, SplitNomineeEmptiness,
    SplitOpeningIndependence,
};
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole, WrittenRefId};
use slip_kiln::kiln::requal::{AddedUsingDirective, RequalSession};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_model::migrate::{DirectiveAfter, MigrateRule};

use super::retained::{Projection, added_directive, certify_session};
use super::rows::{Proposal, Row};
use super::udir::{AfterImage, UdirEdit};
use super::world::World;

struct Head {
    terminal: WrittenRefId,
    first: WrittenRefId,
    expected: Vec<NsRef>,
}

#[derive(Clone, Copy)]
enum Decision {
    Keep,
    Omit,
    Refuse,
}

pub(super) fn check(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    world: &World<'_>,
    rows: &[Row],
    image: &mut AfterImage,
) -> bool {
    let ([old_root], [new_root]) = (rule.from.as_slice(), rule.to.as_slice()) else {
        return false;
    };
    let (Ok(old_root), Ok(new_root)) =
        (std::str::from_utf8(old_root), std::str::from_utf8(new_root))
    else {
        return false;
    };
    let candidates: HashSet<_> = image
        .values()
        .filter(|applied| applied.after == DirectiveAfter::PairGuarded)
        .filter_map(|applied| match &applied.edit {
            UdirEdit::Pair { path, omit_guard: false, .. } => path.get(1).copied(),
            _ => None,
        })
        .collect();
    if candidates.is_empty() {
        return false;
    }
    let ast = unit.ast();
    let (old_root, new_root) = (ast.symbols().intern(old_root), ast.symbols().intern(new_root));
    let heads = retained_heads(unit, rows, &candidates);
    let changes: Vec<_> = image
        .iter()
        .filter(|(_, applied)| applied.after == DirectiveAfter::PairGuarded)
        .filter_map(|(&decl, applied)| {
            let UdirEdit::Pair { path, omit_guard: false, .. } = &applied.edit else { return None };
            let child = *path.get(1)?;
            let heads = heads.get(&child)?;
            let answer = decide(unit, world, image, decl, path, (old_root, new_root), heads)
                .unwrap_or(Decision::Refuse);
            (!matches!(answer, Decision::Keep)).then_some((decl, answer))
        })
        .collect();
    for &(decl, answer) in &changes {
        let applied = image.get_mut(&decl).unwrap();
        let UdirEdit::Pair { file, at, semi_lo, rooted, omit_guard, subjects, .. } =
            &mut applied.edit
        else {
            unreachable!("only a guarded pair was checked");
        };
        match answer {
            Decision::Omit => {
                *rooted = true;
                *omit_guard = true;
            }
            Decision::Refuse => {
                applied.after = DirectiveAfter::RefuseVisibility;
                applied.edit = UdirEdit::RefuseVisibility {
                    file: *file,
                    lo: *semi_lo,
                    hi: *at,
                    subjects: subjects.clone(),
                };
            }
            Decision::Keep => unreachable!("no change"),
        }
    }
    !changes.is_empty()
}

/// Only schedule written namespace heads that P0 leaves as written.
/// The recorded name indexes the query, whose result proves the binding.
fn retained_heads(
    unit: &Unit<'_>,
    rows: &[Row],
    candidates: &HashSet<Symbol>,
) -> BTreeMap<Symbol, Vec<Head>> {
    let ast = unit.ast();
    let refs = &ast.written_refs;
    let rewritten: HashSet<_> = rows
        .iter()
        .filter(|r| {
            r.site.is_some() && matches!(r.proposal, Proposal::Reroot | Proposal::Spell { .. })
        })
        .map(|r| r.terminal)
        .collect();
    let terminals: BTreeSet<_> = rows.iter().map(|r| r.terminal).collect();
    let Ok(original) =
        NamespaceLookupAt::new(ast, unit.sm(), &slip_kiln::kiln::ast::NsCounterfactual::NONE)
    else {
        return BTreeMap::new();
    };
    let mut heads = BTreeMap::<_, Vec<_>>::new();
    for terminal in terminals.into_iter().filter(|id| !rewritten.contains(id)) {
        if refs.get(terminal).role == RefRole::UsingDirective {
            continue;
        }
        let mut first = terminal;
        let mut chain = vec![terminal];
        while let QualLink::Entry(previous) = refs.get(first).qualifier.link() {
            first = previous;
            chain.push(previous);
        }
        let row = refs.get(first);
        if !matches!(row.qualifier.link(), QualLink::None | QualLink::Global)
            || !matches!(row.role, RefRole::Nns | RefRole::NamespaceAlias)
        {
            continue;
        }
        let name =
            refs.lookup_names(first).iter().find_map(|name| name.as_ident()).or_else(|| {
                row.found.or(row.entity).and_then(|d| ast.decls.get(d).name().as_ident())
            });
        let Some(name) = name.filter(|name| candidates.contains(name)) else { continue };
        let expected = chain
            .into_iter()
            .rev()
            .map_while(|id| {
                let entity = refs.get(id).entity?;
                matches!(
                    ast.decls.get(entity).kind(),
                    DeclKind::Namespace | DeclKind::NamespaceAlias
                )
                .then(|| original.namespace(NsRef::Real(entity)).ok())
                .flatten()
            })
            .collect::<Vec<_>>();
        if !expected.is_empty() {
            heads.entry(name).or_default().push(Head { terminal, first, expected });
        }
    }
    heads
}

fn other_directives<'a>(
    unit: &Unit<'_>,
    image: &'a AfterImage,
    guarded: DeclId,
    projection: &Projection,
) -> Option<Vec<AddedUsingDirective<'a>>> {
    let mut additions = Vec::new();
    for (&other, applied) in image.iter().filter(|&(other, _)| *other != guarded) {
        match &applied.edit {
            UdirEdit::Pair { file, at, path, rooted: false, omit_guard: false, .. } => {
                additions.push((
                    other,
                    added_directive(
                        unit,
                        other,
                        *file,
                        *at,
                        path,
                        Some(&projection.pair_boundaries),
                    )
                    .ok()?,
                ));
            }
            UdirEdit::RefuseVisibility { .. } => {}
            // The Kiln query models one rooted nomination replacement.
            UdirEdit::Pair { .. } | UdirEdit::Retarget { .. } => return None,
        }
    }
    additions.sort_unstable_by_key(|(decl, _)| *decl);
    Some(additions.into_iter().map(|(_, directive)| directive).collect())
}

fn decide(
    unit: &Unit<'_>,
    world: &World<'_>,
    image: &AfterImage,
    decl: DeclId,
    path: &[Symbol],
    (old_root, new_root): (Symbol, Symbol),
    heads: &[Head],
) -> Option<Decision> {
    let ast = unit.ast();
    let sm = unit.sm();
    let refs = &ast.written_refs;
    let UdirEdit::Pair { file, at, .. } = image.get(&decl)?.edit else { return None };
    let anchor = added_directive(unit, decl, file, at, path, None).ok()?.at;
    let heads: Vec<_> = heads
        .iter()
        .filter(|head| {
            let written = sm.expansion_loc(refs.get(head.first).range.lo);
            written == anchor || is_before_in_tu(sm, anchor, written)
        })
        .collect();
    if heads.is_empty() {
        return Some(Decision::Keep);
    }
    let projection = Projection::from_openings(unit, &world.placed_openings()?).ok()?;
    let unresolved = world.unresolved_openings();
    let watched: Vec<_> = heads.iter().map(|head| head.terminal).collect();
    let pp = unit.pp_record()?;
    let added = other_directives(unit, image, decl, &projection)?;
    let retained: Vec<_> = std::iter::once(old_root).chain(path.iter().skip(1).copied()).collect();
    let session = |guard: Option<SplitGuardedImport<'_>>| {
        let session = RequalSession::with_split_directive_pair_options(
            ast,
            sm,
            pp,
            (&projection.edited, &projection.segments),
            new_root,
            &added,
            SplitDirectivePair { retained_directive: decl, retained: &retained, guard },
            unit.placement_options(),
        )
        .ok()?;
        let mut directives = added.clone();
        if let Some(guard) = guard {
            directives.push(AddedUsingDirective {
                at: guard.at,
                written: guard.target,
                rooted: true,
                target: guard.target,
                at_boundary: None,
            });
        }
        if !certify_session(unit, &session, &projection.segments, &directives) {
            return None;
        }
        // This payload replaces the guarded pair's old leg and inserts the
        // other legs. It contains no implicit rewrites of other directives.
        if !session.respelled_directives().is_empty() {
            return None;
        }
        (unresolved.is_empty()
            || session.split_directive_pair_independence(&unresolved, &watched)
                == SplitOpeningIndependence::Independent)
            .then_some(session)
    };
    let guarded = session(Some(SplitGuardedImport { at: anchor, target: path, id: at }))?;
    let preserves = |session: &RequalSession<'_, '_>, head: &Head| {
        let answer = session.retained_namespace_lookup(head.terminal).ok()?;
        Some(
            answer.components.len() == head.expected.len()
                && answer.components.iter().zip(&head.expected).all(|(binding, expected)| {
                    !binding.ambiguous && binding.nominees.as_slice() == [*expected]
                }),
        )
    };
    if heads.iter().all(|head| preserves(&guarded, head) == Some(true)) {
        return Some(Decision::Keep);
    }
    let unguarded = session(None)?;
    let old = ast.using_target(decl)?;
    if unguarded.split_nominee_emptiness(old).ok()? != SplitNomineeEmptiness::Empty
        || !heads.iter().all(|head| {
            !refs.get(head.first).range.lo.is_macro() && preserves(&unguarded, head) == Some(true)
        })
    {
        return Some(Decision::Refuse);
    }
    // A missing answer does not prove that withholding the guard repairs the
    // view. Both alternatives must be understood in this observer.
    if heads.iter().any(|head| preserves(&guarded, head).is_none()) {
        return Some(Decision::Refuse);
    }
    Some(Decision::Omit)
}

#[cfg(test)]
mod tests {
    use slip_kiln::ParseOptions;
    use slip_kiln::kiln::ast::NsCounterfactual;
    use slip_kiln::tree::Tree;
    use slip_model::edits::{Reason, tiers};
    use slip_model::transform::Ownership;
    use slip_model::{FileRef, Piece};

    use super::*;
    use crate::case_scratch::Scratch;
    use crate::relocate::blocks::{MigrateClaimBuilder, opening_anchor, opening_file_span};
    use crate::relocate::requalify::udir::Applied;

    fn world_with_refused_opening<'u>(unit: &'u Unit<'u>) -> World<'u> {
        let ast = unit.ast();
        let sm = unit.sm();
        let main = unit.main_file().unwrap();
        let position = |at| sm.offset_of(at).map(|(f, b)| (f, u64::from(b))).unwrap();
        let roots: Vec<_> = ast.namespace_defs().filter(|n| n.parent == ast.tu).collect();
        let moved = roots.iter().find(|n| position(n.namespace_kw).0 == main).unwrap();
        let early = roots
            .iter()
            .find(|n| sm.file_name(position(n.namespace_kw).0).ends_with("early.h"))
            .unwrap();
        let files = |f| {
            let bytes = sm.original_bytes(f)?;
            Some(FileRef {
                path: unit.real_path(f)?.to_vec(),
                size: bytes.len() as u64,
                content: slip_model::hash::content_digest(&bytes),
            })
        };
        let ownership =
            Ownership { owned: vec![files(main).unwrap().path], readonly: vec![], rebuilt: vec![] };
        let mut builder = MigrateClaimBuilder::new();
        let span = moved.name.unwrap();
        builder
            .push_replace(
                main,
                position(span.lo).1,
                position(span.hi).1,
                vec![Piece::Literal(b"acme".to_vec())],
                vec![],
                tiers::T0,
                None,
                &files,
            )
            .unwrap();
        let span = ast.decl_extents.get(early.decl).unwrap().full;
        let (file, offset) = position(span.lo);
        let end = opening_file_span(sm, span).map(|(_, _, hi)| hi);
        let (file, lo, hi, tier, macro_site) = opening_anchor(unit, span.lo, file, offset, end);
        builder
            .push_refuse(
                file,
                lo,
                hi,
                Reason::StayNotHonoured,
                vec![],
                vec![],
                tier,
                macro_site,
                &files,
            )
            .unwrap();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let world = World::build(unit, &rule, &ownership, &builder).unwrap();
        assert_eq!(world.unresolved_openings(), [early.decl]);
        world
    }

    /// WP-442 / Kiln WP-5254: a sibling namespace in an unresolved root can
    /// be independent, while an unresolved opening of the guarded nominee
    /// prevents the omission.
    #[test]
    fn wp442_omits_a_guard_only_when_unresolved_openings_are_independent() {
        let main = b"#include \"early.h\"\n#include \"keep.h\"\n\
            namespace legacy { struct Moved {}; }\n\
            using namespace legacy;\nusing namespace cl;\nvoid cl::keep() {}\n";
        let keep = b"namespace legacy::cl { void keep(); }\n";
        for (name, omitted) in [("sys", true), ("cl", false)] {
            let early = format!("namespace legacy {{ namespace {name} {{ int other; }} }}\n");
            let scratch = Scratch::in_test_root_or_temp("wp442-opening-independence").unwrap();
            let tree = Tree::new(
                &scratch,
                name,
                &[("main.cpp", main), ("early.h", early.as_bytes()), ("keep.h", keep)],
            )
            .unwrap();
            let observer = tree.observer("main.cpp", "c++17", &[]);
            let mut options = ParseOptions::default();
            options.pp_record = true;
            options.written = true;
            let (_, checked) = tree
                .parse(&observer, &options, |unit| {
                    assert_eq!(unit.errors(), 0);
                    let ast = unit.ast();
                    let sm = unit.sm();
                    let position = |at| sm.offset_of(at).map(|(f, b)| (f, u64::from(b))).unwrap();
                    let world = world_with_refused_opening(unit);
                    let sym = |text| ast.symbols().intern(text);
                    let (old, new, cl) = (sym("legacy"), sym("acme"), sym("cl"));
                    let mut image = AfterImage::new();
                    let mut pair = None;
                    for (_, row) in ast
                        .written_refs
                        .iter()
                        .filter(|(_, row)| row.role == RefRole::UsingDirective)
                    {
                        let using = row.enclosing.unwrap();
                        let target = ast.using_target(using).unwrap();
                        let nested = ast.decls.get(target).name().as_ident() == Some(cl);
                        if nested {
                            pair = Some((using, target));
                        }
                        let semi = ast.decl_extents.get(using).unwrap().semi().unwrap();
                        let (file, semi_lo) = position(semi.lo);
                        let path = if nested { vec![new, cl] } else { vec![new] };
                        let after =
                            if nested { DirectiveAfter::PairGuarded } else { DirectiveAfter::Pair };
                        image.insert(
                            using,
                            Applied {
                                after,
                                edit: UdirEdit::Pair {
                                    file,
                                    at: position(semi.hi).1,
                                    semi_lo,
                                    pieces: vec![],
                                    path,
                                    subjects: vec![],
                                    rooted: false,
                                    omit_guard: false,
                                    old_site: None,
                                },
                            },
                        );
                    }
                    let (pair, target) = pair.unwrap();
                    let (terminal, row) = ast
                        .written_refs
                        .iter()
                        .find(|(_, row)| row.role == RefRole::Redecl)
                        .unwrap();
                    let QualLink::Entry(first) = row.qualifier.link() else {
                        panic!("expected the written cl qualifier")
                    };
                    let original =
                        NamespaceLookupAt::new(ast, sm, &NsCounterfactual::NONE).unwrap();
                    let heads = [Head {
                        terminal,
                        first,
                        expected: vec![original.namespace(NsRef::Real(target)).unwrap()],
                    }];
                    let decision =
                        decide(unit, &world, &image, pair, &[new, cl], (old, new), &heads);
                    assert_eq!(matches!(decision, Some(Decision::Omit)), omitted, "{name}");
                })
                .unwrap();
            checked.expect("Kiln parsed the pair fixture");
        }
    }
}
