//! Indeterminate tests (`spec/digest.md` §10, §14): side A only; the units
//! flagged for a cause other than `Pending` are exactly the
//! `indeterminate` lines, and none of those has the cause `Pending`. A
//! unit indeterminate only for `Pending` is ignored while `Area` exists.
//! `expect.txt` has `indeterminate` lines only (`common::pairs::indeterminate`).

mod common;

#[test]
fn indeterminate() {
    common::run_all("indeterminate", common::pairs::indeterminate);
}

/// The former equality pairs still have identical declared and derived
/// groups. The newly recorded substitution kind refuses both images.
#[test]
fn wp291_unread_keys_are_the_only_refusal_in_equal_pairs() {
    let root = common::manifest().join("tests/indeterminate/_");
    for name in [
        "alias-guide-from-user-guide",
        "typeof-unqual-k1-proofs",
        "wp218-fr2-ttp-ctad-variants",
        "wp3775-parenthesised-requires-spine",
    ] {
        let dir = root.join(name);
        let a = common::digest_side(&dir, common::Side::A).unwrap();
        let b = common::digest_side(&dir, common::Side::B).unwrap();
        let expect = common::expect(&dir).unwrap();
        let causes: Vec<_> = expect
            .iter()
            .map(|e| format!("{} (unaccounted substitution/kind)", e.name()))
            .collect();
        assert_eq!(common::hard_indeterminate(&a), causes, "{name}: side A");
        assert_eq!(common::hard_indeterminate(&b), causes, "{name}: side B");
        common::pairs::judge_differ(&expect, true, &a, &b)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}
