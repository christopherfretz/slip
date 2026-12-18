//! Review probe for WP-258: a `Mixed` root (one member kept by policy) whose
//! header is a certified replacement-list token is not renamed at its
//! `#define` (Rule H applies to `AllMovers` roots only).
use super::*;

#[test]
fn zz_review258_mixed_macro_root_is_not_renamed_at_its_define() {
    let m = "#pragma once\n#define LEGACY_DEF(n) namespace legacy { int n() { return 1; } int keep_##n() { return 2; } }\n";
    let a = "#include \"m.h\"\nLEGACY_DEF(one)\nint u() { return legacy::one() + legacy::keep_one(); }\n";
    let files = [("m.h", m), ("a.cpp", a)];
    let lp = pin_loop("zz258-mixed", &rule(), "stay legacy::keep_one()\n", &files, None);
    eprintln!("{:?} rounds={} refusals={:?} policy={}", lp.end, lp.rounds, lp.refusals, lp.policy);
    assert_converged("zz258-mixed", &lp, None);
    assert_eq!(post(&lp, "m.h"), m, "the stayer keep_one must stay in legacy");
}
