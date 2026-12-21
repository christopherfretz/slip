//! Review probes, Rule S round 6: the call operator specialisation of a
//! generic lambda inside a variadic function template, whose pattern chain
//! stops at the instantiated call operator template.
use super::{Decided, decided_with};

const DECLS: &str = "int foo(int,int); int bar(int,int);";

fn run(std: &str, lib: &str, user: &str, includes: &[(&str, &str)]) -> Decided {
    let pre = format!("namespace lib {{ {DECLS}\n{lib}}}\n{user}");
    let post = pre.replacen("foo(1, 2)", "bar(2, 1)", 1);
    let d = decided_with(std, &pre, "foo(1, 2)", &post, "bar(2, 1)", includes);
    eprintln!("DECIDED {d:?}");
    d
}

const USER: &str = "int ua() { return lib::each<int, long>(1); }\n";
const HEAD: &str = "template <class... T> int each(int a) {\n  return [](auto v) {\n    int n = int(sizeof...(T));\n    int r = foo(1, 2);\n    return r + n + int(v);\n";

#[test]
fn zz_r291r6_generic_lambda_body_tail_included_names_enclosing_pack() {
    let lib = format!("{HEAD}#include \"tail.inc\"\n");
    let d = run("c++20", &lib, USER, &[("tail.inc", "  }(a);\n}\n")]);
    assert!(d.accepted.is_empty(), "accepted: {d:?}");
}

#[test]
fn zz_r291r6_control_generic_lambda_body_in_place() {
    let lib = format!("{HEAD}  }}(a);\n}}\n");
    let d = run("c++20", &lib, USER, &[]);
    assert!(d.accepted.is_empty(), "accepted: {d:?}");
}

#[test]
fn zz_r291r6_generic_lambda_body_tail_included_without_a_pack() {
    let lib = "template <class U> int each(U a) {\n  return [](auto v) {\n    int n = 3;\n    int r = foo(1, 2);\n    return r + n + int(v);\n#include \"tail.inc\"\n";
    let d = run("c++20", lib, "int ua() { return lib::each(1); }\n", &[("tail.inc", "  }(a);\n}\n")]);
    // In place the same text is refused generic_lambda for both keys.
    assert!(d.accepted.is_empty(), "accepted: {d:?}");
}

/// The site's enclosing expression is instantiation-dependent and ends in
/// an included file: in place this is `under_dependent`.
#[test]
fn zz_r291r6_dependent_enclosing_expression_ends_in_an_included_file() {
    let lib = "template <class U> int each(U a) {\n  int r = [](int x) {\n    return foo(1, 2) +\n#include \"rest.inc\"\n";
    let d = run("c++20", lib, "int ua() { return lib::each(1); }\n", &[("rest.inc", "    int(sizeof(U)) + x; }(1);\n  return r;\n}\n")]);
    assert!(d.accepted.is_empty(), "accepted: {d:?}");
}

#[test]
fn zz_r291r6_control_dependent_enclosing_expression_in_place() {
    let lib = "template <class U> int each(U a) {\n  int r = [](int x) {\n    return foo(1, 2) +\n    int(sizeof(U)) + x; }(1);\n  return r;\n}\n";
    let d = run("c++20", lib, "int ua() { return lib::each(1); }\n", &[]);
    assert!(d.accepted.is_empty(), "accepted: {d:?}");
    assert!(d.refused.contains_key("under_dependent"), "{d:?}");
}
