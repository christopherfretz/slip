//! KNOWN WRONG, a stated limit (`spec/verify.md` §4): the compilers differ, and
//! no real code is known that has it. In all three modes `slip migrate`
//! publishes the images, and `slip verify` calls them verified.
//!
//! A braced list meets two overloads after the move, and the parameter class of
//! the one in the read-only `acme` has only an explicit constructor for it. By
//! [over.match.list]/1 and CWG 2856 both count, so the call is ambiguous. GCC
//! does that. Clang and the front end drop the explicit one, so the call is the
//! same before and after the move.
use super::lost_candidate::{Program, REJECTED, Values, published_values_at};

const CLASSES: &str = "#pragma once
struct X { explicit constexpr X() { } };
struct Y { constexpr Y() { } };
";
const CANDIDATE: &str = "namespace acme { constexpr int k(X, int) { return 9; } }\n";
const CONSTRAINT: &str = "template <class T> constexpr int g(T x) {
  if constexpr (requires { k({}, x); }) return 7; else return 50;
}";
const DEDUCTION: &str = "template <class T> constexpr auto h(T x, int) -> decltype(k({}, x)) \
{ return 7; }
template <class T> constexpr int h(T, long) { return 50; }
template <class T> constexpr int g(T x) { return h(x, 0); }";
const CALL: &str = "template <class T> constexpr int g(T x) { return k({}, x); }";

fn publish(standards: &[&str], name: &'static str, acme: &str, body: &str, gcc: Values) {
    let program = Program {
        name,
        dep: format!("{CLASSES}{acme}"),
        main: format!(
            "#include \"dep/dep.h\"
namespace legacy {{
constexpr int k(Y, int) {{ return 7; }}
{body}
}}
int main() {{ return legacy::g(0); }}
"
        ),
        older: true,
    };
    published_values_at(standards, "explicit-constructor", &[(program, [7, 7], gcc)]);
}

/// KNOWN WRONG, a stated limit: GCC 13 and 14 give 50 for each published image
/// instead of 7, and no error tells.
#[test]
fn known_wrong_a_candidate_with_an_explicit_constructor_changes_a_check() {
    publish(&["c++20", "c++23"], "constraint", CANDIDATE, CONSTRAINT, [7, 50]);
    publish(&["c++17", "c++20", "c++23"], "deduction", CANDIDATE, DEDUCTION, [7, 50]);
}

/// KNOWN WRONG, a stated limit: the published image breaks the build with GCC
/// 13 and 14.
#[test]
fn known_wrong_a_candidate_with_an_explicit_constructor_breaks_the_gcc_build() {
    publish(&["c++17", "c++20", "c++23"], "call", CANDIDATE, CALL, [7, REJECTED]);
}

/// The dependency has no such candidate, and the image is right.
#[test]
fn a_check_without_a_candidate_with_an_explicit_constructor_keeps_its_value() {
    publish(&["c++20", "c++23"], "constraint-twin", "", CONSTRAINT, [7, 7]);
}
