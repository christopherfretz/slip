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
    assert_rows(
        "fr6",
        fr6::cases().map(wraps_driver::observe).chain(std::iter::once_with(fr6::unjudged_row)),
    );
}
#[test]
fn wp297_review_f_fixtures() {
    assert_rows("review-f", review_f::rows());
}
