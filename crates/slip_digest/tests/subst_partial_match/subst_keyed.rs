//! Design 267r2 §7.1: a binding made inside an alias template, a default
//! template argument or a constraint, compared through the key that holds
//! it (`docs/design/notes/267r2-cxx/`, each fixture proved by clang 19 in
//! `prove.py`/`proofs.txt` there; `_pre` is the original, `_post` the wrong
//! image (class `A` declared in `n2`, rule `n2::A` is `n1::A`; swaps also
//! `n1::B` is `n2::B`), `_ctl` the control (`n1` renamed `m1`)).
//!
//! Round 3 (Kiln `07530ba1e`): inside a partial specialisation's match the
//! key's account is not whole, so the match's unit is refused
//! (`substitution/unaccounted`) on both images; the section assertion is
//! empty because no section of the stream carries the alias's bindings,
//! only the account does. Outside a match there is no key, and the pins
//! say which Kiln change closes them (design 267r2 §9).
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

/// Step 2: the wrong image is not Verified, the unit of every moved class's
/// match is indeterminate by the account, and so is the control's.
fn in_match(name: &str, fixture: [&str; 3], std: &str, swap: bool, units: usize) {
    let [pre, wrong, control] = images(fixture, std, swap);
    assert_eq!(pre.1.partial_keys, units, "{name}: {:?}", pre.1);
    assert_eq!(pre.1.unaccounted.len(), units, "{name}: {:?}", pre.1);
    assert!(
        pre.1.unaccounted.iter().all(|a| matches!(a, Some(n) if *n > 0)),
        "{name}: every match key is partly unaccounted at this pin: {:?}",
        pre.1
    );
    // The verdict first, so that a reader that drops the account fails
    // here, on the wrong answer, and not only on the missing cause.
    let verdict = compare(&pre.0, &wrong.0);
    assert_ne!(
        verdict.kind,
        VerdictKind::Verified,
        "{name}: the wrong image verifies: {verdict:?}"
    );
    refused_images(name, [&pre, &wrong, &control], "substitution/unaccounted", &[]);
    let moved: &[&str] = if swap { &["n2::A", "n1::B"] } else { &["n2::A"] };
    for class in moved {
        assert!(
            verdict.findings.iter().any(|(kind, unit)| {
                *kind == FindingKind::DerivedIndeterminate
                    && unit.starts_with(UNIT_NAME)
                    && unit.contains(class)
            }),
            "{name}: the match of {class} is not refused: {verdict:?}"
        );
    }
    let verdict = compare(&pre.0, &control.0);
    assert!(
        !verdict.findings.iter().any(|(kind, _)| *kind == FindingKind::DerivedChanged),
        "{name}: control changed: {verdict:?}"
    );
}

/// Step 3: no key holds the binding outside a match; the pin is today's
/// verdict, and the test name says which Kiln change turns it into a
/// Mismatch.
fn plain(name: &str, fixture: [&str; 3], std: &str, swap: bool, wrong: VerdictKind) {
    let [pre, post, control] = images(fixture, std, swap);
    assert_eq!(pre.1.keys, [0; 5], "{name}: {:?}", pre.1);
    assert!(unit_names(&pre.0).is_empty(), "{name}: {:?}", unit_names(&pre.0));
    let verdict = compare(&pre.0, &post.0);
    assert_eq!(verdict.kind, wrong, "{name}: wrong image {verdict:?}");
    let verdict = compare(&pre.0, &control.0);
    assert_eq!(verdict.kind, VerdictKind::Verified, "{name}: control {verdict:?}");
    for (out, table) in [&pre, &post, &control] {
        assert_row_count(out, table);
    }
}

// ---- Step 2: inside a match ----

#[test]
fn swap_alias_refused_until_alias_units() {
    in_match("swap_alias", fixture!("swap_alias"), "c++17", true, 2);
}

#[test]
fn move_alias_refused_until_alias_units() {
    in_match("move_alias", fixture!("move_alias"), "c++17", false, 3);
}

#[test]
fn move_alias_nested_refused_until_alias_units() {
    in_match("move_alias_nested", fixture!("move_alias_nested"), "c++17", false, 3);
}

#[test]
fn move_alias_shared_refused_until_alias_units() {
    in_match("move_alias_shared", fixture!("move_alias_shared"), "c++17", false, 6);
}

#[test]
fn move_alias_head_nttp_refused_until_alias_units() {
    in_match("move_alias_head_nttp", fixture!("move_alias_head_nttp"), "c++17", false, 2);
}

#[test]
fn move_member_alias_refused_until_alias_units() {
    in_match("move_member_alias", fixture!("move_member_alias"), "c++17", false, 3);
}

#[test]
fn move_alias_pack_refused_until_alias_units() {
    in_match("move_alias_pack", fixture!("move_alias_pack"), "c++17", false, 2);
}

#[test]
fn move_default_in_match_refused_until_kiln_wp4465() {
    in_match("move_default_in_match", fixture!("move_default_in_match"), "c++17", false, 3);
}

#[test]
fn move_alias_default_in_match_refused_until_kiln_wp4465() {
    in_match(
        "move_alias_default_in_match",
        fixture!("move_alias_default_in_match"),
        "c++17",
        false,
        3,
    );
}

#[test]
fn move_concept_in_match_refused_until_kiln_wp3550() {
    in_match("move_concept_in_match", fixture!("move_concept_in_match"), "c++20", false, 3);
}

#[test]
fn move_requires_in_match_refused_until_kiln_wp3550() {
    in_match("move_requires_in_match", fixture!("move_requires_in_match"), "c++20", false, 3);
}

// ---- Step 3: outside a match (limit `partial-match-delegations-unkeyed`
// and its plain siblings; every wrong image below verifies at this pin) ----

#[test]
fn move_plain_verifies_until_kiln_alias_keys_everywhere() {
    plain("move_plain", fixture!("move_plain"), "c++17", false, VerdictKind::Verified);
}

#[test]
fn swap_plain_verifies_until_kiln_alias_keys_everywhere() {
    plain("swap_plain", fixture!("swap_plain"), "c++17", true, VerdictKind::Verified);
}

#[test]
fn move_plain_alias_of_alias_verifies_until_kiln_alias_keys_everywhere() {
    plain(
        "move_plain_alias_of_alias",
        fixture!("move_plain_alias_of_alias"),
        "c++17",
        false,
        VerdictKind::Verified,
    );
}

#[test]
fn move_plain_member_alias_verifies_until_kiln_alias_keys_everywhere() {
    plain(
        "move_plain_member_alias",
        fixture!("move_plain_member_alias"),
        "c++17",
        false,
        VerdictKind::Verified,
    );
}

/// Design 267r2 expected the specialisation's own rows to reject this; they
/// do not (the call `f` sits in the alias, whose bindings no key holds), so
/// it joins KR-267r2-1's repros.
#[test]
fn move_plain_fn_template_verifies_until_kiln_alias_keys_everywhere() {
    plain(
        "move_plain_fn_template",
        fixture!("move_plain_fn_template"),
        "c++17",
        false,
        VerdictKind::Verified,
    );
}

/// As `move_plain_fn_template`, for a member of a class template.
#[test]
fn move_plain_class_member_verifies_until_kiln_alias_keys_everywhere() {
    plain(
        "move_plain_class_member",
        fixture!("move_plain_class_member"),
        "c++17",
        false,
        VerdictKind::Verified,
    );
}

#[test]
fn move_default_plain_verifies_until_kiln_default_keys_everywhere() {
    plain(
        "move_default_plain",
        fixture!("move_default_plain"),
        "c++17",
        false,
        VerdictKind::Verified,
    );
}

#[test]
fn swap_default_plain_verifies_until_kiln_default_keys_everywhere() {
    plain(
        "swap_default_plain",
        fixture!("swap_default_plain"),
        "c++17",
        true,
        VerdictKind::Verified,
    );
}

#[test]
fn move_var_default_plain_verifies_until_kiln_default_keys_everywhere() {
    plain(
        "move_var_default_plain",
        fixture!("move_var_default_plain"),
        "c++17",
        false,
        VerdictKind::Verified,
    );
}

#[test]
fn move_concept_plain_verifies_until_kiln_wp3550() {
    plain(
        "move_concept_plain",
        fixture!("move_concept_plain"),
        "c++20",
        false,
        VerdictKind::Verified,
    );
}

#[test]
fn move_requires_fn_plain_verifies_until_kiln_wp3550() {
    plain(
        "move_requires_fn_plain",
        fixture!("move_requires_fn_plain"),
        "c++20",
        false,
        VerdictKind::Verified,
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
