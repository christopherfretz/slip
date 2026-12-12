//! Re-checks 1 and 2 of WP-267, landed (design 267r2 §3.1 steps 4, 5, 7, 8,
//! 10 and 12). Every body is proved by clang 19: re-check 1's in
//! `docs/design/notes/267r-cxx/` (`prove.py`), re-check 2's in
//! `docs/design/notes/267r-cxx/r2/` (`prove.py`). Each compiles as the pre
//! (`PRE_IMAGE`, nothing defined), the wrong image (`-DB`: `n::S`'s `X`,
//! `k` and `K` renamed `h`, `h7` and `h6`, so `T::X`, `T::k` and `T::K`
//! bind `Base`'s; rules `h -> X`, `h7 -> k`, `h6 -> K`) and the control
//! (`-Dn=m`, rule `m -> n`).

use super::review_cases::{
    RefRole, charged_proof_case, proof_case, proof_image, proof_rename_rule,
};
use super::*;

macro_rules! r1 {
    ($n:literal) => {
        include_str!(concat!("../../../../docs/design/notes/267r-cxx/", $n, ".cpp"))
    };
}

macro_rules! r2 {
    ($n:literal) => {
        include_str!(concat!("../../../../docs/design/notes/267r-cxx/r2/", $n, ".cpp"))
    };
}

fn images(source: &str, wrong_rules: &RuleTable) -> [(Output, Table); 3] {
    [
        proof_image(source, "PRE_IMAGE", &RuleTable::empty()),
        proof_image(source, "B", wrong_rules),
        proof_image(source, "n=m", &relocate_rule()),
    ]
}

/// The wrong image is rejected by the match's own unit (`derived_changed`),
/// no substitution unit fails closed, and the control verifies.
fn rejected(name: &str, source: &str, rules: &RuleTable, carried: &[Section]) -> Pair {
    let [pre, wrong, control] = images(source, rules);
    assert_eq!(pre.1.partial_keys, 1, "{name}: {:?}", pre.1);
    for (out, _) in [&pre, &wrong, &control] {
        assert_eq!(substitution_causes(out), [], "{name}");
    }
    assert_sections(name, &pre.1, &wrong.1, &control.1, carried);
    let verdict = compare(&pre.0, &wrong.0);
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{name}: {verdict:?}");
    assert!(
        verdict.findings.iter().any(|(kind, unit)| {
            *kind == FindingKind::DerivedChanged && unit.starts_with(UNIT_NAME)
        }),
        "{name}: not rejected by the match's unit: {verdict:?}"
    );
    let control_verdict = compare(&pre.0, &control.0);
    assert_eq!(control_verdict.kind, VerdictKind::Verified, "{name}: control {control_verdict:?}");
    for (out, table) in [&pre, &wrong, &control] {
        assert_row_count(out, table);
    }
    verdict
}

/// Every image's match unit is indeterminate for `cause`; with `operands`,
/// the wrong image is also rejected by that declaration's operand unit
/// (today's second witness, which the account does not replace).
fn refused(
    name: &str,
    source: &str,
    cause: &'static str,
    carried: &[Section],
    operands: Option<&str>,
) {
    let [pre, wrong, control] = images(source, &proof_rename_rule());
    refused_images(name, [&pre, &wrong, &control], cause, carried);
    if let Some(unit) = operands {
        let verdict = compare(&pre.0, &wrong.0);
        assert!(
            verdict
                .findings
                .iter()
                .any(|(kind, name)| { *kind == FindingKind::DerivedChanged && name == unit }),
            "{name}: {unit} does not reject the wrong image: {verdict:?}"
        );
    }
}

/// WP-4696 accounts for the pure dependent base of the partial match.
fn dependent_base_match(
    name: &str,
    source: &str,
    rows: usize,
    carried: &[Section],
    wrong_names: &[&str],
) {
    let [pre, wrong, control] = images(source, &proof_rename_rule());
    assert_substitution_proof(
        name,
        [&pre, &wrong, &control],
        [0, 1, 0, 0, 0],
        (rows, rows),
        carried,
        wrong_names,
    );
}

fn keyed_proof(
    name: &str,
    source: &str,
    keys: [usize; 5],
    rows: usize,
    carried: &[Section],
    wrong: &[&str],
) {
    let [pre, wrong_image, control] = images(source, &proof_rename_rule());
    assert_substitution_proof(
        name,
        [&pre, &wrong_image, &control],
        keys,
        (0, rows),
        carried,
        wrong,
    );
}

/// No binding of the match changes (`-DB` is a no-op for it): both images
/// verify and nothing fails closed (re-check 2's guard-width controls).
fn verifies(name: &str, source: &str) {
    let [pre, wrong, control] = images(source, &proof_rename_rule());
    for (tag, image) in [("wrong", &wrong), ("control", &control)] {
        let verdict = compare(&pre.0, &image.0);
        assert_eq!(verdict.kind, VerdictKind::Verified, "{name} {tag}: {verdict:?}");
        assert_eq!(substitution_causes(&image.0), [], "{name} {tag}");
    }
    assert_eq!(substitution_causes(&pre.0), [], "{name}");
    assert_eq!(pre.1.partial_keys, 1, "{name}: {:?}", pre.1);
    assert_sections(name, &pre.1, &wrong.1, &control.1, &[]);
}

// ---- Step 4 (MF-1): re-check 1's controls and probes ----

/// Re-check 1's control for `wa2b_bound_qualifier_argument`: the same
/// qualifier in a template argument, no array bound. Kiln WP-5018 charges
/// the `sizeof` of `W<...>`, a class template specialization.
#[test]
fn wa2_control_no_bound_type() {
    let source = r1!("wa2_control_no_bound_type");
    charged_proof_case(source, RefRole::Type, &["n", "S", "X"], &[Rows]);
}

/// Re-check 1's control for `wa2b_bound_value_binding`: the value binding
/// outside a bound. Kiln WP-5018 charges the `sizeof` of `W<T::k>`.
#[test]
fn wa2_control_no_bound_value() {
    let source = r1!("wa2_control_no_bound_value");
    charged_proof_case(source, RefRole::Expr, &["n", "S", "k"], &[Slots, Rows]);
}

#[test]
fn template_name_in_qualifier() {
    let source = r1!("template_name_in_qualifier");
    proof_case(source, RefRole::Nns, &["n", "S", "X"], &[Rows]);
}

#[test]
fn decltype_in_alias_arg() {
    let source = r1!("decltype_in_alias_arg");
    proof_case(source, RefRole::Type, &["n", "S", "X"], &[Rows]);
}

/// `T::K` names an enumeration (rule `h6 -> K`).
#[test]
fn enum_in_qualifier_arg() {
    let source = r1!("enum_in_qualifier_arg");
    proof_case(source, RefRole::Type, &["n", "S", "K"], &[Rows]);
}

/// `G<T>::X` reaches `n::S::X` through `using typename U::X`; the using
/// declaration's own operand unit also rejects the wrong image.
#[test]
fn using_decl_dependent_base_compares_after_wp4696() {
    dependent_base_match(
        "using_decl_dependent_base",
        r1!("using_decl_dependent_base"),
        2,
        &[Rows],
        &[
            "bindings in the match of PP<type-parameter-0-0, typename F<typename G<type-parameter-0-0>::X>::type> for <n::S, void>",
            "G<n::S>::<using S::X>::<operands>",
        ],
    );
}

/// In this N-8 alias chain, WP-4432 links the Alias keys and the match's
/// account is zero. The unread Alias keys still refuse both comparisons.
/// `A1`'s operand unit independently rejects the wrong image.
#[test]
fn nested_alias_underlying() {
    keyed_proof(
        "nested_alias_underlying",
        r1!("nested_alias_underlying"),
        [0, 1, 0, 0, 2],
        2,
        &[Rows],
        &["A1::<operands>", "bindings in alias A1<n::S>"],
    );
}

// ---- Step 8 (N-1): a qualified template name in a dependent qualifier ----

/// Kiln WP-4470 gives `E4<typename T::X>::template Z<int>` its keyed rows.
/// Since Kiln WP-5008 the pattern's argument prints with its qualifier
/// (`typename E4<...>::template Z<int>::type`), where
/// it printed `typename template Z<int>::type` before.
#[test]
fn qtn_rows_since_kiln_wp4470() {
    let name = "qtn_qualifier_argument";
    let [pre, wrong, control] = images(r1!("qtn_qualifier_argument"), &proof_rename_rule());
    for (label, (out, table)) in [("pre", &pre), ("wrong", &wrong), ("control", &control)] {
        assert_eq!(table.keys, [0, 1, 0, 0, 0], "{name} {label}: {table:?}");
        assert_eq!(table.keyed_rows, 3, "{name} {label}: {table:?}");
        assert_eq!(table.unaccounted, [Some(0)], "{name} {label}: {table:?}");
        assert_eq!(causes(out), [], "{name} {label}");
        assert_row_count(out, table);
    }
    assert_sections(name, &pre.1, &wrong.1, &control.1, &[Rows]);
    let verdict = compare(&pre.0, &wrong.0);
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    assert_eq!(
        verdict.findings,
        [(
            FindingKind::DerivedChanged,
            "bindings in the match of PP<type-parameter-0-0, typename E4<typename type-parameter-0-0::X>::template Z<int>::type> for <n::S, void>"
                .to_owned(),
        )]
    );
    let verdict = compare(&pre.0, &control.0);
    assert_eq!(verdict.kind, VerdictKind::Verified, "{verdict:?}");
    assert_eq!(verdict.findings, []);
}

// ---- Step 12 (N-7): the rows are a list ----

/// `n::S`'s `X` and `Y` exchange what they declare (rules `X -> Y`,
/// `Y -> X`): the partial's two rows bind the other member each. As a set
/// the rows would be equal; the rows section must differ (and the slots,
/// which hold the substituted root).
#[test]
fn rows_keep_their_order_image() {
    let cls = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns_key("n")),
        name: ident("S"),
        disc: None,
    }
    .id();
    let exchange = |after: &str, before: &str| Rule {
        parent: Parent::Unit(cls),
        kind: KeyKind::Class,
        name: ident(after),
        disc: None,
        to_parent: Parent::Unit(cls),
        to_name: ident(before),
    };
    let rules = RuleTable::new(vec![exchange("X", "Y"), exchange("Y", "X")]).expect("rules");
    rejected(
        "rows_keep_their_order_image",
        r1!("rows_keep_their_order_image"),
        &rules,
        &[Slots, Rows],
    );
}

// ---- Step 5: re-check 2's bodies ----

const DEPENDENT_BASE_UNIT: &str =
    "bindings in the match of PP<type-parameter-0-0, void> for <n::S, void>";

#[test]
fn dependent_base_compares_after_wp4696() {
    dependent_base_match(
        "dependent_base",
        r2!("dependent_base"),
        1,
        &[Slots, Rows],
        &[DEPENDENT_BASE_UNIT],
    );
}

#[test]
fn dependent_base_template_member_compares_after_wp4696() {
    dependent_base_match(
        "dependent_base_template_member",
        r2!("dependent_base_template_member"),
        2,
        &[Slots, Rows],
        &[DEPENDENT_BASE_UNIT],
    );
}

#[test]
fn pack_second() {
    rejected("pack_second", r2!("pack_second"), &proof_rename_rule(), &[Slots, Rows]);
}

#[test]
fn member_partial() {
    rejected("member_partial", r2!("member_partial"), &proof_rename_rule(), &[Slots, Rows]);
}

/// `A::X` is bound when `O<n::S>` is instantiated, not by the match: the
/// slot holds the substituted `void_t<…, T>`, and `O<n::S>`'s operand unit
/// rejects too.
#[test]
fn member_partial_outer_binding() {
    let source = r2!("member_partial_outer_binding");
    let verdict = rejected("member_partial_outer_binding", source, &proof_rename_rule(), &[Slots]);
    assert!(verdict.findings.iter().any(|(_, name)| name == "O<n::S>::<operands>"), "{verdict:?}");
}

#[test]
fn macro_whole_partial() {
    rejected(
        "macro_whole_partial",
        r2!("macro_whole_partial"),
        &proof_rename_rule(),
        &[Slots, Rows],
    );
}

#[test]
fn macro_head_nttp() {
    let [pre, wrong, control] = images(r2!("macro_head_nttp"), &proof_rename_rule());
    assert_substitution_proof(
        "macro_head_nttp",
        [&pre, &wrong, &control],
        [0, 1, 0, 0, 0],
        (1, 1),
        &[Slots, Rows],
        &["bindings in the match of PH<type-parameter-0-0 *, P> for <n::S *, (void *)nullptr>"],
    );
}

#[test]
fn bound_constant_in_args() {
    let source = r2!("bound_constant_in_args");
    rejected("bound_constant_in_args", source, &proof_rename_rule(), &[Slots, Rows]);
}

#[test]
fn bound_array_of_member() {
    let source = r2!("bound_array_of_member");
    rejected("bound_array_of_member", source, &proof_rename_rule(), &[Slots, Rows]);
}

/// The legacy operand and the default's own bindings detect the change.
#[test]
fn alias_default() {
    alias_default_proof("alias_default", r2!("alias_default"));
}

#[test]
fn alias_default_in_void_t() {
    alias_default_proof("alias_default_in_void_t", r2!("alias_default_in_void_t"));
}

#[test]
fn alias_default_nested() {
    alias_default_proof("alias_default_nested", r2!("alias_default_nested"));
}

fn alias_default_proof(name: &str, source: &str) {
    keyed_proof(
        name,
        source,
        [0, 1, 0, 1, 0],
        1,
        &[Slots, Rows],
        &["ED::<operands>", "bindings in default argument 2 of ED for <n::S>"],
    );
}

#[test]
fn head_alias_value() {
    let [pre, wrong, control] = images(r2!("head_alias_value"), &proof_rename_rule());
    assert_substitution_proof(
        "head_alias_value",
        [&pre, &wrong, &control],
        [0, 1, 0, 0, 1],
        (0, 1),
        &[Slots, Rows],
        &["A::<operands>", "bindings in alias A<n::S>"],
    );
}

#[test]
fn head_alias_type() {
    let [pre, wrong, control] = images(r2!("head_alias_type"), &proof_rename_rule());
    assert_substitution_proof(
        "head_alias_type",
        [&pre, &wrong, &control],
        [0, 1, 0, 0, 1],
        (0, 1),
        &[Slots, Rows],
        &["bindings in alias VP<n::S>", "VP::<operands>"],
    );
}

#[test]
fn pack_in_alias_expansion() {
    keyed_proof(
        "pack_in_alias_expansion",
        r2!("pack_in_alias_expansion"),
        [0, 1, 0, 0, 1],
        2,
        &[Slots, Rows],
        &["bindings in alias VX<Base, n::S>", "VX::<operands>"],
    );
}

/// The slot holds the substituted alias. WP-4432 supplies the member
/// alias key with the binding selected for the specialisation.
#[test]
fn member_alias_of_class_template() {
    keyed_proof(
        "member_alias_of_class_template",
        r2!("member_alias_of_class_template"),
        [0, 1, 0, 0, 1],
        1,
        &[Slots, Rows],
        &[
            "bindings in alias Tr<int>::R<n::S>",
            "bindings in the match of PP<type-parameter-0-0, void> for <n::S, void>",
            "Tr<int>::R::<operands>",
        ],
    );
}

/// WP-4657 accounts for the member alias's enclosing class lookup.
#[test]
fn member_alias_dependent_outer_tracks_enclosing_binding() {
    let [pre, wrong, control] = images(r2!("member_alias_dependent_outer"), &proof_rename_rule());
    assert_substitution_proof(
        "member_alias_dependent_outer",
        [&pre, &wrong, &control],
        [0, 1, 0, 0, 1],
        (1, 2),
        &[Slots, Rows],
        &[
            "bindings in alias Tr<n::S>::R<int>",
            "Tr<n::S>::<operands>",
            "bindings in the match of PP<type-parameter-0-0, void> for <n::S, void>",
            "Tr<n::S>::R",
        ],
    );
}

/// Kiln WP-4456 supplies the missing row for the macro-written argument
/// of the member partial. The relocated control verifies.
#[test]
fn macro_member_partial_rows_since_kiln_wp4456() {
    let source = r2!("macro_member_partial");
    let pre = proof_image(source, "PRE_IMAGE", &RuleTable::empty());
    assert_eq!(pre.1.unaccounted, [Some(0)], "{:?}", pre.1);
    assert_eq!(pre.1.keyed_rows, 1, "{:?}", pre.1);
    rejected("macro_member_partial", source, &proof_rename_rule(), &[Slots, Rows]);
}

#[test]
fn macro_qualifier_fn_rows_since_kiln_wp4456() {
    rejected("macro_qualifier_fn", r2!("macro_qualifier_fn"), &proof_rename_rule(), &[Slots, Rows]);
}

#[test]
fn macro_object_like_rows_since_kiln_wp4456() {
    rejected("macro_object_like", r2!("macro_object_like"), &proof_rename_rule(), &[Slots, Rows]);
}

#[test]
fn macro_nested_template_id_rows_since_kiln_wp4456() {
    rejected(
        "macro_nested_template_id",
        r2!("macro_nested_template_id"),
        &proof_rename_rule(),
        &[Rows],
    );
}

/// A head non-type parameter whose type holds a bound with a binding: no
/// root slot holds it (KR-267r-2), so `head-operand` refuses.
#[test]
fn head_bound_operand_refused_until_kiln_kr267r2() {
    let source = r2!("head_bound_operand");
    refused("head_bound_operand", source, "substitution/head-operand", &[Slots, Rows], None);
}

#[test]
fn bound_deduced_array() {
    verifies("bound_deduced_array", r2!("bound_deduced_array"));
}

#[test]
fn folded_control_plain() {
    verifies("folded_control_plain", r2!("folded_control_plain"));
}

#[test]
fn folded_deduced_bitint() {
    verifies("folded_deduced_bitint", r2!("folded_deduced_bitint"));
}

#[test]
fn folded_deduced_vector() {
    verifies("folded_deduced_vector", r2!("folded_deduced_vector"));
}

// ---- Step 7 (SF-2): `head-operand` stays as wide as it is ----

/// The literal `4` in a head NTTP type holds no selection, but Slip does
/// not decide which expression forms can (design 267r2 step 7): the
/// control is refused until Kiln gives the head NTTP type a root slot.
#[test]
fn head_literal_operand_verifies_once_kiln_kr267r2_lands() {
    let source = r2!("head_literal_operand");
    refused("head_literal_operand", source, "substitution/head-operand", &[Rows], None);
}

/// The same shape without the literal now reaches a `Type` slot (WP-4246).
#[test]
fn head_no_literal() {
    let [pre, wrong, control] = images(r2!("head_no_literal"), &proof_rename_rule());
    assert_substitution_proof(
        "head_no_literal",
        [&pre, &wrong, &control],
        [0, 1, 0, 0, 0],
        (2, 2),
        &[Rows],
        &["bindings in the match of PL<type-parameter-0-0, void, N> for <n::S, void, 0>"],
    );
}

// ---- Variants of the bug class (fix round 3, N-5): a binding in a
// root's bound that no ordinary operand holds ----

/// A function pointer type's `noexcept` operand in the match's argument:
/// the bound is read from the root, and the rows hold `T::X`.
#[test]
fn noexcept_in_root() {
    let source = r1!("noexcept_in_root");
    proof_case(source, RefRole::Type, &["n", "S", "X"], &[Slots, Rows]);
}

/// A vector size in the match's argument is folded (Kiln keeps the
/// count, not the expression): every image's unit is
/// `substitution/folded`, the relocation included.
#[test]
fn vector_size_in_root() {
    refused(
        "vector_size_in_root",
        r1!("vector_size_in_root"),
        "substitution/folded",
        &[Slots, Rows],
        None,
    );
}

/// A lambda's `noexcept` operand in the match's argument: the closure has
/// no owner Slip can name, so every image's unit is unsupported
/// (`local/closure-owner`), including the binding-preserving relocation.
#[test]
fn lambda_noexcept_in_root() {
    let [pre, wrong, control] = images(r1!("lambda_noexcept_in_root"), &proof_rename_rule());
    assert_sections("lambda_noexcept_in_root", &pre.1, &wrong.1, &control.1, &[]);
    for (tag, (out, _)) in [("pre", &pre), ("wrong", &wrong), ("control", &control)] {
        let causes = substitution_causes(out);
        assert!(
            causes.iter().any(|(unit, cause)| {
                unit.starts_with(UNIT_NAME) && *cause == Cause::Unsupported("local/closure-owner")
            }),
            "{tag}: {causes:?}"
        );
    }
    let verdict = compare(&pre.0, &wrong.0);
    assert_ne!(verdict.kind, VerdictKind::Verified, "{verdict:?}");
    let verdict = compare(&pre.0, &control.0);
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    assert_eq!(
        verdict.findings,
        [
            (
                FindingKind::DerivedIndeterminate,
                "bindings in the match of PP<type-parameter-0-0, void> for <m::S, void>".to_owned(),
            ),
            (
                FindingKind::DerivedIndeterminate,
                "PP<type-parameter-0-0, void>::<operands>".to_owned(),
            ),
        ],
        "{verdict:?}"
    );
}
