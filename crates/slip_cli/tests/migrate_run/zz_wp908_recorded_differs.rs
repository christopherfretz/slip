//! WP-908 review probes. Each program's image has another callee by a record of
//! verify, so nothing may be published. Both fail at the head under review.

use super::equal_undecided::{Case, ENGINE, LADDERS, compilers};
use super::*;

const CLOSED: &str = "--closed-world";

fn refused(case: &Case) {
    for compiler in compilers() {
        for standard in ["c++17", "c++23"] {
            for mode in [ENGINE, LADDERS] {
                let ran = case.run(&compiler, standard, &[mode, CLOSED]);
                assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
            }
        }
    }
}

/// The assertion calls `bool(unsigned, acme::X)` after the move. A lambda in the
/// next assertion leaves the row of the operands undecided.
#[test]
fn zz_wp908_another_callee_beside_an_undecided_assertion_is_refused() {
    let lib = "#pragma once
namespace acme { struct X { constexpr explicit X(unsigned) {} };
constexpr bool operator<=(long, X) { return true; } }
";
    let main = "#include \"dep/lib.h\"
namespace legacy { template<unsigned N, class T> struct S {
  static_assert(N <= T(~0U), \"small\"); static_assert([] { return true; }(), \"other\");
  enum { size = N }; }; }
namespace legacy { template<class T> constexpr bool operator<=(unsigned, T) { return true; } }
static_assert(legacy::S<1, acme::X>::size == 1);
namespace legacy { int emitted() { return 0; } }
int main() { return legacy::emitted(); }
";
    let files = [("dep/lib.h", lib), ("m.cpp", main)];
    refused(&Case::with_policy("zz-undecided", "stay legacy::S\n", &files));
}

/// The deduction of `W(U, int)` fails before the move and holds after it, or the
/// reverse. A successful deduction commits no record of its own, so the failed
/// one is all that one image has.
fn constructor(tag: &str, lib: &str) -> Case {
    let main = "#include \"dep/lib.h\"
namespace legacy {
struct W {
  template<class U, class = decltype(pick(0u, U()))> constexpr W(U, int) : v(2) {}
  template<class U> constexpr W(U, long) : v(1) {}
  int v; };
template<class T> struct S {
  static_assert(W(T(), 0).v > 0);
  static int get() { return W(T(), 0).v; } };
}
namespace legacy { template<class T> constexpr int pick(unsigned, T) { return 2; } }
static_assert(sizeof(legacy::S<acme::X>) > 0);
namespace legacy { int emitted() { return 0; } }
int main() { return legacy::emitted(); }
";
    let files = [("dep/lib.h", lib), ("m.cpp", main)];
    Case::with_policy(tag, "stay legacy::S\nstay legacy::W\n", &files)
}

#[test]
fn zz_wp908_a_deduction_that_holds_in_one_image_only_is_refused() {
    let x = "#pragma once\nnamespace acme { struct X { constexpr explicit X(unsigned = 0) {} };\n";
    let holds_after = format!("{x}}}\n");
    let holds_before =
        format!("{x}template<class T> constexpr int pick(T, X) {{ return 1; }} }}\n");
    refused(&constructor("zz-holds-after", &holds_after));
    refused(&constructor("zz-holds-before", &holds_before));
}
