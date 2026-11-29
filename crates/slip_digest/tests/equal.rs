//! Must-equal pairs (`spec/digest.md` §14): the two sides' `Digests` are
//! equal with `Detail::All`; a unit only one side has, declared or
//! derived, is a failure, and `expect.txt` has no `derived-*` line
//! (`common::pairs::equal`, `spec/landed/harness/WP-047.md`).

mod common;

#[test]
fn equal() {
    common::run_all("equal", common::pairs::equal);
}

/// WP-126 fix round 3 (SF1): the review's `fpow` shape at n = 22
/// (`equal/_/wp126-fr3-fpow-22`: a non-dependent function pointer type that
/// holds 2^22 uses of `int`, in a friend class template's head) is equal and
/// fast. Writing every type of the head without the memos took 143 s at this
/// size (16 times more per 4 more levels); with the memos for a type that
/// holds no template parameter it takes a fraction of a second. The bound is
/// generous for a loaded host and far below the unmemoised time.
#[test]
fn wp126_fr3_fpow_22_is_fast() {
    let dir = common::manifest().join("tests/equal/_/wp126-fr3-fpow-22");
    let start = std::time::Instant::now();
    common::pairs::equal(&dir).unwrap_or_else(|e| panic!("{e}"));
    let took = start.elapsed();
    assert!(took < std::time::Duration::from_secs(30), "the fpow pair took {took:?}");
}
