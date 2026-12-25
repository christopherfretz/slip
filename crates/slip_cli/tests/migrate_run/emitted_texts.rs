//! The texts, numbers and names of types in which what an image emits can
//! differ from its source (`spec/landed/migrate/WP-713.md` §4). In each wrong
//! program the image takes another overload, for `struct legacy::S` names
//! another type there. Its right twin has no such second type.

use super::emitted_images::{Compiler, LADDERS, Program, Ran, STANDARDS, clang, gccs};
use super::wp463_ladders::rows;
use super::*;

const LEVELS: [&str; 2] = ["-O0", "-O2"];

/// What makes the image take the other overload.
const SECOND: &str = "namespace acme { namespace { typedef int S; } }\n";
const SPACE: &str = "namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
inline int one() { return 1; }
}
";
const SAID: &str = "const char *volatile last;
#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) { last = t; return v; }
";

fn compilers(what: &str) -> Vec<Compiler> {
    let mut all = gccs(what);
    all.push(clang());
    all
}

/// Runs `main` for every compiler, standard, level and mode.
fn each(tag: &str, main: &str, check: impl Fn(&Compiler, &str, &Ran)) {
    let program = Program { tag, dep: "", main };
    for compiler in compilers("the texts that a program emits") {
        for standard in STANDARDS {
            for level in LEVELS {
                for mode in LADDERS {
                    let ran = program.run_with(&compiler, standard, mode, &[level]);
                    check(&compiler, standard, &ran);
                }
            }
        }
    }
}

/// Nothing is published, and the comparison says why.
fn refused(ran: &Ran, parts: &[&str]) {
    assert_eq!(ran.patch, "", "{}", ran.at);
    let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}: {}", ran.at, ran.said) };
    let why = get_str(reader, "reason").unwrap();
    assert!(parts.iter().any(|part| why.contains(part)), "{}: {why}", ran.at);
}

/// The right twin of `main` is published and keeps its value, but for g++ where
/// a text of the source changes: its code does not show which one that is.
fn twin(tag: &str, main: &str, value: i32, text_changes: bool) {
    let main = main.replace(SECOND, "");
    each(&format!("{tag}-twin"), &main, |compiler, standard, ran| {
        if text_changes && compiler.name != "clang" {
            refused(ran, &["does not show which text of the source it is"]);
        } else {
            ran.published(compiler, standard, [value, value]);
        }
    });
}

/// 7 before and 50 after. One text is the one that verify accepted, and the
/// other is another literal of the source.
#[test]
fn wp713_a_text_that_no_record_explains_is_refused() {
    let main = format!(
        "{SAID}{SPACE}{SECOND}inline const char *which(legacy::v1::S *) {{ return \"seven\"; }}
inline const char *which(void *) {{ return \"fifty\"; }}
int main() {{
  struct legacy::S *p = nullptr;
  int n = SAID(legacy::one());
  last = which(p);
  return last[0] == 's' ? 7 : 50 * n;
}}
"
    );
    each("text", &main, |_, _, ran| refused(ran, &["which", "a string constant changed"]));
    twin("text", &main, 7, true);
}

/// 7 before and 50 after. Both are literals of the source, and the second reads
/// like the first with the name moved.
#[test]
fn wp713_a_text_that_only_looks_renamed_is_refused() {
    let main = format!(
        "const char *volatile last;
{SPACE}{SECOND}inline const char *which(legacy::v1::S *) {{ return \"legacy::one() was asked\"; }}
inline const char *which(void *) {{ return \"acme::one() was asked\"; }}
int main() {{
  struct legacy::S *p = nullptr;
  last = which(p);
  return last[0] == 'l' ? 7 : 50 * legacy::one();
}}
"
    );
    each("literal", &main, |_, _, ran| refused(ran, &["which", "a string constant changed"]));
    twin("literal", &main, 7, false);
}

/// 13 before and 11 after: by chance the lengths of `legacy::one()` and of
/// `acme::one()`, which is a text that changes beside it.
#[test]
fn wp713_a_number_that_is_the_length_of_a_text_is_refused() {
    let main = format!(
        "{SAID}{SPACE}{SECOND}inline int which(legacy::v1::S *) {{ return 13; }}
inline int which(void *) {{ return 11; }}
int main() {{ struct legacy::S *p = nullptr; SAID(legacy::one()); return which(p); }}
"
    );
    let changed = ["which", "$13", "`13", " 13"];
    each("length", &main, |_, _, ran| refused(ran, &changed));
    twin("length", &main, 13, true);
}

/// 7 before and 50 after, for the program reads the name of a type. It follows
/// the rename, so the image is published, and the name is listed.
#[test]
fn wp713_the_name_of_a_type_that_a_program_reads_is_listed() {
    let program = |read: &str| {
        format!(
            "#include <typeinfo>
namespace legacy {{ struct S {{ int v; }}; }}
int main() {{ return {read} ? 7 : 50; }}
"
        )
    };
    let listed = |ran: &Ran| -> Vec<[String; 2]> {
        let [reader] = rows(&ran.summary, "emitted") else { panic!("{}", ran.said) };
        let pair = |v: &Value| ["before", "after"].map(|k| get_str(v, k).unwrap().to_owned());
        rows(reader, "type_names").iter().map(pair).collect()
    };
    let name = program("typeid(legacy::S).name()[1] == '6'");
    each("type-name", &name, |compiler, standard, ran| {
        ran.published(compiler, standard, [7, 50]);
        assert_eq!(listed(ran), [["N6legacy1SE", "N4acme1SE"].map(str::to_owned)], "{}", ran.at);
    });
    let size = program("sizeof(legacy::S) == sizeof(int) && typeid(int).name()[0] == 'i'");
    each("no-type-name", &size, |compiler, standard, ran| {
        ran.published(compiler, standard, [7, 7]);
        assert!(listed(ran).is_empty(), "{}: {}", ran.at, ran.said);
    });
}

/// A text that changes in `main` and in a function of a namespace that does not
/// move: neither has another name, and each has its own record. A second
/// function without a record changes nothing.
#[test]
fn wp713_a_text_of_a_function_that_stays_is_found_by_its_name() {
    let main = format!(
        "{SAID}{SPACE}namespace other {{
__attribute__((noinline)) int f(int v) {{ return SAID(legacy::one()) + v; }}
__attribute__((noinline)) int g(int v) {{ return v; }}
}}
int main() {{ return other::f(4) + other::g(1) + SAID(legacy::one()); }}
"
    );
    each("stays", &main, |compiler, standard, ran| {
        if compiler.name == "clang" {
            ran.published(compiler, standard, [7, 7]);
        } else {
            refused(ran, &["does not show which text of the source it is"]);
        }
    });
}

/// No rule touches `other::g`, whose assembler name is the one that
/// `legacy::f` gets: the call would reach the other function.
#[test]
fn wp713_a_given_name_that_a_mover_gets_is_refused() {
    let main = "namespace legacy { __attribute__((noinline)) int f(int v) { return v; } }
namespace other { int g(int) __asm__(\"_ZN4acme1fEi\"); }
int main(int n, char **) { return n > 9 ? other::g(n) : legacy::f(7); }
";
    each("given", main, |_, _, ran| {
        assert_eq!(ran.patch, "", "{}", ran.at);
    });
    let twin = main.replace("_ZN4acme1fEi", "_ZN4acme1gEi");
    each("given-twin", &twin, |compiler, standard, ran| {
        assert_ne!(ran.patch, "", "{} {standard}: {}", compiler.name, ran.said);
    });
}
