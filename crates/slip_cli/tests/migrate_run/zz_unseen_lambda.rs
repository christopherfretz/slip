//! `--hold-unseen-rows` and a row that differs only in its lookup sets
//! (WP-875): the differing lookup is in a lambda that is written outside every
//! body, where no command compiles it.

use super::equal_undecided::{Case, compilers, left_out};
use super::*;

/// `dep/t.h` holds `template`; `m.cpp` instantiates it for `int` alone.
fn held(tag: &str, std: &str, template: &str, uses: &str) {
    let w = "#pragma once\nnamespace acme {\nstruct OS { };\n\
             template <class T> char emit(T, long) { return 1; }\n\
             template <class T> int helper(T) { return 4; }\n}\n";
    let t = format!("#pragma once\n#include \"dep/w.h\"\nnamespace acme {{\n{template}\n}}\n");
    let own =
        "#pragma once\n#include \"dep/w.h\"\nnamespace legacy {\nint emit(acme::OS, int);\n}\n";
    let main = format!(
        "#include \"own.h\"\n#include \"dep/t.h\"\n\
         int legacy::emit(acme::OS, int) {{ return 2; }}\n{uses}\n"
    );
    let files = [("dep/w.h", w), ("dep/t.h", &*t), ("own.h", own), ("m.cpp", &*main)];
    for compiler in compilers() {
        let case = Case::with_policy(tag, "", &files);
        let ran =
            case.run(&compiler, std, &["--judged-control", "--closed-world", "--hold-unseen-rows"]);
        left_out(&ran, "--hold-unseen-rows: 1 row(s) that differ are not wholly in code");
    }
}

#[test]
fn a_lambda_in_an_unused_default_argument_holds_its_row() {
    held(
        "unseen-lambda-argument",
        "c++17",
        "template <class T> int f(T t, int n = [] { return emit(T(), 0); }()) { return n * 10 + helper(t); }",
        "template int acme::f<int>(int, int);\nint main() { return acme::f(3, 1); }",
    );
}

#[test]
fn a_lambda_in_a_default_template_argument_holds_its_row() {
    held(
        "unseen-lambda-template-argument",
        "c++20",
        "template <class T, int N = [] { return (int)sizeof(emit(T(), 0)); }()> int f(T t) { return N * 10 + helper(t); }",
        "template int acme::f<int, 1>(int);\nint main() { return acme::f<int, 1>(3); }",
    );
}

#[test]
fn a_lambda_in_an_unused_member_default_argument_holds_its_row() {
    held(
        "unseen-lambda-member",
        "c++17",
        "template <class T> struct C { int g(T t, int n = [] { return emit(T(), 0); }()) { return n * 10 + helper(t); } };",
        "template struct acme::C<int>;\nint main() { return acme::C<int>().g(3, 1); }",
    );
}

#[test]
fn a_lambda_in_a_noexcept_operand_holds_its_row() {
    held(
        "unseen-lambda-noexcept",
        "c++20",
        "template <class T> int f(T t) noexcept(sizeof([] { return emit(T(), 0); }) == 1) { return helper(t); }",
        "template int acme::f<int>(int);\nint main() { return acme::f(3); }",
    );
}
