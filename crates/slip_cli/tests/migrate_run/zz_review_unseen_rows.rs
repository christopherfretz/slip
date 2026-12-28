//! Review probe: a row in code that no command compiles has to be classed so,
//! and `--hold-unseen-rows` has to hold its reader (WP-799 §2).

use super::emitted_images::Ran;
use super::equal_undecided::{Case, compilers};
use super::wp463_ladders::rows;
use super::*;

const ENGINE: &str = "--judged-control";
const CLOSED: &str = "--closed-world";
const HOLD: &str = "--hold-unseen-rows";

const OTHERS: &str = "#pragma once
namespace other {
struct W { };
struct Os { };
template <class T> int put(Os, const T &) { return 7; }
}
";
const OWN: &str = "#pragma once
#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; }
template <class T> constexpr int cn(int) requires requires { put(other::Os(), T()); } { return 11; }
template <class T> constexpr int cn(long) { return 5; }
";
const DROPPED: &str = "struct Out { };
template <class T, class = decltype(T() + 1)> int put(Out, T) { return 3; }
";
const AMBIGUOUS: &str = "template <class T> int put(other::Os, const T &) { return 3; }\n";

/// Nothing of the program emits `probe<K>` or `never`, and no default argument
/// or constant expression is code.
const FORMS: [(&str, &str); 3] = [
    (
        "through-a-template",
        "template <class T> int probe() { return cn<T>(0); }
inline int never() { return probe<legacy::K>(); }",
    ),
    ("unused-default-argument", "int g(int x = cn<legacy::K>(0)) { return 3; }"),
    (
        "constant-expression-only",
        "constexpr int c() { return cn<legacy::K>(0); }\nstatic_assert(c() > 0);",
    ),
];

fn case(tag: &str, names: &str, uses: &str) -> Case {
    let names = format!("#pragma once\n#include \"w.h\"\nnamespace acme {{\n{names}}}\n");
    let main = format!(
        "#include \"own.h\"\n{uses}\nvoid named(legacy::K) {{ }}\nint main() {{ return 3 + legacy::K().k; }}\n"
    );
    let files = [("dep/w.h", OTHERS), ("dep/t.h", &*names), ("own.h", OWN), ("m.cpp", &*main)];
    Case::new(tag, &files)
}

fn classes(ran: &Ran) -> Vec<String> {
    rows(&ran.summary, "emitted")
        .iter()
        .filter_map(|row| get_field(row, "undecided"))
        .flat_map(|u| rows(u, "differing"))
        .map(|row| get_str(row, "class").unwrap().to_owned())
        .collect()
}

#[test]
fn a_row_in_code_that_nothing_emits_is_not_called_compiled_here() {
    let compiler = &compilers()[0];
    let mut wrong = Vec::new();
    for (tag, uses) in FORMS {
        let ran = case(tag, DROPPED, uses).run(compiler, "c++20", &[ENGINE, CLOSED]);
        let found = classes(&ran);
        if found.iter().any(|c| c == "compiled_here") {
            wrong.push(format!("{tag}: {found:?}"));
        }
        let held = case(tag, DROPPED, uses).run(compiler, "c++20", &[ENGINE, CLOSED, HOLD]);
        if !held.patch.is_empty() {
            wrong.push(format!("{tag}: published with {HOLD}"));
        }
    }
    // `never()` returns 11 as written and 5 in the image: `put` is ambiguous there.
    let ran = case("ambiguous", AMBIGUOUS, FORMS[0].1).run(compiler, "c++20", &[ENGINE, CLOSED, HOLD]);
    if !ran.patch.is_empty() {
        wrong.push(format!("ambiguous: published with {HOLD}, classes {:?}", classes(&ran)));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
