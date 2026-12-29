//! WP-929 (`spec/landed/verify/WP-929.md`): a macro prints a qualified name that has white
//! space inside. The program reads a part of the text that the rename does not touch, so it
//! keeps its value only if the image has the white space where the source has it.
use super::emitted_images::{Compiler, clang, gccs};
use super::equal_undecided::{Case, ENGINE, LADDERS, moved};
use super::*;

/// The value is 7 where the character behind the last `:` of the text is an `o`.
const SAID: &str = "#define SAID(x) said(#x, (x))
inline int said(const char *t, int v) {
  const char *n = t;
  for (; *t; ++t) if (*t == ':') n = t + 1;
  return n[0] == 'o' ? 6 + v : 50;
}
namespace legacy { inline int one() { return 1; } namespace in { inline int one() { return 1; } } }
";

fn compilers() -> Vec<Compiler> {
    let mut all = gccs("a printed name with white space inside");
    all.push(clang());
    all
}

/// `body` is published in every mode with `name` in it, and its value is 7 before and after.
fn stays_there(tag: &str, body: &str, name: &str) {
    let main = format!("{SAID}{body}");
    let case = Case::new(tag, &[("m.cpp", &main)]);
    for compiler in compilers() {
        for standard in ["c++17", "c++23"] {
            for mode in [&[ENGINE][..], &[LADDERS], &[]] {
                let ran = case.run(&compiler, standard, &[mode, &["--closed-world"]].concat());
                let [_, image] = moved(&ran, &compiler, standard, [7, 7]);
                let image = fs::read_to_string(image.join("m.cpp")).unwrap();
                assert!(image.contains(name), "{}:\n{image}", ran.at);
            }
        }
    }
}

#[test]
fn wp929_a_space_before_the_colons_of_a_printed_name_stays_there() {
    let body = "int main() { return SAID(legacy ::one()); }\n";
    stays_there("space-before", body, "SAID(acme ::one())");
}

#[test]
fn wp929_a_line_break_before_the_colons_of_a_printed_name_stays_there() {
    let body = "int main() { return SAID(legacy\n::one()); }\n";
    stays_there("break-before", body, "SAID(acme\n::one())");
}

#[test]
fn wp929_a_space_in_a_printed_name_of_a_macro_body_stays_there() {
    let body = "#define ONE legacy ::one()
#define PRINT(x) SAID(x)
int main() { return PRINT(ONE); }
";
    stays_there("space-body", body, "acme ::one()\n");
}

#[test]
fn wp929_a_space_in_a_printed_name_of_two_qualifiers_stays_there() {
    let body = "int main() { return SAID(legacy ::in::one()); }\n";
    stays_there("space-two", body, "SAID(acme ::in::one())");
}
