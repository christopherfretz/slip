//! Design 267r2 §7.1: a binding made inside an alias template, a default
//! template argument or a constraint, compared through the key that holds
//! it (`docs/design/notes/267r2-cxx/`, each fixture proved by clang 19 in
//! `prove.py`/`proofs.txt` there; `_pre` is the original, `_post` the wrong
//! image (class `A` declared in `n2`, rule `n2::A` is `n1::A`; swaps also
//! `n1::B` is `n2::B`), `_ctl` the control (`n1` renamed `m1`)).
//!
//! At Kiln `07530ba1e`, the enclosing match's incomplete account
//! refused the in-match cases, while plain cases verified without keys.
//! WP-4432 and WP-4479 supply Alias keys, WP-4465 and WP-4481 supply
//! `DefaultArg` keys, and WP-4483 supplies Satisfaction keys. At
//! `cc449f4ed`, the parent match accounts are complete. Slip refuses
//! the unread keys through one `substitution/kind` sentinel per kind
//! until WP-267 §4 gives each kind a reader.
//!
//! These are a module of the `subst_partial_match` binary, not a binary of
//! their own, so they cost no extra link in CI; filter with `subst_keyed::`.

use super::*;

fn ns(n: &str) -> Digest {
    ns_key(n)
}

fn class_rule(from: &str, to: &str, cls: &str) -> Rule {
    Rule {
        parent: Parent::Unit(ns(from)),
        kind: KeyKind::Class,
        name: ident(cls),
        disc: None,
        to_parent: Parent::Unit(ns(to)),
        to_name: ident(cls),
    }
}

/// The wrong image's rules: `n2::A` is `n1::A` (and, for a swap, `n1::B`
/// is `n2::B`).
fn wrong_rules(swap: bool) -> RuleTable {
    let mut rules = vec![class_rule("n2", "n1", "A")];
    if swap {
        rules.push(class_rule("n1", "n2", "B"));
    }
    RuleTable::new(rules).expect("rules")
}

/// The control's rule: `m1` is `n1`.
fn control_rules() -> RuleTable {
    RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("m1"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("n1"),
    }])
    .expect("rules")
}

macro_rules! fixture {
    ($name:literal) => {
        [
            include_str!(concat!("../../../../docs/design/notes/267r2-cxx/", $name, "_pre.cpp")),
            include_str!(concat!("../../../../docs/design/notes/267r2-cxx/", $name, "_post.cpp")),
            include_str!(concat!("../../../../docs/design/notes/267r2-cxx/", $name, "_ctl.cpp")),
        ]
    };
}

fn images([pre, post, ctl]: [&str; 3], std: &str, swap: bool) -> [(Output, Table); 3] {
    let extra = Extra::default();
    [
        inspect_std(pre, std, &RuleTable::empty(), &extra, |_| ()),
        inspect_std(post, std, &wrong_rules(swap), &extra, |_| ()),
        inspect_std(ctl, std, &control_rules(), &extra, |_| ()),
    ]
}

/// Pin the exact unread kinds and any independent witness on the wrong image.
fn refused_by_unread_keys(
    name: &str,
    fixture: [&str; 3],
    std: &str,
    swap: bool,
    (matches, rows): (usize, usize),
    unread: &[(SubstKind, usize)],
    additional_wrong: &[(FindingKind, &str)],
) {
    let [pre, wrong, control] = images(fixture, std, swap);
    let mut keys = [0; KIND_WORDS.len()];
    keys[kind_index(SubstKind::PartialMatch)] = matches;
    let mut sentinels = Vec::new();
    for &(kind, count) in unread {
        let index = kind_index(kind);
        keys[index] = count;
        sentinels.push(format!("<substitution kind {}>", KIND_WORDS[index]));
    }
    sentinels.sort_unstable();
    let expected_causes: Vec<_> = sentinels
        .iter()
        .map(|name| (name.clone(), Cause::Unaccounted("substitution/kind")))
        .collect();
    let expected_findings: Vec<_> =
        sentinels.into_iter().map(|name| (FindingKind::DerivedIndeterminate, name)).collect();
    let accounts = vec![Some(0); matches];
    for (image, (out, table)) in [("pre", &pre), ("wrong", &wrong), ("control", &control)] {
        assert_eq!(table.keys, keys, "{name} {image}: {table:?}");
        assert_eq!(table.partial_keys, matches, "{name} {image}: {table:?}");
        assert_eq!(table.keyed_rows, rows, "{name} {image}: {table:?}");
        assert_eq!(table.unaccounted, accounts, "{name} {image}: {table:?}");
        assert_eq!(unit_names(out).len(), matches, "{name} {image}");
        assert_row_count(out, table);
        for (i, kind) in KIND_WORDS.iter().enumerate().skip(2) {
            assert_eq!(
                counter(out, &format!("digest.substitution.unread.{kind}")),
                keys[i] as u64,
                "{name} {image}: unread {kind}"
            );
        }
        let mut actual_causes = substitution_causes(out);
        actual_causes.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(actual_causes, expected_causes, "{name} {image}");
    }
    if matches != 0 {
        assert_sections(name, &pre.1, &wrong.1, &control.1, &[]);
    }

    let is_substitution =
        |unit: &str| unit.starts_with(UNIT_NAME) || unit.starts_with("<substitution");
    let wrong = compare(&pre.0, &wrong.0);
    let control = compare(&pre.0, &control.0);
    for (image, verdict) in [("wrong", &wrong), ("control", &control)] {
        assert_eq!(verdict.kind, VerdictKind::Mismatch, "{name} {image}: {verdict:?}");
        let mut actual_findings: Vec<_> =
            verdict.findings.iter().filter(|(_, unit)| is_substitution(unit)).cloned().collect();
        actual_findings.sort_unstable();
        assert_eq!(actual_findings, expected_findings, "{name} {image}: {verdict:?}");
    }
    let additional: Vec<_> = wrong
        .findings
        .iter()
        .filter(|(_, unit)| !is_substitution(unit))
        .map(|(kind, unit)| (*kind, unit.as_str()))
        .collect();
    assert_eq!(additional, additional_wrong, "{name}: wrong {wrong:?}");
    if matches == 0 {
        assert_eq!(control.findings, expected_findings, "{name}: control {control:?}");
    } else {
        assert!(
            !control.findings.iter().any(|(kind, _)| *kind == FindingKind::DerivedChanged),
            "{name}: control changed: {control:?}"
        );
    }
}

// ---- Step 2: inside a match ----

// Kiln WP-4432 records Alias keys for the match's linked delegations.

#[test]
fn swap_alias_refused_until_alias_units() {
    refused_by_unread_keys(
        "swap_alias",
        fixture!("swap_alias"),
        "c++17",
        true,
        (2, 0),
        &[(SubstKind::Alias, 2)],
        &[],
    );
}

#[test]
fn move_alias_refused_until_alias_units() {
    refused_by_unread_keys(
        "move_alias",
        fixture!("move_alias"),
        "c++17",
        false,
        (3, 0),
        &[(SubstKind::Alias, 3)],
        &[],
    );
}

#[test]
fn move_alias_nested_refused_until_alias_units() {
    refused_by_unread_keys(
        "move_alias_nested",
        fixture!("move_alias_nested"),
        "c++17",
        false,
        (3, 0),
        &[(SubstKind::Alias, 6)],
        &[],
    );
}

#[test]
fn move_alias_shared_refused_until_alias_units() {
    refused_by_unread_keys(
        "move_alias_shared",
        fixture!("move_alias_shared"),
        "c++17",
        false,
        (6, 0),
        &[(SubstKind::Alias, 3)],
        &[],
    );
}

#[test]
fn move_alias_head_nttp_refused_until_alias_units() {
    const PRE_A: &str =
        "bindings in the match of PH<type-parameter-0-0 *, P> for <n1::A *, (int *)nullptr>";
    const WRONG_A: &str =
        "bindings in the match of PH<type-parameter-0-0 *, P> for <n2::A *, (int *)nullptr>";
    const CONTROL_A: &str =
        "bindings in the match of PH<type-parameter-0-0 *, P> for <m1::A *, (int *)nullptr>";
    const C: &str =
        "bindings in the match of PH<type-parameter-0-0 *, P> for <n2::C *, (int *)nullptr>";
    assert_head_type_refusal(
        "move_alias_head_nttp",
        images(fixture!("move_alias_head_nttp"), "c++17", false),
        [&[PRE_A, C], &[WRONG_A, C], &[CONTROL_A, C]],
        (0, 2),
        &[],
        [
            &[(FindingKind::DerivedChanged, "R::<operands>")],
            &[(FindingKind::Removed, "<static_assert>"), (FindingKind::Added, "<static_assert>")],
        ],
    );
}

#[test]
fn move_member_alias_refused_until_alias_units() {
    refused_by_unread_keys(
        "move_member_alias",
        fixture!("move_member_alias"),
        "c++17",
        false,
        (3, 0),
        &[(SubstKind::Alias, 3)],
        &[],
    );
}

#[test]
fn move_alias_pack_refused_until_alias_units() {
    refused_by_unread_keys(
        "move_alias_pack",
        fixture!("move_alias_pack"),
        "c++17",
        false,
        (2, 0),
        &[(SubstKind::Alias, 2)],
        &[],
    );
}

// Kiln WP-4465 links the DefaultArg keys. WP-4432 links the Alias
// keys in the combined case.

#[test]
fn move_default_in_match_refused_until_default_arg_units() {
    refused_by_unread_keys(
        "move_default_in_match",
        fixture!("move_default_in_match"),
        "c++17",
        false,
        (3, 3),
        &[(SubstKind::DefaultArg, 3)],
        &[],
    );
}

#[test]
fn move_alias_default_in_match_refused_until_alias_and_default_arg_units() {
    refused_by_unread_keys(
        "move_alias_default_in_match",
        fixture!("move_alias_default_in_match"),
        "c++17",
        false,
        (3, 0),
        &[(SubstKind::Alias, 3), (SubstKind::DefaultArg, 3)],
        &[],
    );
}

// Kiln WP-4483 records the Satisfaction keys.

#[test]
fn move_concept_in_match_refused_until_satisfaction_units() {
    refused_by_unread_keys(
        "move_concept_in_match",
        fixture!("move_concept_in_match"),
        "c++20",
        false,
        (3, 0),
        &[(SubstKind::Satisfaction, 6)],
        &[],
    );
}

#[test]
fn move_requires_in_match_refused_until_satisfaction_units() {
    refused_by_unread_keys(
        "move_requires_in_match",
        fixture!("move_requires_in_match"),
        "c++20",
        false,
        (3, 0),
        &[(SubstKind::Satisfaction, 3)],
        &[],
    );
}

// ---- Step 3: outside a match ----

// Kiln WP-4479 commits Alias keys for concrete substitutions outside matches.

#[test]
fn move_plain_refused_until_alias_units() {
    refused_by_unread_keys(
        "move_plain",
        fixture!("move_plain"),
        "c++17",
        false,
        (0, 0),
        &[(SubstKind::Alias, 3)],
        &[],
    );
}

#[test]
fn swap_plain_refused_until_alias_units() {
    refused_by_unread_keys(
        "swap_plain",
        fixture!("swap_plain"),
        "c++17",
        true,
        (0, 0),
        &[(SubstKind::Alias, 2)],
        &[],
    );
}

#[test]
fn move_plain_alias_of_alias_refused_until_alias_units() {
    refused_by_unread_keys(
        "move_plain_alias_of_alias",
        fixture!("move_plain_alias_of_alias"),
        "c++17",
        false,
        (0, 0),
        &[(SubstKind::Alias, 6)],
        &[],
    );
}

#[test]
fn move_plain_member_alias_refused_until_alias_units() {
    refused_by_unread_keys(
        "move_plain_member_alias",
        fixture!("move_plain_member_alias"),
        "c++17",
        false,
        (0, 0),
        &[(SubstKind::Alias, 3)],
        &[],
    );
}

/// Kiln WP-4544 owns the additional ordinary refusal of `x`.
#[test]
fn move_plain_fn_template_refused_until_alias_units() {
    refused_by_unread_keys(
        "move_plain_fn_template",
        fixture!("move_plain_fn_template"),
        "c++17",
        false,
        (0, 0),
        &[(SubstKind::Alias, 3)],
        &[],
    );
}

#[test]
fn move_plain_class_member_refused_until_alias_units() {
    refused_by_unread_keys(
        "move_plain_class_member",
        fixture!("move_plain_class_member"),
        "c++17",
        false,
        (0, 0),
        &[(SubstKind::Alias, 3)],
        &[],
    );
}

// Kiln WP-4481 commits DefaultArg keys for concrete defaults outside matches.

#[test]
fn move_default_plain_refused_until_default_arg_units() {
    refused_by_unread_keys(
        "move_default_plain",
        fixture!("move_default_plain"),
        "c++17",
        false,
        (0, 0),
        &[(SubstKind::DefaultArg, 3)],
        &[],
    );
}

#[test]
fn swap_default_plain_refused_until_default_arg_units() {
    refused_by_unread_keys(
        "swap_default_plain",
        fixture!("swap_default_plain"),
        "c++17",
        true,
        (0, 0),
        &[(SubstKind::DefaultArg, 2)],
        &[],
    );
}

#[test]
fn move_var_default_plain_refused_until_default_arg_units() {
    refused_by_unread_keys(
        "move_var_default_plain",
        fixture!("move_var_default_plain"),
        "c++17",
        false,
        (0, 0),
        &[(SubstKind::DefaultArg, 3)],
        &[],
    );
}

// Kiln WP-4483 commits Satisfaction keys outside matches.

#[test]
fn move_concept_plain_refused_until_satisfaction_units() {
    refused_by_unread_keys(
        "move_concept_plain",
        fixture!("move_concept_plain"),
        "c++20",
        false,
        (0, 0),
        &[(SubstKind::Satisfaction, 6)],
        &[],
    );
}

/// Kiln WP-4544 owns the additional ordinary refusal of `x`.
#[test]
fn move_requires_fn_plain_refused_until_satisfaction_units() {
    refused_by_unread_keys(
        "move_requires_fn_plain",
        fixture!("move_requires_fn_plain"),
        "c++20",
        false,
        (0, 0),
        &[(SubstKind::Satisfaction, 3)],
        &[],
    );
}

// ---- Re-check 2's direct swap (design 267r2 step 5): the call is written
// in the partial's own argument, so its rows hold it ----

/// `n1::A` and `n2::B` exchange namespaces; ADL in `f(mk<T>())`, written
/// directly in the match, picks the other `f` for each. The rows reject it.
#[test]
fn swap_direct() {
    let extra = Extra::default();
    let pre = inspect_std(
        include_str!("../../../../docs/design/notes/267r-cxx/r2/swap_direct_pre.cpp"),
        "c++20",
        &RuleTable::empty(),
        &extra,
        |_| (),
    );
    let post = inspect_std(
        include_str!("../../../../docs/design/notes/267r-cxx/r2/swap_direct_post.cpp"),
        "c++20",
        &wrong_rules(true),
        &extra,
        |_| (),
    );
    assert_eq!(pre.1.partial_keys, 2, "{:?}", pre.1);
    assert!(pre.1.unaccounted.iter().all(|a| *a == Some(0)), "{:?}", pre.1);
    assert_eq!(differing(&pre.1, &post.1), BTreeSet::from([Slots, Rows]));
    let verdict = compare(&pre.0, &post.0);
    assert_eq!(verdict.kind, VerdictKind::Mismatch, "{verdict:?}");
    for class in ["n2::A", "n1::B"] {
        assert!(
            verdict.findings.iter().any(|(kind, unit)| {
                *kind == FindingKind::DerivedChanged
                    && unit.starts_with(UNIT_NAME)
                    && unit.contains(class)
            }),
            "the match of {class}: {verdict:?}"
        );
    }
    for (out, table) in [&pre, &post] {
        assert_row_count(out, table);
    }
}
