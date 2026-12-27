//! Review probe of WP-819. Fails at 0fb9eff0: `left: "1/0"`.
use super::*;

/// The `judged_control` report of a switch-on run whose one judgment published:
/// nothing was rejected (`spec/harness.md`: "It is `0/0` if nothing was rejected").
#[test]
fn zz_a_hold_before_the_first_judgment_is_no_stay_after_reject() {
    let control = json::parse(
        br#"{"stop":"published","judgments":1,"stays":[{"units":[{"key":"585a","name":"llvm::use(const llvm::Dep &)","reason":"reach","from":["llvm::Dep"]}],"files":[],"reach_folds":2}]}"#,
    )
    .unwrap();
    assert_eq!(stay_after_reject(&[control]), "0/0");
}
