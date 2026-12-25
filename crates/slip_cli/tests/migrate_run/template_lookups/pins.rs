//! Programs whose end the rule for template lookups neither causes nor cures:
//! each states what it waits for.
use super::*;

/// A class template with a defaulted comparison. The directive of the file
/// finds what the dependency has in `acme` once it moves: a better comparison
/// of the member (7 becomes 50), which every mode refuses, or one of another
/// class, which every mode publishes.
#[test]
fn wp730_a_better_operator_of_a_defaulted_comparison_is_refused() {
    let compares = |head: &str, result: &str, op: &str, equal: &str, friend: &str, call: &str| {
        [("E", 50), ("Q", 7)].map(|(class, after)| {
            let less = if equal == "true" { "false" } else { "std::strong_ordering::less" };
            let main = format!(
                "#include \"dep/dep.h\"
struct E {{ int v; }}; struct Q {{}};
template <class T> constexpr {result} operator{op}(const T &, const T &) {{ return {equal}; }}
namespace $NS {{ inline int other() {{ return 0; }} }}
using namespace $NS;
template <class T> struct W {{ E e; {friend} = default; }};
int main() {{ return {call} ? 7 : 50; }}\n"
            );
            let dep = format!(
                "#pragma once\n{head}struct E; struct Q;
namespace acme {{ constexpr {result} operator{op}(const {class} &, const {class} &) {{ return {less}; }} }}\n"
            );
            (after, programs::program([("m.cpp", main), ("dep/dep.h", dep)]))
        })
    };
    let equal = compares(
        "",
        "bool",
        "==",
        "true",
        "friend bool operator==(const W &, const W &)",
        "W<int>{} == W<int>{}",
    );
    let three_way = compares(
        "#include <compare>\n",
        "std::strong_ordering",
        "<=>",
        "std::strong_ordering::equal",
        "std::strong_ordering operator<=>(const W &) const",
        "(W<int>{} <=> W<int>{}) == 0",
    );
    for (name, twins) in [("friend", equal), ("three-way", three_way)] {
        for (after, program) in twins {
            for standard in ["c++20", "c++23"] {
                let name = format!("defaulted-{name}-{after}");
                let moved = program.moved(&name, standard);
                assert_eq!(moved, vec![after; moved.len()], "{name} {standard}");
                for mode in MODES {
                    let ran = program.ran_in(&name, standard, mode);
                    if after == 7 {
                        ran.publishes(7);
                        continue;
                    }
                    ran.never_changes(7);
                    ran.withholds("base_verified");
                    if mode == ENGINE {
                        let rows = BTreeSet::from(["finding/DerivedChanged".to_owned()]);
                        assert_eq!(ran.refusing(), [("m.cpp".to_owned(), rows)], "{name}");
                    }
                }
            }
        }
    }
}

/// A right program refused (KNOWN LIMIT), on main too: beside the `==` of the
/// namespace the front end calls the defaulted `!=` deleted, and the run ends
/// before it plans. Both compilers accept it. It turns with a pin move of the
/// front end.
#[test]
fn wp730_a_defaulted_not_equal_is_called_deleted_known_limit() {
    let program = programs::program([
        (
            "m.cpp",
            "#include \"dep/dep.h\"
template <class T> constexpr bool operator==(const T &, const T &) { return true; }
namespace legacy { inline int other() { return 0; } }
using namespace legacy;
template <class T> struct W { int v; bool operator!=(const W &) const = default; };
int main() { return W<int>{} != W<int>{} ? 50 : 7; }
".to_owned(),
        ),
        (
            "dep/dep.h",
            "#pragma once
template <class T> struct W;
namespace acme { template <class T> constexpr bool operator==(const W<T> &, const W<T> &) { return false; } }
".to_owned(),
        ),
    ]);
    for standard in ["c++20", "c++23"] {
        // No text of it moves: these are the values before.
        let values = program.moved("defaulted-not-equal", standard);
        assert!(values.iter().all(|v| *v == 7), "{values:?}");
        let (code, stderr, ran) = program.run("defaulted-not-equal", standard, &[]);
        assert_eq!(code, 1, "{standard}: {stderr}");
        assert!(stderr.contains("its 'operator!=' is implicitly deleted"), "{stderr}");
        ran.unwrap().withholds("fold_error");
    }
}

const TRAIT: &Files = &[
    (
        "m.cpp",
        "#include \"own.h\"
namespace legacy { int run() { return use(other::W()); } }
int main() { return legacy::run(); }
",
    ),
    (
        "own.h",
        "#pragma once
#include \"dep/tt.h\"
#include \"dep/w.h\"
namespace legacy {
struct Str {
  int n = 0;
  template <class T, class = stdx::enable_if_t<stdx::ctor<stdx::Any, T>::value>> Str(T) {}
};
inline int operator%(Str, Str) { return 11; }
}
#include \"dep/use.h\"
",
    ),
    (
        "dep/tt.h",
        "#pragma once
namespace stdx {
template <bool B> struct bc { static constexpr bool value = B; };
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T, class... A> using ctor_impl = bc<__is_constructible(T, A...)>;
template <class T, class... A> struct ctor : ctor_impl<T, A...> {};
struct Any { template <class T> Any(T) {} };
struct No { No(int *); };
}
",
    ),
    (
        "dep/w.h",
        "#pragma once
namespace other { struct W { int w = 1; }; inline int operator%(W, W) { return 7; } }
",
    ),
    (
        "dep/use.h",
        "#pragma once
namespace legacy {
template <class T> int use(T t) { return t % t; }
}
",
    ),
];

/// KNOWN LIMIT (WP-733): a right program, 7 before and after. The operator that
/// leaves was only a candidate, and its conversion named `enable_if`, whose
/// specializations are then in the first image alone. The comparison cannot say
/// why they are gone, so no judged mode publishes; the ordinary mode does.
#[test]
fn wp730_a_trait_that_only_a_lost_candidate_asked_known_limit() {
    for standard in STANDARDS {
        let ran = migrate("trait", standard, TRAIT, ENGINE);
        ran.rejects();
        let row = BTreeSet::from(["finding/DerivedChanged".to_owned()]);
        assert_eq!(ran.refusing(), [("m.cpp".to_owned(), row)], "{standard}");
        migrate("trait", standard, TRAIT, LADDERS).withholds("reader_not_accepted");
        migrate("trait", standard, TRAIT, &[]).publishes(7);
    }
}
