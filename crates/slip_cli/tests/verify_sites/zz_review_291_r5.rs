//! Review probes, Rule S round 5: packs that reach the definition through a
//! file split (a parameter list, mem-initializer or body tail written in an
//! included file), a self-inclusion, and a #line directive.
use super::{Decided, decided_with};

const DECLS: &str = "int foo(int,int); int bar(int,int);";

/// `lib` must hold `foo(a, b)` once; the post-image swaps it.
fn run(std: &str, lib: &str, user: &str, includes: &[(&str, &str)]) -> Decided {
    let pre = format!("namespace lib {{ {DECLS}\n{lib}}}\n{user}");
    let post = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let d = decided_with(std, &pre, "foo(a, b)", &post, "bar(b, a)", includes);
    eprintln!("{d:?}");
    d
}

fn refused_pack(name: &str, d: &Decided) {
    assert!(d.accepted.is_empty(), "{name}: accepted {d:?}");
    assert_eq!(d.refused.get("pack"), Some(&1), "{name}: {d:?}");
}

fn accepted(name: &str, d: &Decided) {
    assert_eq!(d.accepted.len(), 1, "{name}: {d:?}");
}

const SITE: &str = "int r = [](int a, int b) { return foo(a, b); }(1, 2);";

// A function parameter pack declared in a parameter list written in an
// included file. The same text written in place is refused pack
// (wp291_parameter_pack_with_pack_free_body).
#[test]
fn zz_r291r5_parameter_pack_in_an_included_parameter_list() {
    let lib = format!(
        "template <class... T> int each(\n#include \"params.inc\"\n) {{\n  {SITE}\n  return r;\n}}\n"
    );
    let d = run("c++17", &lib, "int ua() { return lib::each(1, 2); }\n", &[("params.inc", "T... ts\n")]);
    refused_pack("params", &d);
}

#[test]
fn zz_r291r5_control_parameter_pack_written_in_place() {
    let lib = format!("template <class... T> int each(T... ts) {{\n  {SITE}\n  return r;\n}}\n");
    let d = run("c++17", &lib, "int ua() { return lib::each(1, 2); }\n", &[]);
    refused_pack("in place", &d);
}

// The body's tail, with the pack, written in an included file.
#[test]
fn zz_r291r5_pack_in_an_included_body_tail() {
    let lib = format!(
        "template <class... T> int each(int a) {{\n  {SITE}\n#include \"tail.inc\"\n"
    );
    let d = run(
        "c++17",
        &lib,
        "int ua() { return lib::each<int, long>(1); }\n",
        &[("tail.inc", "  return r + a + int(sizeof...(T));\n}\n")],
    );
    refused_pack("tail", &d);
}

#[test]
fn zz_r291r5_control_pack_free_included_body_tail() {
    let lib = format!(
        "template <class... T> int each(int a) {{\n  {SITE}\n#include \"tail.inc\"\n"
    );
    let d = run(
        "c++17",
        &lib,
        "int ua() { return lib::each<int, long>(1); }\n",
        &[("tail.inc", "  return r + a;\n}\n")],
    );
    accepted("tail control", &d);
}

// A mem-initializer holding the pack, written in an included file; the
// site is in the body.
#[test]
fn zz_r291r5_pack_in_an_included_mem_initializer() {
    let lib = format!(
        "template <class... T> struct S {{\n  int m;\n  S(int a) :\n#include \"init.inc\"\n  {{\n    {SITE}\n    m += r + a;\n  }}\n}};\n"
    );
    let d = run(
        "c++17",
        &lib,
        "int ua() { return lib::S<int, long>(1).m; }\n",
        &[("init.inc", "m(int(sizeof...(T)))\n")],
    );
    refused_pack("mem-init", &d);
}

#[test]
fn zz_r291r5_control_pack_free_included_mem_initializer() {
    let lib = format!(
        "template <class... T> struct S {{\n  int m;\n  S(int a) :\n#include \"init.inc\"\n  {{\n    {SITE}\n    m += r + a;\n  }}\n}};\n"
    );
    let d = run(
        "c++17",
        &lib,
        "int ua() { return lib::S<int, long>(1).m; }\n",
        &[("init.inc", "m(0)\n")],
    );
    accepted("mem-init control", &d);
}

// The definition's own file included again inside the definition: the
// pack row lies outside H in buffer offsets, its entering directive inside.
#[test]
fn zz_r291r5_self_inclusion_inside_the_definition() {
    let pre = format!(
        "#ifndef SELF\n#define SELF\nnamespace lib {{ {DECLS}\n\
         template <class... T> int each(int a) {{\n  {SITE}\n  r +=\n#include \"main.cpp\"\n  ;\n  return r + a;\n}}\n}}\n\
         int ua() {{ return lib::each<int, long>(1); }}\n#else\nint(sizeof...(T))\n#endif\n"
    );
    let post = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let d = decided_with("c++17", &pre, "foo(a, b)", &post, "bar(b, a)", &[]);
    eprintln!("{d:?}");
    refused_pack("self", &d);
}

// A #line directive inside the definition before the pack name.
#[test]
fn zz_r291r5_line_directive_before_the_pack() {
    let lib = format!(
        "template <class... T> int each(int a) {{\n  {SITE}\n#line 1 \"other.h\"\n  return r + a + int(sizeof...(T));\n}}\n"
    );
    let d = run("c++17", &lib, "int ua() { return lib::each<int, long>(1); }\n", &[]);
    refused_pack("line", &d);
}

// The pack named in an included default argument of the definition.
#[test]
fn zz_r291r5_pack_in_an_included_default_argument() {
    let lib = format!(
        "template <class... T> int each(int a, int d =\n#include \"def.inc\"\n) {{\n  {SITE}\n  return r + a + d;\n}}\n"
    );
    let d = run(
        "c++17",
        &lib,
        "int ua() { return lib::each<int, long>(1); }\n",
        &[("def.inc", "int(sizeof...(T))\n")],
    );
    refused_pack("default", &d);
}

// Only the closing brace is in an included file; the pack is named in the
// base file's body text, before the directive.
#[test]
fn zz_r291r5_pack_in_base_file_body_with_an_included_closing_brace() {
    let lib = format!(
        "template <class... T> int each(int a) {{\n  {SITE}\n  return r + a + int(sizeof...(T));\n#include \"close.inc\"\n"
    );
    let d = run("c++17", &lib, "int ua() { return lib::each<int, long>(1); }\n", &[("close.inc", "}\n")]);
    refused_pack("close", &d);
}

// The same with a function parameter pack declared in the parameter list.
#[test]
fn zz_r291r5_parameter_pack_with_an_included_closing_brace() {
    let lib = format!(
        "template <class... T> int each(T... ts) {{\n  {SITE}\n  return r;\n#include \"close.inc\"\n"
    );
    let d = run("c++17", &lib, "int ua() { return lib::each(1, 2); }\n", &[("close.inc", "}\n")]);
    refused_pack("close params", &d);
}
