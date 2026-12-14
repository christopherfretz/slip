//! Review probe: the guarded-pair refold whose recheck still fails must not
//! reach the final image. The permanent test runs with `--max-pins 0`, which
//! withholds every image, so its final-image assertions hold with or without
//! the pin of the unchecked pair. Run with the default limits instead.
use super::*;

#[test]
fn zz_an_unchecked_pair_refold_never_reaches_the_final_image() {
    let root = test_root("zz-pair-refold-final-image");
    let source = PAIR_SOURCE.replace(
        "struct Moved {};",
        "struct Moved {}; void scope() { static_assert(__PRETTY_FUNCTION__[5] == 'l'); }",
    );
    let summary = run(&root, "2", &source, "", PAIR_FILES);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    // The pair's subject is pinned: yaml stays in legacy and is named in full.
    assert!(patch.contains("+using namespace ::legacy::yaml;"), "{patch}");
    // The unchecked refold moved yaml to acme and kept `using namespace yaml;`.
    assert!(!patch.contains("+namespace acme::yaml"), "{patch}");
    assert_eq!(get_u64(&summary, "m4.rq.judge.pair_fallback"), Some(1), "{summary:?}");
    assert!(get_u64(&summary, "m4.rq.judge.pair_pins").unwrap() > 0, "{summary:?}");
}
