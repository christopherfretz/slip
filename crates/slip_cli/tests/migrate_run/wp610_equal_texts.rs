//! WP-610. Two readers of one macro can take different entities by the same
//! text. A ladder has that text once, and each reader is judged on what it
//! selected itself.
use super::refused::{TEXTS, refused_for};
use super::wp463_ladders::{report, rows};
use super::wp571_split::{Run, migrate_at};
use super::wp636_stays::{answered, answered_beside_texts, causes, same_value};
use super::*;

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

/// The judged control rejected an image in which `main` selects another entity.
/// Then the entities `stays` that the text names stay, and nothing else. What it
/// publishes leaves the text as it was and returns 0.
/// `texts` are the readers whose compiled texts changed in that image.
fn rejected(standard: &str, (main, texts): (&str, &[&str]), stays: &[&str], run: &Run) {
    let first = format!("{main}: finding: Changed");
    let stays: Vec<_> = stays.iter().map(|name| format!("refuted_name: {name}")).collect();
    let of = (&*run.root, &run.summary);
    answered_beside_texts(of, (&[&first], texts), "refusal_free", &[&stays.join("; ")]);
    assert!(!run.patch.contains("+#define"), "{}", run.patch);
    same_value(standard, &run.root, &run.summary, 0);
}

const TAKES: [&str; 2] = ["legacy::detail::Take(int)", "legacy::detail::Take(long)"];

#[test]
fn wp610_readers_that_select_different_overloads_agree_on_one_text() {
    let refused = refused_for(TEXTS);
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
    refused.runs(18);
}

/// The new text gives one reader another overload, or none. The ladder loop and
/// the judged control (WP-884) keep the overloads that the macro names.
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
            let reader: (_, &[_]) = match name {
                "third" => ("c.cpp", &["b.cpp", "m.cpp"]),
                "no-string" => ("b.cpp", &[]),
                _ => ("b.cpp", &["m.cpp"]),
            };
            rejected(standard, reader, &TAKES, &run(name, standard, &header, units, true));
            let run = run(name, standard, &header, units, false);
            assert_eq!(run.stop(), "refusal_free", "{name} {standard}: {:?}", run.summary);
            assert!(!run.patch.contains("+#define"), "{name} {standard}: {}", run.patch);
            assert_eq!(pinned(&run), TAKES, "{name} {standard}: {}", run.patch);
        }
    }
}

/// The third reader has the text in a string only, so nothing says what the
/// name denotes there.
#[test]
fn wp610_a_reader_with_the_text_in_a_string_only_is_not_overruled() {
    let refused = refused_for(TEXTS);
    let header = format!("{}{TAKE}", header(BOX));
    let units = [
        "int other(); int text();
int main() { legacy::Box<int> b{1}; return EXPECT_TAKE(b) + other() + text() - 6; }\n",
        "int other() { return EXPECT_TAKE(legacy::Box<int>{1}); }\n",
        "#define TEXT\n//t.h\nint text() { return EXPECT_TAKE(1); }\n",
    ];
    for standard in STANDARDS {
        let stays = "finding: Changed: all that c.cpp reads: \
                     legacy::Box; legacy::detail::Take; legacy::detail::Take";
        let engine = run("text", standard, &header, units, true);
        let first = ["c.cpp: finding: Changed"];
        answered(&engine.root, &engine.summary, &first, "base_verified", &[stays]);
        let run = run("text", standard, &header, units, false);
        assert_eq!(run.stop(), "base_verified", "{standard}: {:?}", run.summary);
        assert!(run.patch.is_empty(), "{standard}: {}", run.patch);
    }
    refused.runs(3);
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
            ("b.cpp", &["legacy::detail::Kind", "legacy::detail::Kind"][..]),
        ),
        (
            "variable",
            kinds("enum { Value = 5 };", "inline int Value = 4;", &format!("{value})\n")),
            "VALUE()",
            9,
            ["(anonymous enum)", "Value"],
            ("m.cpp", &["legacy::detail::(anonymous enum)", "legacy::detail::Value"]),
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
            ("m.cpp", &["legacy::detail::Value", "legacy::detail::Value()"]),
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
            ("b.cpp", &TAKES),
        ),
    ] {
        let main = format!("int other();\nint main() {{ return {call} + other() - {sum}; }}\n");
        let other = format!("#define ALT\n//t.h\nint other() {{ return {call}; }}\n");
        for standard in STANDARDS {
            let (reader, stays) = judged;
            let reader = (reader, &[if reader == "m.cpp" { "b.cpp" } else { "m.cpp" }][..]);
            let engine = run(name, standard, &header, [&main, &other, ""], true);
            if name == "function-object" {
                // Nothing else moves.
                let kept = stays.iter().map(|name| format!("refuted_name: {name}"));
                let kept = kept.collect::<Vec<_>>().join("; ");
                assert_eq!(causes(&engine.root, &engine.summary), [kept], "{standard}");
                assert_eq!((engine.stop(), &*engine.patch), ("base_verified", ""), "{standard}");
            } else {
                rejected(standard, reader, stays, &engine);
            }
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
        let stays = "refuted_name: legacy::detail::Take; refuted_name: legacy::detail::Take";
        let engine = run("dependent", standard, &header, units, true);
        let of = (&*engine.root, &engine.summary);
        answered_beside_texts(of, (&first, &["m.cpp"]), "refusal_free", &[stays]);
        same_value(standard, &engine.root, &engine.summary, 0);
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
