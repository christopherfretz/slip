//! Characterization of the archived namespace-wrap fixtures with the real CLI verifier.

#[path = "../../slip_refactor/tests/common/mod.rs"]
mod common;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;

#[path = "../../slip_refactor/tests/relocate_wraps/base.rs"]
mod base;
#[path = "../../slip_refactor/tests/relocate_wraps/fr1.rs"]
mod fr1;
#[path = "../../slip_refactor/tests/relocate_wraps/fr2.rs"]
mod fr2;
#[path = "../../slip_refactor/tests/relocate_wraps/fr3.rs"]
mod fr3;
#[path = "../../slip_refactor/tests/relocate_wraps/fr4.rs"]
mod fr4;
#[path = "../../slip_refactor/tests/relocate_wraps/fr5.rs"]
mod fr5;
#[path = "../../slip_refactor/tests/relocate_wraps/fr6.rs"]
mod fr6;
#[path = "../../slip_refactor/tests/relocate_wraps/review_f.rs"]
mod review_f;

fn assert_rows(suite: &str, observed: impl Iterator<Item = String>) {
    let expected = include_str!("../../slip_refactor/tests/relocate_wraps/archive.tsv")
        .lines()
        .filter_map(|row| row.split_once('\t'))
        .filter_map(|(key, row)| (key == suite).then_some(row));
    let mut expected: Vec<_> = expected.collect();
    expected.sort_unstable();
    let mut observed: Vec<_> = observed.collect();
    observed.sort_unstable();
    assert_eq!(observed.len(), expected.len(), "{suite}: fixture count");
    for (got, want) in observed.iter().zip(expected) {
        assert_eq!(got, want, "{suite}: recorded planner and verification result");
    }
}

#[test]
fn wp297_base_fixtures() {
    assert_rows("base", base::rows());
}

fn record(suite: &str, cases: impl Iterator<Item = &'static wraps_driver::Variant<'static>>) {
    assert_rows(suite, cases.map(wraps_driver::observe));
}

#[test]
fn wp297_fr1_fixtures() {
    record("fr1", fr1::cases());
}
#[test]
fn wp297_fr2_fixtures() {
    record("fr2", fr2::cases());
}
#[test]
fn wp297_fr3_fixtures() {
    record("fr3", fr3::cases());
}
#[test]
fn wp297_fr4_fixtures() {
    record("fr4", fr4::cases());
}
#[test]
fn wp297_fr5_fixtures() {
    assert_rows("fr5", fr5::rows());
}
#[test]
fn wp297_fr6_fixtures() {
    assert_rows("fr6", fr6::rows());
}
#[test]
fn wp297_review_f_fixtures() {
    assert_rows("review-f", review_f::rows());
}

#[test]
fn wp297_clang_checks_changed_dependency_with_observer_flags() {
    use std::collections::BTreeMap;
    use wraps_driver::{Variant, clang_observers};

    let files = &[
        ("a.cpp", "#include \"api.h\"\n"),
        (
            "api.h",
            "namespace legacy { inline namespace v1 { int x; } inline namespace v1 { int y; } }",
        ),
    ];
    let case = Variant {
        class: "clang",
        name: "changed-dependency",
        policy: "",
        files,
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    };
    let pre: BTreeMap<_, _> =
        files.iter().map(|&(name, body)| (name.to_owned(), body.as_bytes().to_vec())).collect();
    let mut post = pre.clone();
    post.insert(
        "api.h".to_owned(),
        b"namespace legacy { inline namespace v1 { int x; }        namespace v1 { int y; } }"
            .to_vec(),
    );
    assert_eq!(pre["api.h"].len(), post["api.h"].len());

    let strict = &[("a.cpp", &["-Werror=inline-namespace-reopened-noninline"][..])];
    assert_eq!(
        clang_observers(&case, &pre, &post, strict, &[], None),
        [(
            "a.cpp",
            "ok".to_owned(),
            "ERR(inline namespace reopened as a non-inline namespace [-Werror,-Winline-namespace-reopened-noninline])"
                .to_owned(),
            "unchecked".to_owned(),
        )],
    );
    assert_eq!(
        clang_observers(&case, &pre, &post, &[("a.cpp", &[])], &[], None),
        [("a.cpp", "ok".to_owned(), "ok".to_owned(), "unchecked".to_owned())],
    );
    assert_eq!(
        clang_observers(&case, &pre, &pre, strict, &[], Some("#error named check ran\n")),
        [("a.cpp", "ok".to_owned(), "ok".to_owned(), "ERR(named check ran)".to_owned())],
    );
}

#[test]
fn wp297_rebuilt_ownership_is_explicit_even_under_gen() {
    use wraps_driver::{Variant, observe, observe_rebuilt};

    let case = Variant {
        class: "ownership",
        name: "explicit-rebuilt",
        policy: "",
        files: &[
            ("gen/api.h", "namespace legacy { inline int helper() { return 7; } }\n"),
            ("a.cpp", "#include \"gen/api.h\"\nint main() { return legacy::helper() - 7; }\n"),
        ],
        views: None,
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    };
    assert_eq!(
        observe(&case),
        concat!(
            "ownership\texplicit-rebuilt\trename-owner\t[\"Some(Accepted):{}\"]\t",
            "a.cpp=f618ea399754031216024d6832524bc873bae6042e57c1b6b5f9658e06a7e5fc,",
            "gen/api.h=f384a69f671c24fc2119d9f7321986946995e487177ebb1a183ffec94c766329\t",
            "[(\"a.cpp\", \"ok\", \"ok\", \"unchecked\")]\tverified",
        ),
    );
    assert_eq!(
        observe_rebuilt(&case, &["gen"]),
        concat!(
            "ownership\texplicit-rebuilt\trename-owner\t[\"Some(Refused):{}\"]\t",
            "a.cpp=120e87d1c7bb497c85dd19bae4695aa9fadcce49c90c73860c95e696dc563950,",
            "gen/api.h=6448bef29e248cf3f16a44eb8c04b4ae9e840370ecae6c23e9d96b3f3852a34f\t",
            "[(\"a.cpp\", \"ok\", \"ok\", \"unchecked\")]\tverified",
        ),
    );
}
