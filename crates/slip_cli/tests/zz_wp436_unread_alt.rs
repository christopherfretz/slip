//! Review probe for WP-436: the unread alternative of a staying definition
//! (spec/migrate.md D-skip). Each case is planned with one observer, then the
//! final image is compiled under the configuration no observer read.

#[path = "../../slip_refactor/tests/common/mod.rs"]
mod common;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;

use wraps_driver::{Variant, clang_check, rule, run_checked};

fn unread_alt(name: &str, src: &str) {
    let files = [("a.cpp", src)];
    let views: &[(&str, &[&str])] = &[("a.cpp", &[])];
    let v = Variant {
        class: "w1",
        name,
        policy: "stay legacy::keep1\nstay legacy::keep2\n",
        files: &files,
        views: Some(views),
        include: &[],
        checks: &[],
        pre_ill_formed: false,
    };
    let c = run_checked(&v, &rule());
    eprintln!("rounds={} refusals={:?}", c.rounds.len(), c.refusals(0));
    eprintln!("---- a.cpp ----\n{}----", c.post_of("a.cpp"));
    let pre = std::collections::BTreeMap::from([("a.cpp".to_owned(), src.as_bytes().to_vec())]);
    let alt_pre = clang_check(&format!("{name}-alt-pre"), &pre, &["-DALT"], "#include \"a.cpp\"\n");
    let alt_post =
        clang_check(&format!("{name}-alt-post"), &c.post, &["-DALT"], "#include \"a.cpp\"\n");
    eprintln!("observed clang={:?} verify={}", c.clang, c.verify);
    eprintln!("unread configuration -DALT: pre={alt_pre} post={alt_post}");
    c.assert_clang_ok();
    assert_eq!(alt_pre, "ok");
    assert_eq!(alt_post, "ok", "the unread alternative of a stayer left legacy");
}

/// q1's shape: the observed alternative is the first branch.
#[test]
fn zz_unread_else_alternative_of_stayer() {
    unread_alt(
        "zz-unread-else",
        "namespace legacy {
inline int keep1() { return 1; }
#ifndef ALT
inline int keep2() { return 2; }
#else
inline int keep2() { return 3; }
#endif
inline int other() { return 0; }
}
inline int use() { return legacy::keep1() + legacy::keep2() + legacy::other(); }
",
    );
}

/// The observed alternative is the `#else` branch.
#[test]
fn zz_unread_if_alternative_of_stayer() {
    unread_alt(
        "zz-unread-if",
        "namespace legacy {
inline int keep1() { return 1; }
#ifdef ALT
inline int keep2() { return 3; }
#else
inline int keep2() { return 2; }
#endif
inline int other() { return 0; }
}
inline int use() { return legacy::keep1() + legacy::keep2() + legacy::other(); }
",
    );
}
