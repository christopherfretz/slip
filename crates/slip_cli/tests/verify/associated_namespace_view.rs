//! The namespaces of a lookup that found nothing to select, in a failed
//! substitution (`spec/digest.md` §2.5). A move puts `legacy` into `acme`, and
//! a dependency, or a declaration that stays, opens `acme` as well. If no
//! namespace of the lookup holds a function by the end of the unit, each is
//! written from the class that brings it. Else every one is written from its
//! own view, and the image is refused though it may be right.
//! `associated_namespace_refused` has the programs that need this.
//!
//! Every program states the value of its constant `value` before and after the
//! move. Clang and GCC 14 check both, so a program that is verified is a right
//! one and a wrong twin is one that changes its value.

use super::{Fixture, declare, get, image, oracle, proc, run_bounded, str_at};
use slip_model::digests::SCHEME;
use slip_model::hash::content_digest;
use std::collections::BTreeMap;
use std::io::Write as _;

/// `acme` declares something. `K<int>` needs an instantiation to know that
/// `hit(const K<int> &)` is not viable, and that defines `flag`.
const PRELUDE: &str = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
template <class A, class B> struct Two { };
template <template <class> class T> struct Templ { };
template <class T> struct Box { };
template <class T> struct Al { using type = T; };
namespace dep { template <class T> struct Vec { }; template <class A, class B> struct Pair { }; }
";
/// `X<T>::v` is 9 if `hit(T())` can be called, else 7.
const CHECK: &str = "template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(hit(T()))>::type> \
{ static constexpr int v = 9; };
";
/// The value is 50 if something defined `flag`.
const VALUE: &str = "constexpr int x = SCOPEX<TYPE>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
";

const EMPTY: &str = "namespace acme { }\n";
/// A candidate that does not fit, and shows in nothing.
const NO_FIT: &str = "namespace acme { struct Q { }; int hit(Q); }\n";
/// A candidate that does not fit, and trying it defines `flag`.
const SEEN: &str = "namespace acme { int hit(const K<int> &); }\n";
/// A candidate that fits.
const FITS: &str = "namespace acme { struct Any { template <class T> Any(const T &); }; \
                    int hit(Any); }\n";

/// What `slip verify` says of a program, and its value before and after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Expect {
    /// Verified. The value stays 7.
    Same,
    /// Verified by outcome. The value stays 7.
    Outcome,
    /// Refused for the failed substitution alone, though the value stays 7.
    Attempt,
    /// Refused for something else too, though the value stays 7.
    Refused,
    /// Refused, and the value goes from 7 to this one.
    Wrong(i32),
    /// Refused, and the value goes from 7 to this one with GCC. Clang's stays.
    WrongGcc(i32),
    /// Refused for this reason, and the value ends as this one.
    For(&'static str, i32),
}
use Expect::{Attempt, For, Outcome, Refused, Same, Wrong, WrongGcc};

#[derive(Clone)]
pub(super) struct Program {
    name: String,
    /// The dependency's header, `dep/<name>.h`.
    dep: String,
    before: String,
    after: String,
    expect: Expect,
}

/// The program that `legacy` moves in as a whole.
pub(super) fn moved(name: &str, dep: String, before: String, expect: Expect) -> Program {
    let after = before.replace("legacy", "acme");
    Program { name: name.to_owned(), dep, before, after, expect }
}

/// `source`, then the value of the check for `ty`.
fn checked(source: &str, ty: &str) -> String {
    format!("{source}\n{}", VALUE.replace("SCOPE", "").replace("TYPE", ty))
}

/// Compiles `<dir>/<name>.cpp` and compares its `value` with Clang and with
/// GCC. A program that has none is run.
fn assert_value(f: &Fixture, standard: &str, dir: &str, name: &str, values: [i32; 2]) {
    let text = std::fs::read_to_string(f.path(&format!("{dir}/{name}.cpp"))).unwrap();
    if !text.contains("constexpr int value") {
        let mut linkers = vec![oracle::oracle().link()];
        linkers.extend(gcc().map(|gcc| {
            // GCC looks for the linker on `PATH`.
            let mut gcc = gcc.command();
            gcc.env("PATH", std::env::var_os("PATH").unwrap());
            gcc
        }));
        for (mut compiler, value) in linkers.into_iter().zip(values) {
            compiler.current_dir(f.path(dir)).arg(format!("-std={standard}"));
            compiler.args(["-w", "-o", "program"]).arg(format!("{name}.cpp"));
            let out = run_bounded(compiler);
            assert_eq!(out.code(), Some(0), "{standard} {dir}/{name}: {}", out.stderr);
            let ran = run_bounded(proc::built(&f.path(dir).join("program")));
            assert_eq!(ran.code(), Some(value), "{standard} {dir}/{name}");
        }
        return;
    }
    let check = format!("{dir}/{name}.value.cc");
    let mut compilers = vec![oracle::oracle().compile()];
    compilers.extend(gcc().map(|gcc| gcc.command()));
    for (mut compiler, value) in compilers.into_iter().zip(values) {
        f.write(&check, &format!("#include \"{name}.cpp\"\nstatic_assert(value == {value});\n"));
        compiler.current_dir(f.path(dir)).arg(format!("-std={standard}"));
        compiler.args(["-w", "-fsyntax-only"]).arg(format!("{name}.value.cc"));
        let out = run_bounded(compiler);
        assert_eq!(out.code(), Some(0), "{standard} {dir}/{name}: {}", out.stderr);
    }
}

/// GCC 14, or `None` with a message that the test harness does not capture.
/// The gate has the compiler (`SLIP_REQUIRE_ALL=1`), so it fails there.
fn gcc() -> Option<oracle::Subject> {
    let found = oracle::find_subject(&["g++-14", "g++"]).filter(|gcc| {
        let out = gcc.command().arg("-dumpversion").output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().split('.').next() == Some("14")
    });
    if found.is_none() {
        let gate = std::env::var_os("SLIP_REQUIRE_ALL").is_some_and(|v| v == "1");
        assert!(!gate, "no g++ 14 on PATH (SLIP_REQUIRE_ALL=1)");
        let said = "\n*** SKIPPED: the values with GCC. No g++ 14 on PATH. ***\n";
        std::io::stderr().write_all(said.as_bytes()).unwrap();
    }
    found
}

/// What `slip verify` says of each program of one plan: `verified`,
/// `by outcome`, or its reasons with the number of keys.
fn verdicts(f: &Fixture, programs: &[Program], standard: &str, lines: &str) -> Vec<String> {
    let mut entries = Vec::new();
    for p in programs {
        let include = format!("#include \"dep/{}.h\"\n", p.name);
        f.both(&format!("dep/{}.h", p.name), &p.dep);
        f.write(&format!("s/{}.cpp", p.name), &(include.clone() + &p.before));
        f.write(&format!("post/{}.cpp", p.name), &(include + &p.after));
        let dir = f.path("s");
        entries.push(format!(
            "{{\"directory\": \"{}\", \"file\": \"{name}.cpp\", \
             \"command\": \"clang++ -std={standard} -c {name}.cpp\"}}",
            dir.display(),
            name = p.name
        ));
    }
    f.write("cdb.json", &format!("[\n{}\n]\n", entries.join(",\n")));
    f.write("rule.txt", &format!("relocate legacy => :: acme\n{lines}"));
    let plan = f.parse_with(&["--owned", "s", "--readonly", "s/dep"]);
    let mut paths = Vec::new();
    let mut args = image(f, &mut paths);
    let mut declaration = args.clone();
    declaration.extend(["--owned", "s", "--readonly", "s/dep"]);
    let declared = declare(f, &plan, "rule.txt", &declaration);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl", "--findings", "1000"]);
    let (_, report) = f.verify_report(&plan, &args);

    let list = |v: &super::Value, field: &str| {
        v.get(field).and_then(|v| v.as_array().map(<[_]>::to_vec)).unwrap_or_default()
    };
    let main = |v: &super::Value| str_at(v, "main").rsplit('/').next().unwrap().to_owned();
    let mut said = BTreeMap::new();
    for reader in list(&report, "not_verified") {
        let mut why: Vec<_> = list(&reader, "not_waived")
            .iter()
            .map(|r| format!("{} {}", str_at(r, "cause"), super::u64_at(r, "keys")))
            .collect();
        why.sort();
        said.insert(main(&reader), why.join(", "));
    }
    for reader in list(&report, "verified_by_outcome") {
        said.insert(main(&reader), "by outcome".to_owned());
    }
    assert_eq!(super::u64_at(get(&report, "observers"), "failed"), 0, "{report:?}");
    let verdict = |p: &Program| said.get(&format!("{}.cpp", p.name)).cloned();
    programs.iter().map(|p| verdict(p).unwrap_or_else(|| "verified".to_owned())).collect()
}

/// Checks the programs at each standard: their values, and what verify says.
fn check(name: &str, programs: &[Program], lines: &str) {
    check_at(&["c++20", "c++23"], name, programs, lines);
}

pub(super) fn check_at(standards: &[&str], name: &str, programs: &[Program], lines: &str) {
    let mut wrong = Vec::new();
    for &standard in standards {
        // `slip declare` reads at most 64 units.
        for (n, programs) in programs.chunks(64).enumerate() {
            let f = Fixture::new(&format!("associated-{name}-{standard}-{n}"));
            let verdicts = verdicts(&f, programs, standard, lines);
            for (p, said) in programs.iter().zip(verdicts) {
                let after = match p.expect {
                    Wrong(value) | For(_, value) => [value, value],
                    WrongGcc(value) => [7, value],
                    Same | Outcome | Attempt | Refused => [7, 7],
                };
                assert_value(&f, standard, "s", &p.name, [7, 7]);
                assert_value(&f, standard, "post", &p.name, after);
                let as_expected = match p.expect {
                    Same => said == "verified",
                    Outcome => said == "by outcome",
                    Attempt => said == "derived_changed 1",
                    For(reason, _) => said == reason,
                    Wrong(_) | WrongGcc(_) => said != "verified" && said != "by outcome",
                    Refused => !["verified", "by outcome", "derived_changed 1"].contains(&&*said),
                };
                if !as_expected {
                    wrong.push(format!("{standard} {}: {:?}, but {said}", p.name, p.expect));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The ways a class or an enumeration brings its namespace, with every
/// content of the dependency's `acme`. The right image is refused if `legacy`
/// holds a function, or if a class or a template of the global namespace brings
/// that one, which always counts as holding a function.
#[test]
fn a_namespace_is_written_from_the_class_that_brings_it() {
    let e = "namespace legacy { struct E { int v; }; }";
    let inner = |text: &str| format!("namespace legacy {{ {text} }}");
    let base = |text: &str| format!("struct Z {{ }};\n{e}\n{text}");
    let ways: [(&str, String, &str); 24] = [
        ("class", e.to_owned(), "legacy::E"),
        ("argument", e.to_owned(), "Two<legacy::E, int>"),
        ("dependency_argument", e.to_owned(), "dep::Vec<legacy::E>"),
        ("template_argument", inner("template <class T> struct E { };"), "Templ<legacy::E>"),
        ("base", base("struct D : legacy::E { };"), "D"),
        ("virtual_base", base("struct B : virtual legacy::E { };\nstruct D : B { };"), "D"),
        ("enclosing_class", inner("struct Out { struct E { int v; }; };"), "legacy::Out::E"),
        ("enumeration", inner("enum class E { a };"), "legacy::E"),
        ("opaque_enumeration", inner("enum E : int;"), "legacy::E"),
        ("nested_enumeration", inner("struct Out { enum E { a }; };"), "legacy::Out::E"),
        ("inline", inner("inline namespace v1 { struct E { int v; }; }"), "legacy::E"),
        ("friend", inner("struct E { int v; friend int other(E); };"), "legacy::E"),
        ("specialisation", inner("template <class T> struct E { };"), "legacy::E<int>"),
        (
            "member_of_specialisation",
            inner("template <class T> struct O { struct E { }; };"),
            "legacy::O<int>::E",
        ),
        ("pointer", e.to_owned(), "legacy::E *"),
        ("member_pointer", e.to_owned(), "int legacy::E::*"),
        ("function_pointer", e.to_owned(), "legacy::E (*)(int)"),
        ("array_pointer", e.to_owned(), "legacy::E (*)[3]"),
        (
            "nested_namespace",
            inner("namespace in { struct E { }; } struct E { };"),
            "Two<legacy::in::E, legacy::E>",
        ),
        (
            "local_class",
            inner("inline auto mk() { struct E { int v; }; return E{}; }")
                + "\nusing L = decltype(legacy::mk());",
            "L",
        ),
        ("dependency_alias", e.to_owned(), "typename Al<legacy::E>::type"),
        (
            "alias_template",
            inner("struct E { int v; }; template <class T> using A = Box<T>;"),
            "legacy::A<legacy::E>",
        ),
        // The class of the dependency brings `acme` too, before and after.
        ("both", e.to_owned(), "Two<legacy::E, acme::P>"),
        ("both_in_dependency", e.to_owned(), "dep::Pair<legacy::E, acme::P>"),
    ];
    let in_legacy = ["friend", "local_class"];
    let in_global = [
        "argument",
        "template_argument",
        "base",
        "virtual_base",
        "nested_namespace",
        "alias_template",
        "both",
    ];
    let mut programs = Vec::new();
    for (way, source, ty) in &ways {
        let function = in_legacy.contains(way) || in_global.contains(way);
        let empty = if function { Attempt } else { Same };
        let contents =
            [("empty", EMPTY, empty), ("no_fit", NO_FIT, Attempt), ("seen", SEEN, Wrong(50))];
        for (what, acme, expect) in contents {
            let class = "namespace acme { struct P { }; }\n";
            // `acme` was found before as well.
            let both = way.starts_with("both");
            if both && what != "empty" {
                continue;
            }
            let dep = format!("{PRELUDE}{}{acme}{CHECK}", if both { class } else { "" });
            programs.push(moved(&format!("{way}_{what}"), dep, checked(source, ty), expect));
        }
    }
    for (way, source, ty) in &ways[..3] {
        let dep = format!("{PRELUDE}{FITS}{CHECK}");
        programs.push(moved(&format!("{way}_fits"), dep, checked(source, ty), Wrong(9)));
    }
    check("bringers", &programs, "");
}

/// Two entities bring the namespace, and one of them stays. Or another class
/// brings `acme` after the move than brought `legacy` before. `Two` is global
/// and brings the global namespace, which counts as holding a function, so the
/// right image is refused too.
#[test]
fn another_class_that_brings_the_destination_is_a_difference() {
    let two = "namespace legacy { struct S { }; struct E { int v; }; }";
    let apart = "namespace legacy { struct S { }; }\nnamespace acme { struct E { int v; }; }";
    let mut programs = Vec::new();
    for (what, acme, expect) in [
        ("empty", EMPTY, Attempt),
        ("no_fit", NO_FIT, Attempt),
        ("seen", SEEN, Wrong(50)),
        ("fits", FITS, Wrong(9)),
    ] {
        programs.push(Program {
            name: format!("part_{what}"),
            dep: format!("{PRELUDE}{acme}{CHECK}"),
            before: checked(two, "Two<legacy::S, legacy::E>"),
            after: checked(apart, "Two<legacy::S, acme::E>"),
            expect,
        });
    }
    let e = "namespace legacy { struct E { int v; }; }";
    let moved_e = "namespace acme { struct E { int v; }; }";
    let swaps = [
        ("argument", (e, "Two<legacy::E, int>"), (moved_e, "Two<acme::P, int>")),
        ("order", (e, "Two<legacy::E, int>"), (moved_e, "Two<int, acme::E>")),
        (
            "base",
            ("namespace legacy { struct E { }; }\nstruct D : legacy::E { };", "D"),
            ("namespace acme { struct E { }; }\nstruct D : acme::P { };", "D"),
        ),
        (
            "alias",
            ("namespace legacy { struct E { }; using T = E; }", "legacy::T"),
            ("namespace acme { struct E { }; using T = P; }", "acme::T"),
        ),
    ];
    for (what, before, after) in swaps {
        for (acme, seen, expect) in [("", "empty", Refused), (SEEN, "seen", Wrong(50))] {
            programs.push(Program {
                name: format!("swap_{what}_{seen}"),
                dep: format!("{PRELUDE}namespace acme {{ struct P {{ }}; }}\n{acme}{CHECK}"),
                before: checked(before.0, before.1),
                after: checked(after.0, after.1),
                expect,
            });
        }
    }
    check("other-class", &programs, "kept legacy::S\n");
}

/// The candidates that are found and do not fit, by the way lookup found
/// them: in `legacy`, or `legacy` names them. A candidate that the lookup finds
/// in `legacy`, through a using-declaration too, moves with it, and the right
/// image is refused if a dependency opens `acme`. A qualified call without
/// template arguments is looked up where the template is defined, and one
/// through a using-directive finds the candidate in the other namespace.
#[test]
fn a_candidate_in_the_moved_namespace_keeps_its_own_view() {
    let found = "struct Q { }; int hit(Q);";
    let other = "namespace other { struct Q { }; int hit(Q); }\n";
    let e = "struct E { int v; };";
    // The check is in the dependency, in `legacy`, or it names `legacy::hit`.
    let adl = |text: String| (CHECK, checked(&text, "legacy::E"));
    let ordinary = |text: &str| {
        let value = VALUE.replace("SCOPE", "legacy::").replace("TYPE", "E");
        ("", format!("{e}\nnamespace legacy {{ {text}\n{CHECK}}}\n{value}"))
    };
    let qualified = |text: &str| {
        let check = CHECK.replace("hit(", "legacy::hit(");
        ("", format!("{e}\n{text}\n{check}{}", checked("", "E")))
    };
    let ways = [
        ("adl", adl(format!("namespace legacy {{ {found} {e} }}"))),
        (
            "adl_inline",
            adl(format!("namespace legacy {{ inline namespace v1 {{ {found} }} {e} }}")),
        ),
        (
            "adl_friend",
            adl("namespace legacy { struct Q { }; struct E { friend int hit(Q, E); }; }".to_owned()),
        ),
        ("adl_using", adl(format!("{other}namespace legacy {{ using other::hit; {e} }}"))),
        (
            "adl_inline_using",
            adl(format!(
                "{other}namespace legacy {{ inline namespace v1 {{ using other::hit; }} {e} }}"
            )),
        ),
        ("ordinary", ordinary(found)),
        ("ordinary_using", {
            let (dep, text) = ordinary("using other::hit;");
            (dep, format!("{other}{text}"))
        }),
        ("ordinary_directive", {
            let (dep, text) = ordinary("using namespace other;");
            (dep, format!("{other}{text}"))
        }),
        ("qualified", qualified(&format!("namespace legacy {{ {found} }}"))),
        (
            "qualified_inline",
            qualified(&format!("namespace legacy {{ inline namespace v1 {{ {found} }} }}")),
        ),
        ("qualified_using", qualified(&format!("{other}namespace legacy {{ using other::hit; }}"))),
        (
            "qualified_directive",
            qualified(&format!("{other}namespace legacy {{ using namespace other; }}")),
        ),
    ];
    let mut programs = Vec::new();
    for (way, (check, source)) in &ways {
        let function = way.starts_with("adl") || ["ordinary", "ordinary_using"].contains(way);
        let empty = if function { Attempt } else { Same };
        for (what, acme, expect) in
            [("alone", "", Same), ("empty", EMPTY, empty), ("seen", SEEN, Wrong(50))]
        {
            let dep = format!("{PRELUDE}{acme}{check}");
            programs.push(moved(&format!("{way}_{what}"), dep, source.clone(), expect));
        }
    }
    check("routes", &programs, "");
}

/// The same with an inline namespace that the dependency opens as well, and
/// with a template-id. A qualified call without template arguments records its
/// candidates where the template is defined; a template-id records them in the
/// failed substitution. The moved namespace holds a function in each, so the
/// right image is refused too.
#[test]
fn a_candidate_in_an_inline_namespace_keeps_the_view_of_the_namespace() {
    const E: &str = "struct E { int v; };";
    const INLINE: &str = "namespace acme { inline namespace v1 { } }\n";
    const INLINE_SEEN: &str =
        "namespace acme { inline namespace v1 { int hit(const K<int> &); } }\n";
    let found = "struct Q { }; int hit(Q);";
    let template = "struct Q { }; template <class T> int hit(Q);";
    let candidate = "template <class T> int hit(const K<int> &);";
    let inline = |text: &str| format!("namespace legacy {{ inline namespace v1 {{ {text} }}");
    let adl = checked(&format!("{} {E} }}", inline(found)), "legacy::E");
    let ordinary = {
        let value = VALUE.replace("SCOPE", "legacy::").replace("TYPE", "E");
        format!("{E}\n{}\n{CHECK}}}\n{value}", inline(found))
    };
    let template_id = |text: &str| {
        let check = CHECK.replace("hit(", "legacy::hit<T>(");
        format!("{E}\n{text}\n{check}{}", checked("", "E"))
    };
    let direct = template_id(&format!("namespace legacy {{ {template} }}"));
    let through = template_id(&format!("{} }}", inline(template)));
    let direct_seen = format!("namespace acme {{ {candidate} }}\n");
    let through_seen = format!("namespace acme {{ inline namespace v1 {{ {candidate} }} }}\n");
    let programs = [
        ("adl_empty", format!("{INLINE}{CHECK}"), &adl, Attempt),
        ("adl_seen", format!("{INLINE_SEEN}{CHECK}"), &adl, Wrong(50)),
        ("ordinary_empty", INLINE.to_owned(), &ordinary, Attempt),
        ("ordinary_seen", INLINE_SEEN.to_owned(), &ordinary, Wrong(50)),
        ("template_id_empty", EMPTY.to_owned(), &direct, Attempt),
        ("template_id_seen", direct_seen, &direct, Wrong(50)),
        ("template_id_inline_empty", INLINE.to_owned(), &through, Attempt),
        ("template_id_inline_seen", through_seen, &through, Wrong(50)),
    ]
    .map(|(name, dep, source, expect)| {
        moved(name, format!("{PRELUDE}{dep}"), source.clone(), expect)
    });
    check("inline", &programs, "");
}

/// `legacy` and the dependency's `acme` name the same function with a
/// using-declaration or a using-directive. A using-declaration of a function
/// puts one in the namespace, so the right image is refused too.
#[test]
fn a_using_declaration_is_not_mistaken_for_the_one_of_the_dependency() {
    let other =
        "namespace other { struct Q { }; int hit(Q); }\nnamespace acme { using other::hit; }\n";
    let one_more =
        "namespace more { int hit(const K<int> &); }\nnamespace acme { using more::hit; }\n";
    let e = "struct E { int v; };";
    let in_legacy = |name: &str| {
        let value = VALUE.replace("SCOPE", "legacy::").replace("TYPE", "E");
        format!("{e}\nnamespace legacy {{ {name}\n{CHECK}}}\n{value}")
    };
    let adl = |name: &str| checked(&format!("namespace legacy {{ {name} {e} }}"), "legacy::E");
    let declaration = "using other::hit;";
    let directive = "using namespace other;";
    let inline = "inline namespace v1 { using other::hit; }";
    // Whether both name it after the move, or the dependency alone.
    let ways = [
        ("adl", CHECK, adl(declaration), declaration, Attempt),
        ("adl_inline", CHECK, adl(inline), "using other::hit;", Attempt),
        ("ordinary", "", in_legacy(declaration), declaration, Attempt),
        ("ordinary_directive", "", in_legacy(directive), directive, Attempt),
    ];
    let mut programs = Vec::new();
    for (way, check, source, name, expect) in ways {
        let dep = format!("{PRELUDE}{other}{check}");
        programs.push(moved(&format!("{way}_both"), dep.clone(), source.clone(), expect));
        let after = source.replace("legacy", "acme").replace(name, "");
        let name = format!("{way}_dependency_alone");
        programs.push(Program { name, dep, before: source.clone(), after, expect: Refused });
        if way != "adl_inline" {
            let dep = format!("{PRELUDE}{}{one_more}{check}", other.replace("acme", "third"));
            programs.push(moved(&format!("{way}_seen"), dep, source, Wrong(50)));
        }
    }
    check("using", &programs, "");
}

/// A using-declaration that moves into the namespace its qualifier names. The
/// qualifier found the dependency's name, and not the using-declaration.
#[test]
fn a_name_imported_from_the_destination_moves_with_its_using_declaration() {
    let dep = "namespace acme { constexpr int pick(int) { return 7; } struct A { int v = 7; };
    inline namespace w { constexpr int deep(int) { return 7; } }
    struct B { constexpr int f(int) const { return 7; } }; }\n";
    let program =
        |(name, source): (&str, &str)| moved(name, dep.to_owned(), format!("{source}\n"), Same);
    let programs = [
        (
            "function",
            "namespace legacy { using ::acme::pick; }
namespace legacy { constexpr int g() { return pick(1); } }
constexpr int value = legacy::g();",
        ),
        (
            "relative",
            "namespace legacy { using acme::A; }
constexpr int value = legacy::A().v;",
        ),
        (
            "dependent",
            "namespace legacy { using ::acme::pick; }
namespace legacy { template <class T> constexpr int f(T x) { return pick(x); } }
constexpr int value = legacy::f(1);",
        ),
        (
            "in_inline",
            "namespace legacy { inline namespace v1 { using ::acme::pick; } }
constexpr int value = legacy::pick(1);",
        ),
        (
            "from_inline",
            "namespace legacy { using ::acme::deep; }
constexpr int value = legacy::deep(1);",
        ),
        (
            "in_class",
            "namespace legacy { struct D : ::acme::B { using B::f; }; }
constexpr int value = legacy::D().f(1);",
        ),
    ]
    .map(program);
    check_at(&["c++17", "c++20", "c++23"], "import", &programs, "");

    // A name found through another using-declaration of the namespace: the
    // shadow keeps the function and not the way to it, so its key has every
    // view of the namespace (`spec/digest.md` §3.4). A limit, not a fault.
    let own = "namespace acme { constexpr int far(int) { return 7; } }\n";
    let other = "namespace third { constexpr int far(int) { return 7; } }
namespace acme { using third::far; }\n";
    let refused = |name: &str, dep: &str, source: &str| {
        let value = "constexpr int value = legacy::far(1) + legacy::in::far(0) - 7;\n";
        moved(name, dep.to_owned(), format!("{source}\n{value}"), Refused)
    };
    let chains = [
        refused(
            "in_the_source",
            own,
            "namespace legacy { using ::acme::far; namespace in { using legacy::far; } }",
        ),
        refused(
            "in_the_dependency",
            other,
            "namespace legacy { using ::acme::far; namespace in { using ::third::far; } }",
        ),
    ];
    check_at(&["c++17", "c++20", "c++23"], "import-chain", &chains, "");
    let dep = "namespace acme { enum class N { a = 7 }; }\n".to_owned();
    let source =
        "namespace legacy { using enum ::acme::N; }\nconstexpr int value = int(legacy::a);\n";
    check("import-enum", &[moved("enumeration", dep, source.to_owned(), Same)], "");
}

/// The move changes what a using-declaration stands for.
#[test]
fn a_using_declaration_that_names_something_else_after_the_move_is_a_difference() {
    let pick = "namespace acme { constexpr int pick(int) { return 7; } }\n";
    let long = "namespace legacy { constexpr int pick(long) { return 9; } }\n";
    let program = |name: &str, dep: &str, source: String| {
        moved(name, dep.to_owned(), source + "\n", Wrong(9))
    };
    let mut programs = vec![
        program(
            "in_the_destination",
            pick,
            format!(
                "{long}namespace acme {{ using ::acme::pick; constexpr int r = pick(1L); }}
constexpr int value = acme::r;"
            ),
        ),
        program(
            "elsewhere",
            pick,
            format!(
                "{long}namespace third {{ using ::acme::pick; }}
constexpr int value = third::pick(1L);"
            ),
        ),
        program(
            "in_the_moved_namespace",
            pick,
            format!(
                "{long}namespace legacy {{ namespace in {{ using ::acme::pick; }} }}
constexpr int value = legacy::in::pick(1L);"
            ),
        ),
        program(
            "chain",
            pick,
            format!(
                "{long}namespace legacy {{ namespace in {{ using ::acme::pick; }} }}
namespace third {{ using legacy::in::pick; }}
constexpr int value = third::pick(1L);"
            ),
        ),
        program(
            "chain_in_the_dependency",
            "namespace third { constexpr int pick(int) { return 7; } }
namespace acme { using third::pick; }\n",
            format!(
                "{long}namespace legacy {{ namespace in {{ using ::acme::pick; }} }}
constexpr int value = legacy::in::pick(1L);"
            ),
        ),
        program(
            "in_class",
            "struct Z7 { constexpr int f(int) const { return 7; } };
struct Z9 { constexpr int f(int) const { return 9; } };
using N = Z7;
namespace acme { using N = Z9; }\n",
            "namespace legacy { struct D : Z7, Z9 { using N::f; }; }
constexpr int value = legacy::D().f(1);"
                .to_owned(),
        ),
    ];
    // The using-declaration stands for one overload fewer: it is before the
    // other one now.
    let import = "{ using ::acme::pick; constexpr int r = pick(1L); }\n";
    let own = "namespace acme { constexpr int pick(long) { return 7; } }\n";
    programs.push(Program {
        name: "one_fewer".to_owned(),
        dep: pick.replace('7', "9"),
        before: format!("{own}namespace legacy {import}constexpr int value = legacy::r;\n"),
        after: format!("namespace acme {import}{own}constexpr int value = acme::r;\n"),
        expect: Wrong(9),
    });
    check_at(&["c++17", "c++20", "c++23"], "redirected", &programs, "");
    let enumeration = program(
        "enumeration",
        "enum class N { a = 7 };\nnamespace acme { enum class N { a = 9 }; }\n",
        "namespace legacy { using enum N; }\nconstexpr int value = int(legacy::a);".to_owned(),
    );
    check("redirected-enum", &[enumeration], "");
}

/// The other substitutions that can fail. Such a one records its failure and
/// not the lookup, so a candidate that shows in nothing is no difference.
#[test]
fn the_other_kinds_of_failed_substitution_are_unchanged() {
    let none = "template <class T> constexpr int pick(...) { return 7; }
template <class T> struct X { static constexpr int v = pick<T>((T *)0); };\n";
    let kinds = [
        (
            "alias",
            "template <class T> using R = decltype(hit(T()));
template <class...> using vt = void;
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, vt<R<T>>> { static constexpr int v = 9; };\n"
                .to_owned(),
        ),
        (
            "function",
            "template <class T> constexpr int pick(T *, decltype(hit(T())) *) { return 9; }
template <class T> constexpr int pick(T *, ...) { return 7; }
template <class T> struct X { static constexpr int v = pick((T *)0, 0); };\n"
                .to_owned(),
        ),
        (
            "default_argument",
            "template <class T, class U = decltype(hit(T()))> constexpr int pick(T *) { return 9; }\n"
                .to_owned()
                + none,
        ),
        (
            "constant_argument",
            "template <class T, int = sizeof(hit(T()))> constexpr int pick(T *) { return 9; }\n"
                .to_owned()
                + none,
        ),
    ];
    let mut programs = Vec::new();
    for (kind, check) in &kinds {
        for (what, acme, expect) in [
            ("alone", "", Same),
            ("empty", EMPTY, Same),
            ("no_fit", NO_FIT, Same),
            ("seen", SEEN, Wrong(50)),
            ("fits", FITS, Wrong(9)),
        ] {
            let source = checked("namespace legacy { struct E { int v; }; }", "legacy::E");
            let dep = format!("{PRELUDE}{acme}{check}");
            programs.push(moved(&format!("{kind}_{what}"), dep, source, expect));
        }
    }
    check("kinds", &programs, "");
}

/// A lookup that selects something in a substitution that fails later. The
/// record names the selected function only. A candidate of `acme` that is
/// tried and lost is in no field, and trying it makes `St<int>::v` start
/// before `St<long>::v`. That the namespace is written from its own view is
/// the only difference, and it refuses the right programs with the wrong ones.
#[test]
fn a_lookup_that_selected_something_keeps_the_view_of_the_namespace() {
    const START: &str = "inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
template <class T> struct K2 { char c[&St<T *>::v ? 1 : 2]; };
int touch(...);
int touch(const K2<int> &);
template <class...> using vt = void;
template <int> struct N { using type = void; };
";
    const PARTIAL: &str =
        "template <class T, class U = void> struct X { static constexpr int v = 7; };\n";
    const PICK: &str = "template <class T> constexpr int pick(...) { return 7; }
template <class T> struct X { static constexpr int v = pick<T>((T *)0); };\n";
    const LOST: &str = "namespace acme { int touch(const K<int> &); }\n";
    const FAILED: &str = "unaccounted substitution/unaccounted 1";
    const CHECK: &str = "unaccounted substitution/row-unresolved 1";
    let kinds = [
        (
            "partial",
            PARTIAL,
            "template <class T> struct X<T, vt<decltype(touch(T())), typename T::nope>> \
             { static constexpr int v = 9; };\n",
            FAILED,
        ),
        (
            "partial_size",
            PARTIAL,
            "template <class T> struct X<T, typename N<sizeof(touch(T())) + \
             sizeof(typename T::nope)>::type> { static constexpr int v = 9; };\n",
            FAILED,
        ),
        (
            "function",
            "template <class T, class = decltype(touch(T())), class = typename T::nope> \
             constexpr int pick(T *) { return 9; }\n",
            PICK,
            FAILED,
        ),
        (
            "constant_argument",
            "template <class T, int = sizeof(touch(T())), class = typename T::nope> \
             constexpr int pick(T *) { return 9; }\n",
            PICK,
            FAILED,
        ),
        (
            "return_type",
            "template <class T> constexpr auto pick(T *) \
             -> decltype(touch(T()), typename T::nope(), 0) { return 9; }\n",
            PICK,
            FAILED,
        ),
        (
            "alias",
            "template <class T> using R = decltype(touch(T()), typename T::nope());
template <class T, class U = void> struct X { static constexpr int v = 7; };\n",
            "template <class T> struct X<T, vt<R<T>>> { static constexpr int v = 9; };\n",
            FAILED,
        ),
        (
            "concept",
            "template <class T> concept C = requires (T t) { touch(t); typename T::nope; };\n",
            "template <class T> struct X { static constexpr int v = C<T> ? 9 : 7; };\n",
            CHECK,
        ),
    ];
    let source = "namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
int *b = &St<long>::v;
int *a = &St<int>::v;
int z = sizeof(K<int>);
int main() { return x == 7 ? n : 9; }
";
    let (mut opened, mut stays) = (Vec::new(), Vec::new());
    for (kind, first, second, reason) in kinds {
        for (what, acme, value) in [("empty", EMPTY, 7), ("no_fit", NO_FIT, 7), ("lost", LOST, 50)]
        {
            let acme = acme.replace("hit", "touch");
            let dep = format!("{START}{acme}{first}{second}");
            let name = format!("{kind}_{what}");
            opened.push(moved(&name, dep, source.to_owned(), For(reason, value)));
            // The same from a declaration that stays.
            let acme = acme.replace("{ }", "{ struct R { }; }");
            let dep = format!("{START}{first}{second}");
            stays.push(moved(&name, dep, acme + source, For(reason, value)));
        }
        let expect = if reason == CHECK { For(reason, 7) } else { Outcome };
        let dep = format!("{START}{first}{second}");
        opened.push(moved(&format!("{kind}_alone"), dep, source.to_owned(), expect));
    }
    check("selected", &opened, "");
    check("selected-stays", &stays, "enumerate\n");
}

/// The destination is open in the owned sources already. If `legacy` holds a
/// function that the lookup finds, the right image is refused.
#[test]
fn a_declaration_that_stays_in_the_destination_is_no_difference() {
    let e = "struct E { int v; };";
    let found = "struct Q { }; int hit(Q);";
    let other = "namespace other { struct Q { }; int hit(Q); }";
    let adl = |text: &str| (CHECK, checked(text, "legacy::E"));
    let qualified = |text: &str| {
        let check = CHECK.replace("hit(", "legacy::hit(");
        ("", format!("{e}\n{text}\n{check}{}", checked("", "E")))
    };
    let ways = [
        ("class", adl(&format!("namespace legacy {{ {e} }}"))),
        ("adl", adl(&format!("namespace legacy {{ {found} {e} }}"))),
        ("adl_using", adl(&format!("{other}\nnamespace legacy {{ using other::hit; {e} }}"))),
        ("qualified", qualified(&format!("namespace legacy {{ {found} }}"))),
        (
            "qualified_inline",
            qualified(&format!("namespace legacy {{ inline namespace v1 {{ {found} }} }}")),
        ),
    ];
    let mut programs = Vec::new();
    for (way, (check, source)) in &ways {
        let stays = if way.starts_with("adl") { Attempt } else { Same };
        for (what, acme, expect) in
            [("stays", "namespace acme { struct R { }; }\n", stays), ("seen", SEEN, Wrong(50))]
        {
            let dep = format!("{PRELUDE}{check}");
            let source = format!("{acme}{source}");
            programs.push(moved(&format!("{way}_{what}"), dep, source, expect));
        }
    }
    let dep = format!("{PRELUDE}{CHECK}");
    // Another class than `Q`: the programs are one plan, and `legacy::Q` of the
    // others moves to `acme::Q`.
    let no_fit = "namespace acme { struct P { }; int hit(P); }\n";
    programs.push(moved("class_no_fit", dep, format!("{no_fit}{}", ways[0].1.1), Attempt));
    check("stays", &programs, "enumerate\n");
}

/// The programs in which the missing rule was found. A check of a concept is
/// refused for its unresolved row, whatever the view.
#[test]
fn a_comparison_and_a_call_that_find_nothing_verify() {
    let source = "namespace legacy { struct E { int v; }; }
constexpr int value = X<legacy::E>::v;
int main() { return value; }
";
    let candidates = "namespace acme { struct Q { }; int hit(Q); bool operator==(Q, Q); }\n";
    let mut programs = Vec::new();
    for (what, expression) in [("call", "hit(T())"), ("comparison", "T() == T()")] {
        for (how, acme, expect) in [
            ("empty", EMPTY.to_owned(), Same),
            ("both", format!("namespace legacy {{ }}\n{EMPTY}"), Same),
            ("candidate", candidates.to_owned(), Attempt),
        ] {
            let dep = acme + &CHECK.replace("hit(T())", expression);
            programs.push(moved(&format!("{what}_{how}"), dep, source.to_owned(), expect));
        }
    }
    let concept = format!("{EMPTY}template <class T> concept C = requires (T t) {{ t == t; }};\n");
    let source = "namespace legacy { struct E { int v; }; }
constexpr int value = C<legacy::E> ? 9 : 7;
int main() { return value; }
";
    let refused = For("unaccounted substitution/row-unresolved 1", 7);
    programs.push(moved("concept", concept, source.to_owned(), refused));
    check("found", &programs, "");
}

/// The qualifier of a name that is left unresolved writes every view of its
/// namespace when the function came through a using-declaration: its found
/// set does not keep the shadow (`spec/digest.md` §3.4, case 3). So this
/// right program is refused when a dependency opens `acme`.
#[test]
fn the_qualifier_of_an_unresolved_name_through_a_using_declaration_is_refused() {
    let source = "namespace other { template <class T> constexpr int g(T t) { return t.v; } }
namespace legacy { using other::g; struct E { int v; }; }
template <class T> constexpr int h(T t) { return legacy::g(t); }
constexpr int value = h(legacy::E{7});
int main() { return value; }
";
    let programs = [
        moved("alone", String::new(), source.to_owned(), Same),
        moved("empty", EMPTY.to_owned(), source.to_owned(), For("changed 1", 7)),
    ];
    check("unresolved", &programs, "");
}

/// A store of an older scheme wrote the namespace from its own view, so
/// nothing is compared with it (`spec/digest.md` §11).
#[test]
fn a_store_of_the_older_scheme_is_refused() {
    let f = Fixture::new("associated-older-scheme");
    f.both("dep/d.h", &format!("{PRELUDE}{EMPTY}{CHECK}"));
    let source = checked("namespace legacy { struct E { int v; }; }", "legacy::E");
    let source = format!("#include \"dep/d.h\"\n{source}");
    f.write("s/a.cpp", &source);
    f.write("post/a.cpp", &source.replace("legacy", "acme"));
    f.db(&["a.cpp"]);
    let plan = f.parse_with(&["--owned", "s", "--readonly", "s/dep"]);
    f.write("rule.txt", "relocate legacy => :: acme\n");
    let mut paths = Vec::new();
    let mut args = image(&f, &mut paths);
    let mut declaration = args.clone();
    declaration.extend(["--owned", "s", "--readonly", "s/dep"]);
    let out = declare(&f, &plan, "rule.txt", &declaration);
    assert_eq!(out.code(), Some(0), "{out:?}");
    args.extend(["--declared", "d.decl"]);

    let (observer, _) = f.observers(&plan)[0].clone();
    let path = f.shard_path(&plan, "map", 0, &observer);
    let written = std::fs::read(&path).unwrap();
    // The writer has one version, so the number is changed in the bytes. The
    // digest of the unit follows it.
    let digests = f.shard(&plan, "map", 0, &observer).0.digests.unwrap();
    let mut head = vec![u8::try_from(SCHEME).unwrap()];
    head.extend(digests.tu.0);
    let at = written.windows(head.len()).position(|w| w == head).unwrap();
    for (scheme, code, verdict) in [(SCHEME, 0, "verdict verified"), (4, 4, "verdict incomplete")] {
        let mut bytes = written.clone();
        bytes[at] = u8::try_from(scheme).unwrap();
        // The last 32 bytes are the digest of the others.
        let end = bytes.len() - 32;
        let trailer = content_digest(&bytes[..end]);
        bytes[end..].copy_from_slice(trailer.as_bytes());
        std::fs::write(&path, bytes).unwrap();
        let out = f.verify(&plan, &args);
        assert_eq!((out.code(), out.last_line()), (Some(code), verdict), "{scheme}: {out:?}");
        assert_eq!(out.stderr.contains("unknown digest scheme"), scheme != SCHEME, "{out:?}");
    }
}

/// WRONG IMAGES that this change starts to accept. Main (22aec6aaec) refuses
/// each: its attempt differs by the own view of the read-only `acme`. No
/// program may be verified, by outcome or strictly.
#[test]
fn zz_wrong_images_that_main_refuses() {
    let e = "namespace legacy { struct E { int v; }; }\n";
    let later = |name: &str, dep: &str, use_: &str| {
        let any = "struct Any { template <class T> constexpr Any(const T &) { } };\n";
        moved(
            name,
            format!(
                "#ifndef SECOND\n{PRELUDE}{any}{CHECK}{dep}#else\nnamespace acme {{ int hit(Any); }}\n#endif\n"
            ),
            format!(
                "{e}int run() {{ return {use_}; }}\n#define SECOND\n#include \"dep/{name}.h\"\n\
                 int main() {{ return run(); }}\n"
            ),
            Wrong(9),
        )
    };
    let failed = |name: &str, what: &str| {
        let check = CHECK.replace("hit(T())", what);
        let before = checked(e, "legacy::E");
        moved(name, format!("{PRELUDE}int sink(...);\n{SEEN}{check}"), before, Wrong(50))
    };
    // 2^18 paths of using-directives: Kiln gives the row no route and clears
    // ROUTES_COMPLETE.
    let mut dia = String::from("namespace z { struct Q { }; int hit(Q); }\n");
    dia += "namespace a18 { using namespace z; } namespace b18 { using namespace z; }\n";
    for i in (0..18).rev() {
        let next = format!("{{ using namespace a{0}; using namespace b{0}; }}", i + 1);
        dia += &format!("namespace a{i} {next} namespace b{i} {next}\n");
    }
    dia += "using namespace a0; using namespace b0;\n";
    let weak = "extern \"C\" [[gnu::weak]] int probe();
template <class T> struct W { friend int probe() { return 1; } };
namespace acme { int hit(const W<int> &); }\n";
    let programs = [
        // GCC 13 and 14 go from 7 to 9, Clang 19 stays at 7: GCC instantiates
        // the constexpr function at the end of the unit, where `acme::hit` is
        // declared.
        later(
            "later_function",
            "template <class T> constexpr int f(T) { return X<T>::v; }\n",
            "f(legacy::E{})",
        ),
        later(
            "later_member",
            "template <class T> struct S { constexpr int f() const { return X<T>::v; } };\n",
            "S<legacy::E>{}.f()",
        ),
        // GCC 13 and 14 go from 7 to 50, Clang 19 stays at 7: GCC looks `hit`
        // up although `miss` found nothing.
        failed("failed_plus", "miss(T()) + hit(T())"),
        failed("failed_equal", "(T() == T()) + hit(T())"),
        // Clang 19, GCC 13 and GCC 14 go from 7 to 50.
        moved(
            "incomplete_routes",
            format!("{PRELUDE}{dia}{weak}{CHECK}"),
            format!(
                "{e}constexpr int x = X<legacy::E>::v;\n\
                 int main() {{ int (*volatile p)() = probe; return p ? 50 : 7; }}\n"
            ),
            Wrong(50),
        ),
    ];
    let mut accepted = Vec::new();
    for standard in ["c++17", "c++20", "c++23"] {
        let f = Fixture::new(&format!("zz-associated-wrong-{standard}"));
        for (p, said) in programs.iter().zip(verdicts(&f, &programs, standard, "")) {
            if said == "verified" || said == "by outcome" {
                accepted.push(format!("{standard} {}: {said}", p.name));
            }
        }
    }
    assert!(accepted.is_empty(), "{accepted:#?}");
}

/// WRONG IMAGES, main refuses each. The function is in the namespace that the
/// class leaves, and a dependency declares it there. GCC 13 and 14 find it
/// before the move and not after it: the value goes from 50 to 7 for the
/// operands and from 9 to 7 for the later declarations. Clang's stays 7.
#[test]
fn zz_wrong_images_with_a_function_in_the_source_namespace() {
    let e = "namespace legacy { struct E { int v; }; }\n";
    let seen = "namespace legacy { int hit(const K<int> &); }\nnamespace acme { }\n";
    let using = "namespace more { int hit(const K<int> &); }
namespace legacy { using more::hit; }\nnamespace acme { }\n";
    let failed = |name: &str, dep: &str, what: &str| {
        let check = CHECK.replace("hit(T())", what);
        let dep = format!("{PRELUDE}{dep}{check}");
        moved(name, dep, checked(e, "legacy::E"), Wrong(7))
    };
    let later = |name: &str, what: &str, function: &str| {
        let check = CHECK.replace("hit(T())", what);
        let dep = format!(
            "#ifndef SECOND\n{PRELUDE}namespace acme {{ }}
struct Any {{ template <class T> constexpr Any(const T &) {{ }} }};
{check}template <class T> constexpr int f(T) {{ return X<T>::v; }}
#else\nnamespace legacy {{ {function} }}\n#endif\n"
        );
        let source = format!(
            "{e}int run() {{ return f(legacy::E{{}}); }}\n#define SECOND
#include \"dep/{name}.h\"\nint main() {{ return run(); }}\n"
        );
        moved(name, dep, source, Wrong(7))
    };
    let programs = [
        failed("source_sum", seen, "miss(T()) + hit(T())"),
        failed("source_comparison", seen, "(T() == T()) + hit(T())"),
        failed("source_using", using, "miss(T()) + hit(T())"),
        later("source_later", "hit(T())", "int hit(Any);"),
        later("source_later_comparison", "T() == T()", "bool operator==(Any, Any);"),
    ];
    let mut accepted = Vec::new();
    for standard in ["c++17", "c++20", "c++23"] {
        let f = Fixture::new(&format!("zz-associated-source-{standard}"));
        for (p, said) in programs.iter().zip(verdicts(&f, &programs, standard, "")) {
            if said == "verified" || said == "by outcome" {
                accepted.push(format!("{standard} {}: {said}", p.name));
            }
        }
    }
    assert!(accepted.is_empty(), "{accepted:#?}");
}

/// Passes. A function template that a using-declaration brings behind the
/// lookup: the only test that needs function templates counted.
#[test]
fn zz_a_using_declaration_of_a_function_template_is_refused() {
    let dep = format!(
        "#ifndef SECOND\n{PRELUDE}{CHECK}
template <class T> constexpr int f(T) {{ return X<T>::v; }}
#else\nnamespace more {{ template <class U> int hit(U); }}
namespace acme {{ using more::hit; }}\n#endif\n"
    );
    let source = "namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }\n#define SECOND
#include \"dep/using_template.h\"\nint main() { return run(); }\n";
    for standard in ["c++17", "c++20", "c++23"] {
        let f = Fixture::new(&format!("zz-associated-using-template-{standard}"));
        let program = [moved("using_template", dep.clone(), source.to_owned(), Wrong(9))];
        let said = verdicts(&f, &program, standard, "");
        assert_eq!(said, ["derived_changed 1"], "{standard}");
    }
}

/// RIGHT IMAGES that are refused: `acme` has no function and no function
/// template as a member, only a class that has one.
#[test]
fn zz_a_member_template_of_a_class_is_no_function_of_the_namespace() {
    let programs = [
        ("member", "struct Y { int get(); };"),
        ("member_template", "struct Y { template <class U> int get(U); };"),
        ("constructor_template", "struct Y { template <class U> Y(const U &); };"),
    ]
    .map(|(name, class)| {
        let dep = format!("{PRELUDE}namespace acme {{ {class} }}\n{CHECK}");
        let e = "namespace legacy { struct E { int v; }; }\n";
        moved(name, dep, checked(e, "legacy::E"), Same)
    });
    for standard in ["c++17", "c++20", "c++23"] {
        let f = Fixture::new(&format!("zz-associated-member-template-{standard}"));
        let said = verdicts(&f, &programs, standard, "");
        assert!(said.iter().all(|v| v == "verified"), "{standard}: {said:?}");
    }
}
