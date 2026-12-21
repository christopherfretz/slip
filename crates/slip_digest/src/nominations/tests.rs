//! WP-515. Start with a real lookup and damage one piece of its evidence.
//! In particular an exact witness list cannot stand in for the origin
//! chains, the digest of the owner, or an intact introducer.
use super::*;
use crate::{Cause, Detail, ReadOnly};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::keys::RuleTable;

const DIRECT: &str = "namespace legacy { using ::lib::pick; }\n\
    using namespace legacy; namespace client { int value = pick(1); }\n";

fn with_reader(
    src: &str,
    change: impl FnOnce(&mut [Written]),
    check: impl FnOnce(&mut Reader<'_, '_>, DeclId, Vec<DirectiveWitness>),
) {
    let main = format!("#include \"lib.h\"\n{src}");
    let files = [("m.cpp", main.as_str()), ("lib.h", "namespace lib { int pick(int); }\n")];
    let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let path = |f| p.path(f).unwrap_or_default().as_bytes().to_vec();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let options = Options {
            rules: &RuleTable::empty(),
            read_only: ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: false,
            rule_use: false,
            reach_net: false,
            tokens: &[],
            owned_lists: false,
        };
        crate::walk::run_kept(&input, &options, &[], |w, written, _| {
            let mut written = written.to_vec();
            change(&mut written);
            let all: Vec<_> = p.ast.decls.ids().collect();
            let d = all
                .iter()
                .copied()
                .find(|&d| p.ast.decls.get(d).kind() == DeclKind::UsingDirective)
                .unwrap();
            let mut index =
                UsingDirectiveWitnessIndex::new(p.ast, p.sm, MovedDeclarations::Decls(&all));
            let answer = index.query(d);
            let UsingDirectiveWitnesses::Exact(ws) = answer else { panic!("{answer:?}") };
            assert!(!ws.is_empty());
            check(&mut Reader::new(w, &written), d, ws);
        });
    })
    .unwrap();
}

fn selected(f: impl FnOnce(&mut Reader<'_, '_>, DeclId, DirectiveWitness, WrittenRefId)) {
    with_reader(
        DIRECT,
        |_| {},
        |r, d, ws| {
            let [x] = ws.as_slice() else { panic!("{ws:?}") };
            assert!(x.selected);
            let DirectiveLookup::Written(id) = x.lookup else { panic!() };
            let actual = r.uses(d, ws.clone()).unwrap();
            assert_eq!(actual[0].routes.len(), 1);
            assert!(!actual[0].outcome.is_empty());
            f(r, d, x.clone(), id);
        },
    );
}

#[test]
fn wp515_ordinary_directive_path_includes_every_udir_step() {
    // The qualifier hub in the using declaration is found by ordinary
    // lookup, through two directives. A qualified terminal alone would
    // not exercise Ordinary.udir.
    let src = "namespace indirect { namespace hub { using ::lib::pick; } }\n\
             namespace mid { using namespace indirect; }\n\
             namespace legacy { using namespace mid; using hub::pick; }\n";
    with_reader(
        src,
        |_| {},
        |r, _, _| {
            let refs = &r.w.ast.written_refs;
            let (id, row) = refs
                .iter()
                .find(|(id, row)| {
                    row.role == RefRole::Nns
                        && refs.routes(*id).iter().any(|route| refs.route_udirs(route).len() == 2)
                })
                .unwrap();
            assert_eq!(refs.route_state(id), RouteState::Complete);
            let route =
                refs.routes(id).iter().find(|route| refs.route_udirs(route).len() == 2).unwrap();
            let dirs: Vec<_> =
                refs.route_udirs(route).iter().copied().map(QualStep::Udir).collect();
            assert_eq!(refs.qual_steps(route), dirs);
            assert!(r.declaration(row.enclosing.unwrap()).is_none());
        },
    );
}

#[test]
fn wp515_introducer_needs_exact_resolved_rows_and_complete_routes() {
    selected(|r, d, _, _| {
        let mut refs = r.w.ast.written_refs.clone();
        let id = r.introductions[&d][0];
        let row = *refs.get(id);
        let routes = refs.route_set_id(id).unwrap();
        assert!(r.exact_introduction(&refs, id));
        for flag in [REF_INEXACT, REF_UNRESOLVED] {
            let mut damaged = row;
            damaged.flags |= flag;
            let bad = refs.push(damaged).unwrap();
            refs.set_routes(bad, routes);
            assert!(!r.exact_introduction(&refs, bad), "{flag}");
        }
        refs.clear_routes(id);
        assert!(!r.exact_introduction(&refs, id));
    });
}

#[test]
fn wp515_qualifiers_alone_cannot_identify_an_introducer() {
    selected(|r, d, x, _| {
        let using = r.w.ast.shadow_using(x.found).unwrap();
        let refs = &r.w.ast.written_refs;
        let ids = r.introductions.get_mut(&using).unwrap();
        ids.retain(|&id| refs.get(id).role == RefRole::Nns);
        assert!(!ids.is_empty());
        assert!(r.declaration(using).is_none());
        assert!(r.uses(d, vec![x]).is_err());
    });
}

#[test]
fn wp515_selected_route_requires_the_named_origin_directive_and_complete_set() {
    selected(|r, d, mut x, id| {
        let mut refs = r.w.ast.written_refs.clone();
        let using = r.w.ast.shadow_using(x.found).unwrap();
        assert!(Reader::direct_route(&refs, using, &x).is_none());
        let correct = x.found;
        x.found = x.moved;
        assert_ne!(correct, x.found);
        assert!(Reader::direct_route(&refs, d, &x).is_none());
        x.found = correct;
        let routes = refs.routes(id).to_vec();
        let partial = refs.intern_routes(&[], &routes, 0);
        refs.set_routes(id, partial);
        assert!(Reader::direct_route(&refs, d, &x).is_none());
        refs.clear_routes(id);
        assert!(Reader::direct_route(&refs, d, &x).is_none());
    });
}

#[test]
fn wp515_indeterminate_or_missing_entity_key_cannot_prove_an_outcome() {
    selected(|r, d, x, _| {
        let entity = r.w.entity(r.w.ast.strip_shadow(x.found));
        let (key, _) = r.w.keys.get_mut(&entity).unwrap();
        let KeyRes::Key { cause, .. } = key else { panic!() };
        *cause = Some(Cause::Unaccounted("test"));
        assert!(r.uses(d, vec![x.clone()]).is_err());
        r.w.keys.insert(entity, (KeyRes::None(None), 0));
        assert!(r.uses(d, vec![x]).is_err());
    });
}

#[test]
fn wp515_using_and_owner_must_have_distinct_determinate_uncollided_units() {
    for kind in [KeyKind::UsingDeclaration, KeyKind::Variable] {
        for damage in ["cause", "collision", "missing", "wrong kind"] {
            if kind == KeyKind::Variable && damage == "wrong kind" {
                continue;
            }
            with_reader(
                DIRECT,
                |units| {
                    let u = units.iter_mut().find(|u| u.kind == kind).unwrap();
                    match damage {
                        "cause" => u.add_cause(Cause::Unaccounted("test")),
                        "collision" => u.collided = true,
                        "missing" => u.entity = None,
                        _ => u.kind = KeyKind::UsingEnum,
                    }
                },
                |r, d, ws| {
                    assert!(r.uses(d, ws).is_err(), "{kind:?} {damage}");
                },
            );
        }
    }
}

#[test]
fn wp515_empty_owner_record_does_not_witness_an_outcome() {
    selected(|r, d, x, id| {
        let owner = r.w.ast.written_refs.get(id).enclosing.unwrap();
        r.units.get_mut(&r.w.entity(owner)).unwrap().clear();
        assert!(r.uses(d, vec![x]).is_err());
    });
}

#[test]
fn wp515_shadow_has_to_match_the_selected_binding_even_for_the_same_target() {
    selected(|r, _, x, id| {
        let site = lookup_site(r.w, x.lookup).unwrap();
        let row = r.w.ast.written_refs.get(id);
        let mut evidence = using_declaration_routes(r.w.ast, r.w.sm, id, None);
        let UsingDeclarationRoutes::Selected { binding, .. } = &mut evidence else { panic!() };
        assert_ne!(binding.found, binding.entity);
        binding.found = binding.entity;
        assert!(r.read(site, row, &[x], evidence).is_none());
    });
}

#[test]
fn wp515_another_origin_does_not_replace_a_direct_route() {
    selected(|r, d, x, id| {
        use slip_kiln::kiln::ast::written_refs::{QualPath, ROUTES_COMPLETE, RouteKind};
        let mut refs = r.w.ast.written_refs.clone();
        let mut routes = refs.routes(id).to_vec();
        let mut also = routes[0];
        let RouteKind::Ordinary { scope, .. } = also.kind else { panic!() };
        also.kind = RouteKind::Ordinary { scope, udir: None, path: QualPath::EMPTY };
        routes.push(also);
        let both = refs.intern_routes(&[], &routes, ROUTES_COMPLETE);
        refs.set_routes(id, both);
        assert_eq!(Reader::direct_route(&refs, d, &x), Some(id));
    });
}

#[test]
fn wp515_unlocatable_or_cross_file_witness_has_no_source() {
    selected(|r, d, x, id| {
        let span = r.w.ast.written_refs.get(id).range;
        let header = r.w.ast.decl_extents.get(x.moved).unwrap().full;
        assert!(source(r.w, header).is_some());
        assert!(source(r.w, Span::new(header.lo, span.hi)).is_none());
        assert!(source(r.w, Span::empty(span.lo)).is_none());
        assert!(source(r.w, Span::new(span.hi, span.lo)).is_none());
        r.w.subject_path = &|_| Vec::new();
        assert_eq!(r.uses(d, vec![x]), Err(None));
    });
}

#[test]
fn wp515_specialization_is_not_a_written_witness() {
    let src = "namespace legacy { using ::lib::pick; } using namespace legacy;\n\
             template<class T> int call(T t){return pick(t);} int b=call(1);";
    with_reader(
        src,
        |_| {},
        |r, d, ws| {
            let refs = &r.w.ast.written_refs;
            let spec = ws
                .iter()
                .find(|x| matches!(x.lookup, DirectiveLookup::Spec(_)))
                .unwrap_or_else(|| panic!("{ws:?}"));
            let site = lookup_site(r.w, spec.lookup).unwrap();
            assert_eq!(Reader::direct_route(refs, d, spec), None);
            assert_eq!(r.uses(d, vec![spec.clone()]), Err(Some(site)));
        },
    );
}

#[test]
fn wp515_binding_kind_has_to_match_the_lookup_and_all_candidates_must_resolve() {
    let src = "namespace legacy { using ::lib::pick; } using namespace legacy;\n\
             int value=pick(1); template<class T> int call(T t){return pick(t);}";
    with_reader(
        src,
        |_| {},
        |r, d, ws| {
            let actual = r.uses(d, ws.clone()).unwrap();
            assert_eq!(actual.len(), 2);
            let written = ws.iter().find(|x| x.selected).unwrap();
            let definition =
                ws.iter().find(|x| matches!(x.lookup, DirectiveLookup::Definition { .. })).unwrap();
            let DirectiveLookup::Written(a) = written.lookup else { panic!() };
            let DirectiveLookup::Definition { entry: b, .. } = definition.lookup else { panic!() };
            assert_eq!(written.found, definition.found);
            let row = r.w.ast.written_refs.get(a);
            let pattern = r.w.ast.written_refs.get(b);
            let direct = using_declaration_routes(r.w.ast, r.w.sm, a, None);
            let candidates = using_declaration_routes(r.w.ast, r.w.sm, b, None);
            let site = lookup_site(r.w, definition.lookup).unwrap();
            let group = std::slice::from_ref(definition);
            assert!(r.read(site.clone(), pattern, group, direct.clone()).is_none());
            let UsingDeclarationRoutes::Selected { binding, adl } = direct else { panic!() };
            let several = UsingDeclarationRoutes::Several { bindings: vec![binding], adl };
            assert!(r.read(site.clone(), pattern, group, several).is_none());
            assert!(
                r.read(
                    lookup_site(r.w, written.lookup).unwrap(),
                    row,
                    std::slice::from_ref(written),
                    candidates.clone()
                )
                .is_none()
            );

            // An id appended to a separate table has no binding in this AST.
            let mut detached = r.w.ast.written_refs.clone();
            let missing = detached.push(*detached.get(a)).unwrap();
            let unknown = using_declaration_routes(r.w.ast, r.w.sm, missing, None);
            assert!(r.read(site.clone(), pattern, group, unknown.clone()).is_none());
            // Even when no candidate was selected from this directive,
            // missing binding evidence cannot be treated as an empty chain.
            let mut unselected = written.clone();
            unselected.selected = false;
            assert!(
                r.read(
                    lookup_site(r.w, written.lookup).unwrap(),
                    row,
                    &[unselected],
                    unknown.clone()
                )
                .is_none()
            );
            let UsingDeclarationRoutes::Unknown(reason) = unknown else { panic!() };
            let UsingDeclarationRoutes::Definition { mut candidates, open } = candidates else {
                panic!()
            };
            candidates.push(Err(reason));
            assert!(
                r.read(
                    site,
                    pattern,
                    group,
                    UsingDeclarationRoutes::Definition { candidates, open }
                )
                .is_none()
            );
        },
    );
}

#[test]
fn wp515_selected_route_with_an_inline_step_refuses() {
    let src = "namespace legacy { inline namespace v1 { int pick(int); } } using namespace legacy; int value=pick(0);";
    with_reader(
        src,
        |_| {},
        |r, d, ws| {
            let [x] = ws.as_slice() else { panic!("{ws:?}") };
            assert_eq!(x.path, [d]);
            assert_eq!(Reader::direct_route(&r.w.ast.written_refs, d, x), None);
            assert!(r.uses(d, ws).is_err());
        },
    );
}

#[test]
fn wp515_missing_selection_or_owner_has_no_substitute() {
    selected(|r, d, x, id| {
        let site = lookup_site(r.w, x.lookup).unwrap();
        let evidence = using_declaration_routes(r.w.ast, r.w.sm, id, None);
        let row = *r.w.ast.written_refs.get(id);
        for partial in [WrittenRef { entity: None, ..row }, WrittenRef { enclosing: None, ..row }] {
            assert!(
                r.read(site.clone(), &partial, std::slice::from_ref(&x), evidence.clone())
                    .is_none()
            );
        }
        r.introductions.remove(&d).unwrap();
        assert!(r.declaration(d).is_none());
    });
}

#[test]
fn wp515_unselected_directive_witness_with_indeterminate_key_refuses() {
    let src = "namespace legacy { using ::lib::pick; int pick(long); }\n\
               using namespace legacy; namespace client { int value = pick(1); }\n";
    with_reader(
        src,
        |_| {},
        |r, d, ws| {
            assert_eq!(ws.len(), 2, "{ws:?}");
            let selected = ws.iter().find(|x| x.selected).unwrap();
            let unselected = ws.iter().find(|x| !x.selected).unwrap();
            assert_ne!(selected.found, unselected.found);
            let actual = r.uses(d, ws.clone()).unwrap();
            assert_eq!(actual.len(), 1);
            assert_eq!(actual[0].found.len(), 2);
            assert_eq!(actual[0].supplied.len(), 1);

            let entity = r.w.entity(r.w.ast.strip_shadow(unselected.found));
            assert_ne!(entity, r.w.entity(r.w.ast.strip_shadow(selected.found)));
            let (key, _) = r.w.keys.get_mut(&entity).unwrap();
            let KeyRes::Key { cause, .. } = key else { panic!() };
            *cause = Some(Cause::Unaccounted("test"));
            assert!(r.uses(d, ws.clone()).is_err());
            r.w.keys.insert(entity, (KeyRes::None(None), 0));
            assert!(r.uses(d, ws).is_err());
        },
    );
}

#[test]
fn wp515_selected_callee_with_indeterminate_key_refuses_when_directive_only_loses() {
    let src = "namespace legacy { int pick(long); }\n\
               int pick(int);\n\
               using namespace legacy;\n\
               namespace client { int value = pick(1); }\n";
    with_reader(
        src,
        |_| {},
        |r, d, ws| {
            let [x] = ws.as_slice() else { panic!("{ws:?}") };
            assert!(!x.selected, "{x:?}");
            let DirectiveLookup::Written(id) = x.lookup else { panic!() };
            let callee = r.w.ast.written_refs.get(id).entity.unwrap();
            let witness_entity = r.w.entity(r.w.ast.strip_shadow(x.found));
            let callee_entity = r.w.entity(callee);
            assert_ne!(witness_entity, callee_entity);
            let actual = r.uses(d, ws.clone()).unwrap();
            assert_eq!(actual.len(), 1);
            assert!(actual[0].selected.is_some());
            assert!(actual[0].supplied.is_empty());

            let (key, _) = r.w.keys.get_mut(&callee_entity).unwrap();
            let KeyRes::Key { cause, .. } = key else { panic!() };
            *cause = Some(Cause::Unaccounted("test"));
            assert!(r.uses(d, ws.clone()).is_err());
            r.w.keys.insert(callee_entity, (KeyRes::None(None), 0));
            assert!(r.uses(d, ws).is_err());
        },
    );
}

#[test]
fn wp515_definition_lookup_with_one_indeterminate_directive_candidate_refuses() {
    let src = "namespace legacy { using ::lib::pick; int pick(long); }\n\
               using namespace legacy;\n\
               template<class T> int call(T t) { return pick(t); }\n";
    with_reader(
        src,
        |_| {},
        |r, d, ws| {
            assert_eq!(ws.len(), 2, "{ws:?}");
            assert!(ws.iter().all(|x| matches!(x.lookup, DirectiveLookup::Definition { .. })));
            let actual = r.uses(d, ws.clone()).unwrap();
            assert_eq!(actual.len(), 1);
            assert_eq!(actual[0].found.len(), 2);
            assert!(actual[0].selected.is_none());

            let entity = r.w.entity(r.w.ast.strip_shadow(ws[1].found));
            let (key, _) = r.w.keys.get_mut(&entity).unwrap();
            let KeyRes::Key { cause, .. } = key else { panic!() };
            *cause = Some(Cause::Unaccounted("test"));
            assert!(r.uses(d, ws.clone()).is_err());
            r.w.keys.insert(entity, (KeyRes::None(None), 0));
            assert!(r.uses(d, ws).is_err());
        },
    );
}
