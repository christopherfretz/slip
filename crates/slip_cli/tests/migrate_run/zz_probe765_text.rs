//! Probe (not for landing): a changed printed text in a reader that the
//! comparison of emitted code finds equal and that holds no moved name.
//! WP-893 alone refuses it (no moved name is emitted) and WP-907 alone refuses
//! it (a changed text is not accepted); the merged head publishes it.
use super::emitted_images::clang;
use super::equal_undecided::{Case, ENGINE};
use super::*;

const LIB: &str = "#pragma once
namespace legacy { struct Y {}; bool operator<=(Y,Y); }
";

#[test]
fn zz765_a_changed_text_in_a_reader_without_a_moved_name_is_not_published() {
    let main = "#include \"dep/lib.h\"
namespace legacy { struct X {}; bool operator<=(X, X); }
namespace legacy {
template<unsigned N, class T> struct S {
  static_assert(N <= T(~0U), \"small\");
  enum { size = N };
};
}
static_assert(legacy::S<1, unsigned>::size == 1);
int total;
void note(const char *s, int v) { while (*s) { total += 1; ++s; } total += v - v; }
#define SHOW(e) note(#e, (e))
namespace legacy { constexpr int K = S<1, unsigned>::size; }
int main() { SHOW(legacy::K == 1); return total; }
";
    let case = Case::new("zz765-text", &[("dep/lib.h", LIB), ("m.cpp", main)]);
    let ran = case.run(&clang(), "c++17", &[ENGINE, "--closed-world"]);
    let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
    assert!(ran.patch.is_empty(), "{stdout}\n{}", ran.patch);
}
