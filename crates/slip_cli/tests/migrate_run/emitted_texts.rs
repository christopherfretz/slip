//! The texts, numbers and names of types in which what an image emits can
//! differ from its source (`spec/landed/migrate/WP-713.md` §4). In each wrong
//! program for Clang the image finds another operator. Those for g++ took another
//! overload, for `struct acme::S` named another type. Since Kiln WP-6279 no such
//! image is written ([`Ran::respelled`]).

use super::emitted_images::{Compiler, LADDERS, Program, Ran, STANDARDS, clang, gccs};
use super::equal_undecided::Case;
use super::wp463_ladders::rows;
use super::*;

const LEVELS: [&str; 2] = ["-O0", "-O2"];
/// Why an image with another text is refused, right or wrong.
const CHANGED: &str = "and a changed text is not accepted yet";

/// What made the image take the other overload. In each program `any` calls
/// that one too, so that the source has its symbol. No rule touches it, and a
/// symbol that only the image had would be without a name.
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
    refused_for(ran, parts);
}

/// The comparison refuses the first image for one of these reasons.
fn refused_for(ran: &Ran, parts: &[&str]) {
    let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}: {}", ran.at, ran.said) };
    let why = get_str(reader, "reason").unwrap();
    assert!(parts.iter().any(|part| why.contains(part)), "{}: {why}", ran.at);
    ran.not_any(reader);
}

/// `main`, which has [`SECOND`], and its twin without that are published and keep
/// their value. KNOWN LOSS: they are refused if a text changes, until a rule tells
/// which text of the source it is.
fn right(tag: &str, main: &str, value: i32, text_changes: bool) {
    let twin = main.replace(SECOND, "");
    assert_ne!(twin, main);
    each(tag, main, |compiler, standard, ran| {
        if text_changes {
            refused(ran, &[CHANGED]);
        } else {
            ran.respelled(compiler, standard, value);
        }
    });
    each(&format!("{tag}-twin"), &twin, |compiler, standard, ran| {
        if text_changes {
            refused(ran, &[CHANGED]);
        } else {
            ran.published(compiler, standard, [value, value]);
        }
    });
}

/// Refuses a wrong program that clang compiles. In the image the range-based
/// `for` of the generic lambda, which stays, finds the other `operator!=`:
/// `second` runs there and not `first`. Both are inlined, so the code shows
/// only what they do. No record shows it.
fn refused_with_clang(tag: &str, [first, second]: [&str; 2], main: &str, part: &str) {
    let dep = format!(
        "#pragma once
inline const char *volatile last = \"\";
inline volatile int number;
namespace other {{
struct It {{ const int *p; }};
struct Any {{ It i; Any(It x) : i(x) {{}} }};
inline bool operator!=(It a, Any b) {{ {second}; return a.p != b.i.p; }}
inline It &operator++(It &a) {{ ++a.p; return a; }}
inline int operator*(It a) {{ return *a.p; }}
struct R {{
  int d[3] = {{1, 2, 4}};
  It begin() const {{ return {{d}}; }}
  It end() const {{ return {{d + 3}}; }}
}};
}}
namespace legacy {{
inline bool operator!=(other::It a, other::It b) {{ {first}; return a.p != b.p; }}
}}
"
    );
    let main = format!(
        "#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) {{ last = t; return v; }}
namespace legacy {{
inline constexpr auto sum = [](const auto &q) {{ int s = 0; for (int v : q) s += v; return s; }};
inline int one() {{ return 1; }}
int run() {{ return sum(other::R()); }}
}}
bool any(other::It a) {{ return a != other::Any(a); }}
int main() {{ {main} }}
"
    );
    let program = Program { tag, dep: &dep, main: &main };
    for standard in STANDARDS {
        // It is wrong: a run without ladders has no comparison.
        let ran = program.run_with(&clang(), standard, "", &["-O2"]);
        ran.published(&clang(), standard, [7, 50]);
        for mode in LADDERS {
            let ran = program.run_with(&clang(), standard, mode, &["-O2"]);
            refused_for(&ran, &[part]);
            // What is published then is not the refused move: the function that
            // the reason names stays, and the rest moves.
            assert!(ran.patch.is_empty() || mode == "--judged-control", "{}", ran.at);
            if !ran.patch.is_empty() {
                ran.published(&clang(), standard, [7, 7]);
            }
        }
    }
}

/// The three wrong programs below for clang.
#[test]
fn wp713_a_text_or_a_number_of_another_function_is_refused_with_clang() {
    let text = "int n = SAID(legacy::one()); legacy::run(); return last[0] == 's' ? 7 : 50 * n;";
    refused_with_clang("text-for", [r#"last = "seven""#, r#"last = "fifty""#], text, CHANGED);
    let literal = "legacy::run(); return last[0] == 'l' ? 7 : 50;";
    let texts = [r#"last = "legacy::one() was asked""#, r#"last = "acme::one() was asked""#];
    refused_with_clang("literal-for", texts, literal, CHANGED);
    let length = "SAID(legacy::one()); legacy::run(); return number == 13 ? 7 : 50;";
    let part = "the operand 13 became 11";
    refused_with_clang("length-for", ["number = 13", "number = 11"], length, part);
}

/// One text is the one that verify accepted, and the other is another literal of
/// the source.
#[test]
fn wp713_a_text_that_no_record_explains_is_refused() {
    let main = format!(
        "{SAID}{SPACE}{SECOND}inline const char *which(legacy::v1::S *) {{ return \"seven\"; }}
inline const char *which(void *) {{ return \"fifty\"; }}
const char *any(void *p) {{ return which(p); }}
int main() {{
  struct legacy::S *p = nullptr;
  int n = SAID(legacy::one());
  last = which(p);
  return last[0] == 's' ? 7 : 50 * n;
}}
"
    );
    right("text", &main, 7, true);
}

/// Both are literals of the source, and the second reads like the first with the
/// name moved.
#[test]
fn wp713_a_text_that_only_looks_renamed_is_not_taken() {
    let main = format!(
        "const char *volatile last;
{SPACE}{SECOND}inline const char *which(legacy::v1::S *) {{ return \"legacy::one() was asked\"; }}
inline const char *which(void *) {{ return \"acme::one() was asked\"; }}
const char *any(void *p) {{ return which(p); }}
int main() {{
  struct legacy::S *p = nullptr;
  last = which(p);
  return last[0] == 'l' ? 7 : 50 * legacy::one();
}}
"
    );
    right("literal", &main, 7, false);
}

/// 13 and 11 are by chance the lengths of `legacy::one()` and of `acme::one()`,
/// which is a text that changes beside it. The image is refused for the text.
#[test]
fn wp713_a_number_that_is_the_length_of_a_text_is_refused() {
    let main = format!(
        "{SAID}{SPACE}{SECOND}inline int which(legacy::v1::S *) {{ return 13; }}
inline int which(void *) {{ return 11; }}
int any(void *p) {{ return which(p); }}
int main() {{ struct legacy::S *p = nullptr; SAID(legacy::one()); return which(p); }}
"
    );
    right("length", &main, 13, true);
}

/// The names of types of the one reader that the report lists, before and after.
fn listed(ran: &Ran) -> Vec<[String; 2]> {
    let [reader] = rows(&ran.summary, "emitted") else { panic!("{}", ran.said) };
    let pair = |v: &Value| ["before", "after"].map(|k| get_str(v, k).unwrap().to_owned());
    rows(reader, "type_names").iter().map(pair).collect()
}

/// 7 before and 50 after, for the program reads the name of a type. It follows
/// the rename, so the image is published, and the name is listed.
#[test]
fn wp713_the_name_of_a_type_that_a_program_reads_is_listed() {
    let program = |read: &str| {
        format!(
            "namespace std {{
struct type_info {{
  virtual ~type_info();
  const char *name() const {{ return text; }}
  const char *text;
}};
}}
namespace legacy {{ struct S {{ int v; }}; }}
int main() {{ volatile int one = 1; return {read} ? 7 : 50; }}
"
        )
    };
    let name = program("typeid(legacy::S).name()[one] == '6'");
    each("type-name", &name, |compiler, standard, ran| {
        ran.published(compiler, standard, [7, 50]);
        assert_eq!(listed(ran), [["N6legacy1SE", "N4acme1SE"].map(str::to_owned)], "{}", ran.at);
    });
    let size = program("sizeof(legacy::S) == sizeof(int) && typeid(int).name()[one - 1] == 'i'");
    each("no-type-name", &size, |compiler, standard, ran| {
        ran.published(compiler, standard, [7, 7]);
        assert!(listed(ran).is_empty(), "{}: {}", ran.at, ran.said);
    });
}

/// A text that changes in `main` and in a function of a namespace that does not
/// move. KNOWN LOSS: the image is right.
#[test]
fn wp713_known_loss_a_text_of_a_function_that_stays() {
    let main = format!(
        "{SAID}{SPACE}namespace other {{
__attribute__((noinline)) int f(int v) {{ return SAID(legacy::one()) + v; }}
__attribute__((noinline)) int g(int v) {{ return v; }}
}}
int main() {{ return other::f(4) + other::g(1) + SAID(legacy::one()); }}
"
    );
    each("stays", &main, |_, _, ran| refused(ran, &[CHANGED]));
}

/// KNOWN LOSS: two right images. The text of an assertion names what moved, and
/// so does the text that a compiler makes of the name of a function. The reason
/// has the text before and after.
#[test]
fn wp713_known_loss_a_text_that_names_what_moved() {
    let assertion = "const char *volatile last;
[[noreturn]] void fails(const char *);
#define CHECK(x) ((x) ? void() : fails(#x))
namespace legacy { inline int one() { return 1; } }
int main(int n, char **) { CHECK(legacy::one() == n); return 7; }
void fails(const char *text) { last = text; throw 1; }
";
    let name = "const char *volatile last;
namespace legacy { __attribute__((noinline)) int f() { last = __PRETTY_FUNCTION__; return 7; } }
int main() { return legacy::f(); }
";
    for (tag, main, before, after) in [
        ("assertion", assertion, "legacy::one() == n", "acme::one() == n"),
        ("function-name", name, "int legacy::f()", "int acme::f()"),
    ] {
        let reason = format!("a string constant changed, \"{before}\" -> \"{after}\", {CHANGED}");
        let program = Program { tag, dep: "", main };
        for compiler in compilers("a text that names what moved") {
            for standard in STANDARDS {
                program.run_with(&compiler, standard, "", &[]).published(
                    &compiler,
                    standard,
                    [7, 7],
                );
            }
        }
        each(tag, main, |_, _, ran| refused(ran, &[&reason]));
    }
}

/// 7 before and 50 after, in every mode without the comparison and in none with
/// it, with Clang.
fn wrong_text(tag: &str, dep: &str, main: &str) {
    let program = Program { tag, dep, main };
    for standard in ["c++17", "c++20", "c++23"] {
        let ran = program.run_with(&clang(), standard, "", &[]);
        ran.published(&clang(), standard, [7, 50]);
        for level in LEVELS {
            for mode in LADDERS {
                refused(&program.run_with(&clang(), standard, mode, &[level]), &[CHANGED]);
            }
        }
    }
}

/// The image finds another `operator!=` in the range-based `for` of a generic
/// lambda that stays, while the program is compiled: `run()` is 7 before and
/// another number after.
const RANGE: &str = "#pragma once
namespace other {
struct It { const int *p; };
struct Any { It i; constexpr Any(It x) : i(x) {} };
inline constexpr bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }
inline constexpr It &operator++(It &a) { ++a.p; return a; }
inline constexpr int operator*(It a) { return *a.p; }
struct R {
  int d[3] = {1, 2, 4};
  constexpr It begin() const { return {d}; }
  constexpr It end() const { return {d + 3}; }
};
}
namespace legacy { inline constexpr bool operator!=(other::It a, other::It b) { return a.p != b.p; } }
";
const SUMMED: &str = "namespace legacy {
inline constexpr auto sum = [](const auto &q) { int s = 0; for (int v : q) s += v; return s; };
inline constexpr int one() { return 1; }
constexpr int run() { constexpr other::R r; return sum(r); }
}
bool any(other::It a) { return a != other::Any(a); }
";

/// The text that a macro makes changes in a branch that is never taken. The
/// one that changes in the output is another literal of the same function,
/// which no rename changes.
#[test]
fn wp713_a_text_that_is_never_emitted_does_not_explain_another() {
    let main = format!(
        "{SAID}{SUMMED}int main() {{
  if (false) SAID(legacy::one());
  const char *w;
  if constexpr (legacy::run() == 7) w = \"legacy::one()\"; else w = \"acme::one()\";
  last = w;
  return last[0] == 'l' ? 7 : 50;
}}
"
    );
    wrong_text("dead", RANGE, &main);
}

/// The text of a macro and a literal that no rename changes are two arguments
/// of one call. They read alike, and the code takes their address once.
#[test]
fn wp713_a_text_does_not_explain_another_with_the_same_address() {
    let main = format!(
        "{SAID}{SUMMED}#define TWO(x, y) two(#x, y) * x
__attribute__((noinline)) static int two(const char *a, const char *b) {{
  last = b;
  return a[0] == b[0];
}}
int main() {{
  constexpr const char *w = legacy::run() == 7 ? \"legacy::one()\" : \"acme::one()\";
  TWO(legacy::one(), w);
  return last[0] == 'l' ? 7 : 50;
}}
"
    );
    wrong_text("shared", RANGE, &main);
}

/// Two objects of the program whose names hold one that g++ gives to the text
/// that it makes of the name of a function. The image that took the other one is not
/// written.
#[test]
fn wp713_a_text_with_such_a_name_of_its_object_is_published() {
    let main = format!(
        "const char *volatile last;
{SPACE}{SECOND}static const char a__PRETTY_FUNCTION__[] = \"legacy::one() asked\";
static const char b__PRETTY_FUNCTION__[] = \"acme::one() asked\";
inline const char *which(legacy::v1::S *) {{ return a__PRETTY_FUNCTION__; }}
inline const char *which(void *) {{ return b__PRETTY_FUNCTION__; }}
const char *any(void *p) {{ return which(p); }}
int main() {{
  struct legacy::S *p = nullptr;
  last = which(p);
  return last[0] == 'l' ? 7 : 50 * legacy::one();
}}
"
    );
    let program = Program { tag: "object-name", dep: "", main: &main };
    for compiler in gccs("a text with a name like that of the compiler") {
        for standard in STANDARDS {
            program.run_with(&compiler, standard, "", &[]).not_respelled();
            for level in LEVELS {
                for mode in LADDERS {
                    let ran = program.run_with(&compiler, standard, mode, &[level]);
                    ran.respelled(&compiler, standard, 7);
                }
            }
        }
    }
}

/// §3: the characters with which the comparison marks a text, in an ordinary
/// literal. A compiler writes them as escapes, and the right image is published.
#[test]
fn wp713_a_text_with_the_marks_of_the_comparison_is_published() {
    let main = r#"const char *volatile last;
namespace legacy { __attribute__((noinline)) int f() { last = "\1\2\3"; return 7; } }
int main() { int n = legacy::f(); return last[0] == 1 && last[1] == 2 && last[2] == 3 ? n : 50; }
"#;
    each("marks", main, |compiler, standard, ran| ran.published(compiler, standard, [7, 7]));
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

/// What a `std::function` does with the type of its target, without the library:
/// `Fn` takes any object that can be called.
const FREE: &str = "namespace std { struct type_info { virtual ~type_info();
  const char *name() const { return text; } const char *text; }; }
const void *volatile seen;
template <class F> struct Handler {
  static const std::type_info *type() { return &typeid(F); }
  static int call(void *f, int v) { return (*static_cast<F *>(f))(v); } };
struct Fn { void *f; int (*call)(void *, int); const std::type_info *(*type)();
  template <class F> Fn(F &f) : f(&f), call(&Handler<F>::call), type(&Handler<F>::type) {} };
";
const CLOSURE: &str = "auto l = [](int v) { return v + 1; };";
const CALLED: &str = "Fn f(l); seen = f.type(); return f.call(f.f, x);";

/// Each listed name is that of the source with the root moved. Returns how many.
fn follow(ran: &Ran) -> usize {
    let names = listed(ran);
    for [before, after] in &names {
        assert!(before.contains("6legacy"), "{}: {before}", ran.at);
        assert_eq!(*after, before.replace("6legacy", "4acme"), "{}", ran.at);
    }
    names.len()
}

/// g++ on `AArch64` can pad between two objects with the names of types at `-O2`,
/// and an object with such a line is not one name. KNOWN LOSS there: the image is
/// right.
fn padded(compiler: &Compiler, level: &str, ran: &Ran) -> bool {
    let can = cfg!(target_arch = "aarch64") && compiler.name != "clang" && level == "-O2";
    can && ran.patch.is_empty()
}

/// `program` is published by every compiler at both levels and keeps `value`.
/// `pairs` names are listed.
fn kept(tag: &str, program: &str, value: i32, pairs: usize) {
    let program = Program { tag, dep: "", main: program };
    for compiler in compilers("the name of a local type") {
        for level in LEVELS {
            let ran = program.run_with(&compiler, "c++20", "--judged-control", &[level]);
            if padded(&compiler, level, &ran) {
                continue;
            }
            ran.published(&compiler, "c++20", [value, value]);
            assert_eq!(follow(&ran), pairs, "{}: {}", ran.at, ran.said);
        }
    }
}

/// `run`, which stores `target` in a `std::function`, is published in a closed world
/// with every compiler at both levels. The whole library is read each time, so
/// this is one standard and one mode; [`FREE`] stands in for the rest.
fn stored(tag: &str, of_namespace: &str, target: &str, check: impl Fn(&Compiler, &Ran)) {
    let main = format!(
        "#include <functional>
namespace legacy {{
{of_namespace}
int run(int x) {{ std::function<int(int)> f = {target}; return f(x); }}
}}
int main() {{ return legacy::run(1); }}
"
    );
    let case = Case::new(tag, &[("m.cpp", &main)]);
    let options = ["--judged-control", "--closed-world"];
    for compiler in compilers("a function that stores what it calls") {
        for level in LEVELS {
            let level = format!("\"-c\",\"{level}\"");
            let (code, said, ran) = case.run_beside(&compiler, "c++20", &options, &level, &[]);
            assert_eq!(code, 0, "{}: {said}", ran.at);
            ran.published(&compiler, "c++20", [2, 2]);
            check(&compiler, &ran);
        }
    }
}

/// Before WP-915 this was refused, with g++ at both levels and with clang at `-O0`.
#[test]
fn wp915_a_function_that_stores_a_lambda_is_published() {
    stored("stored-lambda", "", "[](int v) { return v + 1; }", |compiler, ran| {
        if compiler.name == "clang" {
            follow(ran);
        } else {
            let names = ["*ZN6legacy3runEiEUliE_", "*ZN4acme3runEiEUliE_"].map(str::to_owned);
            assert_eq!(listed(ran), [names], "{}", ran.at);
        }
    });
}

/// The same with a class of the namespace, which has a row.
#[test]
fn wp915_a_function_that_stores_an_object_of_a_class_is_published() {
    let class = "struct F { int operator()(int v) const { return v + 1; } };";
    stored("stored-class", class, "F()", |_, ran| {
        follow(ran);
    });
}

/// What such a function does with the type, for every standard, level and mode.
#[test]
fn wp915_a_function_that_takes_the_type_of_a_lambda_is_published() {
    let main = format!(
        "{FREE}namespace legacy {{ int run(int x) {{ {CLOSURE} {CALLED} }} }}
int main() {{ return legacy::run(6); }}
"
    );
    each("closure", &main, |compiler, standard, ran| {
        ran.published(compiler, standard, [7, 7]);
        assert_eq!(follow(ran), 1, "{}: {}", ran.at, ran.said);
    });
}

/// 7 before and 50 after, for the program reads the name of its closure, which is
/// listed like that of any type.
#[test]
fn wp915_the_name_of_a_closure_that_a_program_reads_is_listed() {
    let main = format!(
        "{FREE}namespace legacy {{ int run(int x) {{ {CLOSURE} Fn f(l); seen = f.type();
  const char *n = f.type()->name(); volatile int skip = n[0] == '*';
  return n[skip + 2] == '6' ? 7 : 50; }} }}
int main() {{ return legacy::run(6); }}
"
    );
    each("closure-name", &main, |compiler, standard, ran| {
        ran.published(compiler, standard, [7, 50]);
        assert_eq!(follow(ran), 1, "{}: {}", ran.at, ran.said);
    });
}

/// Two closures of one function have a pair each. What a function that stays has
/// of the same form is not listed.
#[test]
fn wp915_each_closure_has_its_own_name() {
    let two = format!(
        "{FREE}namespace legacy {{ int run(int x) {{
  auto a = [](int v) {{ return v + 1; }}; auto b = [](int v) {{ return v + 2; }};
  Fn f(a), g(b); seen = f.type(); seen = g.type();
  return f.call(f.f, x) * 10 + g.call(g.f, x); }} }}
int main() {{ return legacy::run(2); }}
"
    );
    kept("two-closures", &two, 34, 2);
    let stays = format!(
        "{FREE}namespace other {{ int keep(int x) {{ {CLOSURE} {CALLED} }} }}
namespace legacy {{ int run(int x) {{ {CLOSURE} {CALLED} }} }}
int main() {{ return legacy::run(6) * 10 + other::keep(1); }}
"
    );
    kept("closure-that-stays", &stays, 72, 1);
}

/// The other types that only their file sees, and the names that other files see
/// too, which have rows or an order of their own and moved before WP-915.
#[test]
fn wp915_other_types_without_a_name_of_the_program_are_published() {
    let program = |functions: &str, value: &str| {
        format!("{FREE}namespace legacy {{ {functions} }}\nint main() {{ return {value}; }}\n")
    };
    let class = "struct L { int operator()(int v) const { return v + 1; } } l;";
    let run = "legacy::run(6)";
    for (tag, functions, call, value, pairs) in [
        ("local-class", format!("int run(int x) {{ {class} {CALLED} }}"), run, 7, 1),
        (
            "closure-of-a-variable",
            format!(
                "static const auto h = [](int v) {{ return v + 1; }};
int run(int x) {{ auto l = h; {CALLED} }}"
            ),
            run,
            7,
            1,
        ),
        ("inline-function", format!("inline int run(int x) {{ {CLOSURE} {CALLED} }}"), run, 7, 1),
        (
            "template",
            format!("template <class T> int run(T x) {{ {CLOSURE} {CALLED} }}"),
            "legacy::run(6) + legacy::run(6L)",
            14,
            2,
        ),
    ] {
        kept(tag, &program(&functions, call), value, pairs);
    }
}

/// An `asm` statement elsewhere in the unit takes nothing from the rule.
#[test]
fn wp915_an_unrelated_asm_statement_changes_nothing() {
    let main = format!(
        "{FREE}int before() {{ asm(\"nop\"); return 1; }}
namespace legacy {{ int run(int x) {{ {CLOSURE} asm(\"nop\"); {CALLED} }} }}
int after() {{ asm volatile(\"\" : : : \"memory\"); return 1; }}
int main() {{ return legacy::run(6); }}
"
    );
    kept("closure-beside-asm", &main, 7, 1);
}
