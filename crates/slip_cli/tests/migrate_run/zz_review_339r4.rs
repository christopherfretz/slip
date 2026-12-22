//! Review probes, round 4: more block-first declaration shapes in the
//! ladder census. Each opening moves in full, so no entity may stay.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::*;

fn report(tag: &str, header: &str, src: &str) {
    report_with(tag, &[("s.h", header)], src);
}

fn report_with(tag: &str, files: &[(&str, &str)], src: &str) {
    let root = test_root(&format!("zz339r4-{tag}"));
    let s = run_with_options(&root, "10", src, "", files, &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let census = get_field(&s, "stayer_census").cloned();
    let stop = get_str(&s, "stop_reason").map(str::to_owned);
    let missing =
        rows(get_field(&rows(&s, "rounds")[0], "site_ladders").unwrap(), "moved_without_span");
    eprintln!("ZZ {tag}: stop={stop:?} census={census:?} moved_without_span={missing:?}\n{patch}");
    assert_eq!(stop.as_deref(), Some("refusal_free"), "{tag}");
    assert!(patch.contains("+namespace acme"), "{tag}: {patch}");
    assert!(missing.is_empty(), "{tag}: {missing:?}");
    let census = census.unwrap();
    assert_eq!(get_u64(&census, "unexplained"), Some(0), "{tag}: {census:?}");
    assert_eq!(get_u64(&census, "stayers"), Some(0), "{tag}: {census:?}");
}

#[test]
fn zz339r4_block_first_in_a_lambda() {
    report(
        "lambda",
        "#pragma once\nnamespace legacy { inline int w() { auto l = [] { int t(); return t(); }; return l(); } inline int t() { return 0; } }\n",
        "#include \"s.h\"\nint main() { return legacy::w(); }\n",
    );
}

#[test]
fn zz339r4_block_first_extern_in_an_inline_member() {
    report(
        "member",
        "#pragma once\nnamespace legacy { struct A { int m() { extern int v; return v; } }; inline int v = 0; }\n",
        "#include \"s.h\"\nint main() { legacy::A a; return a.m(); }\n",
    );
}

#[test]
fn zz339r4_block_first_in_a_nested_namespace() {
    report(
        "nested",
        "#pragma once\nnamespace legacy { namespace in { inline int w() { int t(); return t(); } inline int t() { return 0; } } }\n",
        "#include \"s.h\"\nint main() { return legacy::in::w(); }\n",
    );
}

#[test]
fn zz339r4_block_first_in_a_function_template() {
    report(
        "template",
        "#pragma once\nnamespace legacy { template <class T> int w(T) { int t(); return t(); } inline int t() { return 0; } }\n",
        "#include \"s.h\"\nint main() { return legacy::w(1); }\n",
    );
}

#[test]
fn zz339r4_block_first_in_a_local_class_member() {
    report(
        "local-class",
        "#pragma once\nnamespace legacy { inline int w() { struct L { static int f() { int t(); return t(); } }; return L::f(); } inline int t() { return 0; } }\n",
        "#include \"s.h\"\nint main() { return legacy::w(); }\n",
    );
}

#[test]
fn zz339r4_block_first_defined_in_another_header() {
    report_with(
        "two-headers",
        &[
            ("s.h", "#pragma once\nnamespace legacy { inline int w() { int t(); return t(); } }\n#include \"d.h\"\n"),
            ("d.h", "#pragma once\nnamespace legacy { inline int t() { return 0; } }\n"),
        ],
        "#include \"s.h\"\nint main() { return legacy::w(); }\n",
    );
}

// Shapes whose declarations have a non-namespace semantic parent but are
// no block-scope externs: the census must read the same whatever the
// `is_local_extern` gate in records.rs says (mutant MC).
#[test]
fn zz339r4_mc_enumerators_friends_and_members() {
    report(
        "mc-shapes",
        "#pragma once\nnamespace legacy { enum E { ea, eb }; enum class F { fa }; struct A { friend int hid(A) { return 0; } friend int dec(A); static int s; enum { an }; }; inline int A::s = 1; inline int dec(A) { return ea; } template <class T> inline int vt = 0; }\n",
        "#include \"s.h\"\nint main() { legacy::A a; return hid(a) + dec(a) + legacy::A::s + legacy::A::an + legacy::vt<int> + int(legacy::F::fa) - 1; }\n",
    );
}

#[test]
fn zz339r4_mc_friend_first_declared_in_a_class_outside() {
    report_with(
        "mc-outside-friend",
        &[("s.h", "#pragma once\nnamespace legacy { struct B; int g(B); struct B { friend int g(B); int v = 0; }; inline int g(B b) { return b.v; } }\n")],
        "#include \"s.h\"\nstruct C { friend int legacy::g(legacy::B); };\nint main() { return legacy::g(legacy::B{}); }\n",
    );
}
