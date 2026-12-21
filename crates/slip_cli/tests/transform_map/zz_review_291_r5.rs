//! Reviewer probes for WP-291 (Rule S), round 5: a definition whose body
//! ends in an included file. The pack named in that tail lies in H, but H
//! is read from the tree nodes placed in the base file only.
use super::{assert_site_accepted, assert_site_refused, example, site_refused, site_run, site_tree};

const CALL: &str = "int ua() { return lib::each<int, long>(1); }\n";
const LIB: &str = "template <class... T> int each(int a) {\n  \
                   int r = [](int a, int b) { return foo(a, b); }(1, 2);\n\
                   #include \"tail.inc\"\n";

#[test]
fn zz_r291r5_pack_named_in_an_included_body_tail() {
    let t = site_tree("zz-r5-tail", "c++17", LIB, CALL);
    t.write("src/tail.inc", "  return r + a + int(sizeof...(T));\n}\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert_eq!(site_refused(&t, "pack"), 1, "{}", s.check.stdout);
}

#[test]
fn zz_r291r5_pack_declared_in_an_included_body_tail() {
    let lib = "template <class U> int each(U u) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n\
               #include \"tail.inc\"\n";
    let t = site_tree("zz-r5-tail-decl", "c++26", lib, "int ua() { return lib::each(1); }\n");
    t.write("src/tail.inc", "  r += [](auto... v) { return 0; }(1, 2);\n  return r;\n}\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert_eq!(site_refused(&t, "pack"), 1, "{}", s.check.stdout);
}

#[test]
fn zz_r291r5_control_pack_free_included_body_tail() {
    let t = site_tree("zz-r5-tail-control", "c++17", LIB, CALL);
    t.write("src/tail.inc", "  return r + a;\n}\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 1, &[("src/lib.h:6:37", 1)], "lib::each");
}

/// A3 shape: a binding pack declared and indexed by a site-derived constexpr
/// in the body tail. Pre-image returns element 0, post-image element 1.
#[test]
fn zz_r291r5_binding_pack_index_moved_by_the_site_in_a_body_tail() {
    let lib = "constexpr int foo(int a, int b) { return a; }\n\
               constexpr int bar(int a, int b) { return a; }\n\
               template <class U> int each(U u) {\n  \
               constexpr int i = foo(0, 1);\n\
               #include \"tail.inc\"\n";
    let t = site_tree("zz-r5-tail-index", "c++26", lib, "int ua() { return lib::each(5); }\n");
    t.write(
        "src/tail.inc",
        "  int arr[2] = {int(u), int(u) + 1};\n  auto [...xs] = arr;\n  return xs...[i];\n}\n",
    );
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
}
