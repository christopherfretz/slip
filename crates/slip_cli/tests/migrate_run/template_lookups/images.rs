//! Programs whose published image has another value, or does not compile with
//! one compiler, and what guards against them. Each says which it is.
use super::programs::main;
use super::programs::*;
use super::*;

/// Before C++20 `fn<5>(t)` is a call only where lookup finds a template `fn`
/// ([temp.names]/2). The one that moves was the last: the selection stays,
/// and g++ does not compile the image. The definition itself is refused, so
/// the program without an instantiation is too.
#[test]
fn wp730_a_template_name_that_is_lost_before_cxx20_is_refused() {
    let named = |other: &'static str| Form {
        other,
        lost: "struct Z {}; template <int N> int fn(Z) { return 1; }",
        template: "template <class T> int pick(T t) { return fn<5>(t); }\n",
        call: "$DEPpick(other::W())",
    };
    let by_argument = named("template <int N, class T> int fn(T) { return N; }");
    let kept = Form {
        template: "struct Y {}; template <int N> int fn(Y) { return 1; }
template <class T> int pick(T t) { return fn<5>(t); }\n",
        ..by_argument
    };
    for standard in STANDARDS {
        for (name, value, program) in [
            ("template-name-read-only", 5, by_argument.read_only()),
            ("template-name-owned", 5, by_argument.owned()),
            ("template-name-unused", 3, by_argument.read_only().with("m.cpp", main(THREE).1)),
        ] {
            let ran = program.ran(name, standard, &[]);
            if standard == "c++17" {
                ran.never_changes(value);
                match name {
                    "template-name-owned" => ran.goes_on(&[("legacy::pick", "finding")]),
                    _ => ran.rejects(),
                }
                let rows = BTreeSet::from(["finding/Changed".to_owned()]);
                assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{name}");
            } else {
                ran.publishes(value);
            }
            for mode in [LADDERS, &[]] {
                program.ran_in(name, standard, mode).never_changes(value);
            }
        }
        // Another template of the name is left.
        kept.read_only().ran("template-name-kept", standard, &[]).publishes(5);
    }
}

/// The operators of a range-for that clang selects, and `g++` does not.
const RANGE: &str = "struct It { const int *p; };
struct Any { It i; constexpr Any(It x) : i(x) {} };
inline constexpr bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }
inline constexpr It &operator++(It &a) { ++a.p; return a; }
inline constexpr int operator*(It a) { return *a.p; }
struct R {
  int a[3] = {1, 2, 4};
  constexpr It begin() const { return {a}; }
  constexpr It end() const { return {a + 3}; }
};";

/// KNOWN WRONG, in every mode and also with `--open-world`: only the caller of
/// a read-only template moves, and clang looks for the operators of its
/// range-for again from there (7 becomes 3). The front end records the
/// selection of the definition alone, which g++ makes in both images. It
/// waits for a record of the other.
fn range_for_from_its_caller(name: &str, template: &str, call: &str) {
    let lib = format!(
        "{HEAD}namespace other {{ {RANGE} }}
namespace legacy {{
inline constexpr bool operator!=(other::It a, other::It b) {{ return a.p != b.p; }}
{template}
}}\n"
    );
    let program = program([
        main(&format!("return ::legacy::{call};")),
        ("own.h", format!("{HEAD}#include \"dep/lib.h\"\n")),
        ("dep/lib.h", lib),
    ]);
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS, &[], &["--judged-control", "--open-world"]] {
            let ran = program.ran_in(name, standard, mode);
            assert_eq!(ran.stop(), "refusal_free", "{name} {standard} {mode:?}");
            assert_eq!(ran.before, vec![7; ran.before.len()], "{name} {standard}");
            let after = ran.after.unwrap();
            assert_eq!(after, [3, 7][..after.len()], "{name} {standard} {mode:?}");
        }
    }
}

#[test]
fn wp730_a_range_for_in_a_constexpr_function_changes_with_its_caller_known_wrong() {
    range_for_from_its_caller(
        "range-constexpr",
        "template <class T> constexpr int go() {
  T r{}; int s = 0; for (int v : r) s += v; return s; }",
        "go<other::R>()",
    );
}

#[test]
fn wp730_a_range_for_in_a_default_argument_changes_with_its_caller_known_wrong() {
    range_for_from_its_caller(
        "range-default-argument",
        "template <class T> int pick(const T &, int n = [](const auto &r) {
  int s = 0; for (int v : r) s += v; return s; }(T())) { return n; }",
        "pick(other::R())",
    );
}

/// KNOWN WRONG in every mode, with `--open-world` too, and before this rule: a
/// generic lambda of the owned text has the range-for. The image that moves it
/// is refused, for the lambda. In the next one the lambda stays and only its
/// caller moves, and Clang looks for the operators again from there (7 becomes
/// 3, 5 or 10). g++ keeps the selection of the definition, which is the one
/// that the front end records, so its image is right.
///
/// No rule of the planner can answer this: that image has no other text in it
/// than a moved caller. The compiler's own output, compared after the run
/// (WP-713), does, when the compiler of the build is Clang.
///
/// Where the lambda is the dependency's, the ordinary mode alone publishes the
/// same change, and the judged modes refuse it:
/// `wp730_a_range_for_that_selects_another_operator_is_refused`.
#[test]
fn wp730_a_range_for_in_an_owned_lambda_changes_with_its_caller_known_wrong() {
    let (_, template, call) = LOOPS[2];
    for (operator, from, changed, lost, other) in &leaving() {
        let form = Form { other, lost, template, call };
        let [mut owned, mut read_only] = [form.owned(), form.read_only()];
        (owned.clang_22, read_only.clang_22) = (true, true);
        let gcc = gcc("the value that stays").map(|_| 7);
        let clang = clang22().map(|_| *changed);
        let after: Vec<_> = [*changed].into_iter().chain(gcc).chain(clang).collect();
        let every: &[&[&str]] = &[ENGINE, LADDERS, &[], &["--judged-control", "--open-world"]];
        for (owner, program, modes) in [("owned", &owned, every), ("read-only", &read_only, &[&[]])]
        {
            let name = format!("range-lambda-{operator}-{owner}");
            for standard in STANDARDS.into_iter().filter(|s| s >= from) {
                for mode in modes {
                    let ran = program.ran_in(&name, standard, mode);
                    assert_eq!(ran.stop(), "refusal_free", "{name} {standard} {mode:?}");
                    assert_eq!(ran.before, vec![7; after.len()], "{name} {standard}");
                    assert_eq!(ran.after.as_ref(), Some(&after), "{name} {standard} {mode:?}");
                    // The caller is all that moves.
                    let call = "+namespace acme { int run() {";
                    assert!(ran.patch.contains(call), "{}", ran.patch);
                    assert_eq!(ran.patch.matches("\n+++ ").count(), 1, "{}", ran.patch);
                }
            }
        }
    }
}

/// KNOWN WRONG in the same way, two more forms of owned text: the range-for is
/// in a default member initializer, or in a `constexpr` function that
/// initializes a `constexpr` variable template. The template stays, its user
/// moves, and Clang selects the operator of the iterator's own namespace from
/// there (7 becomes 14 for `*`, 3 for `++`). g++ keeps 7. The ladders alone
/// publish nothing of the first form.
#[test]
fn wp730_a_range_for_in_an_owned_initializer_changes_with_its_user_known_wrong() {
    let operators = [
        (
            "deref",
            14,
            "constexpr It &operator++() { ++p; return *this; }",
            "template <class I> constexpr int operator*(I a) { return 2 * *a.p; }",
            "constexpr int operator*(other::It a) { return *a.p; }",
        ),
        (
            "inc",
            3,
            "constexpr int operator*() const { return *p; }",
            "template <class I> constexpr I &operator++(I &a) { a.p += a.p[0]; return a; }",
            "constexpr other::It &operator++(other::It &a) { ++a.p; return a; }",
        ),
    ];
    let forms = [
        (
            "member",
            "template <class T> struct S { T r{}; int n = [this] {
  int s = 0; for (int v : r) s += v; return s; }(); };",
            "S<other::R>().n",
        ),
        (
            "variable",
            "template <class T> constexpr int go() {
  T r{}; int s = 0; for (int v : r) s += v; return s; }
template <class T> constexpr int total = go<T>();",
            "total<other::R>",
        ),
    ];
    for (operator, changed, member, generic, better) in operators {
        for (form, template, call) in forms {
            let mut program = program([
                main(&format!("return {call};")),
                (
                    "own.h",
                    format!(
                        "{HEAD}#include \"dep/other.h\"\nnamespace $NS {{
struct K {{ int k = 0; }};
{template}
}}\n"
                    ),
                ),
                (
                    "dep/other.h",
                    format!(
                        "{HEAD}namespace other {{
struct It {{
  const int *p;
  constexpr bool operator!=(It b) const {{ return p != b.p; }}
  {member}
}};
{generic}
struct R {{
  int a[4] = {{1, 2, 4, 0}};
  constexpr It begin() const {{ return {{a}}; }}
  constexpr It end() const {{ return {{a + 3}}; }}
}};
}}
namespace legacy {{ {better} }}\n"
                    ),
                ),
            ]);
            program.clang_22 = true;
            let gcc = gcc("the value that stays").map(|_| 7);
            let clang = clang22().map(|_| changed);
            let after: Vec<_> = [changed].into_iter().chain(gcc).chain(clang).collect();
            let name = format!("range-{form}-{operator}");
            for standard in STANDARDS {
                for mode in [ENGINE, LADDERS, &[], &["--judged-control", "--open-world"]] {
                    let ran = program.ran_in(&name, standard, mode);
                    assert_eq!(ran.before, vec![7; after.len()], "{name} {standard}");
                    if mode == LADDERS && form == "member" {
                        ran.has_no_patch("base_verified");
                        continue;
                    }
                    assert_eq!(ran.stop(), "refusal_free", "{name} {standard} {mode:?}");
                    assert_eq!(ran.after.as_ref(), Some(&after), "{name} {standard} {mode:?}");
                }
            }
        }
    }
}

/// A right program: how a mode ends with it. `None` publishes it.
type Ends = [Option<&'static str>; 3];
/// The engine rejects the first image and then moves nothing, the ladders
/// cannot decide a reader, and the ordinary mode publishes.
const ORDINARY_ALONE: Ends = [Some("base_verified"), Some("reader_not_accepted"), None];
/// Verify cannot decide a reader. In a judged mode that refuses the image.
const UNDECIDED: &[&str] = &["unverified/DerivedIndeterminate", "unverified/Indeterminate"];

/// Every compiler gives `value` before, and `ends` says how each of [`MODES`]
/// ends. The engine's first image is refused with `rows`.
fn ends_with(name: &str, standard: &str, program: &Program, value: i32, ends: Ends, rows: &[&str]) {
    for (mode, end) in MODES.into_iter().zip(ends) {
        let ran = program.ran_in(name, standard, mode);
        assert_eq!(ran.before, vec![value; ran.before.len()], "{name} {standard} {mode:?}");
        match end {
            None => ran.publishes(value),
            Some(stop) => ran.has_no_patch(stop),
        }
        if mode == ENGINE && end.is_some() {
            let rows = rows.iter().map(ToString::to_string).collect();
            assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{name} {standard}");
        }
    }
}

/// `text` moves, and `dep` is read-only.
fn beside(call: &str, text: &str, dep: &str) -> Program {
    program([
        main(&format!("return {call};")),
        ("own.h", format!("{HEAD}#include \"dep/op.h\"\nnamespace $NS {{\n{text}}}\n")),
        ("dep/op.h", format!("{HEAD}{dep}\n")),
    ])
}

/// `begin` of a range-for is a call by a name, and the destination has a
/// better one (6 becomes 7). Every mode refuses it, and publishes its twin,
/// where the one of the destination takes another class.
#[test]
fn wp730_a_better_begin_of_a_range_for_is_refused() {
    let begin = |acme: &str| {
        beside(
            "pick(other::R<Tag2>())",
            "struct Tag2 {};
template <class T> int pick(const T &r) { int s = 0; for (int v : r) s += v; return s; }\n",
            &format!(
                "namespace other {{
struct Q {{}};
template <class T> struct R {{ int a[3] = {{1, 2, 4}}; }};
template <class R_> const int *begin(const R_ &r) {{ return r.a + 1; }}
template <class R_> const int *end(const R_ &r) {{ return r.a + 3; }}
}}
namespace acme {{ {acme} }}"
            ),
        )
    };
    let wrong = begin("template <class T> const int *begin(const other::R<T> &r) { return r.a; }");
    let right = begin("inline const int *begin(const other::Q &) { return nullptr; }");
    for standard in STANDARDS {
        let moved = wrong.moved("range-begin", standard);
        assert_eq!(moved, vec![7; moved.len()], "{standard}");
        let ends = [Some("base_verified"); 3];
        ends_with("range-begin", standard, &wrong, 6, ends, &["finding/DerivedChanged"]);
        ends_with("range-begin-right", standard, &right, 6, [None; 3], &[]);
    }
}

/// The better operator is of the destination, and a generic lambda in a
/// `decltype` uses it: g++ selects it (3 becomes 7), clang looks from the
/// definition (3 in both). Every mode refuses it.
///
/// Its right twin has no other operator. The ordinary mode publishes it. The
/// judged modes refuse it too, a loss: verify decides no such specialization.
#[test]
fn wp730_a_better_operator_in_a_lambda_of_a_decltype_is_refused() {
    let lambda = |acme: &str| {
        beside(
            "pick(other::R())",
            "template <class T> int pick(const T &q) {
  using L = decltype([](const auto &r) { int s = 0; for (int v : r) s += v; return s; });
  return L{}(q);
}\n",
            &format!("namespace other {{ {RANGE} }}\nnamespace acme {{ {acme} }}"),
        )
    };
    let better =
        "inline constexpr bool operator!=(other::It a, other::It b) { return a.p != b.p; }";
    let (wrong, right) = (lambda(better), lambda(""));
    for standard in ["c++20", "c++23"] {
        let moved = wrong.moved("range-decltype-lambda", standard);
        assert_eq!(moved, [3, 7][..moved.len()], "{standard}");
        let ends = [Some("base_verified"), Some("base_verified"), Some("verify_rejected")];
        let rows = &["finding/DerivedChanged"];
        ends_with("range-decltype-lambda", standard, &wrong, 3, ends, rows);
        ends_with("range-decltype-right", standard, &right, 3, ORDINARY_ALONE, UNDECIDED);
    }
}

/// The destination has the better operator, and a lambda's `noexcept` shows
/// which one it selects (5 becomes 11). Every mode refuses it.
///
/// Its right twin takes another class. The ordinary mode publishes it. The
/// judged modes refuse it too, a loss: verify decides no such specialization.
#[test]
fn wp730_a_better_operator_that_a_lambdas_noexcept_shows_is_refused() {
    let shows = |operand: &str, parameters: &str| {
        beside(
            "pick(other::W())",
            &format!(
                "template <class T> int pick(T t) {{
  auto l = [](auto x) noexcept(noexcept(x % {operand})) {{ return 0; }};
  return noexcept(l(t)) ? 5 : 11;
}}\n"
            ),
            &format!(
                "namespace other {{ struct W {{}}; struct Q {{}};
template <class T> constexpr char operator%(W, T) noexcept {{ return 5; }}
}}
namespace acme {{ constexpr int operator%({parameters}) {{ return 11; }} }}"
            ),
        )
    };
    let bit_int = |parameters| {
        let mut program = shows("(_BitInt(32))1", parameters);
        program.clang_only = true;
        program
    };
    let ends = [Some("base_verified"), Some("reader_not_accepted"), Some("verify_rejected")];
    let rows = &["finding/DerivedChanged", "finding/DerivedIndeterminate"];
    for standard in STANDARDS {
        for (name, wrong, right) in [
            ("lambda-noexcept", shows("1", "other::W, int"), shows("1", "other::Q, int")),
            ("lambda-bit-int", bit_int("other::W, _BitInt(32)"), bit_int("other::Q, _BitInt(32)")),
        ] {
            let moved = wrong.moved(name, standard);
            assert_eq!(moved, vec![11; moved.len()], "{name} {standard}");
            ends_with(name, standard, &wrong, 5, ends, rows);
            let name = format!("{name}-right");
            ends_with(&name, standard, &right, 5, ORDINARY_ALONE, UNDECIDED);
        }
    }
}

/// A generic lambda as a default template argument, by its value and by its
/// type. The destination or the old namespace has the better operator. g++ 13
/// takes neither program; g++ 14 takes the second one, and it changes there too.
fn lambda_arguments() -> [(&'static str, i32, i32, Program, Program); 2] {
    let of_value = |legacy: &str| {
        beside(
            "pick(other::R())",
            "template <class T, auto F = [](const auto &r) {
  int s = 0; for (int v : r) s += v; return s; }>
auto pick(const T &q) { return F(q); }\n",
            &format!("namespace other {{ {RANGE} }}\nnamespace legacy {{ {legacy} }}"),
        )
    };
    let of_type = |acme: &str| {
        beside(
            "pick(E{0})",
            "template <class T, class L = decltype([](auto x) { return int(x % 1); })>
int pick(T t) { return L{}(t); }\n",
            &format!(
                "struct E {{ int v; constexpr E(int i) : v(i) {{}} }};
template <class T> constexpr int operator%(E, T) {{ return 5; }}
namespace acme {{ {acme} }}"
            ),
        )
    };
    let better =
        "inline constexpr bool operator!=(other::It a, other::It b) { return a.p != b.p; }";
    let mut programs = [
        ("lambda-argument-value", 7, 3, of_value(better), of_value("")),
        (
            "lambda-argument-type",
            5,
            11,
            of_type("constexpr int operator%(E, int) { return 11; }"),
            of_type("constexpr int another(E, int) { return 11; }"),
        ),
    ];
    for (.., wrong, right) in &mut programs {
        (wrong.clang_only, right.clang_only) = (true, true);
    }
    programs
}

/// KNOWN WRONG in the ordinary mode alone, with or without the closed world:
/// it publishes beside a reader that verify cannot decide. [`lambda_arguments`]
/// change there (7 to 3, 5 to 11).
#[test]
fn wp730_a_lambda_as_a_template_argument_changes_in_the_ordinary_mode_known_wrong() {
    for (name, before, after, wrong, _) in lambda_arguments() {
        for standard in ["c++20", "c++23"] {
            let ran = wrong.ran_in(name, standard, &[]);
            assert_eq!(ran.stop(), "refusal_free", "{name} {standard}");
            assert_eq!(ran.before, [before], "{name} {standard}");
            assert_eq!(ran.after, Some(vec![after]), "{name} {standard}: {}", ran.patch);
        }
    }
}

/// The judged modes publish nothing of [`lambda_arguments`]. That does not
/// tell the wrong program from the right one: they refuse its right twin as
/// well (KNOWN LIMIT, a loss), which the ordinary mode publishes.
#[test]
fn wp730_a_lambda_as_a_template_argument_moves_in_no_judged_mode_known_limit() {
    for (name, before, _, wrong, right) in lambda_arguments() {
        for standard in ["c++20", "c++23"] {
            for (mode, stop) in [(ENGINE, "base_verified"), (LADDERS, "reader_not_accepted")] {
                let ran = wrong.ran_in(name, standard, mode);
                ran.has_no_patch(stop);
                assert_eq!(ran.before, [before], "{name} {standard}");
            }
            let value = if name == "lambda-argument-value" { 3 } else { 5 };
            let name = format!("{name}-right");
            ends_with(&name, standard, &right, value, ORDINARY_ALONE, UNDECIDED);
        }
    }
}
