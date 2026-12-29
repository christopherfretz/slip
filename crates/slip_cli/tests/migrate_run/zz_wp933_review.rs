//! Review probes of WP-933.

use super::emitted_images::{Compiler, Program, clang, gccs};
use super::emitted_texts::RANGE;

fn compilers() -> Vec<Compiler> {
    let mut all = gccs("the text of the name of a function");
    all.push(clang());
    all
}

const HOLE: &str = "const char *volatile last;
namespace legacy {
inline constexpr auto sum = [](const auto &q) { int s = 0; for (int v : q) s += v; return s; };
constexpr int run() { constexpr other::R r; return sum(r); }
}
bool any(other::It a) { return a != other::Any(a); }
";

/// The image calls another function than the source (WP-713's `operator!=`), and
/// the two differ in the text of their own name alone once they are inlined.
/// The second compile takes both texts away. 7 before and 50 after.
#[test]
fn zz_wp933_the_name_text_of_another_function_is_refused() {
    let main = format!(
        "{HOLE}inline const char *a_text() {{ return __PRETTY_FUNCTION__; }}
inline const char *b_text() {{ return __PRETTY_FUNCTION__; }}
int main() {{
  const char *w;
  if constexpr (legacy::run() == 7) w = a_text(); else w = b_text();
  last = w;
  const char *p = last;
  return p[12] == 'a' ? 7 : 50;
}}
"
    );
    let program = Program { tag: "zz933-swap", dep: RANGE, main: &main };
    // g++ takes the change back by itself for this program; Clang publishes it.
    let ran = program.run_with(&clang(), "c++20", "--judged-control", &["-O2"]);
    assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
}

/// A literal that the program writes is a part of the text, and the program
/// compares it. 7 before and 50 after.
#[test]
fn zz_wp933_a_literal_that_is_a_part_of_the_name_text_is_refused() {
    let main = "extern \"C\" int strncmp(const char *, const char *, decltype(sizeof 0));
const char *volatile last;
template <class T> const char *type_name() { return __PRETTY_FUNCTION__; }
namespace legacy { struct InstPass { int v; }; }
int main() {
  last = type_name<legacy::InstPass>();
  const char *n = last;
  while (*n != '=') ++n;
  n += 2;
  if (strncmp(n, \"legacy::\", 8) == 0) n += 8;
  return *n == 'I' ? 7 : 50;
}
";
    let program = Program { tag: "zz933-prefix", dep: "#pragma once\n", main };
    for compiler in compilers() {
        for level in ["-O0", "-O2"] {
            let ran = program.run_with(&compiler, "c++20", "--judged-control", &[level]);
            assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
        }
    }
}
