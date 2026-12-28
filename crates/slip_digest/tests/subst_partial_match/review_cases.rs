//! Design 267r's binding proofs and their binding-preserving controls.

use super::*;
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::names::DeclNameView;
pub(super) use slip_kiln::kiln::ast::written_refs::RefRole;

fn names_match(ast: &Ast, mut actual: Option<DeclId>, path: &[&str]) -> bool {
    path.iter().rev().all(|name| {
        let Some(decl) = actual.map(|d| ast.decls.get(d)) else { return false };
        actual = decl.ctx();
        matches!(ast.names.view(decl.name()), DeclNameView::Identifier(s) if ast.symbols().as_str(s) == *name)
    })
}

pub(super) fn assert_bound_row(ast: &Ast, kind: RefRole, path: &[&str]) {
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

pub(super) fn proof_rename_rule() -> RuleTable {
    let cls = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns_key("n")),
        name: ident("S"),
        disc: None,
    }
    .id();
    RuleTable::new(
        [
            (KeyKind::Class, "h", "X"),
            (KeyKind::Variable, "h7", "k"),
            (KeyKind::Enumeration, "h6", "K"),
        ]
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

pub(super) fn proof_case(source: &str, kind: RefRole, path: &[&str], carried: &[Section]) {
    proof_case_as(source, kind, path, carried, false);
}

/// A binding proof whose match key Kiln WP-5018 charges: a `noexcept`
/// operand or the `sizeof` of a class template specialization. The binding row is still
/// recorded and the sections still carry it, but the key is indeterminate
/// (`substitution/unaccounted`) on every side, so the wrong image and the
/// control get the same verdict: a mismatch whose one finding is that
/// key, derived indeterminate. The strict proof is lost until Kiln
/// accounts the charge; it does not turn into a verified wrong image.
pub(super) fn charged_proof_case(source: &str, kind: RefRole, path: &[&str], carried: &[Section]) {
    proof_case_as(source, kind, path, carried, true);
}

fn proof_case_as(source: &str, kind: RefRole, path: &[&str], carried: &[Section], charged: bool) {
    let (pre, table) = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_bound_row(ast, kind, path);
    });
    let unit: Vec<Cause> = causes(&pre)
        .into_iter()
        .filter(|(name, _)| name.starts_with(UNIT_NAME))
        .map(|(_, cause)| cause)
        .collect();
    let expected: &[Cause] =
        if charged { &[Cause::Unaccounted("substitution/unaccounted")] } else { &[] };
    assert_eq!(unit, expected, "{path:?}");
    let (post, post_table) = proof_image(source, "B", &proof_rename_rule());
    let (control, control_table) = proof_image(source, "n=m", &relocate_rule());
    assert_sections(&format!("{path:?}"), &table, &post_table, &control_table, carried);
    let wrong = compare(&pre, &post);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{wrong:?}");
    let verdict = compare(&pre, &control);
    if charged {
        for pair in [&wrong, &verdict] {
            assert!(
                matches!(&pair.findings[..], [(FindingKind::DerivedIndeterminate, name)]
                    if name.starts_with(UNIT_NAME)),
                "{pair:?}"
            );
        }
        assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    } else {
        assert!(
            wrong.findings.iter().any(|(kind, name)| {
                *kind == FindingKind::DerivedChanged && name.starts_with(UNIT_NAME)
            }),
            "{wrong:?}"
        );
        assert_eq!(verdict.kind, VerdictKind::Verified, "{verdict:?}");
    }
    assert_row_count(&pre, &table);
    assert_row_count(&post, &post_table);
    assert_row_count(&control, &control_table);
}

pub(super) fn proof_image(source: &str, define: &str, rules: &RuleTable) -> (Output, Table) {
    inspect_cpp_with(source, rules, &Extra { defines: &[define], ..Extra::default() }, |_| ())
}

macro_rules! binding_proof {
    ($test:ident, $fixture:literal, [$($carried:ident),+], $role:ident, $($member:literal),+) => {
        binding_proof!(@ proof_case, $test, $fixture, [$($carried),+], $role, $($member),+);
    };
    // Kiln WP-5018 charges the match key (`charged_proof_case`).
    (charged $test:ident, $fixture:literal, [$($carried:ident),+], $role:ident, $($member:literal),+) => {
        binding_proof!(@ charged_proof_case, $test, $fixture, [$($carried),+], $role, $($member),+);
    };
    (@ $case:ident, $test:ident, $fixture:literal, [$($carried:ident),+], $role:ident, $($member:literal),+) => {
        #[test]
        fn $test() {
            $case(
                include_str!(concat!("../../../../docs/design/notes/267r-cxx/", $fixture, ".cpp")),
                RefRole::$role,
                &["n", "S", $($member),+],
                &[$($carried),+],
            );
        }
    };
}

binding_proof!(
    wa2a_ttp_in_typedef_qualifier,
    "wa2a_ttp_in_typedef_qualifier",
    [Rows],
    Template,
    "X",
    "Z"
);
binding_proof!(
    wa2a_ttp_in_alias_argument,
    "wa2a_ttp_in_alias_argument",
    [Rows],
    Template,
    "X",
    "Z"
);
binding_proof!(
    wa2a_ttp_in_expression_root,
    "wa2a_ttp_in_expression_root",
    [Rows],
    Template,
    "X",
    "Z"
);
binding_proof!(wa2a_ttp_in_bound, "wa2a_ttp_in_bound", [Rows], Template, "X", "Z");
binding_proof!(wa2b_bound_sizeof_type, "wa2b_bound_sizeof_type", [Slots, Rows], Type, "X");
binding_proof!(wa2b_bound_in_type_root, "wa2b_bound_in_type_root", [Slots, Rows], Type, "X");
binding_proof!(wa2b_bound_qualifier_argument, "wa2b_bound_qualifier_argument", [Rows], Type, "X");
// Kiln WP-5139 closes the variable initializer's key for vt<typename T::X>.
binding_proof!(
    wa2b_bound_variable_template,
    "wa2b_bound_variable_template",
    [Slots, Rows, Edges],
    Type,
    "X"
);
binding_proof!(wa2b_bound_value_binding, "wa2b_bound_value_binding", [Slots, Rows], Expr, "k");
binding_proof!(mf2_second_name_differs, "mf2_second_name_differs", [Rows], Type, "X");

#[test]
fn head_nttp_type() {
    const PRE: &str =
        "bindings in the match of PP<type-parameter-0-0 *, P> for <n::S *, (void *)nullptr>";
    let source = include_str!("../../../../docs/design/notes/267r-cxx/r_head_nttp_type.cpp");
    let pre = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_bound_row(ast, RefRole::Type, &["n", "S", "X"]);
    });
    let wrong = proof_image(source, "B", &proof_rename_rule());
    let control = proof_image(source, "n=m", &relocate_rule());
    assert_substitution_proof(
        "head_nttp_type",
        [&pre, &wrong, &control],
        [0, 1, 0, 0, 0],
        (1, 1),
        &[Slots, Rows],
        &[PRE],
    );
}

binding_proof!(r_bound_in_function_type, "r_bound_in_function_type", [Slots, Rows], Expr, "k");
// Kiln WP-5018: a `noexcept` operand.
binding_proof!(charged r_noexcept_operand, "r_noexcept_operand", [Slots, Rows], Type, "X");
binding_proof!(r_alignof_in_bound, "r_alignof_in_bound", [Slots, Rows], Type, "X");

/// Kiln WP-4256 records the designator's member lookup.
#[test]
fn r_designator_rows_since_kiln_wp4256() {
    let source = include_str!("../../../../docs/design/notes/267r-cxx/r_designator.cpp");
    proof_case(source, RefRole::Expr, &["n", "S", "k"], &[Slots, Rows]);
}

/// Kiln WP-4465 links the concrete default and WP-4651 also records the
/// settled definition-time default. The bound control verifies with both keys.
#[test]
fn r_ttp_default_in_qualifier_tracks_linked_default() {
    let source =
        include_str!("../../../../docs/design/notes/267r-cxx/r_ttp_default_in_qualifier.cpp");
    let pre = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_bound_row(ast, RefRole::Template, &["n", "S", "X", "Z"]);
    });
    let wrong = proof_image(source, "B", &proof_rename_rule());
    let control = proof_image(source, "n=m", &relocate_rule());
    assert_substitution_proof(
        "r_ttp_default_in_qualifier",
        [&pre, &wrong, &control],
        [0, 1, 0, 2, 0],
        (3, 3),
        &[Rows, Edges],
        &[
            "bindings in the match of PP<type-parameter-0-0, typename FD<type-parameter-0-0::X::template Z, typename type-parameter-0-0::X::template Z<int>>::type> for <n::S, void>",
        ],
    );
}

#[test]
fn head_nttp_type_value() {
    let source = include_str!("../../../../docs/design/notes/267r-cxx/r_head_nttp_type_value.cpp");
    let (pre, table) = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_bound_row(ast, RefRole::Expr, &["n", "S", "k"]);
    });
    let post = proof_image(source, "B", &proof_rename_rule());
    let control = proof_image(source, "n=m", &relocate_rule());
    let pre = (pre, table);
    for (out, _) in [&pre, &post] {
        assert_eq!(counter(out, "digest.substitution.head_operand"), 1);
    }
    refused_images(
        "head_nttp_type_value",
        [&pre, &post, &control],
        "substitution/head-operand",
        &[Slots, Rows],
    );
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

/// WP-4432 links `A1`'s type-id to an Alias key. Its keyed row and the
/// ordinary operand unit both reject the wrong image.
#[test]
fn n8_alias_underlying() {
    let source = include_str!("../../../../docs/design/notes/267r-cxx/n8_alias_underlying.cpp");
    let pre = digest_cpp(source, &RuleTable::empty(), &[]);
    assert_eq!(counter(&pre.0, "digest.substitution.rows.expanded"), 0);
    let wrong = proof_image(source, "B", &proof_rename_rule());
    let control = proof_image(source, "n=m", &relocate_rule());
    assert_substitution_proof(
        "n8_alias_underlying",
        [&pre, &wrong, &control],
        [0, 1, 0, 0, 1],
        (0, 2),
        &[Rows],
        &["A1::<operands>", "bindings in alias A1<n::S>"],
    );
}

/// The partial match's key chain: its own account, then the Alias it
/// delegates to, then the default argument the Alias delegates to.
fn delegated_accounts(ast: &Ast) -> [Option<u16>; 3] {
    let refs = &ast.written_refs;
    let (mut id, partial) = refs
        .subst_keys()
        .find(|(_, key)| key.kind == SubstKind::PartialMatch)
        .expect("partial match key");
    let mut accounts = [partial.unaccounted(), None, None];
    for (slot, kind) in [SubstKind::Alias, SubstKind::DefaultArg].into_iter().enumerate() {
        let [edge] = refs.subst_delegations(id) else {
            panic!("expected exactly one recorded {kind:?} delegation");
        };
        assert_eq!(edge.kind, kind);
        id = refs.subst_delegation_key(*edge).expect("committed target");
        accounts[slot + 1] = refs.subst_key(id).unaccounted();
    }
    accounts
}

/// Kiln WP-4825 records the enclosing class specialization's `UsingShadow`
/// on the qualifier row of the unqualified `In` of `In::k` in
/// `O<Base>::N<OtherE>`, a type found through the enclosing class's
/// dependent `using typename T::In;`, and routes the replayed default
/// argument through it: the shape
/// `match_refuses_a_default_account_reached_through_an_alias` used before
/// WP-360 is decided (accounts 0, 0, 1 before WP-4825; 0, 0, 0 now; no
/// cause). `In` names `Base::In` (`k` is 6), not `OtherE::In`: the
/// unqualified lookup does not search `N`'s dependent base. The variant
/// (the type named `X`) binds `X` to `n::S::X` through
/// `using typename T::X;`; the wrong image (`n::S::X` renamed, so `X`
/// finds `Base::X`) is rejected by the
/// default argument's own unit, and the relocation of `n` verifies. The
/// fail-closed path for an account reached through the alias stays pinned
/// by `fail_closed_missing_account_reached_through_alias`.
#[test]
fn match_reads_a_default_account_completed_through_an_enclosing_using_typename() {
    let source = "struct Base { struct In { static constexpr int k = 6; }; };\n\
        struct OtherE { struct In { static constexpr int k = 9; }; };\n\
        template<class T> struct O : T {\n\
        using typename T::In;\n\
        template<class X> struct N : X {\n\
        template<class U, int M = In::k + (int)sizeof(U)> struct I { using type = void; };\n\
        };\n\
        };\n\
        struct B {};\n\
        template<class T> using A1 = typename O<Base>::template N<T>::template I<B>::type;\n\
        template<class T, class = void> struct P { static constexpr int v = 0; };\n\
        template<class T> struct P<T, A1<T>> { static constexpr int v = 1; };\n\
        static_assert(P<OtherE>::v == 1);\n";
    let (out, table) = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_eq!(delegated_accounts(ast), [Some(0), Some(0), Some(0)]);
    });
    assert_eq!(table.keys, [0, 1, 0, 1, 1]);
    assert_eq!(substitution_causes(&out), [], "the match is decided");
    assert_eq!(counter(&out, "digest.substitution.unaccounted"), 0);

    let source = "struct Base { struct X { static constexpr int k = 6; }; };\n\
        namespace n { struct S : Base {\n\
        #ifndef B\n\
        struct X { static constexpr int k = 7; };\n\
        #else\n\
        struct h { static constexpr int k = 7; };\n\
        #endif\n\
        }; }\n\
        struct OtherE { struct X { static constexpr int k = 9; }; };\n\
        template<class T> struct O : T {\n\
        using typename T::X;\n\
        template<class Y> struct N : Y {\n\
        template<class U, int M = X::k + (int)sizeof(U)> struct I { using type = void; };\n\
        };\n\
        };\n\
        struct Z {};\n\
        template<class T> using A1 = typename O<n::S>::template N<T>::template I<Z>::type;\n\
        template<class T, class = void> struct P { static constexpr int v = 0; };\n\
        template<class T> struct P<T, A1<T>> { static constexpr int v = 1; };\n\
        static_assert(P<OtherE>::v == 1);\n";
    let pre = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_eq!(delegated_accounts(ast), [Some(0), Some(0), Some(0)]);
    });
    let wrong = proof_image(source, "B", &proof_rename_rule());
    let control = proof_image(source, "n=m", &relocate_rule());
    assert_substitution_proof(
        "match_reads_a_default_account_completed_through_an_enclosing_using_typename",
        [&pre, &wrong, &control],
        [0, 1, 0, 1, 1],
        (0, 5),
        &[Slots, Rows],
        &[
            "A1::<operands>",
            "O<n::S>::<using S::X>::<operands>",
            "O<n::S>::N<OtherE>::I",
            "O<n::S>::N<OtherE>::<operands>",
            "O<n::S>::N<OtherE>::<definition>::<operands>",
            "bindings in default argument 2 of O<n::S>::N<OtherE>::I for <Z>",
            "bindings in alias A1<OtherE>",
        ],
    );
}

/// Kiln WP-4773 keeps the enclosing class whose dependent `using T::V;`
/// the unqualified `V` of `O<Base>::N<OtherE>` found, and WP-4767 routes
/// the default argument's lookup through it: the shape
/// `match_refuses_a_default_account_reached_through_an_alias` used before
/// WP-349 is decided (accounts 0, 0, 0; no cause). The variant, with a
/// static data member, binds `k` to `n::S::k` through `using T::k;`; the
/// wrong image (`n::S::k` renamed, so `k` finds `Base::k`) is rejected by
/// the default argument's own unit, and the relocation of `n` verifies.
#[test]
fn match_reads_a_default_account_completed_through_an_enclosing_using() {
    let source = "struct Base { enum { V = 6 }; };\n\
        struct OtherE { enum { V = 9 }; };\n\
        template<class T> struct O : T {\n\
        using T::V;\n\
        template<class X> struct N : X {\n\
        template<class U, int M = (int)V + (int)sizeof(U)> struct I { using type = void; };\n\
        };\n\
        };\n\
        struct B {};\n\
        template<class T> using A1 = typename O<Base>::template N<T>::template I<B>::type;\n\
        template<class T, class = void> struct P { static constexpr int v = 0; };\n\
        template<class T> struct P<T, A1<T>> { static constexpr int v = 1; };\n\
        static_assert(P<OtherE>::v == 1);\n";
    let (out, table) = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_eq!(delegated_accounts(ast), [Some(0), Some(0), Some(0)]);
    });
    assert_eq!(table.keys, [0, 1, 0, 1, 1]);
    assert_eq!(substitution_causes(&out), [], "the match is decided");
    assert_eq!(counter(&out, "digest.substitution.unaccounted"), 0);

    let source = "struct Base { static constexpr int k = 6; };\n\
        namespace n { struct S : Base {\n\
        #ifndef B\n\
        static constexpr int k = 7;\n\
        #else\n\
        static constexpr int h7 = 7;\n\
        #endif\n\
        }; }\n\
        struct OtherE { static constexpr int k = 9; };\n\
        template<class T> struct O : T {\n\
        using T::k;\n\
        template<class X> struct N : X {\n\
        template<class U, int M = k + (int)sizeof(U)> struct I { using type = void; };\n\
        };\n\
        };\n\
        struct Z {};\n\
        template<class T> using A1 = typename O<n::S>::template N<T>::template I<Z>::type;\n\
        template<class T, class = void> struct P { static constexpr int v = 0; };\n\
        template<class T> struct P<T, A1<T>> { static constexpr int v = 1; };\n\
        static_assert(P<OtherE>::v == 1);\n";
    let pre = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_eq!(delegated_accounts(ast), [Some(0), Some(0), Some(0)]);
    });
    let wrong = proof_image(source, "B", &proof_rename_rule());
    let control = proof_image(source, "n=m", &relocate_rule());
    assert_substitution_proof(
        "match_reads_a_default_account_completed_through_an_enclosing_using",
        [&pre, &wrong, &control],
        [0, 1, 0, 1, 1],
        (0, 4),
        &[Slots, Rows],
        &[
            "A1::<operands>",
            "O<n::S>::N<OtherE>::I",
            "O<n::S>::<using S::k>::<operands>",
            "O<n::S>::N<OtherE>::<definition>::<operands>",
            "bindings in default argument 2 of O<n::S>::N<OtherE>::I for <Z>",
            "bindings in alias A1<OtherE>",
        ],
    );
}

/// Kiln WP-4659 completes the default argument of a member template that
/// reads the enclosing class's parameter (`typename T::template R<...>`):
/// the match reached through the Alias is decided, not refused. The
/// variant binds `U::X` to `n::S::X` there; the wrong image (`n::S::X`
/// renamed, so `U::X` finds `Base::X`) is rejected by the default
/// argument's own unit, and the relocation of `n` verifies.
#[test]
fn match_reads_a_default_account_completed_through_an_alias() {
    let source = "template<class T> struct O {\n\
        template<class U, class W = typename T::template R<typename U::X>>\n\
        struct I { using type = W; };\n\
        };\n\
        struct A { template<class> using R = void; };\n\
        struct B { using X = int; };\n\
        template<class T> using A1 = typename O<T>::template I<B>::type;\n\
        template<class T, class = void> struct P { static constexpr int v = 0; };\n\
        template<class T> struct P<T, A1<T>> { static constexpr int v = 1; };\n\
        static_assert(P<A>::v == 1);\n";
    let (out, table) = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_eq!(delegated_accounts(ast), [Some(0), Some(0), Some(0)]);
    });
    assert_eq!(table.keys, [0, 1, 0, 1, 1]);
    assert_eq!(substitution_causes(&out), [], "the match is decided");
    assert_eq!(counter(&out, "digest.substitution.unaccounted"), 0);

    let source = "struct Base { struct X { int m; }; };\n\
        namespace n { struct S : Base {\n\
        #ifndef B\n\
        struct X { int m; };\n\
        #else\n\
        struct h { int m; };\n\
        #endif\n\
        }; }\n\
        struct A { template<class> using R = void; };\n\
        template<class T> struct O {\n\
        template<class U, class W = typename T::template R<typename U::X>>\n\
        struct I { using type = W; };\n\
        };\n\
        template<class T> using A1 = typename O<A>::template I<T>::type;\n\
        template<class T, class = void> struct P { static constexpr int v = 0; };\n\
        template<class T> struct P<T, A1<T>> { static constexpr int v = 1; };\n\
        static_assert(P<n::S>::v == 1);\n";
    let pre = inspect_cpp(source, &RuleTable::empty(), &[], |ast| {
        assert_eq!(delegated_accounts(ast), [Some(0), Some(0), Some(0)]);
    });
    let wrong = proof_image(source, "B", &proof_rename_rule());
    let control = proof_image(source, "n=m", &relocate_rule());
    assert_substitution_proof(
        "match_reads_a_default_account_completed_through_an_alias",
        [&pre, &wrong, &control],
        [0, 1, 0, 1, 1],
        (0, 3),
        &[Slots, Rows],
        &["bindings in default argument 2 of O<A>::I for <n::S>", "O<A>::I::<operands>"],
    );
}

#[test]
fn n8_member_typedef_underlying() {
    let source =
        include_str!("../../../../docs/design/notes/267r-cxx/n8_member_typedef_underlying.cpp");
    let (pre, table) = digest_cpp(source, &RuleTable::empty(), &[]);
    let (post, post_table) = proof_image(source, "B", &proof_rename_rule());
    let (control, control_table) = proof_image(source, "n=m", &relocate_rule());
    assert_sections("n8_member_typedef_underlying", &table, &post_table, &control_table, &[]);
    let wrong = compare(&pre, &post);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{wrong:?}");
    assert!(wrong.findings.iter().any(|(_, name)| name.contains("E3<n::S>")), "{wrong:?}");
    assert!(!wrong.findings.iter().any(|(_, name)| name.starts_with(UNIT_NAME)), "{wrong:?}");
    assert_eq!(compare(&pre, &control).kind, VerdictKind::Verified);
    assert_row_count(&pre, &table);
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

fn role_case(expr: &str, role: RefRole, name: Option<&str>, carried: &[Section]) {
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
    assert_eq!(counter(&pre, &format!("digest.substitution.rows.role.{}", role.spelling())), 1);
    let (post, post_table) = proof_image(&source, "B", &RuleTable::empty());
    let (relocated, relocated_table) = proof_image(&source, "n=m", &relocate_rule());
    assert_sections(expr, &table, &post_table, &relocated_table, carried);
    let wrong = compare(&pre, &post);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{wrong:?}");
    assert!(
        wrong.findings.iter().any(|(kind, name)| {
            *kind == FindingKind::DerivedChanged && name.starts_with(UNIT_NAME)
        }),
        "{wrong:?}"
    );
    let control = compare(&pre, &relocated);
    assert_eq!(control.kind, VerdictKind::Verified, "{control:?}");
    assert_row_count(&pre, &table);
}

#[test]
fn rows_role_type() {
    role_case("typename T::X", RefRole::Type, Some("X"), &[Slots, Rows]);
}
#[test]
fn rows_role_nns() {
    role_case("typename T::X::Y", RefRole::Nns, Some("X"), &[Rows]);
}
#[test]
fn rows_role_template() {
    role_case("typename T::template Z<int>", RefRole::Template, Some("Z"), &[Rows, Edges]);
}
#[test]
fn rows_role_expr() {
    role_case("decltype(T::k)", RefRole::Expr, Some("k"), &[Slots, Rows]);
}
#[test]
fn rows_role_member() {
    role_case("decltype(T().m)", RefRole::Member, Some("m"), &[Slots, Rows]);
}
#[test]
fn rows_role_operator() {
    role_case("decltype(T() + T())", RefRole::Operator, None, &[Slots, Rows]);
}

#[test]
fn bound_selection_in_root() {
    let source =
        include_str!("../../../../docs/design/notes/267r-cxx/r_bound_selection_in_root.cpp");
    let (pre, table) = digest_cpp(source, &RuleTable::empty(), &[]);
    assert_eq!(table.keyed_rows, 0);
    let (post, post_table) = proof_image(source, "B", &RuleTable::empty());
    let (control, control_table) = proof_image(source, "n=m", &relocate_rule());
    assert_sections("bound_selection_in_root", &table, &post_table, &control_table, &[Slots]);
    let wrong = compare(&pre, &post);
    assert_eq!(wrong.kind, VerdictKind::Mismatch, "{wrong:?}");
    assert!(
        wrong.findings.iter().any(|(kind, name)| {
            *kind == FindingKind::DerivedChanged && name.starts_with(UNIT_NAME)
        }),
        "{wrong:?}"
    );
    assert!(counter(&pre, "digest.operands.site.3") > 0);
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
            tokens: &[],
            owned_lists: false,
            symbols: None,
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
    let rows_start = trace.sections.iter().find(|(label, _)| *label == "rows").unwrap().1;
    let rows_end = trace.sections.iter().find(|(label, _)| *label == "edges").unwrap().1;
    assert_eq!(
        &trace.stream[usize::try_from(rows_start).unwrap()..usize::try_from(rows_end).unwrap()],
        rows.as_bytes(),
        "{trace:?}"
    );
}

/// The typedef qualifier's argument is bound in the match: a row of the
/// rows section (the frozen walk that also read it from the root is gone
/// with form B, design 267r2 §3 step 1).
#[test]
fn typedef_qualifier_binding_is_a_row() {
    let source = "template<class> struct E { using type = void; };
        struct S { struct X {}; };
        template<class T, class = void> struct P;
        template<class T> struct P<T, typename E<typename T::X>::type> {};
        P<S> selected;";
    let (trace, names) = substitution_trace(source);
    let rows = trace.sections.iter().find(|(label, _)| *label == "rows").expect("rows").1;
    let key = names.iter().find(|(_, name)| name == "S::X").unwrap().0;
    assert!(trace.refs.iter().any(|r| r.key == key && r.offset >= rows), "{trace:?}");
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
    // Whether the root carries the binding too (`[slots, rows]`) or only
    // the rows do (`[rows]`), per construction (`positions.tsv`) and
    // wrapper (`positions-wrappers.txt`): an alias argument and a
    // `decltype` operand are read from the root; a member typedef's
    // qualifier argument is not (design 267r2 §3 step 6).
    const IN_SLOTS: [[bool; 4]; 9] = [
        [true, false, true, false],
        [true, true, true, true],
        [true, false, true, false],
        [true, true, true, true],
        [false, false, false, false],
        [true, false, true, false],
        [true, true, true, true],
        [true, true, true, true],
        [true, true, true, true],
    ];
    let head = include_str!("../../../../docs/design/notes/267r-cxx/positions-head.h");
    let constructions = include_str!("../../../../docs/design/notes/267r-cxx/positions.tsv");
    let wrappers = include_str!("../../../../docs/design/notes/267r-cxx/positions-wrappers.txt");
    let mut cases = 0;
    for (i, row) in constructions.lines().enumerate() {
        let [role, member, ty] = row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let role = RefRole::ALL.into_iter().find(|r| r.spelling() == role).unwrap();
        let path = ["n", "S"].into_iter().chain(member.split("::")).collect::<Vec<_>>();
        for (j, wrapper) in wrappers.lines().enumerate() {
            let slot = wrapper.replace("{type}", ty);
            let source = format!(
                "{head}\n
                template<class T> struct P<T, {slot}> {{ static constexpr int v = 1; }};
                static_assert(P<n::S>::v == 1);"
            );
            let carried: &[Section] = if IN_SLOTS[i][j] { &[Slots, Rows] } else { &[Rows] };
            // Kiln WP-5018 charges a `noexcept` operand (row 3) under
            // every wrapper. Kiln WP-6366 charges `sizeof(E<…>)` (wrapper 2)
            // over every row: the operand completes `E<…>`, and no row names
            // that class. The front end's WP-6780 is to record it; then the
            // strict proof of these eight comes back. What `slip verify` says
            // of two of them: `slip_cli`, `verify::completed_class`.
            if constructions_charged(i) || j == 2 {
                charged_proof_case(&source, role, &path, carried);
            } else {
                proof_case(&source, role, &path, carried);
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 36);
}

/// The rows of `positions.tsv` whose match key Kiln WP-5018 charges: the
/// `noexcept` operand.
fn constructions_charged(row: usize) -> bool {
    row == 3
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
        for ty in ["n::S", "n::S&", "n::S&&"] {
            let source = format!("{head}\n{helper}<{ty}> use;");
            let (pre, table) = digest_cpp(&source, &RuleTable::empty(), &[]);
            // Reference collapsing strips Kiln's replacement marker
            // from the result. The class is a caller argument, with
            // no dependent name in the pattern to account for, and
            // Kiln's account says so (re-check 2's ruling).
            assert_eq!(table.unaccounted, [Some(0)]);
            assert_eq!(table.keyed_rows, 0);
            assert!(!causes(&pre).iter().any(|(name, _)| name.starts_with(UNIT_NAME)));
            let (post, _) = proof_image(&source, "n=m", &relocate_rule());
            assert_eq!(compare(&pre, &post).kind, VerdictKind::Verified);
        }
    }
}
