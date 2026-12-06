//! Design 267r2 §7.1: a binding made inside an alias template, a default
//! template argument or a constraint, compared through the key that holds
//! it (`docs/design/notes/267r2-cxx/`, each fixture proved by clang 19 in
//! `prove.py`/`proofs.txt` there; `_pre` is the original, `_post` the wrong
//! image (class `A` declared in `n2`, rule `n2::A` is `n1::A`; swaps also
//! `n1::B` is `n2::B`), `_ctl` the control (`n1` renamed `m1`)).
//!
//! Form 5 compares each linked or plain key's own binding. The wrong images
//! pin exactly which units and sections change. The controls preserve every
//! substitution unit; the NTTP head keeps its separate static-assert finding.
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

/// Per-kind key counts and keyed rows (partial matches, then all kinds).
type Counts = ([usize; KIND_WORDS.len()], (usize, usize));
type Changed<'a> = &'a [(&'a str, &'a [Section])];

const ALIAS_A: &str = "bindings in alias R<n2::A>";
const ALIAS_B: &str = "bindings in alias R<n1::B>";
const DEFAULT_A: &str = "bindings in default argument 2 of DD for <n2::A>";
const SLOT_ROWS: &[Section] = &[Slots, Rows];

fn assert_counts(name: &str, image: &str, (out, table): &(Output, Table), counts: Counts) {
    let (keys, (partial_rows, all_rows)) = counts;
    let matches = keys[kind_index(SubstKind::PartialMatch)];
    let units = keys.iter().sum::<usize>();
    assert_eq!(table.keys, keys, "{name} {image}: {table:?}");
    assert_eq!(table.partial_keys, matches, "{name} {image}: {table:?}");
    assert_eq!(table.keyed_rows, partial_rows, "{name} {image}: {table:?}");
    assert_eq!(table.all_rows, all_rows, "{name} {image}: {table:?}");
    assert_eq!(table.unaccounted, vec![Some(0); matches], "{name} {image}: {table:?}");
    assert_eq!(table.streams.0.len(), units, "{name} {image}: {table:?}");
    assert_eq!(counter(out, "digest.substitution.units"), units as u64, "{name} {image}");
    for (kind, count) in KIND_WORDS.iter().zip(keys) {
        assert_eq!(
            counter(out, &format!("digest.substitution.units.{kind}")),
            count as u64,
            "{name} {image}: {kind} units"
        );
    }
    assert_row_count(out, table);
    assert!(substitution_causes(out).is_empty(), "{name} {image}: {:?}", causes(out));
}

fn assert_binding_comparison(
    name: &str,
    image: &str,
    (pre, before): &(Output, Table),
    (post, after): &(Output, Table),
    changed: Changed<'_>,
    other: &[(FindingKind, &str)],
) {
    assert!(
        before.streams.0.keys().eq(after.streams.0.keys()),
        "{name} {image}: mapped substitution identities differ"
    );
    let names: BTreeMap<_, _> =
        post.names.iter().map(|(key, name)| (*key, name.as_str())).collect();
    let mut sections = BTreeMap::new();
    for (key, before) in &before.streams.0 {
        let delta: Vec<_> = before
            .iter()
            .zip(&after.streams.0[key])
            .filter_map(|((section, a), (_, b))| (a != b).then_some(*section))
            .collect();
        if !delta.is_empty() {
            assert!(
                sections.insert(names[key], delta).is_none(),
                "{name} {image}: duplicate changed unit name {}",
                names[key]
            );
        }
    }
    let expected: BTreeMap<_, _> =
        changed.iter().map(|&(unit, sections)| (unit, sections.to_vec())).collect();
    assert_eq!(sections, expected, "{name} {image}: sections by substitution unit");

    let findings: Vec<_> = changed
        .iter()
        .map(|&(unit, _)| (FindingKind::DerivedChanged, unit))
        .chain(other.iter().copied())
        .collect();
    let kind = if findings.is_empty() { VerdictKind::Verified } else { VerdictKind::Mismatch };
    let actual = compare(pre, post);
    assert_eq!(actual.kind, kind, "{name} {image}: {actual:?}");
    let actual: Vec<_> =
        actual.findings.iter().map(|(kind, unit)| (*kind, unit.as_str())).collect();
    assert_eq!(actual, findings, "{name} {image}");
}

fn assert_images(
    name: &str,
    [pre, wrong, control]: [(Output, Table); 3],
    counts: Counts,
    changed: Changed<'_>,
    [wrong_other, control_other]: [&[(FindingKind, &str)]; 2],
) {
    for (label, image) in [("pre", &pre), ("wrong", &wrong), ("control", &control)] {
        assert_counts(name, label, image, counts);
    }
    assert_binding_comparison(name, "wrong", &pre, &wrong, changed, wrong_other);
    assert_binding_comparison(name, "control", &pre, &control, &[], control_other);
}

fn case(
    name: &str,
    fixture: [&str; 3],
    std: &str,
    swap: bool,
    counts: Counts,
    changed: Changed<'_>,
) {
    assert_images(name, images(fixture, std, swap), counts, changed, [&[], &[]]);
}

// ---- Step 2: inside a match ----

// Kiln WP-4432 records Alias keys for the match's linked delegations.

#[test]
fn swap_alias() {
    case(
        "swap_alias",
        fixture!("swap_alias"),
        "c++17",
        true,
        ([0, 2, 0, 0, 2], (0, 4)),
        &[(ALIAS_A, SLOT_ROWS), (ALIAS_B, SLOT_ROWS)],
    );
}

#[test]
fn move_alias() {
    case(
        "move_alias",
        fixture!("move_alias"),
        "c++17",
        false,
        ([0, 3, 0, 0, 3], (0, 6)),
        &[(ALIAS_A, SLOT_ROWS)],
    );
}

#[test]
fn move_alias_nested() {
    case(
        "move_alias_nested",
        fixture!("move_alias_nested"),
        "c++17",
        false,
        ([0, 3, 0, 0, 6], (0, 6)),
        &[(ALIAS_A, SLOT_ROWS)],
    );
}

#[test]
fn move_alias_shared() {
    case(
        "move_alias_shared",
        fixture!("move_alias_shared"),
        "c++17",
        false,
        ([0, 6, 0, 0, 3], (0, 6)),
        &[(ALIAS_A, SLOT_ROWS)],
    );
}

/// The head type is now read. The independent operand change on the wrong
/// image and the static-assert comparison limit on the control still apply.
#[test]
fn move_alias_head_nttp() {
    assert_images(
        "move_alias_head_nttp",
        images(fixture!("move_alias_head_nttp"), "c++17", false),
        ([0, 2, 0, 0, 2], (0, 4)),
        &[(ALIAS_A, SLOT_ROWS)],
        [
            &[(FindingKind::DerivedChanged, "R::<operands>")],
            &[(FindingKind::Removed, "<static_assert>"), (FindingKind::Added, "<static_assert>")],
        ],
    );
}

/// The original control also changes a static assertion's message. Keep
/// the message bytes in this twin to test the namespace relocation alone.
#[test]
fn move_alias_head_nttp_preserving_assertion_message() {
    let [pre, _, control] = fixture!("move_alias_head_nttp");
    let original = "A's f is m1::f";
    assert_eq!(control.matches(original).count(), 1);
    let control = control.replace(original, "A's f is n1::f");
    let extra = Extra::default();
    let before = inspect_std(pre, "c++17", &RuleTable::empty(), &extra, |_| ());
    let after = inspect_std(&control, "c++17", &control_rules(), &extra, |_| ());
    let counts = ([0, 2, 0, 0, 2], (0, 4));
    assert_counts("move_alias_head_nttp", "pre", &before, counts);
    assert_counts("move_alias_head_nttp", "control", &after, counts);
    assert_binding_comparison("move_alias_head_nttp", "control", &before, &after, &[], &[]);
}

#[test]
fn move_member_alias() {
    case(
        "move_member_alias",
        fixture!("move_member_alias"),
        "c++17",
        false,
        ([0, 3, 0, 0, 3], (0, 6)),
        &[("bindings in alias Tr<int>::Q<n2::A>", SLOT_ROWS)],
    );
}

#[test]
fn move_alias_pack() {
    case(
        "move_alias_pack",
        fixture!("move_alias_pack"),
        "c++17",
        false,
        ([0, 2, 0, 0, 2], (0, 6)),
        &[("bindings in alias RP<n2::A, n2::C>", SLOT_ROWS)],
    );
}

// Kiln WP-4465 links the DefaultArg keys. WP-4432 links the Alias
// keys in the combined case.

#[test]
fn move_default_in_match() {
    case(
        "move_default_in_match",
        fixture!("move_default_in_match"),
        "c++17",
        false,
        ([0, 3, 0, 3, 0], (3, 9)),
        &[(DEFAULT_A, SLOT_ROWS)],
    );
}

#[test]
fn move_alias_default_in_match() {
    case(
        "move_alias_default_in_match",
        fixture!("move_alias_default_in_match"),
        "c++17",
        false,
        ([0, 3, 0, 3, 3], (0, 6)),
        &[("bindings in default argument 2 of ED for <n2::A>", SLOT_ROWS)],
    );
}

// Kiln WP-4483 records the Satisfaction keys.

#[test]
fn move_concept_in_match() {
    case(
        "move_concept_in_match",
        fixture!("move_concept_in_match"),
        "c++20",
        false,
        ([0, 3, 6, 0, 0], (0, 6)),
        &[("bindings in the satisfaction of CF<n2::A>", &[Rows])],
    );
}

#[test]
fn move_requires_in_match() {
    case(
        "move_requires_in_match",
        fixture!("move_requires_in_match"),
        "c++20",
        false,
        ([0, 3, 3, 0, 0], (0, 6)),
        &[(
            "bindings in the satisfaction of template <class> requires requires { f(mk<T>()); } PP<type-parameter-0-0, void><n2::A>",
            &[Rows],
        )],
    );
}

// ---- Step 3: outside a match ----

// Kiln WP-4479 commits Alias keys for concrete substitutions outside matches.

#[test]
fn move_plain() {
    case(
        "move_plain",
        fixture!("move_plain"),
        "c++17",
        false,
        ([0, 0, 0, 0, 3], (0, 6)),
        &[(ALIAS_A, SLOT_ROWS)],
    );
}

#[test]
fn swap_plain() {
    case(
        "swap_plain",
        fixture!("swap_plain"),
        "c++17",
        true,
        ([0, 0, 0, 0, 2], (0, 4)),
        &[(ALIAS_A, SLOT_ROWS), (ALIAS_B, SLOT_ROWS)],
    );
}

#[test]
fn move_plain_alias_of_alias() {
    case(
        "move_plain_alias_of_alias",
        fixture!("move_plain_alias_of_alias"),
        "c++17",
        false,
        ([0, 0, 0, 0, 6], (0, 6)),
        &[(ALIAS_A, SLOT_ROWS)],
    );
}

#[test]
fn move_plain_member_alias() {
    case(
        "move_plain_member_alias",
        fixture!("move_plain_member_alias"),
        "c++17",
        false,
        ([0, 0, 0, 0, 3], (0, 6)),
        &[("bindings in alias Tr<int>::Q<n2::A>", SLOT_ROWS)],
    );
}

#[test]
fn move_plain_fn_template() {
    case(
        "move_plain_fn_template",
        fixture!("move_plain_fn_template"),
        "c++17",
        false,
        ([0, 0, 0, 0, 3], (0, 6)),
        &[(ALIAS_A, SLOT_ROWS)],
    );
}

#[test]
fn move_plain_class_member() {
    case(
        "move_plain_class_member",
        fixture!("move_plain_class_member"),
        "c++17",
        false,
        ([0, 0, 0, 0, 3], (0, 6)),
        &[(ALIAS_A, SLOT_ROWS)],
    );
}

// Kiln WP-4481 commits DefaultArg keys for concrete defaults outside matches.

#[test]
fn move_default_plain() {
    case(
        "move_default_plain",
        fixture!("move_default_plain"),
        "c++17",
        false,
        ([0, 0, 0, 3, 0], (0, 6)),
        &[(DEFAULT_A, SLOT_ROWS)],
    );
}

#[test]
fn swap_default_plain() {
    case(
        "swap_default_plain",
        fixture!("swap_default_plain"),
        "c++17",
        true,
        ([0, 0, 0, 2, 0], (0, 4)),
        &[(DEFAULT_A, SLOT_ROWS), ("bindings in default argument 2 of DD for <n1::B>", SLOT_ROWS)],
    );
}

#[test]
fn move_var_default_plain() {
    case(
        "move_var_default_plain",
        fixture!("move_var_default_plain"),
        "c++17",
        false,
        ([0, 0, 0, 3, 0], (0, 6)),
        &[("bindings in default argument 2 of VT for <n2::A>", SLOT_ROWS)],
    );
}

// Kiln WP-4483 commits Satisfaction keys outside matches.

#[test]
fn move_concept_plain() {
    case(
        "move_concept_plain",
        fixture!("move_concept_plain"),
        "c++20",
        false,
        ([0, 0, 6, 0, 0], (0, 6)),
        &[("bindings in the satisfaction of CF<n2::A>", &[Rows])],
    );
}

#[test]
fn move_requires_fn_plain() {
    case(
        "move_requires_fn_plain",
        fixture!("move_requires_fn_plain"),
        "c++20",
        false,
        ([0, 0, 3, 0, 0], (0, 6)),
        &[(
            "bindings in the satisfaction of template <class> requires requires { f(mk<T>()); } int h()<n2::A>",
            &[Rows],
        )],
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
    let counts = ([0, 2, 0, 0, 0], (4, 4));
    assert_counts("swap_direct", "pre", &pre, counts);
    assert_counts("swap_direct", "wrong", &post, counts);
    assert_binding_comparison(
        "swap_direct",
        "wrong",
        &pre,
        &post,
        &[
            ("bindings in the match of PP<type-parameter-0-0, void> for <n1::B, void>", SLOT_ROWS),
            ("bindings in the match of PP<type-parameter-0-0, void> for <n2::A, void>", SLOT_ROWS),
        ],
        &[],
    );
}
