//! Reviewer probes for WP-291 (Rule S), round 4: routes by which a pack
//! reaches the definition that the pack_free predicate might not read.
//! Each `zz_r291r4_*` expects the pack refusal unless named `_control`.
use super::{assert_site_accepted, assert_site_refused, example, site_refused, site_run, site_tree};

const LIST: &str = "template <class... X> struct list { int n = 0; };\n";
const CALL: &str = "int ua() { return lib::each<int, long>(1); }\n";

fn expect_pack(t: &super::Tree, name: &str) {
    let s = site_run(t, &example("swap_arguments.cpp"));
    assert_site_refused(t, &s, "finding derived_changed");
    assert_eq!(site_refused(t, "pack"), 1, "{name}\n{}", s.check.stdout);
}

/// T declared in the template head; the statement names it in the body.
fn body_pack(name: &str, std: &str, prefix: &str, stmt: &str) {
    let lib = format!(
        "{prefix}\ntemplate <class... T> int each(int a) {{\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  \
         {stmt}\n  return r + a;\n}}\n"
    );
    let t = site_tree(name, std, &lib, CALL);
    expect_pack(&t, name);
}

// --- a pack named in a fragment #included inside the body (another file) ---

#[test]
fn zz_r291r4_pack_named_in_an_included_fragment() {
    let lib = "template <class... T> int each(int a) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               r +=\n#include \"frag.inc\"\n  ;\n  return r + a;\n}\n";
    let t = site_tree("zz-r4-inc-name", "c++17", lib, CALL);
    t.write("src/frag.inc", "int(sizeof...(T))\n");
    expect_pack(&t, "include-name");
}

#[test]
fn zz_r291r4_pack_declared_in_an_included_fragment() {
    let lib = "int sink(int, int);\ntemplate <class U> int each(U u) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n\
               #include \"frag.inc\"\n  return r;\n}\n";
    let t = site_tree("zz-r4-inc-decl", "c++26", lib, "int ua() { return lib::each(1); }\n");
    t.write("src/frag.inc", "  [](auto...) { return 0; }(1, 2);\n");
    expect_pack(&t, "include-decl");
}

// --- a function with no ordinary parameter: the signature after `)` ---

fn no_param(name: &str, std: &str, signature: &str) {
    let lib = format!(
        "template <class... T> {signature} {{\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  return r;\n}}\n"
    );
    let t = site_tree(name, std, &lib, "int ua() { return lib::each<int, long>(); }\n");
    expect_pack(&t, name);
}

#[test]
fn zz_r291r4_no_parameter_noexcept_names_the_pack() {
    no_param("zz-r4-np-noexcept", "c++17", "int each() noexcept(sizeof...(T) > 0)");
}

#[test]
fn zz_r291r4_no_parameter_trailing_return_names_the_pack() {
    no_param("zz-r4-np-trailing", "c++17", "auto each() -> decltype(int(sizeof...(T)))");
}

#[test]
fn zz_r291r4_no_parameter_trailing_requires_names_the_pack() {
    no_param("zz-r4-np-requires", "c++20", "int each() requires (sizeof...(T) > 0)");
}

// --- other written routes in the body ---

#[test]
fn zz_r291r4_alignas_pack_expansion() {
    body_pack("zz-r4-alignas", "c++17", "", "alignas(T...) char buf[8]; (void)buf;");
}

#[test]
fn zz_r291r4_assume_attribute_names_the_pack() {
    body_pack("zz-r4-assume", "c++23", "", "[[assume(sizeof...(T) > 0)]];");
}

#[test]
fn zz_r291r4_static_assert_names_the_pack() {
    body_pack("zz-r4-static-assert", "c++17", "", "static_assert(sizeof...(T) > 0);");
}

#[test]
fn zz_r291r4_local_enum_names_the_pack() {
    body_pack("zz-r4-enum", "c++17", "", "enum { k = sizeof...(T) }; r += k;");
}

#[test]
fn zz_r291r4_lambda_default_argument_names_the_pack() {
    body_pack(
        "zz-r4-lambda-default",
        "c++17",
        "",
        "r += [](int x = int(sizeof...(T))) { return x; }();",
    );
}

#[test]
fn zz_r291r4_lambda_trailing_return_names_the_pack() {
    body_pack(
        "zz-r4-lambda-trailing",
        "c++17",
        LIST,
        "r += []() -> decltype(list<T...>{}.n) { return 0; }();",
    );
}

#[test]
fn zz_r291r4_variable_template_argument_names_the_pack() {
    body_pack(
        "zz-r4-var-template",
        "c++17",
        "template <class... X> constexpr int count = sizeof...(X);",
        "r += count<T...>;",
    );
}

#[test]
fn zz_r291r4_discarded_if_constexpr_names_the_pack() {
    body_pack("zz-r4-discarded", "c++17", "", "if constexpr (false) { r += int(sizeof...(T)); }");
}

#[test]
fn zz_r291r4_template_for_over_a_pack() {
    let lib = "template <class... T> int each(int a, T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               template for (auto e : {ts...}) { r += e; }\n  return r + a;\n}\n";
    let t = site_tree("zz-r4-template-for-pack", "c++26", lib, "int ua() { return lib::each(1, 2, 3); }\n");
    expect_pack(&t, "template-for-pack");
}

// --- template template parameter packs ---

#[test]
fn zz_r291r4_template_template_pack_named_in_the_body() {
    let lib = "template <class> struct one {};\n\
               template <template <class> class... TT> int each(int a) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               (void)sizeof...(TT);\n  return r + a;\n}\n";
    let t = site_tree("zz-r4-ttp", "c++17", lib, "int ua() { return lib::each<lib::one>(1); }\n");
    expect_pack(&t, "ttp");
}

#[test]
fn zz_r291r4_local_lambda_template_template_pack_declared() {
    let lib = "template <class U> int each(U u) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               r += []<template <class> class... TT>() { return 0; }();\n  return r;\n}\n";
    let t = site_tree("zz-r4-ttp-local", "c++20", lib, "int ua() { return lib::each(1); }\n");
    expect_pack(&t, "ttp-local");
}

// --- a control: the same body without any pack stays accepted ---

#[test]
fn zz_r291r4_control_included_fragment_without_a_pack() {
    let lib = "template <class... T> int each(int a) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               r +=\n#include \"frag.inc\"\n  ;\n  return r + a;\n}\n";
    let t = site_tree("zz-r4-inc-control", "c++17", lib, CALL);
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
fn zz_r291r4_included_binding_pack_index_moved_by_the_site() {
    let (t, s) = index_run(
        "zz-r4-inc-index",
        "  int arr[2] = {int(u), int(u) + 1};\n  auto [...xs] = arr;\n  return xs...[i];\n",
    );
    // Refused `holed_differs` at the head: the element moved is visible.
    assert_site_refused(&t, &s, "finding derived_changed");
}

/// The same index written in lib.h itself: refused `pack` (control of the
/// fragment route).
#[test]
fn zz_r291r4_control_binding_pack_index_in_the_same_file() {
    let lib = INDEX_LIB.replace(
        "#include \"frag.inc\"\n",
        "  int arr[2] = {int(u), int(u) + 1};\n  auto [...xs] = arr;\n  return xs...[i];\n",
    );
    let t = site_tree("zz-r4-same-index", "c++26", &lib, "int ua() { return lib::each(5); }\n");
    expect_pack(&t, "same-file-index");
}
