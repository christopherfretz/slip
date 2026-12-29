//! The text of `__PRETTY_FUNCTION__` in what an image emits
//! (`spec/landed/migrate/WP-933.md`). It follows the rename in a right image, which
//! a second compile without it shows, and it is listed.

use super::emitted_images::{Compiler, Program, Ran, clang, gccs};
use super::emitted_rows::read_wrongly;
use super::emitted_texts::{RANGE, SUMMED};
use super::equal_undecided::{Case, moved};
use super::wp463_ladders::rows;
use super::wp584_compilers::published;
use super::*;

const LEVELS: [&str; 2] = ["-O0", "-O2"];
/// A read-only header with an assertion that prints the function it is in.
const LIB: &str = "#pragma once
void fail(const char *expr, const char *function);
namespace lib {
template <class T> struct ptr { T *p;
  T *operator->() const { if (!p) fail(\"p != 0\", __PRETTY_FUNCTION__); return p; } };
template <class Type> struct box { Type v;
  box(Type a) : v(a) { if (!a.v) fail(\"a.v\", __PRETTY_FUNCTION__); } };
struct any { template <class T> int get(T a) { if (!a.v) fail(\"a.v\", __PRETTY_FUNCTION__); return a.v; } };
}
";

fn compilers() -> Vec<Compiler> {
    let mut all = gccs("the text of the name of a function");
    all.push(clang());
    all
}

/// Runs the engine in a closed world on `body`, which stands behind the header, for
/// every compiler at both levels.
fn each(tag: &str, body: &str, check: impl Fn(&Compiler, &str, &Ran)) {
    let main = format!(
        "#include \"dep/lib.h\"\n{body}\nvoid fail(const char *, const char *) {{ throw 1; }}\n"
    );
    let case = Case::new(tag, &[("dep/lib.h", LIB), ("m.cpp", &main)]);
    let options = ["--judged-control", "--closed-world"];
    for compiler in compilers() {
        for level in LEVELS {
            let words = format!("\"-c\",\"{level}\"");
            let (code, said, ran) = case.run_beside(&compiler, "c++20", &options, &words, &[]);
            assert_eq!(code, 0, "{}: {said}", ran.at);
            check(&compiler, level, &ran);
        }
    }
}

/// Nothing is published, and the reason is the one that `why` begins.
fn refused(ran: &Ran, why: &str) {
    assert_eq!(ran.patch, "", "{}", ran.at);
    let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}: {}", ran.at, ran.said) };
    let reason = get_str(reader, "reason").unwrap();
    assert!(reason.contains(why), "{}: {reason}", ran.at);
}

/// The texts of names of functions that the report lists for the one reader: before,
/// after, and the symbol of the function.
fn listed(ran: &Ran) -> Vec<[String; 3]> {
    let [reader] = rows(&ran.summary, "emitted") else { panic!("{}: {}", ran.at, ran.said) };
    let text = |v: &Value| {
        ["before", "after", "used_by"].map(|k| get_str(v, k).unwrap_or_default().to_owned())
    };
    rows(reader, "function_names").iter().map(text).collect()
}

/// WP-933 §1: each image is right. The text names what moved, be it the function or an
/// argument of a template that stays. It is listed with the function that uses it.
#[test]
fn wp933_the_name_text_of_a_function_is_published_and_listed() {
    let rec = "namespace legacy { namespace proj { struct Rec { int v; };";
    let programs = [
        (
            "member",
            "int get(lib::ptr<Rec> r) { return r->v; } } }
int main() { legacy::proj::Rec r{7}; return legacy::proj::get({&r}); }",
            [
                "T* lib::ptr<T>::operator->() const [with T = legacy::proj::Rec]",
                "T* lib::ptr<T>::operator->() const [with T = acme::proj::Rec]",
            ],
            [
                "T *lib::ptr<legacy::proj::Rec>::operator->() const [T = legacy::proj::Rec]",
                "T *lib::ptr<acme::proj::Rec>::operator->() const [T = acme::proj::Rec]",
            ],
        ),
        (
            "constructor",
            "int get(Rec r) { return lib::box<Rec>(r).v.v; } } }
int main() { return legacy::proj::get({7}); }",
            [
                "lib::box<Type>::box(Type) [with Type = legacy::proj::Rec]",
                "lib::box<Type>::box(Type) [with Type = acme::proj::Rec]",
            ],
            [
                "lib::box<legacy::proj::Rec>::box(Type) [Type = legacy::proj::Rec]",
                "lib::box<acme::proj::Rec>::box(Type) [Type = acme::proj::Rec]",
            ],
        ),
        (
            "template",
            "int get(Rec r) { return lib::any().get(r); } } }
int main() { return legacy::proj::get({7}); }",
            [
                "int lib::any::get(T) [with T = legacy::proj::Rec]",
                "int lib::any::get(T) [with T = acme::proj::Rec]",
            ],
            [
                "int lib::any::get(T) [T = legacy::proj::Rec]",
                "int lib::any::get(T) [T = acme::proj::Rec]",
            ],
        ),
        (
            "plain",
            "int get(int v) { if (!v) fail(\"v\", __PRETTY_FUNCTION__); return v; } } }
int main() { return legacy::proj::get(7); }",
            ["int legacy::proj::get(int)", "int acme::proj::get(int)"],
            ["int legacy::proj::get(int)", "int acme::proj::get(int)"],
        ),
    ];
    for (tag, rest, gcc, clang) in programs {
        each(&format!("wp933-{tag}"), &format!("{rec} {rest}"), |compiler, level, ran| {
            moved(ran, compiler, "c++20", [7, 7]);
            let texts = if compiler.name == "clang" { clang } else { gcc };
            let listed = listed(ran);
            // Where the value is known, an optimised build keeps neither check nor text.
            if level == "-O2" && listed.is_empty() {
                return;
            }
            let [[before, after, user]] = &listed[..] else { panic!("{}: {listed:?}", ran.at) };
            assert_eq!([before, after], texts, "{}", ran.at);
            assert!(user.starts_with("_Z") || user == "main", "{}: {user}", ran.at);
        });
    }
}

/// WP-933 §1: `__func__` has no namespace, and the text of a function that nothing
/// moved touches stays. Both are published, and nothing is listed.
#[test]
fn wp933_a_name_text_that_stays_is_published() {
    let main = "struct Out { int v; };
namespace legacy { int f(int v) { if (!v) fail(__func__, __FUNCTION__); return v; } }
int main() { Out o{1}; return legacy::f(6) + lib::ptr<Out>{&o}->v; }";
    each("wp933-stays", main, |compiler, _, ran| {
        moved(ran, compiler, "c++20", [7, 7]);
        let [reader] = rows(&ran.summary, "emitted") else { panic!("{}: {}", ran.at, ran.said) };
        assert!(rows(reader, "type_names").is_empty(), "{}: {reader:?}", ran.at);
        assert!(listed(ran).is_empty(), "{}: {reader:?}", ran.at);
    });
}

/// WP-933 §3: a program that chooses its code by the length of the text is another one
/// with the new name, and no question of the text.
#[test]
fn wp933_a_choice_by_the_length_of_the_name_text_is_refused() {
    let main = "namespace legacy { int f(int v) {
  if constexpr (sizeof(__PRETTY_FUNCTION__) == 19) return v; else return v + 43; } }
int main() { return legacy::f(7); }";
    each("wp933-length", main, |_, _, ran| assert_eq!(ran.patch, "", "{}", ran.at));
}

/// In the source `run` keeps its own name and a text of the program with the same
/// bytes. In the image, which the compiler reads with `-DWRONG`, it finds the other
/// `which`, whose text is what the new name is: 7 before and 50 after.
const SHARED: &str = "#ifdef WRONG
typedef void P;
#else
typedef int P;
#endif
const char *volatile name;
const char *volatile last;
static const char *which(int *) { return \"int legacy::run()\"; }
static const char *which(void *) { return \"int acme::run()\"; }
const char *any(int *p) { return which(p); }
const char *any(void *p) { return which(p); }
namespace legacy { __attribute__((noinline)) int run() { P *p = nullptr;
  name = __PRETTY_FUNCTION__; last = which(p); return last[4] == 'l' ? 7 : 50; } }
int main() { return legacy::run(); }
";

/// WP-933 §1: the text of the program changed for another reason, and the second compile
/// shows it.
#[test]
fn wp933_a_text_of_the_program_like_the_name_text_is_refused() {
    for compiler in compilers() {
        for level in LEVELS {
            let why = read_wrongly("shared-name-text", SHARED, &compiler, level);
            let why = why.expect_err(&format!("{} {level}", compiler.name));
            let text = "a string constant changed, \"int legacy::run()\" -> \"int acme::run()\"";
            let call = level == "-O0" && why.contains("which");
            assert!(why.contains(text) || call, "{} {level}: {why}", compiler.name);
        }
    }
}

/// WP-933 §1, why no rule asks the symbol: g++ gives the text no symbol, and
/// clang gives one to a text of the program too. If this fails, a compiler has
/// changed.
#[test]
fn wp933_no_compiler_sets_the_name_text_apart() {
    let root = test_root("wp933-forms");
    let file = root.join("shared.cpp");
    fs::write(&file, SHARED).unwrap();
    for compiler in compilers() {
        for level in LEVELS {
            let out = root.join(format!("{}{level}.s", compiler.name));
            let mut build = (compiler.build)();
            build.args(["-std=c++20", "-S", "-w", level]).arg(&file).arg("-o").arg(&out);
            let done = build.output().unwrap();
            let at = format!("{} {level}", compiler.name);
            assert!(done.status.success(), "{at}: {}", String::from_utf8_lossy(&done.stderr));
            let text = fs::read_to_string(&out).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            let of: Vec<usize> =
                (0..lines.len()).filter(|i| lines[*i].ends_with("\"int legacy::run()\"")).collect();
            let [one] = of[..] else { panic!("{at}: {of:?}") };
            let label = lines[..one].iter().rev().find_map(|l| l.strip_suffix(':')).unwrap();
            if compiler.name == "clang" {
                assert_eq!(label, ".L__PRETTY_FUNCTION__._ZN6legacy3runEv", "{at}");
            } else {
                assert!(label.starts_with(".LC"), "{at}: {label}");
                assert!(!text.contains("PRETTY_FUNCTION"), "{at}");
            }
        }
    }
}

/// The one reader is refused by `guard`, a count of the summary.
fn refused_by(ran: &Ran, guard: &str) {
    let counts = ran.summary.get("emitted_time").and_then(|t| t.get("without_function_names"));
    let count = |k| counts.and_then(|c| c.get(k)).and_then(Value::as_u64);
    assert_eq!((count("asked"), count(guard)), (Some(1), Some(1)), "{}: {counts:?}", ran.at);
}

/// WP-933 §2: programs that would return 7 before and 50 after. The image finds another
/// `operator!=`, which no record shows, and with it another literal of the program, and
/// each has a way that the second compile does not show the literal.
#[test]
fn wp933_a_literal_that_the_second_compile_would_hide_is_refused() {
    let own =
        "if constexpr (legacy::run() == 7) return \"legacy::one()\"; else return \"acme::one()\";";
    let text = format!("inline const char *text() {{ {own} }}\n");
    let known =
        format!("{text}inline bool known(const char *p) {{ return __builtin_constant_p(*p); }}\n");
    let pick = format!(
        "constexpr const char *pick(const char *) {{
  if (__builtin_is_constant_evaluated()) {{ {own} }}
  return \"x\";
}}\n"
    );
    let print = "extern \"C\" int printf(const char *, ...);
inline bool known(const char *p) { return __builtin_constant_p(*p); }
inline int print() {
  if constexpr (legacy::run() == 7) return printf(\"legacy::one()\\n\");
  else return printf(\"acme::one()\\n\");
}\n";
    for (tag, helpers, say, guard, levels) in [
        (
            "sizeof",
            &*text,
            "const char *w; if constexpr (sizeof(__PRETTY_FUNCTION__) < 10) w = \"x\"; else w = text();",
            "refused_use",
            &LEVELS[..],
        ),
        (
            "strlen",
            &text,
            "const char *w; if (__builtin_strlen(__PRETTY_FUNCTION__) < 10) w = \"x\"; else w = text();",
            "refused_written",
            &LEVELS,
        ),
        (
            "known",
            &known,
            "const char *w = known(__PRETTY_FUNCTION__) ? text() : \"x\";",
            "refused_written",
            &["-O2"],
        ),
        (
            "pick",
            &pick,
            "static const char *w = pick(__PRETTY_FUNCTION__);",
            "refused_use",
            &LEVELS,
        ),
        // The compiler makes `puts` of it, and the end of the line is gone.
        (
            "printf",
            print,
            "const char *w = \"l\"; if (known(__PRETTY_FUNCTION__)) print();",
            "refused_written",
            &["-O2"],
        ),
    ] {
        let main = format!(
            "const char *volatile last;\n{SUMMED}{helpers}int main() {{
  {say}\n  last = w;\n  return last[0] == 'l' ? 7 : 50;\n}}\n"
        );
        let program = Program { tag: &format!("wp933-hidden-{tag}"), dep: RANGE, main: &main };
        for level in levels {
            let ran = program.run_with(&clang(), "c++20", "--judged-control", &[level]);
            refused(&ran, "a string constant changed");
            refused_by(&ran, guard);
        }
    }
}

/// WP-933 §2: what a program does with a text that it also writes is its behaviour.
#[test]
fn wp933_a_name_text_that_the_program_writes_too_is_refused() {
    let body = "extern \"C\" int strcmp(const char *, const char *);
namespace legacy { __attribute__((noinline)) int f() {
  const char *volatile name = __PRETTY_FUNCTION__;
  return strcmp(name, \"int legacy::f()\") ? 50 : 7; } }
int main() { return legacy::f(); }";
    each("wp933-compared", body, |_, level, ran| {
        assert_eq!(ran.patch, "", "{}", ran.at);
        // g++ can order the code by the text, and then more than texts differ.
        if level == "-O0" {
            refused(ran, "a string constant changed");
            refused_by(ran, "refused_written");
        }
    });
}

/// KNOWN EFFECT, 7 before and 6 after (WP-933 §3): a program that computes with the text
/// when it runs. It gets the new name, and the report lists it. Where the compiler has
/// computed the number already, that is a difference and refused.
#[test]
fn wp933_a_count_of_the_letters_of_the_name_text_follows_the_name_and_is_listed() {
    let main = "namespace legacy { __attribute__((noinline)) int spelled() {
  int n = 4;
  for (const char *volatile p = __PRETTY_FUNCTION__; *p; ++p) n += *p == 'l';
  return n; } }
int main() { return legacy::spelled(); }";
    let program = Program { tag: "wp933-count", dep: "", main };
    for compiler in compilers() {
        for level in LEVELS {
            let ran = program.run_with(&compiler, "c++20", "--judged-control", &[level]);
            ran.published(&compiler, "c++20", [7, 6]);
            assert_eq!(listed(&ran).len(), 1, "{}", ran.at);
        }
    }
}

/// KNOWN EFFECT (WP-933 §3): a program that keeps things by the text gets the new names,
/// and the report lists them.
#[test]
fn wp933_a_table_with_the_name_text_as_its_key_is_published_and_listed() {
    let body = "struct Row { const char *key; int value; };
Row rows[4]; int used;
__attribute__((noinline)) int add(const char *key, int value) {
  rows[used] = {key, value}; return used++; }
namespace legacy { __attribute__((noinline)) void f() { static int at = add(__PRETTY_FUNCTION__, 7);
  (void)at; } }
int main() { legacy::f(); return rows[0].value; }";
    each("wp933-key", body, |compiler, _, ran| {
        moved(ran, compiler, "c++20", [7, 7]);
        assert_eq!(listed(ran).len(), 1, "{}", ran.at);
    });
}

/// Programs that `each` refuses, with a part of the reason.
fn each_refused(tag: &str, body: &str, why: &str) {
    each(tag, body, |_, _, ran| refused(ran, why));
}

/// WP-933 §1: another text of the program changes beside the one of the name. The
/// second compile still has it.
#[test]
fn wp933_another_changed_text_beside_the_name_text_is_refused() {
    let body = "const char *volatile last; const char *volatile name;
#define SAID(x) (last = #x, x)
namespace legacy { __attribute__((noinline)) int one() { name = __PRETTY_FUNCTION__; return 7; } }
int main() { return SAID(legacy::one()); }";
    each_refused("wp933-beside", body, "a string constant changed");
}

/// WP-933 §2: a unit that defines, undefines or tests the macro is refused as before.
/// The definition is in a skipped group in one of them.
#[test]
fn wp933_a_unit_that_uses_such_a_macro_is_refused() {
    let body = "const char *volatile last;
namespace legacy { __attribute__((noinline)) int f() { last = __PRETTY_FUNCTION__; return 7; } }
int main() { return legacy::f(); }";
    each("wp933-no-macro", body, |compiler, _, ran| {
        moved(ran, compiler, "c++20", [7, 7]);
        assert_eq!(listed(ran).len(), 1, "{}", ran.at);
    });
    for (tag, lines) in [
        ("ifdef", "#ifdef __PRETTY_FUNCTION__\n#endif\n"),
        ("defined", "#if 1 && !defined(__PRETTY_FUNCTION__)\n#endif\n"),
        ("value", "#if __PRETTY_FUNCTION__\n#endif\n"),
        ("undef", "#undef __PRETTY_FUNCTION__\n"),
        ("define", "#define __PRETTY_FUNCTION__ \"f\"\n#undef __PRETTY_FUNCTION__\n"),
        ("skipped", "#ifdef NEVER\n#define __PRETTY_FUNCTION__ \"f\"\n#endif\n"),
    ] {
        let body = format!("{lines}{body}");
        each(&format!("wp933-macro-{tag}"), &body, |_, _, ran| {
            refused(ran, "a string constant changed");
            refused_by(ran, "refused_macro");
        });
    }
}

/// WP-933 §1: a chain of macros as that of `BOOST_CURRENT_FUNCTION`, and a lambda.
#[test]
fn wp933_a_chain_of_macros_and_a_lambda_are_published_and_listed() {
    for (tag, body) in [
        (
            "chain",
            "const char *volatile last;
#if defined(__GNUC__) || defined(__clang__)
#define CURRENT __PRETTY_FUNCTION__
#else
#define CURRENT __func__
#endif
#define HERE CURRENT
namespace legacy { __attribute__((noinline)) int f() { last = HERE; return 7; } }
int main() { return legacy::f(); }",
        ),
        (
            "lambda",
            "const char *volatile last;
__attribute__((noinline)) void say(const char *p) { last = p; }
namespace legacy { __attribute__((noinline)) int f() {
  auto l = [] { say(__PRETTY_FUNCTION__); return 7; }; return l(); } }
int main() { return legacy::f(); }",
        ),
    ] {
        each(&format!("wp933-{tag}"), body, |compiler, _, ran| {
            moved(ran, compiler, "c++20", [7, 7]);
            let listed = listed(ran);
            let [[before, after, _]] = &listed[..] else { panic!("{}: {listed:?}", ran.at) };
            assert!(before.contains("legacy::f()"), "{}: {before}", ran.at);
            assert_eq!(&before.replace("legacy", "acme"), after, "{}", ran.at);
        });
    }
}

/// WP-933 §4, KNOWN LOSS: each image is right, and the text is not a pointer alone or a
/// compiler could evaluate it: the type name of a `constexpr` helper, and an assignment
/// in a lambda, which is `constexpr` without a word of the program.
#[test]
fn wp933_known_loss_a_text_that_a_compiler_can_evaluate_is_refused() {
    let last = "const char *volatile last;";
    let helper = format!(
        "{last}
template <class T> constexpr const char *type_name() {{ return __PRETTY_FUNCTION__; }}
namespace legacy {{ struct S {{}}; }}
int main() {{ last = type_name<legacy::S>(); return 7; }}"
    );
    let lambda = format!(
        "{last}
namespace legacy {{ __attribute__((noinline)) int f() {{
  auto l = [] {{ last = __PRETTY_FUNCTION__; return 7; }}; return l(); }} }}
int main() {{ return legacy::f(); }}"
    );
    for (tag, body) in [("helper", helper), ("assigned", lambda)] {
        each(&format!("wp933-{tag}"), &body, |_, _, ran| {
            refused(ran, "a string constant changed");
            refused_by(ran, "refused_use");
        });
    }
}

/// WP-933 §4, KNOWN LOSS: what the option does not reach. Each image is right.
#[test]
fn wp933_known_loss_other_names_of_functions_are_refused() {
    let builtin = "const char *volatile last;
namespace legacy { struct S { int v; };
template <class T> __attribute__((noinline)) int f(T t) {
  last = std::source_location::current().function_name(); return t.v; } }
int main() { return legacy::f(legacy::S{7}); }";
    each_refused(
        "wp933-location",
        &format!("#include <source_location>\n{builtin}"),
        "a string constant changed",
    );
}

/// KNOWN WRONG IMAGE, 7 before and 50 after (WP-933 §3). As the literals above, but the
/// text is an array of characters, so the front end has no literal to tell. The program
/// needs all three: the `operator!=` that no record shows, a text that is no literal,
/// and a question to the optimiser that hides it. If this fails, a guard has closed it.
#[test]
fn wp933_known_wrong_an_array_that_the_second_compile_hides_is_published() {
    let main = format!(
        "const char *volatile last;
{SUMMED}inline bool known(const char *p) {{ return __builtin_constant_p(*p); }}
inline const char *text() {{
  if constexpr (legacy::run() == 7) {{ static const char w[] = {{'l', 0}}; return w; }}
  else {{ static const char w[] = {{'a', 0}}; return w; }}
}}
int main() {{
  const char *w = known(__PRETTY_FUNCTION__) ? text() : \"x\";
  last = w;
  return last[0] == 'l' ? 7 : 50;
}}
"
    );
    let program = Program { tag: "wp933-array", dep: RANGE, main: &main };
    let ran = program.run_with(&clang(), "c++20", "--judged-control", &["-O2"]);
    assert!(ran.patch.contains("namespace acme"), "{}: {}", ran.at, ran.said);
    // It is the array's own text, and no function is said to use it.
    assert_eq!(listed(&ran), [["l", "a", "_ZZ4textvE1w"]], "{}", ran.at);
    // `published` builds without the option that the difference needs.
    let build = [clang().path.display().to_string(), "-O2".to_owned()];
    for (file, value) in [(ran.root.join("src/m.cpp"), 7), (published(&ran.root), 50)] {
        let program = ran.root.join(format!("prog-{value}"));
        let mut command = std::process::Command::new(&build[0]);
        command.args(["-std=c++20", "-w", &build[1], "-I"]).arg(ran.root.join("src"));
        let built = command.arg(&file).arg("-o").arg(&program).status().unwrap();
        assert!(built.success(), "{}", ran.at);
        let code = std::process::Command::new(&program).status().unwrap().code();
        assert_eq!(code, Some(value), "{}: {}", ran.at, file.display());
    }
}
