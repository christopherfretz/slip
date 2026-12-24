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
                ran.withholds("rejected");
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

/// KNOWN WRONG in the ordinary mode alone, before this rule too: it publishes
/// beside a reader whose specializations changed or cannot be decided. The
/// engine and the ladders refuse each program.
#[test]
fn wp730_a_range_for_changes_in_the_ordinary_mode_known_wrong() {
    // `begin` is a call by a name: the destination has a better one.
    let begin = program([
        main("return pick(other::R<Tag2>());"),
        (
            "own.h",
            format!(
                "{HEAD}#include \"dep/op.h\"\nnamespace $NS {{
struct Tag2 {{}};
template <class T> int pick(const T &r) {{ int s = 0; for (int v : r) s += v; return s; }}
}}\n"
            ),
        ),
        (
            "dep/op.h",
            format!(
                "{HEAD}namespace other {{
struct Tag {{}};
template <class T> struct R {{ int a[3] = {{1, 2, 4}}; }};
template <class R_> const int *begin(const R_ &r) {{ return r.a + 1; }}
template <class R_> const int *end(const R_ &r) {{ return r.a + 3; }}
}}
namespace acme {{ template <class T> const int *begin(const other::R<T> &r) {{ return r.a; }} }}\n"
            ),
        ),
    ]);
    // The better operator is of `namespace`, and only `pick` moves.
    let in_lambda = |namespace: &str, template: &str| {
        let lib = format!(
            "{HEAD}namespace other {{ {RANGE} }}
namespace {namespace} {{
inline constexpr bool operator!=(other::It a, other::It b) {{ return a.p != b.p; }}
}}\n"
        );
        program([
            main("return pick(other::R());"),
            ("own.h", format!("{HEAD}#include \"dep/lib.h\"\nnamespace $NS {{\n{template}}}\n")),
            ("dep/lib.h", lib),
        ])
    };
    let of_type = in_lambda(
        "acme",
        "template <class T> int pick(const T &q) {
  using L = decltype([](const auto &r) { int s = 0; for (int v : r) s += v; return s; });
  return L{}(q);
}\n",
    );
    // `auto` makes clang instantiate the lambda where `run` calls `pick`.
    let mut of_argument = in_lambda(
        "legacy",
        "template <class T, auto F = [](const auto &r) {
  int s = 0; for (int v : r) s += v; return s; }>
auto pick(const T &q) { return F(q); }\n",
    );
    of_argument.clang_only = true;
    // What clang gives, and g++, before and after the change.
    for (name, first, before, after, program) in [
        ("range-begin", "c++17", [6, 6], [7, 7], &begin),
        ("range-lambda-argument", "c++20", [7, 7], [3, 3], &of_argument),
        ("range-decltype-lambda", "c++20", [3, 3], [3, 7], &of_type),
    ] {
        for standard in STANDARDS.into_iter().filter(|s| *s >= first) {
            changes_in_the_ordinary_mode(name, standard, program, before, after);
        }
    }
}

/// The ordinary mode publishes `program`, and `before` becomes `after` (clang,
/// g++). The engine and the ladders publish nothing.
fn changes_in_the_ordinary_mode(
    name: &str,
    standard: &str,
    program: &Program,
    before: [i32; 2],
    after: [i32; 2],
) {
    program.ran_in(name, standard, ENGINE).withholds("rejected");
    program.ran_in(name, standard, LADDERS).withholds("reader_not_accepted");
    let ran = program.ran_in(name, standard, &[]);
    assert_eq!(ran.stop(), "refusal_free", "{name} {standard}");
    assert_eq!(ran.before, before[..ran.before.len()], "{name} {standard}");
    let changed = ran.after.unwrap();
    assert_eq!(changed, after[..changed.len()], "{name} {standard}");
}

/// KNOWN WRONG in the ordinary mode alone, before this rule too. The
/// destination has the better operator, and a lambda's `noexcept` shows which
/// one it selects (5 becomes 11). Verify cannot decide such a specialization:
/// the engine and the ladders refuse it, and the ordinary mode publishes
/// beside it.
#[test]
fn wp730_a_gained_operator_that_a_lambdas_noexcept_shows_known_wrong() {
    let shows = |operand: &str, parameter: &str| {
        let template = format!(
            "template <class T> int pick(T t) {{
  auto l = [](auto x) noexcept(noexcept(x % {operand})) {{ return 0; }};
  return noexcept(l(t)) ? 5 : 11;
}}\n"
        );
        let call = "return pick(other::W());";
        program([
            main(call),
            ("own.h", format!("{HEAD}#include \"dep/op.h\"\nnamespace $NS {{\n{template}}}\n")),
            (
                "dep/op.h",
                format!(
                    "{HEAD}namespace other {{ struct W {{}};
template <class T> constexpr char operator%(W, T) noexcept {{ return 5; }}
}}
namespace acme {{ constexpr int operator%(other::W, {parameter}) {{ return 11; }} }}\n"
                ),
            ),
        ])
    };
    let mut bit_int = shows("(_BitInt(32))1", "_BitInt(32)");
    bit_int.clang_only = true;
    for standard in STANDARDS {
        changes_in_the_ordinary_mode(
            "lambda-noexcept",
            standard,
            &shows("1", "int"),
            [5, 5],
            [11, 11],
        );
        changes_in_the_ordinary_mode("lambda-bit-int", standard, &bit_int, [5, 5], [11, 11]);
    }
}
