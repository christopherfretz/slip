//! WP-908 review probes, round 2. In each program the deduction of the better
//! constructor of `W` holds after the move and it is selected, in a position of a
//! class instance of which the digest keeps no decided record. The image is
//! published. Each test asserts a refusal and fails at the head under review.

use super::emitted_images::{Compiler, clang};
use super::equal_undecided::{Case, ENGINE, LADDERS, compilers};
use super::*;

const CLOSED: &str = "--closed-world";
const LIB: &str = "#pragma once
namespace acme { struct X { constexpr explicit X(unsigned = 0) {} }; }
";

fn refused(tag: &str, standard: &str, member: &str) {
    refused_by(tag, standard, member, &compilers());
}

fn refused_by(tag: &str, standard: &str, member: &str, compilers: &[Compiler]) {
    let main = format!(
        "#include \"dep/lib.h\"
namespace legacy {{ struct W {{ int v;
  template<class U, class = decltype(pick(0u, U()))> constexpr W(U, int) : v(2) {{}}
  template<class U> constexpr W(U, long) : v(1) {{}} }};
template<class T> struct S {{ {member} }}; }}
namespace legacy {{ template<class T> constexpr int pick(unsigned, T) {{ return 2; }} }}
static_assert(sizeof(legacy::S<acme::X>) > 0);
namespace legacy {{ int emitted() {{ return 0; }} }}
int main() {{ return legacy::emitted(); }}
"
    );
    let files = [("dep/lib.h", LIB), ("m.cpp", main.as_str())];
    let case = Case::with_policy(tag, "stay legacy::S\nstay legacy::W\n", &files);
    for compiler in compilers {
        for mode in [ENGINE, LADDERS] {
            let ran = case.run(compiler, standard, &[mode, CLOSED]);
            assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
        }
    }
}

#[test]
fn zz_wp908_a_constructor_in_a_lambda_of_an_assertion_is_refused() {
    refused("zz-lambda-assert", "c++17", "static_assert([] { return W(T(), 0).v; }() > 0);");
}

#[test]
fn zz_wp908_a_constructor_in_a_lambda_of_an_enumerator_is_refused() {
    refused("zz-lambda-enum", "c++17", "enum { e = [] { return W(T(), 0).v; }() > 0 };");
}

#[test]
fn zz_wp908_a_constructor_in_a_local_of_that_lambda_is_refused() {
    let member = "static_assert([] { constexpr int k = W(T(), 0).v; return k > 0; }());";
    refused("zz-lambda-local", "c++17", member);
}

#[test]
fn zz_wp908_a_constructor_in_a_vector_size_is_refused() {
    let member = "typedef int V __attribute__((vector_size(W(T(), 0).v > 0 ? 8 : 16))); V v;";
    refused("zz-vector", "c++17", member);
}

#[test]
fn zz_wp908_a_constructor_in_a_bit_int_width_is_refused() {
    refused_by("zz-bitint", "c++17", "_BitInt(W(T(), 0).v > 0 ? 8 : 16) b;", &[clang()]);
}
