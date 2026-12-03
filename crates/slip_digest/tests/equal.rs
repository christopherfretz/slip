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
/// takes O(n) type-walk steps (exact work counter, WP-235; without the memos
/// it visits > 2^22 types and took 143 s).
#[test]
fn wp126_fr3_fpow_22_is_fast() {
    let dir = common::manifest().join("tests/equal/_/wp126-fr3-fpow-22");
    let (wa, wb) = common::pairs::equal_counted(&dir).unwrap_or_else(|e| panic!("{e}"));
    eprintln!("wp126_fr3_fpow_22 work: side_a={wa:?}, side_b={wb:?}");
    for (side, w) in [("A", wa), ("B", wb)] {
        assert!(
            w.type_steps > 0 && w.type_steps <= 450,
            "side {side}: fpow(22) type_steps={} exceeded linear budget <= 450 \
             (measured ~142; unmemoised is > 2^22)",
            w.type_steps
        );
        assert!(
            w.total() <= 5_000,
            "side {side}: fpow(22) total work {} exceeded budget <= 5,000 \
             (measured ~1,583; {w:?})",
            w.total()
        );
    }
}
