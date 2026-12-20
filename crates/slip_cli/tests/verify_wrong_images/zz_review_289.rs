//! Review probes for WP-289 (Rule P): a holder accepted through a string
//! site while a selection inside it, or reached from it, differs. Each
//! image is a `slip rename` of `f` to `renamed` (no namespace rule). The
//! literal decays into a `constexpr` length function in every probe, so it
//! is a string site; the length then picks a branch or a type.

use super::wp285::{Renamed, rename_with};

const LAMBDA_IF_CONSTEXPR: &str = "zz-review-289/lambda-if-constexpr";
const CONSTEXPR_LOCAL_LAMBDA: &str = "zz-review-289/constexpr-local-lambda";
const CONSTEXPR_COND_TYPE: &str = "zz-review-289/constexpr-cond-type";
const LAMBDA_IF_CONSTEXPR_ATTEMPT: &str = "zz-review-289/lambda-if-constexpr-attempt";

pub(super) const FIXTURES: &[&str] =
    &[LAMBDA_IF_CONSTEXPR, CONSTEXPR_LOCAL_LAMBDA, CONSTEXPR_COND_TYPE, LAMBDA_IF_CONSTEXPR_ATTEMPT];

fn classes(r: &Renamed) -> String {
    std::fs::read_to_string(r.work.join("report.json"))
        .map(|s| {
            let v = slip_model::json::parse(s.as_bytes()).expect("the report");
            format!("{:?}", v.get("classes"))
        })
        .unwrap_or_default()
}

/// The image changes which member a generic lambda calls (pre `S::b`,
/// post `S::a`): it must not be accepted.
fn assert_not_accepted(rel: &'static str) {
    let r = rename_with(rel, "zz", &["--report", "report.json"]);
    let shown = r.shown(&r.out);
    eprintln!("ZZ {rel}\n{shown}\nZZ classes {}", classes(&r));
    assert!(
        r.out.stdout.lines().any(|l| l == "state not_verified"),
        "WRONG IMAGE ACCEPTED: {shown}"
    );
}

#[test]
fn zz_review_289_lambda_if_constexpr_is_not_accepted() {
    assert_not_accepted(LAMBDA_IF_CONSTEXPR);
}

#[test]
fn zz_review_289_constexpr_local_lambda_is_not_accepted() {
    assert_not_accepted(CONSTEXPR_LOCAL_LAMBDA);
}

#[test]
fn zz_review_289_constexpr_cond_type_is_not_accepted() {
    assert_not_accepted(CONSTEXPR_COND_TYPE);
}

#[test]
fn zz_review_289_lambda_if_constexpr_attempt_is_not_accepted() {
    assert_not_accepted(LAMBDA_IF_CONSTEXPR_ATTEMPT);
}
