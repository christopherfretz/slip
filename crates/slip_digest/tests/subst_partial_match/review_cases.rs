//! Design 267r's binding proofs and their binding-preserving controls.

use super::*;
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::written_refs::RefRole;

fn names_match(ast: &Ast, mut actual: Option<DeclId>, path: &[&str]) -> bool {
    path.iter().rev().all(|name| {
        let Some(decl) = actual.map(|d| ast.decls.get(d)) else { return false };
        actual = decl.ctx();
        matches!(ast.names.view(decl.name()), DeclNameView::Identifier(s) if ast.symbols().as_str(s) == *name)
    })
}

fn assert_bound_row(ast: &Ast, kind: RefRole, path: &[&str]) {
    let refs = &ast.written_refs;
    assert!(
        refs.subst_keys().any(|(id, key)| {
            key.kind == SubstKind::PartialMatch
                && refs.subst_rows(id).iter().any(|row| {
                    refs.get(row.entry).role == kind && names_match(ast, row.entity, path)
                })
        }),
        "missing {kind:?} binding {path:?}"
    );
}

fn proof_rename_rule() -> RuleTable {
    let cls = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns_key("n")),
        name: ident("S"),
        disc: None,
    }
    .id();
    RuleTable::new(
        [(KeyKind::Class, "h", "X"), (KeyKind::Variable, "h7", "k")]
            .into_iter()
            .map(|(kind, after, before)| Rule {
                parent: Parent::Unit(cls),
                kind,
                name: ident(after),
                disc: None,
                to_parent: Parent::Unit(cls),
                to_name: ident(before),
            })
            .collect(),
    )
    .expect("valid proof rename table")
}

fn proof_case(source: &str, kind: RefRole, path: &[&str]) {
    let (pre, table) = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_bound_row(ast, kind, path);
    });
    assert_row_count(&pre, &table);
    assert_eq!(counter(&pre, "digest.substitution.names_unexplained"), 0);
    assert!(!causes(&pre).iter().any(|(name, _)| name.starts_with(UNIT_NAME)));
    let (post, post_table) = proof_image(source, "B", &proof_rename_rule());
    assert_row_count(&post, &post_table);
    let wrong = compare(&pre, &post);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{wrong:?}");
    assert!(
        wrong.findings.iter().any(|(kind, name)| {
            *kind == FindingKind::DerivedChanged && name.starts_with(UNIT_NAME)
        }),
        "{wrong:?}"
    );
    let (control, control_table) = proof_image(source, "n=m", &relocate_rule());
    assert_row_count(&control, &control_table);
    let verdict = compare(&pre, &control);
    assert_eq!(verdict.kind, VerdictKind::Verified, "{verdict:?}");
}

fn proof_image(source: &str, define: &str, rules: &RuleTable) -> (Output, Table) {
    inspect_cpp_with(source, rules, &Extra { defines: &[define], ..Extra::default() }, |_| ())
}

macro_rules! binding_proof {
    ($test:ident, $fixture:literal, $role:ident, $($member:literal),+) => {
        #[test]
        fn $test() {
            proof_case(
                include_str!(concat!("../../../../docs/design/notes/267r-cxx/", $fixture, ".cpp")),
                RefRole::$role,
                &["n", "S", $($member),+],
            );
        }
    };
}

binding_proof!(wa2a_ttp_in_typedef_qualifier, "wa2a_ttp_in_typedef_qualifier", Template, "X", "Z");
binding_proof!(wa2a_ttp_in_alias_argument, "wa2a_ttp_in_alias_argument", Template, "X", "Z");
binding_proof!(wa2a_ttp_in_expression_root, "wa2a_ttp_in_expression_root", Template, "X", "Z");
binding_proof!(wa2a_ttp_in_bound, "wa2a_ttp_in_bound", Template, "X", "Z");
binding_proof!(wa2b_bound_sizeof_type, "wa2b_bound_sizeof_type", Type, "X");
binding_proof!(wa2b_bound_in_type_root, "wa2b_bound_in_type_root", Type, "X");
binding_proof!(wa2b_bound_qualifier_argument, "wa2b_bound_qualifier_argument", Type, "X");
binding_proof!(wa2b_bound_variable_template, "wa2b_bound_variable_template", Type, "X");
binding_proof!(wa2b_bound_value_binding, "wa2b_bound_value_binding", Expr, "k");
binding_proof!(mf2_second_name_differs, "mf2_second_name_differs", Type, "X");
binding_proof!(head_nttp_type, "r_head_nttp_type", Type, "X");
binding_proof!(r_ttp_default_in_qualifier, "r_ttp_default_in_qualifier", Template, "X", "Z");
binding_proof!(r_bound_in_function_type, "r_bound_in_function_type", Expr, "k");
binding_proof!(r_noexcept_operand, "r_noexcept_operand", Type, "X");
binding_proof!(r_designator, "r_designator", Expr, "k");
binding_proof!(r_alignof_in_bound, "r_alignof_in_bound", Type, "X");

#[test]
fn head_nttp_type_value() {
    let source = include_str!("../../../../docs/design/notes/267r-cxx/r_head_nttp_type_value.cpp");
    let (pre, table) = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_bound_row(ast, RefRole::Expr, &["n", "S", "k"]);
    });
    let (post, post_table) = proof_image(source, "B", &proof_rename_rule());
    for (out, table) in [(&pre, table), (&post, post_table)] {
        assert_row_count(out, &table);
        assert_eq!(counter(out, "digest.substitution.head_operand"), 1);
        assert!(causes(out).iter().any(|(name, cause)| {
            name.starts_with(UNIT_NAME) && *cause == Cause::Unaccounted("substitution/head-operand")
        }));
    }
    let wrong = compare(&pre, &post);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{wrong:?}");
}

#[test]
fn rows_empty_expansion() {
    let source =
        include_str!("../../../../docs/design/notes/267r-cxx/r_empty_expansion_not_reached.cpp");
    let (pre, table) = digest_cpp(source, &RuleTable::empty(), &[]);
    assert_row_count(&pre, &table);
    assert_eq!(table.partial_keys, 2);
    assert_eq!(table.keyed_rows, 1);
    assert_eq!(table.unaccounted, [Some(0), Some(0)]);
    assert!(!causes(&pre).iter().any(|(name, _)| name.starts_with(UNIT_NAME)));
}

#[test]
fn rows_builtin_operator() {
    let source = include_str!("../../../../docs/design/notes/267r-cxx/wa2a_ttp_in_bound.cpp");
    let (pre, table) = digest_cpp(source, &RuleTable::empty(), &[]);
    let (control, _) = proof_image(source, "n=m", &relocate_rule());
    assert_row_count(&pre, &table);
    assert_eq!(counter(&pre, "digest.substitution.rows.builtin"), 1);
    assert_eq!(counter(&pre, "digest.substitution.rows.role.operator"), 1);
    assert_eq!(compare(&pre, &control).kind, VerdictKind::Verified);
}

#[test]
fn rows_still_dependent() {
    let source = "template<class T, class = void> struct G { static const int v = 0; };
        template<class T>
        struct G<T, decltype(void(T()), void([](auto x) { return x.f(T()); }))> {
            static const int v = 1;
        };
        struct H {};
        static_assert(G<H>::v == 1);";
    let (pre, table) = digest_cpp(source, &RuleTable::empty(), &[]);
    assert_row_count(&pre, &table);
    assert_eq!(table.partial_keys, 1);
    assert_eq!(counter(&pre, "digest.substitution.rows.dependent"), 1);
    // The synthetic closure's owner is already outside the parent
    // partial's supported domain. The keyed row itself is dependent.
    let binding_causes = causes(&pre)
        .into_iter()
        .filter(|(name, _)| name.starts_with(UNIT_NAME))
        .collect::<Vec<_>>();
    assert_eq!(binding_causes.len(), 1, "{binding_causes:?}");
    assert_eq!(binding_causes[0].1, Cause::Unsupported("local/closure-owner"));
}

#[test]
fn n8_alias_underlying() {
    let source = include_str!("../../../../docs/design/notes/267r-cxx/n8_alias_underlying.cpp");
    let (pre, table) = digest_cpp(source, &RuleTable::empty(), &[]);
    assert_eq!(counter(&pre, "digest.substitution.rows.expanded"), 0);
    let (post, post_table) = proof_image(source, "B", &proof_rename_rule());
    let wrong = compare(&pre, &post);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{wrong:?}");
    assert!(
        wrong.findings.iter().any(|(kind, name)| {
            *kind == FindingKind::DerivedChanged
                && name.contains("A1")
                && name.ends_with("::<operands>")
        }),
        "{wrong:?}"
    );
    // WP-4432 links A1: the PartialMatch has no local row and a zero
    // account. The unread Alias still makes the binding-preserving control
    // indeterminate while Form A declines the delegation.
    let (control, control_table) = proof_image(source, "n=m", &relocate_rule());
    for (out, table) in [(&pre, table), (&post, post_table), (&control, control_table)] {
        assert_eq!(table.partial_keys, 1);
        assert_eq!(table.other_keys, 1);
        assert_eq!(table.keyed_rows, 0);
        assert_eq!(table.unaccounted, [Some(0)]);
        assert_eq!(counter(out, "digest.substitution.unread.alias"), 1);
        assert!(causes(out).contains(&(
            "<substitution kind alias>".to_owned(),
            Cause::Unaccounted("substitution/kind"),
        )));
    }
    let good = compare(&pre, &control);
    assert_eq!(good.kind, VerdictKind::Mismatch, "{good:?}");
    assert_eq!(
        good.findings,
        [(FindingKind::DerivedIndeterminate, "<substitution kind alias>".to_owned())],
        "{good:?}"
    );
}

#[test]
fn n8_member_typedef_underlying() {
    let source =
        include_str!("../../../../docs/design/notes/267r-cxx/n8_member_typedef_underlying.cpp");
    let (pre, table) = digest_cpp(source, &RuleTable::empty(), &[]);
    assert_row_count(&pre, &table);
    let (post, _) = proof_image(source, "B", &proof_rename_rule());
    let wrong = compare(&pre, &post);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{wrong:?}");
    assert!(wrong.findings.iter().any(|(_, name)| name.contains("E3<n::S>")), "{wrong:?}");
    assert!(!wrong.findings.iter().any(|(_, name)| name.starts_with(UNIT_NAME)), "{wrong:?}");
}

#[test]
fn fail_closed_folded() {
    let source = "template<class...> using void_t = void;
        template<class T, class = void> struct G { static constexpr int v = 0; };
        template<class T> struct G<T, void_t<_BitInt(sizeof(typename T::X) * 8)>> {
            static constexpr int v = 1;
        };
        struct S { using X = int; };
        static_assert(G<S>::v == 1);";
    let (pre, table) = digest_cpp(source, &RuleTable::empty(), &[]);
    assert_row_count(&pre, &table);
    assert_eq!(table.partial_keys, 1);
    assert_eq!(counter(&pre, "digest.substitution.folded"), 1);
    assert!(has(&causes(&pre), "substitution/folded"));
}

const ROLE_HEAD: &str = "template<class...> using void_t = void;
    struct Base {
        struct X { using Y = int; };
        template<class> using Z = int;
        static constexpr int k = 1;
        int m;
        int operator+(Base) const;
    };
    namespace n { struct S : Base {
#ifndef B
        struct X { using Y = int; };
        template<class> using Z = int;
        static constexpr int k = 1;
        int m;
        int operator+(S) const;
#endif
    }; }";

fn role_case(expr: &str, role: RefRole, name: Option<&str>) {
    let source = format!(
        "{ROLE_HEAD}\n
        template<class T, class = void> struct PP {{ static constexpr int v = 0; }};
        template<class T> struct PP<T, void_t<{expr}>> {{ static constexpr int v = 1; }};
        static_assert(PP<n::S>::v == 1);"
    );
    let (pre, table) = inspect_cpp(&source, &RuleTable::empty(), &[], |ast| {
        if let Some(name) = name {
            assert_bound_row(ast, role, &["n", "S", name]);
        } else {
            let refs = &ast.written_refs;
            assert!(refs.subst_keys().any(|(id, key)| {
                key.kind == SubstKind::PartialMatch
                    && refs.subst_rows(id).iter().any(|row| {
                        refs.get(row.entry).role == RefRole::Operator
                            && row.entity.is_some_and(|d| {
                                let decl = ast.decls.get(d);
                                matches!(ast.names.view(decl.name()), DeclNameView::Operator(_))
                                    && names_match(ast, decl.ctx(), &["n", "S"])
                            })
                    })
            }));
        }
    });
    assert_row_count(&pre, &table);
    assert_eq!(counter(&pre, &format!("digest.substitution.rows.role.{}", role.spelling())), 1);
    let (post, _) = proof_image(&source, "B", &RuleTable::empty());
    let wrong = compare(&pre, &post);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{wrong:?}");
    assert!(
        wrong.findings.iter().any(|(kind, name)| {
            *kind == FindingKind::DerivedChanged && name.starts_with(UNIT_NAME)
        }),
        "{wrong:?}"
    );
    let (relocated, _) = proof_image(&source, "n=m", &relocate_rule());
    let control = compare(&pre, &relocated);
    assert_eq!(control.kind, VerdictKind::Verified, "{control:?}");
}

#[test]
fn rows_role_type() {
    role_case("typename T::X", RefRole::Type, Some("X"));
}
#[test]
fn rows_role_nns() {
    role_case("typename T::X::Y", RefRole::Nns, Some("X"));
}
#[test]
fn rows_role_template() {
    role_case("typename T::template Z<int>", RefRole::Template, Some("Z"));
}
#[test]
fn rows_role_expr() {
    role_case("decltype(T::k)", RefRole::Expr, Some("k"));
}
#[test]
fn rows_role_member() {
    role_case("decltype(T().m)", RefRole::Member, Some("m"));
}
#[test]
fn rows_role_operator() {
    role_case("decltype(T() + T())", RefRole::Operator, None);
}

#[test]
fn bound_selection_in_root() {
    let source =
        include_str!("../../../../docs/design/notes/267r-cxx/r_bound_selection_in_root.cpp");
    let (pre, table) = digest_cpp(source, &RuleTable::empty(), &[]);
    assert_eq!(table.keyed_rows, 0);
    let (post, _) = proof_image(source, "B", &RuleTable::empty());
    let wrong = compare(&pre, &post);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{wrong:?}");
    assert!(
        wrong.findings.iter().any(|(kind, name)| {
            *kind == FindingKind::DerivedChanged && name.starts_with(UNIT_NAME)
        }),
        "{wrong:?}"
    );
    assert!(counter(&pre, "digest.operands.site.3") > 0);
    let (control, _) = proof_image(source, "n=m", &relocate_rule());
    let good = compare(&pre, &control);
    assert_eq!(good.kind, VerdictKind::Verified, "{good:?}");
}

fn substitution_trace(source: &str) -> (slip_digest::trace::Trace, Vec<(Digest, String)>) {
    let files = [("main.cpp", source)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let path = |f| p.sm.file_name(f).as_bytes().to_vec();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let rules = RuleTable::empty();
        let options = Options {
            rules: &rules,
            read_only: ReadOnly::new(&|_| false),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        let o = digest(&input, &options);
        let keys = o
            .names
            .iter()
            .filter(|(_, name)| name.starts_with(UNIT_NAME))
            .map(|(key, _)| *key)
            .collect::<Vec<_>>();
        assert_eq!(keys.len(), 1);
        let traced = slip_digest::trace::trace(&input, &options, &keys);
        assert!(!traced.panicked);
        (traced.traces.into_iter().next().expect("recorded substitution trace"), o.names)
    })
    .expect("snippet parses")
}

#[test]
fn rows_keep_their_order() {
    // Z sorts after A, but the match reaches Z first. Both denote int.
    let source = "template<class...> using void_t = void;
        struct S { using A = int; using Z = int; };
        template<class T, class = void> struct P { static constexpr int v = 0; };
        template<class T> struct P<T, void_t<typename T::Z, typename T::A>> {
            static constexpr int v = 1;
        };
        static_assert(P<S>::v == 1);";
    let (trace, names) = substitution_trace(source);
    let mut rows = slip_model::wire::Encoder::default();
    rows.uv(2);
    for (entry, name) in ["S::Z", "S::A"].into_iter().enumerate() {
        let key = names.iter().find(|(_, candidate)| candidate == name).expect(name).0;
        rows.uv(entry as u64).uv(RefRole::Type as u64).uv(0).uv(1).uv(1).digest(&key).uv(0);
    }
    assert!(trace.stream.ends_with(rows.as_bytes()), "encoded rows differ: {trace:?}");
    let names_before_rows: Vec<_> = trace.refs[..trace.refs.len() - 2]
        .iter()
        .map(|r| names.iter().find(|(key, _)| *key == r.key).unwrap().1.as_str())
        .collect();
    assert_eq!(names_before_rows, ["S::Z", "S::A"], "frozen root names");
}

#[test]
fn frozen_root_names_read_the_typedef_qualifier() {
    let source = "template<class> struct E { using type = void; };
        struct S { struct X {}; };
        template<class T, class = void> struct P;
        template<class T> struct P<T, typename E<typename T::X>::type> {};
        P<S> selected;";
    let (trace, names) = substitution_trace(source);
    let before_rows = &trace.refs[..trace.refs.len() - 2];
    let key = names.iter().find(|(_, name)| name == "S::X").unwrap().0;
    assert!(before_rows.iter().any(|r| r.key == key), "frozen qualifier name missing");
}

#[test]
fn rows_found_shadow() {
    let source = "struct B { using type = int; };
        template<class> struct E : B { using B::type; };
        struct S { using X = int; };
        template<class T, class = int> struct P { static constexpr int v = 0; };
        template<class T> struct P<T, typename E<typename T::X>::type> {
            static constexpr int v = 1;
        };
        static_assert(P<S>::v == 1);";
    let (trace, names) = substitution_trace(source);
    let tail_names = trace
        .refs
        .iter()
        .rev()
        .take(2)
        .map(|r| names.iter().find(|(key, _)| *key == r.key).expect("named reference").1.as_str())
        .collect::<Vec<_>>();
    assert_eq!(tail_names, ["E<int>::<shadow B::type>", "B::type"]);
}

#[test]
fn every_position_binds() {
    let head = include_str!("../../../../docs/design/notes/267r-cxx/positions-head.h");
    let constructions = include_str!("../../../../docs/design/notes/267r-cxx/positions.tsv");
    let wrappers = include_str!("../../../../docs/design/notes/267r-cxx/positions-wrappers.txt");
    let mut cases = 0;
    for row in constructions.lines() {
        let [role, member, ty] = row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let role = RefRole::ALL.into_iter().find(|r| r.spelling() == role).unwrap();
        let path = ["n", "S"].into_iter().chain(member.split("::")).collect::<Vec<_>>();
        for wrapper in wrappers.lines() {
            let slot = wrapper.replace("{type}", ty);
            let source = format!(
                "{head}\n
                template<class T> struct P<T, {slot}> {{ static constexpr int v = 1; }};
                static_assert(P<n::S>::v == 1);"
            );
            proof_case(&source, role, &path);
            cases += 1;
        }
    }
    assert_eq!(cases, 36);
}

#[test]
fn reference_collapse_keeps_the_caller_out_of_the_rows() {
    let head = "template<class...> using V = void;
        template<class T, class = void> struct L;
        template<class T> struct L<T, V<T&>> {};
        template<class T, class = void> struct R;
        template<class T> struct R<T, V<T&&>> {};
        namespace n { struct S {}; }";
    for helper in ["L", "R"] {
        for (ty, unexplained) in [("n::S", 0), ("n::S&", 1), ("n::S&&", 1)] {
            let source = format!("{head}\n{helper}<{ty}> use;");
            let (pre, table) = digest_cpp(&source, &RuleTable::empty(), &[]);
            assert_eq!(table.unaccounted, [Some(0)]);
            assert_eq!(table.keyed_rows, 0);
            // Reference collapsing strips Kiln's replacement marker
            // from the result. The class is a caller argument, with
            // no dependent name in the pattern to account for.
            assert_eq!(counter(&pre, "digest.substitution.names_unexplained"), unexplained);
            let (post, _) = proof_image(&source, "n=m", &relocate_rule());
            assert_eq!(compare(&pre, &post).kind, VerdictKind::Verified);
        }
    }
}
