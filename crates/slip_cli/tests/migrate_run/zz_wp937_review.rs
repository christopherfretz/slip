//! Review probes for WP-937: where the row of a dropped constructor stands, and
//! what the compiled comparison does with it there.

use super::could_find_rows::judged;
use super::emitted_images::{Compiler, clang, gccs};
use super::equal_undecided::{Case, ENGINE, left_open, moved};

const LIB: &str =
    "#pragma once\nnamespace acme { struct X { constexpr explicit X(unsigned = 0) {} }; }\n";

/// `take({T(), 0})` selects `W(U, long)` before the move and `W(U, int)` after it.
fn program(converts: &str, value: &str) -> String {
    format!(
        "#include \"dep/lib.h\"
struct W {{ int v;
  template <class U, class = decltype(pick(0u, U()))> constexpr W(U, int) : v(2) {{}}
  template <class U> constexpr W(U, long) : v(1) {{}} }};
constexpr int take(W w) {{ return 1; }}
{converts}
namespace legacy {{ template <class T> constexpr int pick(unsigned, T) {{ return 2; }} }}
namespace legacy {{ inline int emitted() {{ return 0; }} }}
int main() {{ return legacy::emitted() + {value}; }}
"
    )
}

fn compilers() -> Vec<Compiler> {
    let mut all = gccs("review probes of WP-937");
    all.push(clang());
    all
}

/// The list converts in the body of a function template: the row of the dropped
/// constructor is released, and the image is published (the base does the same).
#[test]
fn zz_wp937_a_dropped_constructor_in_a_function_body_is_published() {
    let text = program(
        "template <class T> int asks() {
  if constexpr (requires { requires take({T(), 0}) > 0; }) return 0; else return 1;
}",
        "asks<acme::X>()",
    );
    let case = Case::new("zz-body", &[("dep/lib.h", LIB), ("m.cpp", &text)]);
    for compiler in compilers() {
        let ran = case.run(&compiler, "c++20", &[ENGINE, "--closed-world"]);
        moved(&ran, &compiler, "c++20", [0, 0]);
        let (counters, findings) = judged(&ran, "/m.cpp");
        assert_eq!(counters.get("found_differs"), Some(&0), "{}: {counters:?}", ran.at);
        assert!(findings.iter().any(|(_, name)| name.contains("W::W(")), "{}", ran.at);
    }
}

/// The list converts in a variable template: the row stands there, not in `W`.
#[test]
fn zz_wp937_the_row_stands_where_the_list_converts() {
    let text = program(
        "template <class T> constexpr bool C = take({T(), 0}) > 0;
template <class T> requires C<T> int asks() { return 0; }",
        "asks<acme::X>()",
    );
    let case = Case::new("zz-variable", &[("dep/lib.h", LIB), ("m.cpp", &text)]);
    for compiler in compilers() {
        let ran = case.run(&compiler, "c++20", &[ENGINE, "--closed-world"]);
        left_open(&ran, "place/variable");
    }
}
