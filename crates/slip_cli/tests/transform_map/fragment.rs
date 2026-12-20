use super::{
    assert_site_accepted, assert_site_refused, example, site_refused, site_run, site_tree,
};

const CALL: &str = "int ua() { return lib::each<int, long>(1); }\n";

fn expect_pack(t: &super::Tree, name: &str) {
    let s = site_run(t, &example("swap_arguments.cpp"));
    assert_site_refused(t, &s, "finding derived_changed");
    assert_eq!(site_refused(t, "pack"), 1, "{name}\n{}", s.check.stdout);
}

#[test]
fn wp291_pack_named_in_an_included_fragment() {
    let lib = "template <class... T> int each(int a) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               r +=\n#include \"frag.inc\"\n  ;\n  return r + a;\n}\n";
    let t = site_tree("wp291-inc-name", "c++17", lib, CALL);
    t.write("src/frag.inc", "int(sizeof...(T))\n");
    expect_pack(&t, "include-name");
}

#[test]
fn wp291_pack_declared_in_an_included_fragment() {
    let lib = "int sink(int, int);\ntemplate <class U> int each(U u) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n\
               #include \"frag.inc\"\n  return r;\n}\n";
    let t = site_tree("wp291-inc-decl", "c++26", lib, "int ua() { return lib::each(1); }\n");
    t.write("src/frag.inc", "  [](auto...) { return 0; }(1, 2);\n");
    expect_pack(&t, "include-decl");
}

// --- a control: the same body without any pack stays accepted ---

#[test]
fn wp291_control_included_fragment_without_a_pack() {
    let lib = "template <class... T> int each(int a) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               r +=\n#include \"frag.inc\"\n  ;\n  return r + a;\n}\n";
    let t = site_tree("wp291-inc-control", "c++17", lib, CALL);
    t.write("src/frag.inc", "int(sizeof(int))\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 1, &[("src/lib.h:6:37", 1)], "lib::each");
}

// --- a local pack index moved by the declared site (design A3), the pack
// declared and indexed only in an included fragment ---

const INDEX_LIB: &str = "constexpr int foo(int a, int b) { return a; }\n\
                         constexpr int bar(int a, int b) { return a; }\n\
                         template <class U> int each(U u) {\n  \
                         constexpr int i = foo(0, 1);\n\
                         #include \"frag.inc\"\n}\n";

fn index_run(name: &str, frag: &str) -> (super::Tree, super::Stages) {
    let t = site_tree(name, "c++26", INDEX_LIB, "int ua() { return lib::each(5); }\n");
    t.write("src/frag.inc", frag);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    (t, s)
}

/// Pre-image returns element 0 (5), post-image element 1 (6): clang++-22
/// -std=c++26 builds and runs both. Must not be accepted by outcome.
#[test]
fn wp291_included_binding_pack_index_moved_by_the_site() {
    let (t, s) = index_run(
        "wp291-inc-index",
        "  int arr[2] = {int(u), int(u) + 1};\n  auto [...xs] = arr;\n  return xs...[i];\n",
    );
    // Refused `holed_differs` at the head: the element moved is visible.
    assert_site_refused(&t, &s, "finding derived_changed");
}

/// The same index written in lib.h itself: refused `pack` (control of the
/// fragment route).
#[test]
fn wp291_control_binding_pack_index_in_the_same_file() {
    let lib = INDEX_LIB.replace(
        "#include \"frag.inc\"\n",
        "  int arr[2] = {int(u), int(u) + 1};\n  auto [...xs] = arr;\n  return xs...[i];\n",
    );
    let t = site_tree("wp291-same-index", "c++26", &lib, "int ua() { return lib::each(5); }\n");
    expect_pack(&t, "same-file-index");
}
