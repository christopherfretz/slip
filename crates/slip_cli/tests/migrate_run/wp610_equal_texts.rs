//! WP-610. Two readers of one macro can take different entities by the same
//! text. A ladder has that text once, and each reader is judged on what it
//! selected itself.
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_at};
use super::wp636_stays::{answered, moved, same_value};
use super::*;
use std::collections::BTreeSet;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const LIB: &str = "#include \"t.h\"
int check(const char *text, int value) { return text[0] ? value : -1; }
";
const BOX: &str = "template <class T> int Take(Box<T> &b) { return b.v; }
template <class T> int Take(Box<T> &&b) { return b.v + 1; }
";
const INT: &str = "inline int Take(int) { return 3; }
inline int Take(long) { return 4; }
";
/// An overload that is a better match for `short`, at the destination.
const SHORT: &str =
    "namespace acme { namespace detail { inline int Take(short) { return 9; } } }\n";
const TAKE: &str = "#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))\n";

/// `EXPECT` also makes a string of its argument.
fn header(overloads: &str) -> String {
    format!(
        "#pragma once
int check(const char *text, int value);
#ifdef TEXT
#define EXPECT(V) check(#V, 3)
#else
#define EXPECT(V) check(#V, V)
#endif
namespace legacy {{
template <class T> struct Box {{ T v; }};
namespace detail {{
{overloads}}}
}}
"
    )
}

/// Every unit returns its part of the program's value 0.
fn run(name: &str, standard: &str, header: &str, units: [&str; 3], engine: bool) -> Run {
    let [main, other, third] = units.map(|unit| {
        let at = unit.find("//t.h").map_or(0, |at| at + "//t.h".len());
        let (before, after) = unit.split_at(at);
        format!("{before}\n#include \"t.h\"\n{after}")
    });
    // A read-only declaration in the source namespace, for one program.
    let dep = "namespace legacy { namespace detail { inline int Take(short) { return 9; } } }\n";
    let extra =
        [("t.h", header), ("lib.cpp", LIB), ("b.cpp", &other), ("c.cpp", &third), ("dep/d.h", dep)];
    let mode = if engine { "--judged-control" } else { "--site-ladders" };
    let tag = format!("wp610-{name}-{standard}-{engine}");
    let run = migrate_at(standard, &tag, &main, &extra, "", &[mode], None);
    assert_eq!(run.code, 0, "{tag}");
    run
}

/// The names that stay because a judgment pinned them.
pub(super) fn pinned(run: &Run) -> Vec<&str> {
    let census = run.summary.get("stayer_census").unwrap();
    let pins = rows(census, "rows").iter().filter(|row| get_str(row, "rule") == Some("S6:pin"));
    pins.map(|row| get_str(row, "name").unwrap()).collect()
}

/// The judged control publishes nothing. It rejected an image in which `main`
/// selects another entity, and then `stays` stays.
fn rejected(main: &str, stays: &str, run: &Run) {
    let first = format!("{main}: finding: Changed");
    let stays = format!("finding: Changed: all that {main} reads: {stays}");
    answered(&run.root, &run.summary, &[&first], "base_verified", &[&stays]);
}

const BOX_AND_TAKE: &str = "legacy::Box; legacy::detail::Take(int); legacy::detail::Take(long)";

/// The control rejected an image with the rows `first`. Then only the two
/// overloads that the refused name can select stay (WP-787), and the rest is
/// published, with the program's value.
fn overloads_stay(first: &[&str], overloads: [&str; 2], standard: &str, run: &Run) {
    let stays = overloads.map(|name| format!("refused_name: legacy::detail::{name}")).join("; ");
    answered(&run.root, &run.summary, first, "refusal_free", &[&stays]);
    let kept: BTreeSet<_> = pinned(run).into_iter().collect();
    let expected = overloads.map(|name| format!("legacy::detail::{name}"));
    assert_eq!(kept, expected.iter().map(String::as_str).collect(), "{}", run.patch);
    assert_eq!(moved(&run.summary), 1, "{}", run.patch);
    assert!(!run.patch.contains("+#define"), "{}", run.patch);
    same_value(standard, &run.root, &run.summary, 0);
}

#[test]
fn wp610_readers_that_select_different_overloads_agree_on_one_text() {
    let lvalue = "int main() { legacy::Box<int> b{1}; return EXPECT_TAKE(b) + ";
    let rvalue = "int other() { return EXPECT_TAKE(legacy::Box<int>{1}); }\n";
    let constant = "template <class T> int Take(const Box<T> &b) { return b.v + 2; }\n";
    let main = format!("int other(); int third();\n{lvalue}other() + third() - 6; }}\n");
    for (name, overloads, units) in [
        (
            "three",
            format!("{BOX}{constant}"),
            [
                &*main,
                rvalue,
                "int third() { const legacy::Box<int> c{1}; return EXPECT_TAKE(c); }\n",
            ],
        ),
        (
            "both",
            BOX.into(),
            [
                &main,
                rvalue,
                "int third() { legacy::Box<int> b{1}; \
                 return EXPECT_TAKE(b) + EXPECT_TAKE(legacy::Box<int>{1}); }\n",
            ],
        ),
        (
            "int",
            INT.into(),
            [
                "int other();\nint main() { return EXPECT_TAKE(1) + other() - 7; }\n",
                "int other() { return EXPECT_TAKE(1L); }\n",
                "",
            ],
        ),
    ] {
        let header = format!("{}{TAKE}", header(&overloads));
        for standard in STANDARDS {
            for engine in [false, true] {
                let run = run(name, standard, &header, units, engine);
                assert_eq!(run.stop(), "refusal_free", "{name} {standard}: {:?}", run.summary);
                assert!(run.side("stayers").is_empty(), "{name} {standard}: {:?}", run.summary);
                let one =
                    run.patch.contains("+#define EXPECT_TAKE(E) EXPECT(::acme::detail::Take(");
                assert!(one, "{name} {standard}: {}", run.patch);
                let judged = rows(report(&run.summary), "blame").len();
                assert_eq!(judged, 1, "{name} {standard}: one text is one step");
            }
        }
    }
}

/// The new text gives one reader another overload, or none. The ladder loop
/// keeps the overloads that the macro names, the judged control publishes
/// nothing.
#[test]
fn wp610_a_reader_with_another_overload_at_the_new_text_is_not_overruled() {
    let short = format!("{SHORT}int other() {{ return EXPECT_TAKE(short(1)); }}\n");
    let main = "int other();\nint main() { return EXPECT_TAKE(1) + other() - 6; }\n";
    let two = "int other() { return EXPECT_TAKE(short(1)) + EXPECT_TAKE(1L); }\n";
    let third = format!("{SHORT}int third() {{ return EXPECT_TAKE(short(1)) + EXPECT_TAKE(1L); }}");
    let text = format!("{}{TAKE}", header(INT));
    for (name, header, units) in [
        ("changed", text.clone(), [main, &*short, ""]),
        ("no-string", text.replace("#V", "\"x\""), [main, &short, ""]),
        ("third", text.clone(), [&*main.replace("- 6", "- 10"), two, &third]),
        (
            "stays",
            text,
            [
                &main.replace("- 6", "- 12"),
                "#include \"dep/d.h\"\n\
                 int other() { return EXPECT_TAKE(short(1)); }\n",
                "",
            ],
        ),
    ] {
        for standard in STANDARDS {
            let engine = run(name, standard, &header, units, true);
            if name == "third" {
                let first = ["c.cpp: finding: Changed"];
                overloads_stay(&first, ["Take(int)", "Take(long)"], standard, &engine);
            } else {
                rejected("b.cpp", BOX_AND_TAKE, &engine);
            }
            let run = run(name, standard, &header, units, false);
            assert_eq!(run.stop(), "refusal_free", "{name} {standard}: {:?}", run.summary);
            assert!(!run.patch.contains("+#define"), "{name} {standard}: {}", run.patch);
            let overloads = ["legacy::detail::Take(int)", "legacy::detail::Take(long)"];
            assert_eq!(pinned(&run), overloads, "{name} {standard}: {}", run.patch);
        }
    }
}

/// The third reader has the text in a string only, so nothing says what the
/// name denotes there.
#[test]
fn wp610_a_reader_with_the_text_in_a_string_only_is_not_overruled() {
    let header = format!("{}{TAKE}", header(BOX));
    let units = [
        "int other(); int text();
int main() { legacy::Box<int> b{1}; return EXPECT_TAKE(b) + other() + text() - 6; }\n",
        "int other() { return EXPECT_TAKE(legacy::Box<int>{1}); }\n",
        "#define TEXT\n//t.h\nint text() { return EXPECT_TAKE(1); }\n",
    ];
    for standard in STANDARDS {
        let stays = "legacy::Box; legacy::detail::Take; legacy::detail::Take";
        rejected("c.cpp", stays, &run("text", standard, &header, units, true));
        let run = run("text", standard, &header, units, false);
        assert_eq!(run.stop(), "base_verified", "{standard}: {:?}", run.summary);
        assert!(run.patch.is_empty(), "{standard}: {}", run.patch);
    }
}

/// STATED LIMITS, not wanted behaviour. The new text is right for both
/// readers, but only functions of one overload set may differ between them.
/// Here an `#if` declares entities of other kinds or in one header function.
#[test]
fn wp610_limit_readers_of_one_text_with_other_kinds_of_entities_stay() {
    let kinds = |other: &str, first: &str, last: &str| {
        header(&format!("#ifdef ALT\n{other}\n#else\n{first}\n#endif\n")) + last
    };
    let value = "#define VALUE() EXPECT(legacy::detail::Value";
    for (name, header, call, sum, stay, judged) in [
        (
            "type",
            kinds(
                "using Kind = long;",
                "struct Kind { int v; };",
                "#define SIZE() EXPECT(int(sizeof(legacy::detail::Kind)))\n",
            ),
            "SIZE()",
            12,
            ["Kind", "Kind"],
            ("b.cpp", "legacy::Box; legacy::detail::Kind; legacy::detail::Kind"),
        ),
        (
            "variable",
            kinds("enum { Value = 5 };", "inline int Value = 4;", &format!("{value})\n")),
            "VALUE()",
            9,
            ["(anonymous enum)", "Value"],
            ("m.cpp", "legacy::Box; legacy::detail::(anonymous enum); legacy::detail::Value"),
        ),
        (
            "function-object",
            kinds(
                "inline int Value() { return 5; }",
                "struct F { int operator()() const { return 4; } }; inline F Value;",
                &format!("{value}())\n"),
            ),
            "VALUE()",
            9,
            ["Value()", "Value"],
            (
                "m.cpp",
                "legacy::Box; legacy::detail::F; legacy::detail::Value; legacy::detail::Value()",
            ),
        ),
        (
            "header",
            kinds(
                "inline int Take(long) { return 4; }",
                "inline int Take(int) { return 3; }",
                "static int shared() { return EXPECT(legacy::detail::Take(1)); }\n",
            ),
            "shared()",
            7,
            ["Take(int)", "Take(long)"],
            ("b.cpp", BOX_AND_TAKE),
        ),
    ] {
        let main = format!("int other();\nint main() {{ return {call} + other() - {sum}; }}\n");
        let other = format!("#define ALT\n//t.h\nint other() {{ return {call}; }}\n");
        for standard in STANDARDS {
            let (reader, stays) = judged;
            rejected(reader, stays, &run(name, standard, &header, [&main, &other, ""], true));
            let run = run(name, standard, &header, [&main, &other, ""], false);
            // This one ends with the original image.
            let stop = if name == "function-object" { "base_verified" } else { "refusal_free" };
            assert_eq!(run.stop(), stop, "{name} {standard}: {:?}", run.summary);
            assert_eq!(run.patch.is_empty(), stop == "base_verified", "{name}: {}", run.patch);
            let stay = stay.map(|entity| format!("legacy::detail::{entity}"));
            assert_eq!(pinned(&run), stay, "{name} {standard}: {}", run.patch);
        }
    }
}

/// A STATED LIMIT. The call of one reader is in a template, so its overload
/// is known at the instantiation only.
#[test]
fn wp610_limit_a_dependent_call_beside_an_ordinary_one_stays() {
    let header = format!("{}{TAKE}", header(BOX));
    let units = [
        "int other();
int main() { legacy::Box<int> b{1}; return EXPECT_TAKE(b) + other() - 3; }\n",
        "template <class T> int g() { return EXPECT_TAKE(T{1}); }
int other() { return g<legacy::Box<int>>(); }\n",
        "",
    ];
    for standard in STANDARDS {
        // The conversions of the call in the template are a row of their own.
        let first = ["b.cpp: finding: Changed", "b.cpp: finding: DerivedChanged"];
        let engine = run("dependent", standard, &header, units, true);
        overloads_stay(&first, ["Take", "Take"], standard, &engine);
        let run = run("dependent", standard, &header, units, false);
        assert_eq!(run.stop(), "refusal_free", "{standard}: {:?}", run.summary);
        assert!(!run.patch.contains("+#define"), "{standard}: {}", run.patch);
        assert_eq!(run.side("stayers").len(), 2, "{standard}: {}", run.patch);
    }
}

/// The first pass moves everything that no policy keeps. A ladder that
/// judged one text twice pinned the macros here, and a second or a third
/// pass moved what they name.
#[test]
fn wp610_a_macro_blamed_for_one_text_only_moves_in_the_first_pass() {
    let reader = |shadow: &str, end: &str| {
        format!(
            "#include \"defs.h\"
namespace legacy {{ inline int* h(){{ return nullptr; }} }}
namespace sub {{ namespace acme {{ {shadow} }}
#include \"shared.h\"
}}
{end}"
        )
    };
    let once = "#define FUN ::legacy::f\nstatic int use(){ return FUN(legacy::h()); }\n";
    let twice = "#define FUN ::legacy::f
static int* use(){ return FUN(legacy::h()); }
#define LATE ::legacy::g
static int two(){ return LATE(legacy::f((int*)0)); }\n";
    let call = "namespace legacy { struct Arg {}; }
int foo(){ legacy::Arg a; return f(&a); }
int main(){ return foo() * 10 + sub::use(); }\n";
    let both = "namespace legacy { struct Arg {}; }
int foo(){ legacy::Arg a; return g(&a); }
int* bar(){ legacy::Arg a; return f(&a); }
int main(){ return foo() * 10 + sub::two() + (bar() != nullptr); }\n";
    let key = "namespace legacy { struct Key { int v; }; \
template<class T> int f(T*, Key* k = nullptr){ return k ? k->v : 2; } }\n";
    let plain = "namespace legacy { template<class T> int f(T*){ return 2; } }\n";
    let chain = "namespace legacy { template<class T> int* f(T*){ return nullptr; } }
namespace legacy { template<class T> int g(T*){ return 2; } }\n";
    let options = ["--site-ladders", "--passes", "3", "--no-old-spelling-aliases"];
    for (name, defs, shared, shadow, main, moved, forwarders) in [
        ("key", key, once, "int h();", call, 3, ["f"].as_slice()),
        ("plain", plain, once, "int h();", call, 2, &["f"]),
        ("chain", chain, twice, "int h(); int f(int*);", both, 3, &["f", "g"]),
    ] {
        let other = reader(shadow, "");
        let extra = [("defs.h", defs), ("shared.h", shared), ("b.cpp", &other)];
        for standard in STANDARDS {
            let tag = format!("wp610-once-{name}-{standard}");
            let main = reader("", main);
            let run =
                migrate_at(standard, &tag, &main, &extra, "stay legacy::Arg\n", &options, None);
            assert_eq!(run.code, 22, "{tag}");
            let states: Vec<_> =
                rows(&run.summary, "passes").iter().map(|p| get_str(p, "state").unwrap()).collect();
            assert_eq!(states, ["banked", "no_advance"], "{tag}");
            assert_eq!(run.side("movers").len(), moved, "{tag}: {}", run.patch);
            assert_eq!(run.side("stayers").len(), 1, "{tag}: {}", run.patch);
            for f in forwarders {
                let line = format!("namespace legacy {{ using ::acme::{f}; }}");
                assert_eq!(run.patch.matches(&line).count(), 1, "{tag}: {}", run.patch);
            }
        }
    }
}
