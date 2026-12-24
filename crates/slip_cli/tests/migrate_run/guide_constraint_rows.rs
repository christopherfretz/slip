//! WP-774, whole runs: a class template whose constructor has a constraint,
//! so that the compiler makes a deduction guide with that constraint.
//!
//! The names the constraint finds are compared in `<order>` now. In the judged
//! engine that is one refusal fewer, not a published file: the guide's
//! satisfaction has no account (`substitution/no-account`), and the engine
//! accepts no reader with it. The ordinary mode published the small file and
//! the right twin before, and still does. No mode publishes a wrong twin.
//!
//! The values are g++ 13's. Clang 19 rejects the wrong twins after the move,
//! because it still picks the constrained constructor's guide.
use super::trait_builtin_constrained::{assert_gcc13_exits, run_and_check_value};
use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const ORDINARY: &[&str] = &[];
const LADDERS: &[&str] = &["--site-ladders"];
const ENGINE: &[&str] = &["--judged-control"];

/// The file the unclaimed name was reduced to, from `<ranges>` of libstdc++
/// 16.1: `tuple()` deduces through the guide of the constrained constructor.
const SMALL: &str = "\
template <class T> constexpr bool dc = true;
template <class... E> struct tuple {
  tuple() requires (dc<E> && ...);
  tuple(E...);
};
using A = decltype(tuple());
namespace legacy { struct S { int n = 3; }; }
int main() { legacy::S s; return s.n; }
";

/// `acme::operator@` is a better match than the global `operator*` when `@` is
/// `*`, and says no.
const TUP: &str = "\
template <class T> struct B { constexpr operator bool() const { return true; } };
template <class T> constexpr B<T> dc{};
template <class T, class U> constexpr bool operator*(B<T>, B<U>) { return true; }
template <class... E> struct tup {
  tup(E...) requires (dc<E> * ...);
  static constexpr int n = 7;
};
template <> struct tup<void> { tup(...); static constexpr int n = 50; };
tup(...) -> tup<void>;
namespace legacy { }
namespace acme { template <class T> constexpr bool operator@(B<T>, B<T>) { return false; } }
";
const USES_TUP: &str = "\
namespace legacy { struct S { int v; }; }
int main() { return decltype(tup(legacy::S{}, legacy::S{}))::n; }
";

/// Three classes through one guide, and two functions that are no templates:
/// `<order>` has the same set of names in both images (`spec/digest.md` §2.4,
/// "The template-keyed swap").
const THREE: &str = "\
struct A { };
struct A1 : A { };
template <class T> struct B : A1 { constexpr operator bool() const { return true; } };
template <class T> constexpr B<T> dc{};
constexpr bool operator*(A, A) { return true; }
template <class... E> struct tup {
  tup(E...) requires (dc<E> * ...);
  static constexpr int n = 7;
};
template <> struct tup<void> { tup(...); static constexpr int n = 50; };
tup(...) -> tup<void>;
namespace legacy { }
namespace acme { constexpr bool operator*(A1, A1) { return false; } struct Q { }; }
namespace third { struct R { }; }
";
const USES_THREE: &str = "\
namespace legacy { struct S { int v; }; }
int main() {
  return decltype(tup(legacy::S{}, legacy::S{}))::n
      + 0 * (decltype(tup(acme::Q{}, acme::Q{}))::n + decltype(tup(third::R{}, third::R{}))::n);
}
";

/// The rows the engine reports of the readers it did not accept, as (kind,
/// cause).
fn refusals(summary: &Value) -> Vec<(String, String)> {
    let round = rows(summary, "rounds").last().unwrap();
    let control = get_field(get_field(round, "site_ladders").unwrap(), "judged_control").unwrap();
    rows(get_field(control, "unpublished").unwrap(), "readers")
        .iter()
        .flat_map(|reader| rows(reader, "rows"))
        .map(|row| {
            let evidence = get_field(row, "evidence").unwrap();
            let what = get_field(evidence, "pre").and_then(|at| get_str(at, "what"));
            (get_str(evidence, "kind").unwrap().to_owned(), what.unwrap_or_default().to_owned())
        })
        .collect()
}

const NO_ACCOUNT: &str = "unaccounted substitution/no-account";

/// The engine names the missing account, and no name that nothing claims.
fn only_the_account(tag: &str, summary: &Value) {
    let refused = refusals(summary);
    assert!(!refused.is_empty(), "{tag}: {summary:?}");
    for (kind, what) in &refused {
        assert_eq!((kind.as_str(), what.as_str()), ("DerivedIndeterminate", NO_ACCOUNT), "{tag}");
    }
}

#[test]
fn a_synthesized_guides_constraint_leaves_only_the_missing_account() {
    let right = format!("{}{USES_TUP}", TUP.replace('@', "%"));
    for standard in STANDARDS {
        for (name, source, value) in [("small", SMALL, 3), ("right", right.as_str(), 7)] {
            for (mode, options, stop, publishes) in [
                ("engine", ENGINE, "rejected", false),
                ("ladders", LADDERS, "reader_not_accepted", false),
                ("ordinary", ORDINARY, "refusal_free", true),
            ] {
                let tag = format!("guide-rows-{name}-{mode}-{standard}");
                let (summary, patch) =
                    run_and_check_value(&tag, standard, source, "", options, value);
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
                assert_eq!(!patch.is_empty(), publishes, "{tag}:\n{patch}");
                if mode == "engine" {
                    only_the_account(&tag, &summary);
                }
            }
        }
    }
}

/// `main` returns 7 as written and 50 when `S` moves, so nothing may be
/// published.
#[test]
fn a_synthesized_guides_wrong_twin_is_never_published() {
    let twins = [
        ("fold", TUP.replace('@', "*"), USES_TUP),
        ("three-classes", THREE.to_owned(), USES_THREE),
    ];
    for standard in STANDARDS {
        for (name, header, owned) in &twins {
            for (mode, options, stop) in [
                ("engine", ENGINE, "rejected"),
                ("ladders", LADDERS, "base_verified"),
                ("ordinary", ORDINARY, "verify_rejected"),
            ] {
                let tag = format!("guide-rows-wrong-{name}-{mode}-{standard}");
                let root = test_root(&tag);
                let source = format!("#include \"dep/shape.h\"\n{owned}");
                let flag = format!("\"-std={standard}\"");
                let summary = run_configured(
                    &root,
                    "40",
                    &source,
                    "",
                    &[("dep/shape.h", header)],
                    options,
                    |db| {
                        let raw = fs::read_to_string(db).unwrap();
                        fs::write(db, raw.replace("\"-std=c++20\"", &flag)).unwrap();
                    },
                );
                assert_eq!(get_str(&summary, "stop_reason"), Some(stop), "{tag}: {summary:?}");
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                assert!(patch.is_empty(), "{tag}: published\n{patch}");
                if mode != "engine" {
                    continue;
                }
                let refused = refusals(&summary);
                let has = |kind: &str, cause: Option<&str>| {
                    refused.iter().any(|(k, w)| k == kind && cause.is_none_or(|c| c == w))
                };
                assert!(has("Changed", None), "{tag}: main() changed: {refused:?}");
                assert!(has("DerivedIndeterminate", Some(NO_ACCOUNT)), "{tag}: {refused:?}");

                let src = root.join("src");
                assert_gcc13_exits(&format!("{tag}-before"), standard, &src, 7);
                let moved = root.join("moved");
                fs::create_dir_all(moved.join("dep")).unwrap();
                fs::write(moved.join("dep/shape.h"), header).unwrap();
                fs::write(moved.join("m.cpp"), source.replace("legacy", "acme")).unwrap();
                assert_gcc13_exits(&format!("{tag}-moved"), standard, &moved, 50);
            }
        }
    }
}
