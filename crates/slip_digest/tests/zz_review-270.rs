//! Review of WP-270 (independent reviewer): variants of the
//! `dependent_libraries` addendum. Every pair whose either side has a
//! non-empty `Ast::dependent_libraries` must be not-equal with the cause
//! `unsupported Ast/dependent_libraries`; the skipped-group control is equal.

mod common;

use common::{Digested, Side, digest_side, pairs::judge_equal};
use slip_digest::Cause;

const CAUSE: Cause = Cause::Unsupported("Ast/dependent_libraries");

fn sides(case: &str) -> (Digested, Digested) {
    let dir = common::manifest().join("tests").join("zz_review-270").join(case);
    let a = digest_side(&dir, Side::A).unwrap_or_else(|e| panic!("{case}, side A: {e}"));
    let b = digest_side(&dir, Side::B).unwrap_or_else(|e| panic!("{case}, side B: {e}"));
    (a, b)
}

fn flagged(d: &Digested) -> Vec<(String, Option<Cause>)> {
    let mut out: Vec<_> = d
        .units
        .values()
        .flatten()
        .filter(|u| u.flags & 1 != 0)
        .map(|u| (u.name.clone(), u.cause))
        .collect();
    out.sort();
    out
}

fn refused() -> Vec<(String, Option<Cause>)> {
    vec![("<order>".to_owned(), Some(CAUSE))]
}

fn not_equal_both_ways(case: &str, a: &Digested, b: &Digested) {
    for (x, y, dir) in [(a, b, "A->B"), (b, a, "B->A")] {
        let e = judge_equal(x, y).err().unwrap_or_else(|| panic!("{case} {dir}: judged equal"));
        assert!(e.contains("unsupported Ast/dependent_libraries"), "{case} {dir}: {e}");
    }
}

/// `(case, side A has a pragma, side B has a pragma)`.
const CASES: [(&str, bool, bool); 7] = [
    ("header", true, true),
    ("header-dropped", true, false),
    ("macro", true, false),
    ("macro-lib-name", true, true),
    ("reordered", true, true),
    ("duplicate", true, true),
    ("added", false, true),
];

#[test]
fn zz_review270_variants_are_never_equal() {
    let mut bad = Vec::new();
    for (case, pa, pb) in CASES {
        let (a, b) = sides(case);
        let want = |p: bool| if p { refused() } else { Vec::new() };
        if flagged(&a) != want(pa) {
            bad.push(format!("{case} A: {:?}", flagged(&a)));
        }
        if flagged(&b) != want(pb) {
            bad.push(format!("{case} B: {:?}", flagged(&b)));
        }
        let r = std::panic::catch_unwind(|| not_equal_both_ways(case, &a, &b));
        if r.is_err() {
            bad.push(format!("{case}: pair equal or wrong cause"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn zz_review270_skipped_pragma_is_no_library() {
    let (a, b) = sides("skipped");
    assert_eq!(flagged(&a), Vec::new());
    assert_eq!(flagged(&b), Vec::new());
    judge_equal(&a, &b).unwrap_or_else(|e| panic!("skipped: {e}"));
}
