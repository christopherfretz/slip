//! Review probes for WP-436 (conditional stayer wraps). Each case prints the
//! final image and checks rounds, Clang under every view, verify, and that
//! each declaration stays in its own branch under the expected namespace.

#[path = "../../slip_refactor/tests/common/mod.rs"]
mod common;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;

use wraps_driver::{Checked, Chk, Files, Variant, Views, f, f_if, rule, run_checked};

fn case<'a>(
    name: &'a str,
    policy: &'a str,
    files: Files<'a>,
    views: Option<Views<'a>>,
    checks: &'a [Chk],
) -> Variant<'a> {
    let include: &'a [&'a str] = if checks.is_empty() { &[] } else { &["a.cpp"] };
    Variant { class: "w1", name, policy, files, views, include, checks, pre_ill_formed: false }
}

fn show(c: &Checked<'_>, file: &str) {
    eprintln!("rounds={} refusals={:?}", c.rounds.len(), c.refusals(0));
    eprintln!("---- {file} ----\n{}----", c.post_of(file));
    eprintln!("clang={:?}\nverify={}", c.clang, c.verify);
}

/// Text between the nearest preceding `namespace X {` opener and `decl`.
fn ns_before<'a>(img: &'a str, decl: &str) -> &'a str {
    let at = img.find(decl).unwrap_or_else(|| panic!("{decl} missing"));
    assert_eq!(img.matches(decl).count(), 1, "{decl} duplicated");
    let head = &img[..at];
    let a = head.rfind("namespace acme").map_or(0, |i| i + 1);
    let l = head.rfind("namespace legacy").map_or(0, |i| i + 1);
    if l > a { "legacy" } else { "acme" }
}

fn assert_clean(c: &Checked<'_>) {
    assert_eq!(c.rounds.len(), 1, "{:?}", c.refusals(0));
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
}

/// Name checks for the three-arm chain (per view).
const CHECKS: &[Chk] = &[
    f("legacy::s0()", "s0"),
    f_if("legacy::sa()", "sa", "A"),
    f_if("legacy::sb()", "sb", "B"),
    f_if("legacy::mb()", "mb", "B"),
    f_if("legacy::sb2()", "sb2", "B"),
    f("legacy::s9()", "s9"),
    f("legacy::m()", "m"),
];

/// Three-arm `#if`/`#elif`/`#else` with a stayer in each arm, a mover in the
/// `#elif` arm, adjacent lines (no blank lines), three views.
#[test]
fn zz_three_arm_elif_chain() {
    let src = "namespace legacy {
int s0() { return 0; }
#if defined(A)
int sa() { return 1; }
#elif defined(B)
int sb() { return 2; }
int mb() { return 3; }
int sb2() { return 4; }
#else
int sc() { return 5; }
#endif
int s9() { return 9; }
int m() { return 6; }
}
";
    let files = [("a.cpp", src)];
    let c = run_checked(
        &case(
            "zz-three-arm",
            "stay legacy::s0\nstay legacy::sa\nstay legacy::sb\nstay legacy::sb2\nstay legacy::sc\nstay legacy::s9\n",
            &files,
            Some(&[("a.cpp", &["-DA"]), ("a.cpp", &["-DB"]), ("a.cpp", &[])]),
            CHECKS,
        ),
        &rule(),
    );
    show(&c, "a.cpp");
    assert_clean(&c);
    let img = c.post_of("a.cpp");
    for s in ["int s0()", "int sa()", "int sb()", "int sb2()", "int sc()", "int s9()"] {
        assert_eq!(ns_before(img, s), "legacy", "{s}");
    }
    for m in ["int mb()", "int m()"] {
        assert_eq!(ns_before(img, m), "acme", "{m}");
    }
    // Directives keep their order and count.
    let dirs: Vec<&str> = img.lines().filter(|l| l.trim_start().starts_with('#')).collect();
    assert_eq!(dirs, ["#if defined(A)", "#elif defined(B)", "#else", "#endif"]);
}

/// A conditional nested inside a stayer class body, the class itself in a
/// branch one view skips; a mover follows.
#[test]
fn zz_conditional_inside_stayer_class_in_skipped_branch() {
    let src = "namespace legacy {
int s0() { return 0; }
#ifdef X
struct S {
#ifdef Y
  int y;
#endif
  int x;
};
#endif
int m() { return 1; }
}
";
    let files = [("a.cpp", src)];
    let c = run_checked(
        &case(
            "zz-cond-in-class",
            "stay legacy::s0\nstay legacy::S\n",
            &files,
            Some(&[("a.cpp", &["-DX", "-DY"]), ("a.cpp", &["-DX"]), ("a.cpp", &[])]),
            &[],
        ),
        &rule(),
    );
    show(&c, "a.cpp");
    assert_clean(&c);
    let img = c.post_of("a.cpp");
    assert_eq!(ns_before(img, "struct S {"), "legacy");
    assert_eq!(ns_before(img, "int m()"), "acme");
}

/// Indented directives (group ends at the `#`, not the line start) and a
/// `#define` between two stayers of one branch.
#[test]
fn zz_indented_directives_and_define_in_branch() {
    let src = "namespace legacy {
int m0() { return 0; }
  #ifdef X
int s1() { return 1; }
#define WP436_MID 2
int s2() { return WP436_MID; }
  #else
int s3() { return 3; }
  #endif
int m() { return 4; }
}
";
    let files = [("a.cpp", src)];
    let c = run_checked(
        &case(
            "zz-indented",
            "stay legacy::s1\nstay legacy::s2\nstay legacy::s3\n",
            &files,
            Some(&[("a.cpp", &["-DX"]), ("a.cpp", &[])]),
            &[],
        ),
        &rule(),
    );
    show(&c, "a.cpp");
    assert_clean(&c);
    let img = c.post_of("a.cpp");
    for s in ["int s1()", "int s2()", "int s3()"] {
        assert_eq!(ns_before(img, s), "legacy", "{s}");
    }
    for m in ["int m0()", "int m()"] {
        assert_eq!(ns_before(img, m), "acme", "{m}");
    }
}

/// A header with a branch, seen by two TUs (one per configuration), and a
/// forward declaration whose definition moves in another TU; include guard.
#[test]
fn zz_two_tus_header_branch_forward_decl() {
    let h = "#ifndef ZZ_H
#define ZZ_H
namespace legacy {
struct Fwd;
int k() { return 0; }
#ifdef X
int kx() { return 1; }
int mx() { return 2; }
#else
int ky() { return 3; }
#endif
int m() { return 4; }
}
#endif
";
    let a = "#include \"h.h\"
namespace legacy { struct Fwd { int v; }; }
int use_a(legacy::Fwd *p) { return p->v + legacy::m(); }
";
    let b = "#include \"h.h\"
int use_b(legacy::Fwd *p) { return p ? legacy::m() : 0; }
";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let c = run_checked(
        &case(
            "zz-two-tus",
            "stay legacy::k\nstay legacy::kx\nstay legacy::ky\n",
            &files,
            Some(&[("a.cpp", &["-DX"]), ("b.cpp", &[])]),
            &[],
        ),
        &rule(),
    );
    show(&c, "h.h");
    eprintln!("---- a.cpp ----\n{}", c.post_of("a.cpp"));
    eprintln!("---- b.cpp ----\n{}", c.post_of("b.cpp"));
    assert_clean(&c);
    let img = c.post_of("h.h");
    for s in ["int k()", "int kx()", "int ky()"] {
        assert_eq!(ns_before(img, s), "legacy", "{s}");
    }
    for m in ["struct Fwd;", "int mx()", "int m()"] {
        assert_eq!(ns_before(img, m), "acme", "{m}");
    }
}

/// One stayer whose two ends sit in two different `#ifdef X` groups, with
/// live text between them in the view without X: the view without X sees
/// both ends skipped but no single branch holds the run. Must fail closed.
#[test]
fn zz_member_ends_in_two_skipped_groups_fails_closed() {
    let src = "namespace legacy {
#ifdef X
int s() {
#else
int t() {
#endif
  return 1;
#ifdef X
}
#else
}
#endif
int m() { return 2; }
}
";
    let files = [("a.cpp", src)];
    let c = run_checked(
        &case(
            "zz-two-groups",
            "stay legacy::s\n",
            &files,
            Some(&[("a.cpp", &["-DX"]), ("a.cpp", &[])]),
            &[],
        ),
        &rule(),
    );
    show(&c, "a.cpp");
    c.assert_clang_ok();
    assert_eq!(c.verify, "verified");
    let img = c.post_of("a.cpp");
    // s must remain reachable as legacy::s under X: either the root stays
    // whole, or s is wrapped in legacy.
    assert!(img == src || ns_before(img, "int s()") == "legacy", "{img}");
}
