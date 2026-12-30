//! WP-998, `spec/landed/edits/WP-998.md` §5 to §7: a dependent name in the
//! rename of a namespace, and the rename under the records of a fresh name.
//!
//! `@` marks a place as in `wp998.rs`. Each program prints its value, and the
//! written one must print the same.
use super::wp957::{COMPARE, report};
use super::wp998::{F, File, NEW, OLD, P1, STD, image, rename, rename_within, tree_with, units};
use super::{Out, Tree, last_state, oracle, proc, run_bounded};

use slip_model::json::Value;
use std::time::Duration;

const PRINT: &str = "#include <cstdio>\n";

fn text(parts: &[&str]) -> &'static str {
    Box::leak(parts.concat().into_boxed_str())
}

/// A program of `F` and one source: `before` its include, `body` after it, and
/// a `main` that prints `value`.
fn program(before: &str, body: &str, value: &str) -> Vec<File> {
    let main = format!("int main() {{ std::printf(\"%d\\n\", int({value})); }}\n");
    vec![F, ("src/a.cpp", text(&[PRINT, before, "#include \"src/f.h\"\n", body, &main]))]
}

/// What the program of the tree prints.
fn value(t: &Tree, name: &str, files: &[File], flags: &str) -> String {
    let mut c = oracle::oracle().link();
    c.env("TMPDIR", t.path("")).current_dir(t.path(""));
    c.args([STD, "-I.", "-w", "-o", "m"]).args(flags.split_whitespace()).args(units(files));
    let out = run_bounded(c);
    assert_eq!(out.code(), Some(0), "{name}: {out:?}");
    let ran = run_bounded(proc::built(&t.path("m")));
    assert_eq!(ran.code(), Some(0), "{name}: {ran:?}");
    ran.stdout
}

/// `<chrono>` takes minutes on a loaded machine with a debug build. The bound
/// is for a run that hangs.
const SLOW: Duration = Duration::from_mins(15);

/// The rename writes the marked places and no other, ends in `state`, and the
/// program keeps its value, which is given back.
#[track_caller]
fn kept(name: &str, files: &[File], flags: &str, more: &[&str], state: &str) -> (Tree, String) {
    let t = tree_with(name, files, flags);
    let before = value(&t, name, files, flags);
    let out = rename_within(SLOW, &t, NEW, &[&["--report", "report.json"], more].concat());
    assert_eq!(last_state(&out), Some(state), "{name}: {out:?}");
    assert_eq!(out.code(), Some(0), "{name}: {out:?}");
    for (path, text) in files {
        assert_eq!(t.read(path), image(text, NEW), "{name}: {path}");
    }
    assert_eq!(value(&t, name, files, flags), before, "{name}");
    (t, before)
}

/// Status 1, `state`, each of `lines`, and nothing is written.
#[track_caller]
fn left(name: &str, files: &[File], state: &str, lines: &[&str]) -> (Tree, Out) {
    let t = tree_with(name, files, "");
    value(&t, name, files, "");
    std::fs::remove_file(t.path("m")).unwrap();
    let out = rename(&t, &["--report", "report.json"]);
    assert_eq!(last_state(&out), Some(state), "{name}: {out:?}");
    for line in lines {
        assert!(out.has_line(line), "{name}: no line `{line}`: {out:?}");
    }
    assert_eq!(out.code(), Some(1), "{name}: {out:?}");
    assert!(!out.has_line("written "), "{name}: {out:?}");
    for (path, text) in files {
        assert_eq!(t.read(path), image(text, OLD), "{name}: {path}");
    }
    (t, out)
}

/// State, reason and name of each condition of the report's one reader.
#[track_caller]
fn conditions(t: &Tree) -> [[String; 3]; 4] {
    let report = report(t);
    let rows = report.get("fresh_name").and_then(Value::as_array).unwrap();
    assert_eq!(rows.len(), 1);
    ["n1", "n2", "n3", "records"].map(|word| {
        let c = rows[0].get(word).unwrap();
        ["state", "why", "name"].map(|m| c.get(m).and_then(Value::as_str).unwrap_or("").to_owned())
    })
}

#[track_caller]
fn all_hold(name: &str, t: &Tree) {
    for c in conditions(t) {
        assert_eq!(c, ["holds", "", ""], "{name}");
    }
}

// ---- A dependent name is not the namespace (§5) ----

/// P1 with `line` in its source: verified, and the line stays as it is but
/// for a marked place.
#[track_caller]
fn p1_with(name: &str, line: &str) {
    let mut files = P1.to_vec();
    let main = "int main() { return ";
    let printed = files[3].1.replace(main, "int main() { std::printf(\"%d\\n\", ");
    let printed = printed.replace("- 7; }", "- 7); }");
    files[3].1 = text(&[PRINT, &printed, line, "\n"]);
    let (_, value) = kept(name, &files, "", &["--free-in", "acme"], "verified");
    assert_eq!(value, "0\n", "{name}");
}

#[test]
fn wp998_a_dependent_call_qualified_by_another_namespace() {
    p1_with("dep-acme", "template <class T> int show(T v) { return acme::format(v); }");
}

#[test]
fn wp998_a_dependent_call() {
    p1_with("dep-call", "template <class T> int show(T v) { return format(v); }");
}

#[test]
fn wp998_a_member_of_a_dependent_object() {
    p1_with("dep-member", "template <class T> int show(T t) { return t.format(); }");
}

#[test]
fn wp998_a_member_of_a_template_parameter() {
    p1_with("dep-qualified", "template <class T> int show(T) { return T::format(); }");
}

#[test]
fn wp998_a_dependent_qualifier() {
    p1_with("dep-qualifier", "template <class T> int show(T) { return T::format::v; }");
}

#[test]
fn wp998_a_dependent_base() {
    p1_with("dep-base", "template <class T> struct D : T::format {};");
}

#[test]
fn wp998_a_dependent_using_declaration() {
    p1_with("dep-using", "template <class T> struct D : T { using T::format; };");
}

/// The qualifier of the call is the namespace, and is renamed.
#[test]
fn wp998_a_dependent_call_qualified_by_the_namespace() {
    p1_with(
        "dep-take",
        "namespace legacy { namespace @ { template <class T> int take(T t) { return t; } } }\n\
         template <class T> int show(T t) { return legacy::@::take(t); }",
    );
}

// ---- The member before `<` (§6) ----

const OUTER: &str = "template <int N> struct format {};\n\
     struct I { int format = 0; int operator()(int) { return 0; } };\n";

/// `g(I{}, 0)` is true when `expr` is a comparison, and 5 when it is not one.
fn asks(expr: &str) -> String {
    format!(
        "namespace legacy {{ template <class T> auto g(T t, int) -> decltype({expr}) \
         {{ return true; }} template <class T> int g(T, long) {{ return 5; }} }}\n"
    )
}

const ASKED: &str = "legacy::g(I{}, 0) + legacy::@::width()";

const LESS: &str = "refusal site_refused unsupported_role: ";

/// In each of these programs Clang finds the namespace for the member name and
/// reads `<` as less-than. After the rename it would find the class template:
/// the program would have another value, or not compile.
#[test]
fn wp998_a_member_before_less_is_refused() {
    let macros = format!("#define LESS <\n#define LT(a, b) a < b > (0)\n{OUTER}");
    for (name, body, value) in [
        ("less", [OUTER, &asks("t.format < 1 > (0)")].concat(), ASKED),
        ("less-arrow", [OUTER, &asks("(&t)->format < 1 > (0)")].concat(), ASKED),
        ("less-sum", [OUTER, &asks("1 + t.format < 1 > (0)")].concat(), ASKED),
        ("less-cast", [OUTER, &asks("(int)t.format < 1 > (0)")].concat(), ASKED),
        ("less-macro", [&macros, &*asks("LT(t.format, 1)")].concat(), ASKED),
        (
            "less-body",
            ["#define MEMBER format\n", OUTER, &asks("t.MEMBER < 1 > (0)")].concat(),
            ASKED,
        ),
        ("less-token", [&macros, &*asks("t.format LESS 1 > (0)")].concat(), ASKED),
        (
            "less-operator",
            [OUTER, "struct X {}; bool operator<(X, int);\n", &asks("t.format < 1 > (0)")].concat(),
            ASKED,
        ),
        (
            "less-fold",
            format!(
                "{OUTER}namespace legacy {{ template <class... T> bool g(T... t) \
                 {{ return (t.format < ... < 1); }} }}\n"
            ),
            "legacy::g(I{}, I{}) + legacy::@::width()",
        ),
        (
            "less-uninstantiated",
            format!(
                "{OUTER}namespace legacy {{ template <class T> bool g(T t) \
                 {{ return t.format < 1; }} }}\n"
            ),
            "legacy::@::width()",
        ),
    ] {
        left(name, &program("", &body, value), "refused", &[LESS]);
    }
}

/// The same where the records of a fresh name would decide the reader, and where
/// the member name is in a header that is not owned.
#[test]
fn wp998_a_member_before_less_is_refused_in_every_file() {
    let asked = [OUTER, &asks("t.format < 1 > (0)")].concat();
    let files = program(COMPARE, &asked, ASKED);
    left("less-fresh", &files, "refused", &[LESS]);
    let mut files = program("", "#include \"dep/less.h\"\n", ASKED);
    files.push(("dep/less.h", text(&["#pragma once\n", &asked])));
    left("less-header", &files, "refused", &[LESS]);
}

/// The other way round: a namespace of the new name can turn the template
/// arguments of a member of that name into a comparison.
#[test]
fn wp998_a_member_of_the_new_name_before_less() {
    let body = format!(
        "template <int N> struct {NEW} {{}};\nstruct I {{ int {NEW} = 0; }};\n{}",
        asks(&format!("t.{NEW} < 1 > (0)"))
    );
    let lines = ["refusal name_taken: legacy::format "];
    left("less-new", &program("", &body, ASKED), "refused", &lines);
}

/// A member name that no `<` follows, or that is a template by its keyword.
#[test]
fn wp998_a_member_that_is_not_before_less() {
    let body = "template <int N> struct format {};\n\
         struct I { int format = 0; };\nstruct K { template <int N> int format() { return N; } };\n\
         namespace legacy { template <class T> int g(T t) { return (t.format > 1) + \
         (t.format <= 2) + ((t.format) < 3) + (T::format == 4) + (1 < t.format); }\n\
         template <class T> int k(T t) { return t.template format<4>(); } }\n";
    let files = program("", body, "legacy::k(K{}) * 10 + legacy::@::width()");
    let (_, value) = kept("not-less", &files, "", &[], "verified");
    assert_eq!(value, "43\n");
    // With no template of the name in the reader, no lookup finds one.
    let body = "struct I { int format = 0; };\n\
         namespace legacy { template <class T> bool g(T t) { return t.format < 1; } }\n";
    let files = program("", body, "legacy::g(I{}) + legacy::@::width()");
    let (_, value) = kept("less-no-template", &files, "", &[], "verified");
    assert_eq!(value, "4\n");
}

/// Known wrong at `spec/landed/edits/WP-998.md` §8: the rename of a function
/// does not ask this question, so the program that it writes has another value.
#[test]
fn known_wrong_wp998_a_function_named_like_a_member_before_less() {
    let t = Tree::new("wp998-less-function");
    let body = "int main() { std::printf(\"%d\\n\", legacy::g(I{}, 0) + legacy::format(0)); }\n";
    let own = "namespace legacy { int format(int) { return 3; } }\n";
    let files = [("src/a.cpp", text(&[PRINT, OUTER, own, &asks("t.format < 1 > (0)"), body]))];
    t.write(files[0].0, files[0].1);
    t.db(&["src/a.cpp"]);
    assert_eq!(value(&t, "less-function", &files, ""), "4\n");
    let plan = t.plan("store");
    let mut args = vec!["rename", "--plan", &plan, "--from", "legacy::format", "--to", "f2"];
    args.extend(["--owned", "src", "--store", "store", "--write"]);
    let out = t.slip(&args);
    assert_eq!((last_state(&out), out.code()), (Some("verified"), Some(0)), "{out:?}");
    assert_eq!(value(&t, "less-function", &files, ""), "8\n");
}

// ---- The records of a fresh name (§7) ----

/// A program that includes `<header>` is verified by the records: the front
/// end does not account for each substitution in the library.
#[track_caller]
fn with_header(name: &str, header: &str, flags: &str) {
    let files = program(&format!("#include <{header}>\n"), "", "legacy::@::width()");
    let (t, value) = kept(name, &files, flags, &[], "verified_by_outcome");
    assert_eq!(value, "3\n", "{name}");
    all_hold(name, &t);
}

#[test]
fn wp998_beside_the_header_string() {
    with_header("string", "string", "");
}

#[test]
fn wp998_beside_the_header_vector() {
    with_header("vector", "vector", "");
}

#[test]
fn wp998_beside_the_header_iostream() {
    with_header("iostream", "iostream", "");
}

#[test]
fn wp998_beside_the_header_memory() {
    with_header("memory", "memory", "");
}

/// The library has a namespace-scope `format` of its own, dependent calls of
/// it and members of the name.
#[test]
fn wp998_beside_the_header_format() {
    with_header("format", "format", "");
}

#[test]
fn wp998_beside_the_header_chrono() {
    with_header("chrono", "chrono", "");
}

#[test]
fn wp998_beside_the_header_chrono_in_cpp20() {
    with_header("chrono20", "chrono", "-std=gnu++20");
}

#[test]
fn wp998_p1_beside_the_header_string() {
    let mut files = P1.to_vec();
    files[3].1 = text(&["#include <string>\n", files[3].1]);
    kept("p1-string", &files, "", &["--free-in", "acme"], "verified_by_outcome");
}

/// Something else has the new name, so N1 fails and the reader is not decided.
#[test]
fn wp998_the_new_name_is_not_fresh() {
    let class = format!("struct {NEW} {{ static int width() {{ return 4; }} }};\n");
    let alias = format!("int g() {{ namespace {NEW} = legacy; return {NEW}::@::width(); }}\n");
    let parameter =
        format!("template <class {NEW}> int q({NEW}) {{ return legacy::@::width(); }}\n");
    let member = format!(
        "namespace legacy {{ struct S {{ struct {NEW} {{ static int width() {{ return 4; }} }}; \
         int f() {{ return @::width(); }} }}; }}\n"
    );
    for (name, body) in
        [("class", class), ("alias", alias), ("parameter", parameter), ("member", member)]
    {
        let files = program("#include <string>\n", &body, "legacy::@::width()");
        let (t, _) = left(&format!("not-fresh-{name}"), &files, "not_verified", &[]);
        let [n1, n2, n3, records] = conditions(&t);
        assert_eq!(n1, ["fails", "a written name is no token of the rename", NEW], "{name}");
        for c in [n2, n3, records] {
            assert_eq!(c, ["holds", "", ""], "{name}");
        }
    }
}

/// A lookup that an instantiation does finds the same before and after the
/// rename: by the arguments of a call, in a class, through a using-directive
/// and an inline namespace.
#[test]
fn wp998_lookups_of_an_instantiation_under_the_records() {
    const ADL: &str = "namespace legacy { namespace @ { \
         inline int format(Style s) { return s.w + 40; } inline int size(Style) { return 4; } } }\n";
    const S2: &str = "namespace legacy { namespace @ { struct S2 { int m() { return 1; } }; } }\n";
    for (name, body, call, want) in [
        (
            "own-call",
            "namespace legacy { namespace in { template <class T> int format(T) { return 5; }\n\
             template <class T> int g(T v) { return format(v); } } }\n",
            "legacy::in::g(1) + legacy::@::width()",
            "8\n",
        ),
        (
            "by-argument",
            text(&[
                ADL,
                "int format(...) { return 7; }\n\
                 template <class T> int g(T v) { return format(v); }\n\
                 template <class T> int h(T v) { return size(v); }\n",
            ]),
            "g(legacy::@::Style{2}) + g(1) + h(legacy::@::Style{2})",
            "53\n",
        ),
        (
            "can-call",
            text(&[
                ADL,
                "template <class T> concept Can = requires(T v) { format(v); };\n\
                 template <class T> int g(T) { return Can<T> ? 1 : 2; }\n",
            ]),
            "g(legacy::@::Style{2}) * 10 + g(1)",
            "12\n",
        ),
        (
            "member-qualifier",
            text(&[
                S2,
                "namespace legacy { template <class T> int g(T t) { return t.@::S2::m(); } }\n",
            ]),
            "legacy::g(legacy::@::S2{})",
            "1\n",
        ),
        (
            "member-template",
            "struct H { template <class U> struct format { static const int x = 9; }; };\n\
             namespace legacy { template <class T> int g() \
             { return T::template format<int>::x + @::width(); } }\n",
            "legacy::g<H>()",
            "12\n",
        ),
        (
            "outer-template",
            "template <class T> struct format { static const int x = 5; };\n\
             namespace legacy { template <class T> int g() \
             { return ::format<T>::x + @::width(); } }\n",
            "legacy::g<int>()",
            "8\n",
        ),
        (
            "dependent-base",
            "template <class T> struct Ba { int format(T t) { return t; } };\n\
             namespace legacy { template <class T> struct V : Ba<T> { using Ba<T>::format;\n\
             int run(T t) { return this->format(t) + format(t); } \
             int two() { return @::width(); } }; }\n",
            "legacy::V<int>{}.run(2) + legacy::V<int>{}.two()",
            "7\n",
        ),
        (
            "directive",
            text(&[
                ADL,
                "template <class T> int g(T v) { using namespace legacy::@; Style s{v}; \
                 return width() + s.w + size(s); }\n",
            ]),
            "g(1)",
            "8\n",
        ),
        (
            "parameter",
            "template <class T> struct Bx { static const int x = 6; };\n\
             namespace legacy { template <template <class> class format> int g() \
             { return format<int>::x; }\n\
             template <class T> int h(T v) { auto l = [&](auto format) { return format(v); }; \
             return l([](T x) { return x + 1; }); } }\n",
            "legacy::g<Bx>() + legacy::h(2) + legacy::@::width()",
            "12\n",
        ),
    ] {
        let files = program(COMPARE, body, call);
        let name = format!("lookup-{name}");
        let (t, value) = kept(&name, &files, "", &[], "verified_by_outcome");
        assert_eq!(value, want, "{name}");
        all_hold(&name, &t);
    }
}

/// A dependent name that is the new one: N2 fails beside N1.
#[test]
fn wp998_a_dependent_name_that_is_the_new_one() {
    let body = format!(
        "namespace o {{ struct Z {{}}; inline int {NEW}(Z) {{ return 1; }} }}\n\
         template <class T> int g(T t) {{ return {NEW}(t); }}\n"
    );
    let files = program(COMPARE, &body, "g(o::Z{}) + legacy::@::width()");
    let (t, _) = left("dependent-new", &files, "not_verified", &[]);
    let [n1, n2, ..] = conditions(&t);
    assert_eq!(n1[0], "fails");
    assert_eq!(n2, ["fails", "a dependent name", NEW]);
}
