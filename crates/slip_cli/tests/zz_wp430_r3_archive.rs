//! Review probe: print the post-images behind the two re-recorded WP-297 archive rows
//! and check that every mover moved and every stayer stayed.

#[path = "../../slip_refactor/tests/common/mod.rs"]
mod common;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;

use wraps_driver::{rule, run_checked, Variant};

const V12: Variant<'static> = Variant {
    class: "base",
    name: "zz-adv-v12-angle-and-consecutive-includes",
    policy: "stay legacy::os()\n",
    files: &[
        ("dep/list.def", "inline int d1() { return 1; }\n"),
        ("stayers.def", "inline int os() { return 2; }\n"),
        (
            "a.cpp",
            concat!(
                "namespace legacy {\n",
                "inline int m() { return 0; }\n",
                "#include <list.def>\n",
                "#include \"stayers.def\"\n",
                "}\n",
            ),
        ),
    ],
    views: None,
    include: &[],
    checks: &[],
    pre_ill_formed: false,
};

const P08B: Variant<'static> = Variant {
    class: "FR1",
    name: "zz-fr1-p08b",
    policy: "",
    files: &[
        ("dep/ro1.def", "inline int d1() { return 1; }\n"),
        ("dep/ro2.def", "inline int d2() { return 2; }\n"),
        (
            "a.h",
            "#pragma once\nnamespace legacy {\ninline int m() { return 0; }\n#include <ro1.def>\n#include <ro2.def>\ninline int m2() { return 0; }\n}\n",
        ),
        ("a.cpp", "#include \"a.h\"\n"),
    ],
    views: None,
    include: &[],
    checks: &[],
    pre_ill_formed: false,
};

#[test]
fn zz_wp430_r3_v12_image() {
    let c = run_checked(&V12, &rule());
    let a = c.post_of("a.cpp").to_owned();
    eprintln!("=== V12 rounds={} policy={:?}\n{a}=== verify {}", c.rounds.len(), c.policy, c.verify);
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
    assert_eq!(c.rounds.len(), 1);
    assert_eq!(c.post_of("stayers.def"), "inline int os() { return 2; }\n");
    assert_eq!(c.post_of("dep/list.def"), "inline int d1() { return 1; }\n");
}

#[test]
fn zz_wp430_r3_p08b_image() {
    let c = run_checked(&P08B, &rule());
    let a = c.post_of("a.h").to_owned();
    eprintln!("=== P08B rounds={} policy={:?}\n{a}=== verify {}", c.rounds.len(), c.policy, c.verify);
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
    assert_eq!(c.rounds.len(), 1);
}
