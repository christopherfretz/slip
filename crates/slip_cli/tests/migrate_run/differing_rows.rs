//! Rows that differ in what a template could find, and the comparison of the
//! compiled code that decides them (WP-799,
//! `spec/landed/migrate/WP-799.md`).

use super::emitted_images::{Compiler, Ran, clang, failing, gccs};
use super::emitted_proposals::by_order;
use super::equal_undecided::{Case, compilers, decided_in, left_open, moved, wrapper};
use super::wp463_ladders::rows;
use super::*;

const ENGINE: &str = "--judged-control";
const LADDERS: &str = "--site-ladders";
const CLOSED: &str = "--closed-world";
const HOLD: &str = "--hold-unseen-rows";
const OTHER: &str = "the compiler emits something else";
/// The end of another refusal: the wrong image calls another function.
const ANOTHER: &str = "the symbol is in one text only";

/// `can<K>::v` asks whether `put(Os(), K())` is a call. `other` has the function
/// that is called.
const OTHERS: &str = "#pragma once
namespace other {
struct W { };
struct Os { };
template <class T> int put(Os, const T &) { return 7; }
}
";
const CAN: &str = "#pragma once
#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; }
template <class T, class = void> struct can { static constexpr int v = 5; };
template <class T> struct can<T, decltype(void(put(other::Os(), T())))> { static constexpr int v = 11; };
";
/// Once `K` is in `acme`, the lookup finds a second function there: one that
/// is dropped, or one that makes the call ambiguous.
const DROPPED: &str = "struct Out { };
template <class T, class = decltype(T() + 1)> int put(Out, T) { return 3; }
";
const AMBIGUOUS: &str = "template <class T> int put(other::Os, const T &) { return 3; }\n";

fn acme(names: &str) -> String {
    format!("#pragma once\n#include \"w.h\"\nnamespace acme {{\n{names}}}\n")
}

/// A program that has `uses` and returns `value`. Every one emits a function
/// that is written with the moved name.
fn asking(tag: &str, names: &str, uses: &str, value: &str) -> Case {
    asking_with(tag, CAN, names, uses, value)
}

fn asking_with(tag: &str, own: &str, names: &str, uses: &str, value: &str) -> Case {
    let main = format!(
        "#include \"own.h\"\n{uses}\nvoid named(legacy::K) {{ }}\nint main() {{ return {value} + legacy::K().k; }}\n"
    );
    let files =
        [("dep/w.h", OTHERS), ("dep/t.h", &*acme(names)), ("own.h", own), ("m.cpp", &*main)];
    Case::new(tag, &files)
}

/// The rows that differ in the reader whose main file is `main`, which the
/// comparison accepted: the class, the file and line, and whether there can be
/// further places.
fn released(ran: &Ran, main: &str) -> Vec<(String, String, bool)> {
    let of = |row: &&Value| get_str(row, "main").unwrap().ends_with(main);
    let emitted: Vec<_> = rows(&ran.summary, "emitted").iter().filter(of).collect();
    let [row] = emitted[..] else { panic!("{}: {}", ran.at, ran.said) };
    let Some(undecided) = get_field(row, "undecided") else { return Vec::new() };
    assert_eq!(get_field(undecided, "accepted"), Some(&Value::Bool(true)), "{}: {row:?}", ran.at);
    let mut out: Vec<_> = rows(undecided, "differing")
        .iter()
        .map(|row| {
            let file = get_str(row, "file").unwrap();
            let at =
                format!("{}:{}", file.rsplit('/').next().unwrap(), get_u64(row, "line").unwrap());
            let further = get_field(row, "further_places_may_exist") == Some(&Value::Bool(true));
            (get_str(row, "class").unwrap().to_owned(), at, further)
        })
        .collect();
    out.dedup();
    out
}

/// The one place of all rows that differ in `m.cpp`.
fn place(ran: &Ran) -> (String, String, bool) {
    let [ref one] = released(ran, "/m.cpp")[..] else { panic!("{}: {}", ran.at, ran.said) };
    one.clone()
}

fn printed(ran: &Ran) -> String {
    fs::read_to_string(ran.root.join("stdout")).unwrap()
}

/// The code of the reader decides: a function that drops out of the overload
/// set changes nothing, one that makes a call ambiguous does.
#[test]
fn rows_that_differ_are_decided_by_the_compiled_code() {
    let uses = "int use() { return can<legacy::K>::v; }";
    for standard in ["c++17", "c++20", "c++23"] {
        for compiler in compilers() {
            for mode in [ENGINE, LADDERS] {
                let run = |tag, names| {
                    asking(tag, names, uses, "use()").run(&compiler, standard, &[mode, CLOSED])
                };
                let right = run("dropped", DROPPED);
                moved(&right, &compiler, standard, [11, 11]);
                assert_eq!(place(&right), ("compiled_here".into(), "m.cpp:2".into(), true));
                let wrong = run("ambiguous", AMBIGUOUS);
                assert_eq!(wrong.patch, "", "{}", wrong.at);
                if mode == ENGINE {
                    left_open(&wrong, OTHER);
                }
            }
        }
    }
}

/// Where the row happened, and whether this command compiles it. The program
/// is right in each; the row is released and listed.
#[test]
fn a_released_row_says_what_code_it_is_in() {
    const NOT: &str = "compiled_by_no_reader";
    // It is compiled, but the front end has no record that says so.
    const OPEN: &str = "not_known_compiled";
    const HERE: &str = "compiled_here";
    let forms = [
        // Another file can call it, although nobody does.
        ("external", "int never() { return can<legacy::K>::v; }", "11", HERE),
        ("internal", "static int never() { return can<legacy::K>::v; }", "11", NOT),
        ("inline", "inline int never() { return can<legacy::K>::v; }", "11", NOT),
        ("template", "template <class T> int never() { return can<legacy::K>::v; }", "11", NOT),
        (
            "used-template",
            "template <class T> int t() { return can<T>::v; }",
            "t<legacy::K>()",
            OPEN,
        ),
        ("lambda", "int use() { return [] { return can<legacy::K>::v; }(); }", "use()", OPEN),
        (
            "class",
            "template <class T> struct C { char a[can<T>::v]; };",
            "sizeof(C<legacy::K>)",
            "site_is_a_class",
        ),
    ];
    for (i, (tag, uses, value, class)) in forms.into_iter().enumerate() {
        let all = compilers();
        let compiler = &all[i % all.len()];
        let standard = ["c++23", "c++20", "c++17"][i % 3];
        let case = asking(tag, DROPPED, uses, value);
        let ran = case.run(compiler, standard, &[ENGINE, CLOSED]);
        moved(&ran, compiler, standard, [11, 11]);
        assert_eq!(place(&ran), (class.into(), "m.cpp:2".into(), true), "{}", ran.at);
        let counts = get_field(&ran.summary, "released_by_code_comparison").unwrap();
        assert_eq!(get_u64(counts, "readers"), Some(1), "{}", ran.at);
        assert_eq!(get_u64(get_field(counts, "rows").unwrap(), class), Some(2), "{}", ran.at);
        // What the comparison does not see for certain has a line of its own.
        let said = printed(&ran);
        let line = format!("released, {class}: ");
        assert_eq!(said.contains(&line), class != HERE, "{}: {said}", ran.at);
        assert!(said.contains("further places may exist (front end WP-6645)"), "{said}");
        // The option holds it, whatever its class.
        let held = case.run(compiler, standard, &[ENGINE, CLOSED, HOLD]);
        left_open(&held, HOLD);
    }
}

/// A class made from a template, a later use of a specialization, a use inside
/// of it, a constraint: whatever the place, the comparison refuses the program
/// whose code changes, and the same program is published where only the found
/// set does.
#[test]
fn the_code_decides_wherever_the_row_happened() {
    const OWN: &str = "#pragma once
#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; }
";
    let itself = format!(
        "{OWN}template <class T, class = void> struct can {{ static constexpr int v = 5; static int own() {{ return can<T>::v; }} }};
template <class T> struct can<T, decltype(void(put(other::Os(), T())))> {{ static constexpr int v = 11; static int own() {{ return can<T>::v; }} }};
"
    );
    let puts = "template <class T> concept puts = requires(T t) { put(other::Os(), t); };\n";
    let constrained = format!(
        "{OWN}{puts}template <class T> struct can {{ static constexpr int v = 5; }};
template <class T> requires puts<T> struct can<T> {{ static constexpr int v = 11; }};
"
    );
    let asks = format!(
        "{OWN}{puts}template <class T> int ask() {{ if constexpr (puts<T>) return 11; else return 5; }}\n"
    );
    let size = "int size() { return sizeof(can<legacy::K>); }\n";
    let later = format!("{size}int later() {{ return can<legacy::K>::v; }}");
    let unused = "inline int first() { return can<legacy::K>::v; }
int later() { return can<legacy::K>::v; }";
    let class = "template <class T> struct C { char a[can<T>::v]; };";
    let used = "int use() { return can<legacy::K>::v; }";
    let here = Some("compiled_here");
    // The class of the row; the places of those not compiled here are line 2.
    let forms: [(&str, &str, &str, &str, Option<&str>); 6] = [
        ("class", CAN, class, "sizeof(C<legacy::K>)", Some("site_is_a_class")),
        // The second use is not recorded: only the first is listed.
        ("later", CAN, &later, "later()", here),
        ("later-unused", CAN, unused, "later()", Some("compiled_by_no_reader")),
        ("itself", &itself, size, "can<legacy::K>::own()", here),
        ("constrained", &constrained, used, "use()", here),
        // The front end does not record the place in a template's body: a loss.
        ("asks", &asks, "int use() { return ask<legacy::K>(); }", "use()", None),
    ];
    for (i, (tag, own, uses, value, site)) in forms.into_iter().enumerate() {
        let standard = if i < 4 { "c++17" } else { "c++20" };
        for compiler in compilers() {
            for standard in [standard, "c++23"] {
                let run = |end: &str, names| {
                    asking_with(&format!("{tag}-{end}"), own, names, uses, value).run(
                        &compiler,
                        standard,
                        &[ENGINE, CLOSED],
                    )
                };
                left_open(&run("wrong", AMBIGUOUS), OTHER);
                let right = run("right", DROPPED);
                let Some(class) = site else {
                    left_open(&right, "place/incomplete (UnsweptSpecReplay)");
                    continue;
                };
                moved(&right, &compiler, standard, [11, 11]);
                let (found, place, further) = place(&right);
                assert_eq!((&*found, further), (class, true), "{}", right.at);
                assert!(place.starts_with("m.cpp:"), "{}: {place}", right.at);
                if class != "compiled_here" {
                    assert_eq!(place, "m.cpp:2", "{}", right.at);
                }
            }
        }
    }
}

/// An `operator<<` of the destination for whatever has a `message()`: a
/// printer asks whether a moved type can be printed, and finds it. It drops
/// out; one that takes everything makes the call ambiguous.
#[test]
fn an_operator_of_the_destination_that_a_printer_finds() {
    let own = "#pragma once
#include \"dep/t.h\"
namespace legacy {
struct K { int k = 0; };
template <class T, class = decltype(T().k)> other::Os &operator<<(other::Os &o, const T &) { return o; }
}
template <class T> T &&make();
template <class T, class = void> struct prints { static constexpr int v = 5; };
template <class T> struct prints<T, decltype(void(make<other::Os &>() << make<const T &>()))> { static constexpr int v = 11; };
template <class T> int print(const T &) { return prints<T>::v; }
";
    let drops = "template <class S, class T, class = decltype(T().message())> S &operator<<(S &s, const T &) { return s; }\n";
    let takes = "template <class T> other::Os &operator<<(other::Os &s, const T &) { return s; }\n";
    for compiler in compilers() {
        for standard in ["c++17", "c++23"] {
            let run = |tag, names| {
                let case = asking_with(tag, own, names, "", "print(legacy::K())");
                case.run(&compiler, standard, &[ENGINE, CLOSED])
            };
            left_open(&run("printer-wrong", takes), OTHER);
            let right = run("printer", drops);
            moved(&right, &compiler, standard, [11, 11]);
            assert_eq!(place(&right), ("not_known_compiled".into(), "own.h:10".into(), true));
        }
    }
}

/// A structured binding at namespace scope beside a row that differs, in a
/// namespace that stays and in the one that moves. The front end names its
/// variable, so the right image is published in both.
#[test]
fn a_structured_binding_is_no_reason_to_hold_a_row_that_differs() {
    let outside = "auto [x, y] = legacy::Two();";
    let inside = "namespace legacy { auto [x, y] = Two(); }";
    let own = format!("{CAN}namespace legacy {{ struct Two {{ int a = 4, b = 7; }}; }}\n");
    let asks = "int use() { return can<legacy::K>::v; }";
    for compiler in compilers() {
        for standard in ["c++17", "c++23"] {
            let run = |tag, pair, sum| {
                let uses = format!("{pair}\n{asks}");
                let value = format!("use() - {sum}");
                let case = asking_with(tag, &own, DROPPED, &uses, &value);
                case.run(&compiler, standard, &[ENGINE, CLOSED])
            };
            let stays = run("binding-stays", outside, "x - y");
            moved(&stays, &compiler, standard, [0, 0]);
            let moves = run("binding-moves", inside, "legacy::x - legacy::y");
            moved(&moves, &compiler, standard, [0, 0]);
        }
    }
}

/// A specialization that one file instantiates explicitly is compiled there,
/// and listed as such for the other file, which says that it does not.
#[test]
fn a_row_of_code_that_another_reader_compiles_says_so() {
    let own = format!("{CAN}template <class T> constexpr int use() {{ return can<T>::v; }}\n");
    let a = "#include \"own.h\"\nextern template int use<legacy::K>();\nint a(legacy::K k) { return use<legacy::K>() + k.k; }\n";
    let main = "#include \"own.h\"\ntemplate int use<legacy::K>();\nint a(legacy::K);\nint main() { return a({}); }\n";
    for (names, value) in [(DROPPED, 11), (AMBIGUOUS, 0)] {
        let dep = acme(names);
        let files = [("dep/w.h", OTHERS), ("dep/t.h", &*dep), ("own.h", &*own), ("a.cpp", a)];
        let case = Case::new(&format!("two-{value}"), &[&files[..], &[("m.cpp", main)]].concat());
        for compiler in compilers() {
            let ran = case.run(&compiler, "c++23", &[ENGINE, CLOSED]);
            if value == 0 {
                assert_eq!(ran.patch, "", "{}", ran.at);
                // No option lets the file through that compiles the function:
                // the other one is never released on the ground of a
                // comparison that said no.
                let named = "--publish-unconfirmed=MAIN";
                let ran = case.run(&compiler, "c++23", &[ENGINE, CLOSED, named]);
                assert_eq!(ran.patch, "", "{}", ran.at);
                let line = "released, compiled_by_another_reader";
                assert!(!printed(&ran).contains(line), "{}", ran.at);
                continue;
            }
            moved(&ran, &compiler, "c++23", [value; 2]);
            let other = ("compiled_by_another_reader".into(), "own.h:6".into(), true);
            assert_eq!(released(&ran, "/a.cpp"), [other], "{}", ran.at);
            assert_eq!(place(&ran), ("compiled_here".into(), "own.h:6".into(), true));
        }
    }
}

/// An inline function that one file uses and another does not: no record says
/// that the first one compiles it, and none that no file does.
#[test]
fn a_row_of_code_that_another_reader_only_uses_is_not_known_to_be_compiled() {
    let own = format!("{CAN}inline int use() {{ return can<legacy::K>::v; }}\n");
    let a = "#include \"own.h\"\nint a(legacy::K k) { return k.k; }\n";
    let main = "#include \"own.h\"\nint a(legacy::K);\nint main() { return a({}) + use(); }\n";
    for names in [DROPPED, AMBIGUOUS] {
        let dep = acme(names);
        let files = [
            ("dep/w.h", OTHERS),
            ("dep/t.h", &*dep),
            ("own.h", &*own),
            ("a.cpp", a),
            ("m.cpp", main),
        ];
        let case = Case::new(&format!("used-{}", names.len()), &files);
        for compiler in compilers() {
            let ran = case.run(&compiler, "c++23", &[ENGINE, CLOSED]);
            if names == AMBIGUOUS {
                assert_eq!(ran.patch, "", "{}", ran.at);
                continue;
            }
            moved(&ran, &compiler, "c++23", [11, 11]);
            let open = ("not_known_compiled".into(), "own.h:6".into(), true);
            assert_eq!(released(&ran, "/a.cpp"), std::slice::from_ref(&open), "{}", ran.at);
            assert_eq!(place(&ran), open);
        }
    }
}

/// `cn` is 11 where `put(Os(), T())` is a call, and 5 elsewhere.
const CONSTRAINED: &str = "#pragma once
#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; }
template <class T> constexpr int cn(int) requires requires { put(other::Os(), T()); } { return 11; }
template <class T> constexpr int cn(long) { return 5; }
";
/// `can` of [`CAN`] with a function in place of the constant.
const CALLED: &str = "#pragma once
#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; }
template <class T, class = void> struct can { static constexpr int v() { return 5; } };
template <class T> struct can<T, decltype(void(put(other::Os(), T())))> { static constexpr int v() { return 11; } };
";
/// `cn` of [`CONSTRAINED`] without `requires`.
const DEDUCED: &str = "#pragma once
#include \"dep/t.h\"
namespace legacy { struct K { int k = 0; }; }
template <class T, class = decltype(put(other::Os(), T()))> constexpr int cn(int) { return 11; }
template <class T> constexpr int cn(long) { return 5; }
";

/// Code that something names and that is not emitted: `calls` makes the
/// compiler emit it, and `call()` then returns another value once the name has
/// moved.
fn named_and_not_emitted(
    (tag, own, first): (&str, &str, &str),
    standards: &[&str],
    uses: &str,
    calls: &str,
) {
    for compiler in compilers() {
        for standard in standards {
            let silent = asking_with(tag, own, AMBIGUOUS, uses, "3");
            let ran = silent.run(&compiler, standard, &[ENGINE, CLOSED]);
            moved(&ran, &compiler, standard, [3, 3]);
            let found = released(&ran, "/m.cpp");
            let open = |(class, at, _): &(String, String, bool)| {
                class == "not_known_compiled" && at == "m.cpp:2"
            };
            assert!(found.iter().any(open), "{}: {found:?}", ran.at);
            assert!(found.iter().all(|row| row.0 != "compiled_here"), "{}: {found:?}", ran.at);
            let counts = get_field(&ran.summary, "released_by_code_comparison").unwrap();
            let counts = get_field(counts, "rows").unwrap();
            assert!(get_u64(counts, "not_known_compiled").unwrap() > 0, "{}", ran.at);
            assert_eq!(get_u64(counts, "compiled_here"), Some(0), "{}", ran.at);
            let line = "released, not_known_compiled: ";
            assert!(printed(&ran).contains(line), "{}", ran.at);
            let held = silent.run(&compiler, standard, &[ENGINE, CLOSED, HOLD]);
            left_open(&held, HOLD);
            // The reason names one of the rows with its place and class.
            left_open(&held, first);
            let uses = format!("{uses}\n{calls}");
            let emitted = asking_with(&format!("{tag}-emitted"), own, AMBIGUOUS, &uses, "call()");
            let ran = emitted.run(&compiler, standard, &[ENGINE, CLOSED]);
            left_open(&ran, "the compiler");
        }
    }
}

/// An inline function that nobody calls names a specialization.
#[test]
fn a_template_that_only_an_unused_function_names_is_not_known_to_be_compiled() {
    let uses = "template <class T> int probe() { return cn<T>(0); }
inline int never() { return probe<legacy::K>(); }";
    let calls = "int call() { return never(); }";
    named_and_not_emitted(
        ("unused-caller", CONSTRAINED, "m.cpp:2, not_known_compiled"),
        &["c++20"],
        uses,
        calls,
    );
}

/// The compiler evaluates the call and emits no code for it.
#[test]
fn a_function_that_only_a_constant_names_is_not_known_to_be_compiled() {
    let uses = "constexpr int c() { return can<legacy::K>::v(); }\nstatic_assert(c() > 0);";
    let calls = "int call() { return c(); }";
    named_and_not_emitted(
        ("constant", CALLED, "own.h:5, site_is_a_class"),
        &["c++20"],
        uses,
        calls,
    );
    let uses = "template <class T> constexpr int probe() { return cn<T>(0); }
constexpr int c() { return probe<legacy::K>(); }
static_assert(c() > 0);";
    named_and_not_emitted(
        ("constant-through", CONSTRAINED, "m.cpp:2, not_known_compiled"),
        &["c++20"],
        uses,
        calls,
    );
}

/// The function is emitted, and its default argument is not in its code.
#[test]
fn a_default_argument_that_nobody_needs_is_not_known_to_be_compiled() {
    let uses = "int g(int x = can<legacy::K>::v()) { return x; }";
    let calls = "int call() { return g(); }";
    named_and_not_emitted(
        ("default", CALLED, "own.h:5, site_is_a_class"),
        &["c++17", "c++20"],
        uses,
        calls,
    );
    let uses = "template <class T> constexpr int probe() { return cn<T>(0); }
int g(int x = probe<legacy::K>()) { return x; }";
    named_and_not_emitted(
        ("default-through", DEDUCED, "m.cpp:2, compiled_by_no_reader"),
        &["c++17"],
        uses,
        calls,
    );
    named_and_not_emitted(
        ("default-through", CONSTRAINED, "m.cpp:2, compiled_by_no_reader"),
        &["c++20"],
        uses,
        calls,
    );
}

/// Where the function itself names the specialization, another callee is a
/// direct difference: verify refuses that whatever is compiled.
#[test]
fn another_callee_in_code_that_is_not_emitted_refuses() {
    let forms = [
        ("constant", "constexpr int c() { return cn<legacy::K>(0); }\nstatic_assert(c() > 0);"),
        ("default", "int g(int x = cn<legacy::K>(0)) { return 3; }"),
    ];
    for (tag, uses) in forms {
        let case = asking_with(&format!("callee-{tag}"), CONSTRAINED, AMBIGUOUS, uses, "3");
        for compiler in compilers() {
            let ran = case.run(&compiler, "c++20", &[ENGINE, CLOSED]);
            assert_eq!(ran.patch, "", "{}", ran.at);
            assert!(ran.said.contains("\"Changed\""), "{}: {}", ran.at, ran.said);
        }
    }
}

/// The body of a function that the unit emits whether or not something calls it
/// is known to be compiled, and its default argument is not.
#[test]
fn the_body_of_a_function_that_is_always_emitted_is_compiled() {
    for (tag, parameter, found) in [
        ("body", "", ("compiled_here", "m.cpp:4")),
        ("body-default", "int n = can<legacy::K>::v", ("not_known_compiled", "m.cpp:2")),
    ] {
        let uses = format!("int never({parameter})\n{{\n  return can<legacy::K>::v;\n}}");
        let case = asking(tag, DROPPED, &uses, "11");
        for compiler in compilers() {
            let ran = case.run(&compiler, "c++20", &[ENGINE, CLOSED]);
            moved(&ran, &compiler, "c++20", [11, 11]);
            assert_eq!(place(&ran), (found.0.into(), found.1.into(), true), "{}", ran.at);
        }
    }
}

/// The initialiser of a variable outside of functions is no code of a
/// function: a place there is not known, and the row holds its reader.
#[test]
fn a_row_without_a_known_place_holds_its_reader() {
    let member = "template <class T> struct C { static constexpr int n = can<T>::v; };";
    for (tag, uses, value) in [
        ("variable", "constexpr int n = can<legacy::K>::v;", "n"),
        ("member", member, "C<legacy::K>::n"),
    ] {
        let case = asking(tag, DROPPED, uses, value);
        for compiler in compilers() {
            let ran = case.run(&compiler, "c++23", &[ENGINE, CLOSED]);
            left_open(&ran, "have no known place");
            left_open(&ran, "place/variable");
        }
    }
}

/// No comparison, or none that speaks for every build: nothing is released.
#[test]
fn without_the_comparison_a_row_that_differs_holds_its_reader() {
    let case = asking("options", DROPPED, "int use() { return can<legacy::K>::v; }", "use()");
    let absent = Compiler { path: "/nowhere/bin/clang++-19".into(), ..clang() };
    let missing = format!("--allow-not-compiled={}", absent.path.display());
    let root = test_root("wp799-options");
    let fails = format!("{}={}", absent.path.display(), failing(&root).display());
    let runs: [(&Compiler, &[&str], &str); 3] = [
        (&clang(), &[], "not of a closed world"),
        (&absent, &[CLOSED, &missing], "is not on this machine"),
        (&absent, &[CLOSED, "--compiler", &fails], "out of luck"),
    ];
    for (compiler, options, why) in runs {
        let ran = case.run(compiler, "c++23", &[&[ENGINE], options].concat());
        left_open(&ran, why);
    }
    for mode in [ENGINE, LADDERS] {
        let ran = case.run(&clang(), "c++23", &[mode, CLOSED, "--records-only"]);
        assert_eq!(ran.patch, "", "{}: {}", ran.at, ran.said);
    }
}

/// A row that differs asks for no less than an equal one: another compiler that
/// emits the same decides nothing. A symbol that the front end does not name,
/// here a guard and a thunk, is paired by its order (WP-862), and the image is
/// published.
#[test]
fn a_row_that_differs_needs_the_compiler_of_the_command() {
    let uses = "int use() { return can<legacy::K>::v; }";
    let dir = test_root("wp799-wrappers");
    for gcc in gccs("a compiler that stands in, and a row that differs") {
        let dir = dir.join(gcc.name);
        fs::create_dir_all(&dir).unwrap();
        let other = wrapper(&dir, &gcc, "-fno-ident", Some("g++ (GCC) 99.1.0"));
        let written = gcc.path.display();
        let another = format!("{written}={}", other.display());
        let allowed = format!("--allow-not-compiled={written}");
        for mode in [ENGINE, LADDERS] {
            let options = [mode, CLOSED, "--compiler", &another, &allowed];
            let ran = asking("instead", DROPPED, uses, "use()").run(&gcc, "c++23", &options);
            // With the ladders alone verify's rejection ends it first.
            if mode == ENGINE {
                left_open(&ran, "only the compiler of the command decides it, not ");
            }
            assert_eq!(ran.patch, "", "{}", ran.at);
        }
    }
    let guard = "namespace legacy { inline int made() { return 0; } inline int more = made(); }";
    let thunk = "namespace legacy {
struct A { virtual int a() { return 1; } int x = 0; };
struct B { virtual int b() { return 2; } int y = 0; };
struct S : A, B { int b() override { return 0; } };
}
int more() { legacy::S s; legacy::B *b = &s; return b->b(); }";
    for (tag, extra, value) in
        [("guard", guard, "use() + legacy::more"), ("thunk", thunk, "use() + more()")]
    {
        let case = asking(tag, DROPPED, &format!("{uses}\n{extra}"), value);
        for compiler in compilers() {
            for mode in [ENGINE, LADDERS] {
                let ran = case.run(&compiler, "c++23", &[mode, CLOSED]);
                moved(&ran, &compiler, "c++23", [11, 11]);
                decided_in(&ran, "/m.cpp");
                assert_eq!(by_order(&ran, "elsewhere"), [1, 0], "{}", ran.at);
                assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{}", ran.said);
            }
        }
    }
}

/// A command that the front end does not take has no records, so it is no
/// reader that compiles a function. With the option that takes the command, a
/// row that differs in an inline function that only such a file could use is
/// listed as code that no reader compiles.
#[test]
fn a_command_that_is_not_asked_compiles_no_row() {
    let own = format!("{CAN}inline int never() {{ return can<legacy::K>::v; }}\n");
    let main = "#include \"own.h\"\nvoid named(legacy::K) { }\nint main() { return 11; }\n";
    let dep = acme(DROPPED);
    let files = [
        ("dep/w.h", OTHERS),
        ("dep/t.h", &*dep),
        ("own.h", &*own),
        ("one.asm", "; one\n"),
        ("m.cpp", main),
    ];
    let case = Case::new("not-asked", &files);
    let more: [&[&str]; 1] = [&["ld", "-f", "elf64", "one.asm"]];
    for compiler in compilers() {
        for mode in [ENGINE, LADDERS] {
            let run = |options: &[&str]| {
                let options = [&[mode, CLOSED], options].concat();
                case.run_beside(&compiler, "c++23", &options, "\"-c\"", &more)
            };
            let (_, said, ran) = run(&[]);
            assert_eq!(ran.patch, "", "{}: {said}", ran.at);
            let (code, said, ran) = run(&["--allow-not-asked=ld"]);
            assert_eq!(code, 5, "{}: {said}", ran.at);
            moved(&ran, &compiler, "c++23", [11, 11]);
            let row = ("compiled_by_no_reader".into(), "own.h:6".into(), true);
            assert_eq!(place(&ran), row, "{}", ran.at);
            let line = "released, compiled_by_no_reader: ";
            assert!(said.contains(line) && said.contains("not compared, released by option"));
        }
    }
}

/// `P` in the read-only header finds `acme::operator%` once it has moved, which
/// the comparison may decide (`could_find_rows.rs`). Beside it `plain`, which is
/// no template, calls another `rem`. This is a direct difference, so nothing asks
/// the comparison, not even where no code of the program differs.
#[test]
fn a_direct_difference_beside_such_rows_refuses() {
    let dep = acme(
        "template <class T, class = void> struct P { static constexpr int v = 5; };
template <class T> struct P<T, decltype(void(T() % 1))> { static constexpr int v = 11; };
inline int rem(other::W, long) { return 5; }
inline int plain() { return rem(other::W(), 1); }
",
    );
    let own = "#pragma once
#include \"dep/w.h\"
namespace legacy {
struct K { int k = 0; };
inline int operator%(other::W, int) { return 11; }
inline int rem(other::W, int) { return 11; }
}
#include \"dep/t.h\"
";
    let used =
        "int use() { return acme::P<other::W>::v; }\nint main() { return use() + legacy::K().k; }";
    let never = "inline int never() { return acme::P<other::W>::v; }\nint main() { return 5 + legacy::K().k; }";
    for (tag, text) in [("used", used), ("never", never)] {
        let main = format!("#include \"own.h\"\n{text}\n");
        let files = [("dep/w.h", OTHERS), ("dep/t.h", &*dep), ("own.h", own), ("m.cpp", &*main)];
        let case = Case::new(&format!("direct-{tag}"), &files);
        for compiler in compilers() {
            for mode in [ENGINE, LADDERS] {
                let ran = case.run(&compiler, "c++23", &[mode, CLOSED]);
                assert_eq!(ran.patch, "", "{}", ran.at);
                assert_eq!(rows(&ran.summary, "unconfirmed").len(), 0, "{}: {}", ran.at, ran.said);
                assert!(ran.said.contains("\"Changed\""), "{}: {}", ran.at, ran.said);
            }
        }
    }
}

/// A read-only template calls `hash_value`, with a using-declaration or by the
/// argument's namespace alone. The moved overload for `Token` changes what the
/// other calls could find, and no more; an unconstrained one takes them. The
/// comparison refuses the image with that one and names it (WP-863 §3), so it
/// stays, and the rest is published in the next plan.
#[test]
fn an_overload_that_moves_beside_a_using_declaration() {
    let bodies = [
        ("plain", "return hash_value(v);"),
        ("lambda", "return [&] { return hash_value(v); }();"),
        ("generic", "return [](const auto &x) { return hash_value(x); }(v);"),
        (
            "local",
            "struct L { static int f(const T &x) { return hash_value(x); } }; return L::f(v);",
        ),
        (
            "member",
            "struct L { static int f(const T &x) { return hash_value(x); } int g(const T &x) { return f(x); } }; return L().g(v);",
        ),
    ];
    let main = "#include \"own.h\"
int main() {
  legacy::Token t{7};
  return acme::combine(acme::Code(3)) * 100 + acme::combine(acme::Raw{}) * 10 + acme::combine(t);
}
";
    let mine = "constexpr int hash_value(const Token &) { return 2; }\n";
    let takes =
        format!("{mine}template <class T> constexpr int hash_value(const T &) {{ return 2; }}\n");
    for (i, (tag, body)) in bodies.into_iter().enumerate() {
        for (how, using) in [("adl", ""), ("using", "using ::acme::hash_value; ")] {
            let dep = acme(&format!(
                "struct Code {{ int c; constexpr Code(int v) : c(v) {{ }} }};
struct Raw {{ int r = 5; constexpr operator Code() const {{ return Code(r); }} }};
constexpr int hash_value(const Code &) {{ return 1; }}
constexpr int hash_value(const char *) {{ return 4; }}
template <class T> int combine(const T &v) {{ {using}{body} }}
"
            ));
            for (end, names) in [("right", mine), ("wrong", &*takes)] {
                let own = format!(
                    "#pragma once\n#include \"dep/t.h\"\nnamespace legacy {{\nstruct Token {{ int t; }};\n{names}}}\n"
                );
                let files =
                    [("dep/w.h", OTHERS), ("dep/t.h", &*dep), ("own.h", &*own), ("m.cpp", main)];
                let case = Case::new(&format!("{tag}-{how}-{end}"), &files);
                let all = compilers();
                let compiler = &all[i % all.len()];
                for standard in ["c++17", "c++23"] {
                    let ran = case.run(compiler, standard, &[ENGINE, CLOSED]);
                    moved(&ran, compiler, standard, [112, 112]);
                    if end == "wrong" {
                        let [reader] = rows(&ran.summary, "unconfirmed") else {
                            panic!("{}: {}", ran.at, ran.said)
                        };
                        let why = get_str(reader, "reason").unwrap();
                        assert!(why.contains(ANOTHER), "{}: {why}", ran.at);
                        assert_eq!(get_str(reader, "now"), Some("equal"), "{}", ran.at);
                        let kept =
                            "namespace legacy { template <class T> constexpr int hash_value(";
                        assert!(ran.patch.contains(kept), "{}: {}", ran.at, ran.patch);
                        continue;
                    }
                    // Verify accepts it by the records: no row differs.
                    assert!(released(&ran, "/m.cpp").is_empty(), "{}", ran.at);
                }
            }
        }
    }
}

const TAKES: &str = "template <class T> int probe(const T &) { return 1; }\n";
/// Found, and dropped: it wants another argument.
const DROPS: &str = "template <class T> int probe(const T &, int) { return 1; }\n";
/// `S<Loc>` is the specialization where `probe(Loc())` is a call.
const S: &str = "#include \"dep/t.h\"
namespace legacy { struct Loc { int v = 3; }; }
template <class T, class = void> struct S {
  int same() { return 1; }
  static const int v = 0;
  template <class U> static int g(U) { return S<U>::v; }
  friend int adl(S &) { return 0; }
};
template <class T> struct S<T, decltype((void)probe(T()))> {
  int same() { return 1; }
  static const int v = 7;
  template <class U> static int g(U) { return S<U>::v; }
  friend int adl(S &) { return 7; }
};
";
const SIZE: &str = "int size() { return sizeof(S<legacy::Loc>); }\n";
const SAME: &str = "int same(S<legacy::Loc> &s) { return s.same(); }\n";
const ADL: &str = "int friends(S<legacy::Loc> &t) { return adl(t); }\n";
const EXPL: &str = "template struct S<legacy::Loc>;\n";
const OBJECT: &str = "S<legacy::Loc> s;\n";

/// What becomes of a program whose match has a use without a place.
#[derive(Clone, Copy)]
enum End {
    /// The comparison refuses it. Moved by hand, its value changes.
    Other,
    /// Verify refuses it by a direct difference, before the comparison.
    Direct,
    /// Right, and refused all the same: a row has no known place. A loss.
    Lost,
    /// Right, and accepted by verify alone.
    Moved,
}

/// The front end does not record each use of a specialization that is
/// instantiated already: not an explicit instantiation, a friend found by the
/// argument or a deduction. Whether such a use changes, only the code says.
#[test]
fn a_match_that_misses_a_place_is_decided_by_the_code() {
    let forms: [(&str, &str, Vec<&str>, &str, End); 14] = [
        ("value", TAKES, vec![SIZE, EXPL], "S<legacy::Loc>::v", End::Direct),
        ("adl", TAKES, vec![OBJECT, SIZE, ADL], "friends(s)", End::Other),
        ("member", TAKES, vec![SIZE], "S<int>::g(legacy::Loc())", End::Other),
        ("size", TAKES, vec![SIZE, EXPL], "size() - 1", End::Direct),
        ("fails", DROPS, vec![OBJECT, SIZE, ADL, EXPL], "friends(s)", End::Lost),
        // A member access before them hides the front end's own mark.
        ("value-same", TAKES, vec![SAME, SIZE, EXPL], "S<legacy::Loc>::v", End::Direct),
        ("adl-same", TAKES, vec![SAME, OBJECT, SIZE, ADL], "friends(s)", End::Other),
        ("member-same", TAKES, vec![SAME, SIZE], "S<int>::g(legacy::Loc())", End::Other),
        ("size-same", TAKES, vec![SAME, SIZE, EXPL], "size() - 1", End::Direct),
        ("fails-same", DROPS, vec![SAME, OBJECT, SIZE, ADL, EXPL], "friends(s)", End::Lost),
        ("value-only", TAKES, vec![SAME, EXPL], "S<legacy::Loc>::v", End::Direct),
        ("fails-only", DROPS, vec![SAME, EXPL], "0", End::Moved),
        ("fails-adl", DROPS, vec![SAME, ADL], "0", End::Moved),
        // The object is defined after the call.
        ("adl-only", TAKES, vec![SAME, ADL], "late()", End::Other),
    ];
    let all = compilers();
    for (i, (tag, probe, uses, value, end)) in forms.into_iter().enumerate() {
        let late = if tag == "adl-only" {
            "int late() { extern S<legacy::Loc> s; return friends(s); }\nS<legacy::Loc> s;\n"
        } else {
            ""
        };
        let main = format!("{S}{}{late}int main() {{ return {value}; }}\n", uses.concat());
        let dep = acme(&format!("struct Taken {{ int v = 1; }};\n{probe}"));
        let files = [("dep/w.h", OTHERS), ("dep/t.h", &*dep), ("m.cpp", &*main)];
        let case = Case::new(&format!("place-{tag}"), &files);
        for (n, standard) in ["c++17", "c++23"].into_iter().enumerate() {
            let compiler = &all[(i + n) % all.len()];
            let ran = case.run(compiler, standard, &[ENGINE, CLOSED]);
            match end {
                End::Other => left_open(&ran, OTHER),
                End::Lost => left_open(&ran, "have no known place"),
                End::Direct => {
                    assert_eq!(ran.patch, "", "{}", ran.at);
                    assert_eq!(rows(&ran.summary, "unconfirmed").len(), 0, "{}", ran.said);
                }
                End::Moved => {
                    moved(&ran, compiler, standard, [0, 0]);
                }
            }
        }
    }
}
