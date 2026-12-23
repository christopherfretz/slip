//! WP-641 (`spec/verify.md` §4 step 3). A template is tried for `A | B` and
//! fails, and the built-in operator is chosen. The enumeration moves and the
//! template stays, so the failed attempt is in the first image only. Verify
//! accepts that when the unit that holds the expression is the same. Where the
//! expression is in something without a unit of its own, that is the nearest
//! unit around it.
//!
//! Each program has two wrong twins, which differ from it only in what the
//! expression selects in one of the images:
//! - `CHOSEN`: before the move the template that stays is chosen (50 then 7);
//! - `FOUND`: after the move a template of the destination is chosen (7 then
//!   50). Here the attempt has failed before the move as in the right image.

use std::fmt::Write as _;

use super::*;
use FindingKind::{Changed, DerivedChanged};

const FAILS: &str = "
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
namespace old_root {
template <class E> struct is_mask { static constexpr bool value = false; };
template <class E, class = typename enable_if<is_mask<E>::value>::type>
constexpr int operator|(E, E) { return 50; }
template <class E, class = typename enable_if<is_mask<E>::value>::type>
constexpr bool operator==(E, E) { return false; }
}
";
const FOUND: &str = "
namespace new_root {
template <class E> constexpr int operator|(E, E) { return 50; }
template <class E> constexpr bool operator==(E, E) { return false; }
}
";

/// The standards, the program's name, its text, the call that gives its value,
/// and the unit that holds the expression.
type Program = (&'static [&'static str], &'static str, &'static str, &'static str, &'static str);

const ALL: &[&str] = &["c++17", "c++20", "c++23"];
/// Lambdas in unevaluated operands and in types.
const NEW: &[&str] = &["c++20", "c++23"];

const PROGRAMS: &[Program] = &[
    (ALL, "plain", "inline int f() { return A | B; }", "f()", "f()"),
    (ALL, "local_variable", "inline int f() { int v = A | B; return v; }", "f()", "f()"),
    (ALL, "static_variable", "inline int f() { static int v = A | B; return v; }", "f()", "f()"),
    (ALL, "enumerator", "inline int f() { enum { V = A | B }; return V; }", "f()", "f()"),
    (ALL, "alias", "inline int f() { using V = char[A | B]; return sizeof(V); }", "f()", "f()"),
    (ALL, "default_argument", "inline int f(int v = A | B) { return v; }", "f()", "f(int)"),
    (ALL, "lambda", "inline int f() { auto l = [] { return A | B; }; return l(); }", "f()", "f()"),
    (
        ALL,
        "variable_in_lambda",
        "inline int f() { return [] { int v = A | B; return v; }(); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "nested_lambda",
        "inline int f() { return [] { return [] { int v = A | B; return v; }(); }(); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "generic_lambda",
        "inline int f() { return [](auto) { return A | B; }(0); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "lambda_in_generic_lambda",
        "inline int f() { return [](auto) { return [] { return A | B; }(); }(0); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "lambda_default_argument",
        "inline int f() { return [](int v = A | B) { return v; }(); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "in_member_initialiser",
        "struct S { int v = [] { int w = A | B; return w; }(); };",
        "S().v",
        "S::v",
    ),
    (
        ALL,
        "in_default_argument",
        "inline int f(int v = [] { return A | B; }()) { return v; }",
        "f()",
        "f(int)",
    ),
    (
        ALL,
        "in_constructor",
        "struct S { int v; S() { auto l = [] { return A | B; }; v = l(); } };",
        "S().v",
        "S::S()",
    ),
    (
        ALL,
        "in_constructor_initialiser",
        "struct S { int v; S() : v([] { return A | B; }()) {} };",
        "S().v",
        "S::S()",
    ),
    (ALL, "in_variable", "inline int v = [] { return A | B; }();", "v", "v"),
    (
        ALL,
        "in_static_member",
        "struct S { static inline int v = [] { return A | B; }(); };",
        "S::v",
        "S::v",
    ),
    (
        ALL,
        "in_template_used_twice",
        "template <class T> int g() { return [] { return A | B; }(); }",
        "g<int>() + g<char>() - g<int>()",
        "template <class> int @g()",
    ),
    (
        ALL,
        "variable_in_template_used_twice",
        "template <class T> int g() { int v = A | B; return v; }",
        "g<int>() + g<char>() - g<int>()",
        "template <class> int @g()",
    ),
    (NEW, "in_alias_type", "using X = decltype([] { return A | B; });", "X{}()", "X"),
    (
        NEW,
        "in_local_alias_type",
        "inline int f() { using X = decltype([] { return A | B; }); return X{}(); }",
        "f()",
        "f()",
    ),
    (NEW, "in_member_type", "struct S { decltype([] { return A | B; }) x; };", "S().x()", "S::x"),
    (
        NEW,
        "in_return_type",
        "inline decltype([] { return A | B; }) f() { return {}; }",
        "f()()",
        "f()",
    ),
];

/// A member of a local class: its right image is refused, a known loss. The
/// function around the class is no proof for every member, since no unit has
/// the body of one defaulted on its first declaration (`DEFAULTED`).
const LOCAL_CLASS: &[Program] = &[
    (
        ALL,
        "member",
        "inline int f() { struct S { int g() { return A | B; } }; return S().g(); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "variable_in_member",
        "inline int f() { struct S { int g() { int v = A | B; return v; } }; return S().g(); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "lambda_in_member",
        "inline int f() { struct S { int g() { return [] { return A | B; }(); } }; return S().g(); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "member_initialiser",
        "inline int f() { struct S { int v = A | B; }; return S().v; }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "constructor",
        "inline int f() { struct S { int v; S() : v(A | B) {} }; return S().v; }",
        "f()",
        "f()",
    ),
];

/// The comparison of `e` is in the defaulted operator only. The class `M` is
/// beside the templates: the operator finds them by its argument alone. The
/// attempt's row is the only one that refuses the wrong image.
const DEFAULTED: Program = (
    NEW,
    "defaulted",
    "}
struct B { friend constexpr bool operator==(B, B) { return true; } };
struct M : B {};
namespace defaulted {
inline int f() {
  struct S { M e; bool operator==(const S &) const = default; };
  S a{}, b{};
  return a == b ? 7 : 50;
}",
    "f()",
    "",
);

/// The operands depend on a template parameter, and the template moves with its
/// enumeration. In an owned header the right image is refused, a known loss
/// (WP-680). Here the last field is the unit whose row refuses it.
const DEPENDENT: &[Program] = &[
    (
        ALL,
        "dependent",
        "template <class T> int g(T a) { return a | T(5); }",
        "g(A)",
        "template <class> int @g(type-parameter-0-0)",
    ),
    (
        ALL,
        "dependent_in_generic_lambda",
        "inline int f() { return [](auto a) { return a | B; }(A); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "dependent_variable_in_generic_lambda",
        "inline int f() { return [](auto a) { int v = a | B; return v; }(A); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "dependent_in_nested_lambda",
        "inline int f() { return [](auto a) { return [=] { return a | B; }(); }(A); }",
        "f()",
        "f()",
    ),
    (
        ALL,
        "dependent_in_function_template",
        "template <class T> int g(T a) { return [=] { return a | T(5); }(); }",
        "g(A)",
        "template <class> int @g(type-parameter-0-0)",
    ),
    (
        ALL,
        "dependent_variable_in_template_used_twice",
        "template <class T, int> int g(T a) { return [=] { int v = a | T(5); return v; }(); }",
        "g<E, 1>(A) + g<E, 2>(A) - g<E, 1>(A)",
        "template <class, int> int @g(type-parameter-0-0)",
    ),
    (
        ALL,
        "dependent_in_member_of_class_template",
        "template <class T> struct S { int g(T a) { return [=] { return a | T(5); }(); } };",
        "S<E>().g(A)",
        "S::g(type-parameter-0-0)",
    ),
    (
        ALL,
        "dependent_in_member_initialiser",
        "template <class T> struct S { int v = [] { return T(2) | T(5); }(); };",
        "S<E>().v",
        "S::v",
    ),
    (
        ALL,
        "dependent_in_default_argument",
        "template <class T> struct S { int g(int v = [] { return T(2) | T(5); }()) { return v; } };",
        "S<E>().g()",
        "S::g(int)",
    ),
    (
        ALL,
        "dependent_in_variable_template",
        "template <class T> inline int v = [] { return T(2) | T(5); }();",
        "v<E>",
        "v",
    ),
];

fn chosen() -> String {
    FAILS.replace("value = false", "value = true")
}

fn found() -> String {
    format!("{FAILS}{FOUND}")
}

fn text(&(_, name, body, ..): &Program) -> String {
    format!("namespace @ {{ namespace {name} {{\nenum E {{ A = 2, B = 5 }};\n{body}\n}} }}\n")
}

/// Verify's shard of the move of `program` beside `stays`.
fn moved(program: &Program, standard: &str, twin: &str, stays: &str) -> Shard {
    let pre = format!("#include \"stay.h\"\n{}{}", text(program), use_of(program));
    moved_files(program, standard, twin, &[("stay.h", stays), ("a.cpp", &pre)])
}

/// The same with the program in a header that moves.
fn moved_in_header(program: &Program, standard: &str, stays: &str) -> Shard {
    let header = format!("#pragma once\n#include \"stay.h\"\n{}", text(program));
    let main = format!("#include \"moves.h\"\n{}", use_of(program));
    let files = [("stay.h", stays), ("moves.h", &header), ("a.cpp", &main)];
    moved_files(program, standard, "header", &files)
}

fn use_of(program: &Program) -> String {
    format!("int use() {{ using namespace @::{}; return {}; }}\n", program.1, program.3)
}

/// All of `files` move but the first; the last is the main file.
fn moved_files(program: &Program, standard: &str, twin: &str, files: &[(&str, &str)]) -> Shard {
    let name = format!("holders-{}-{standard}-{twin}", program.1);
    let old: Vec<_> = files.iter().map(|(f, text)| (*f, text.replace('@', "old_root"))).collect();
    let old: Vec<_> = old.iter().map(|(f, text)| (*f, text.as_str())).collect();
    let tree = Tree::new(&name, &old);
    let o = tree.observer_of("a.cpp", &[&format!("-std={standard}"), "-fclang-compat=19"]);
    let m = tree.map(&o);
    assert_eq!(m.outcome.status, Status::Ok, "{name}: {:?}", m.outcome);
    for (file, text) in &files[1..] {
        write(&tree.post.join(file), &text.replace('@', "new_root"));
    }
    let params = tree.params(declared_of(&tree, rename_ns("new_root", "old_root"), &["stay.h"]));
    let v = tree.verify_with(&o, &params).unwrap();
    assert_eq!(v.outcome.status, Status::Ok, "{name}: {:?}", v.outcome);
    v
}

fn findings(v: &Shard) -> Vec<(FindingKind, &str)> {
    v.verdict.as_ref().unwrap().findings.iter().map(|f| (f.kind, f.name.as_str())).collect()
}

/// The reasons of the attempts that are left as findings.
fn reasons(v: &Shard) -> Vec<&str> {
    let b = v.blame.as_ref().unwrap();
    b.reasons.iter().map(|r| b.names[usize::try_from(r.name).unwrap()].as_str()).collect()
}

/// The name of the unit in the program's last field.
fn unit_of(program: &Program) -> String {
    let space = format!("old_root::{}::", program.1);
    if program.4.contains('@') {
        program.4.replace('@', &space)
    } else {
        format!("{space}{}", program.4)
    }
}

/// A wrong twin is refused, and a row names the unit that holds the expression.
fn refused(program: &Program, standard: &str, twin: &str, stays: &str) {
    let v = moved(program, standard, twin, stays);
    let name = format!("{}, {standard}, {twin}", program.1);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{name}");
    assert!(v.by_outcome.is_none(), "{name}");
    let unit = unit_of(program);
    let operands = format!("{unit}::<operands>");
    let rows = findings(&v);
    assert!(
        rows.contains(&(Changed, unit.as_str()))
            || rows.contains(&(DerivedChanged, operands.as_str())),
        "{name}: no row names {unit}: {rows:?}"
    );
}

#[test]
fn an_attempt_without_a_unit_is_proven_by_the_unit_around_it() {
    for program in PROGRAMS {
        for standard in program.0 {
            let v = moved(program, standard, "right", FAILS);
            assert_eq!(
                kind(&v),
                VerdictKind::Verified,
                "{}, {standard}: {:?}",
                program.1,
                findings(&v)
            );
        }
    }
}

#[test]
fn a_call_that_changes_beside_a_failed_attempt_is_refused() {
    for program in PROGRAMS.iter().chain(LOCAL_CLASS) {
        for standard in program.0 {
            refused(program, standard, "chosen", &chosen());
            refused(program, standard, "found", &found());
        }
    }
}

#[test]
fn known_loss_an_attempt_in_a_member_of_a_local_class() {
    for program in LOCAL_CLASS {
        for standard in program.0 {
            only_the_attempt(program, standard, "right", FAILS, "place/no-holder-unit");
        }
    }
    for standard in DEFAULTED.0 {
        only_the_attempt(&DEFAULTED, standard, "right", FAILS, "place/no-selection");
        only_the_attempt(&DEFAULTED, standard, "found", &found(), "place/no-selection");
    }
}

/// WP-680. The one row is `Changed` on the template, or on the function around
/// the generic lambda. It is no attempt's row, and the first program has no
/// lambda. In the main file each program is accepted. The judged control of
/// `slip migrate run` refuses the image for the same row and publishes nothing.
#[test]
fn known_loss_dependent_operands_in_a_header_that_moves() {
    for program in DEPENDENT {
        for standard in program.0 {
            let name = format!("{}, {standard}", program.1);
            let v = moved(program, standard, "right", FAILS);
            assert_eq!(kind(&v), VerdictKind::Verified, "{name}: {:?}", findings(&v));
            let v = moved_in_header(program, standard, FAILS);
            assert_eq!(kind(&v), VerdictKind::Mismatch, "{name}");
            assert!(v.by_outcome.is_none(), "{name}");
            assert_eq!(findings(&v), [(Changed, unit_of(program).as_str())], "{name}");
        }
    }
}

/// The image is refused, by the attempt's row alone.
fn only_the_attempt(program: &Program, standard: &str, twin: &str, stays: &str, reason: &str) {
    let v = moved(program, standard, twin, stays);
    let name = format!("{}, {standard}, {twin}", program.1);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{name}");
    assert!(v.by_outcome.is_none(), "{name}");
    assert_eq!(reasons(&v), [reason], "{name}: {:?}", findings(&v));
    assert_eq!(findings(&v).len(), 1, "{name}: {:?}", findings(&v));
}

/// The attempt for `A` fails in both specialisations of `g`. In the wrong image
/// one of them alone, `g<char>`, finds another operator.
#[test]
fn a_change_in_one_of_two_specialisations_is_refused() {
    let program: Program = (
        ALL,
        "twice",
        "template <class T> int g() { return [] { return A | T(5); }(); }",
        "g<int>() + g<char>() - 7",
        "",
    );
    let fails = FAILS.replace("operator|(E, E)", "operator|(E, long)");
    let found = format!(
        "{fails}
template <class T> struct is_char {{ static constexpr bool value = false; }};
template <> struct is_char<char> {{ static constexpr bool value = true; }};
namespace new_root {{
template <class E, class C, class = typename enable_if<is_char<C>::value>::type>
constexpr int operator|(E, C) {{ return 50; }}
}}
"
    );
    for standard in ALL {
        let v = moved(&program, standard, "right", &fails);
        assert_eq!(kind(&v), VerdictKind::Verified, "{standard}: {:?}", findings(&v));
        let v = moved(&program, standard, "found", &found);
        assert_eq!(kind(&v), VerdictKind::Mismatch, "{standard}");
        assert!(v.by_outcome.is_none(), "{standard}");
        let names: Vec<_> = findings(&v).into_iter().map(|(_, name)| name).collect();
        assert!(names.contains(&"old_root::twice::g<char>()::<definition>"), "{names:?}");
        assert!(!names.iter().any(|n| n.contains("g<int>")), "{names:?}");
        assert_eq!(reasons(&v), ["holder/differs"], "{standard}");
        for (stays, value) in [(&fails, 7), (&found, 50)] {
            value_is(&[&program], standard, stays, "new_root", value);
        }
    }
}

/// The images mean what this file says of them: every program gives 7 in both
/// images, 50 then 7, or 7 then 50.
#[test]
fn values_of_the_images() {
    let programs: Vec<&Program> =
        PROGRAMS.iter().chain(LOCAL_CLASS).chain(DEPENDENT).chain([&DEFAULTED]).collect();
    for standard in ALL {
        let here: Vec<_> = programs.iter().copied().filter(|p| p.0.contains(standard)).collect();
        for (stays, before, after) in
            [(FAILS.to_owned(), 7, 7), (chosen(), 50, 7), (found(), 7, 50)]
        {
            for (root, value) in [("old_root", before), ("new_root", after)] {
                value_is(&here, standard, &stays, root, value);
            }
        }
    }
}

/// Every program has this value in the image that is in `root`.
fn value_is(programs: &[&Program], standard: &str, stays: &str, root: &str, value: i32) {
    let mut source = stays.to_owned();
    let mut main = String::new();
    for p in programs {
        source += &text(p);
        writeln!(main, "{{ using namespace @::{}; if ({} != {value}) return 1; }}", p.1, p.3)
            .unwrap();
    }
    write!(source, "int main() {{\n{main}return 0; }}\n").unwrap();
    let name = format!("holder-values-{standard}-{root}-{value}-{}", programs.len());
    let tree = Tree::new(&name, &[("a.cpp", &source.replace('@', root))]);
    let program = tree.post.join("program");
    let out = oracle::oracle()
        .link()
        .args(["-w", &format!("-std={standard}"), "-o"])
        .arg(&program)
        .arg(tree.post.join("a.cpp"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{name}: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(proc::program(&program).status().unwrap().code(), Some(0), "{name}");
}
