//! Programs whose end the rule for template lookups neither causes nor cures:
//! each states what it waits for.
use super::*;

/// The class template `W` has a defaulted comparison, and the directive of the
/// file finds the operator that the dependency has in `acme` once it moves.
struct Defaulted {
    name: &'static str,
    files: &'static Files,
}

const DEFAULTED: [Defaulted; 2] = [
    Defaulted {
        name: "friend",
        files: &[
            (
                "m.cpp",
                "#include \"dep/dep.h\"
struct E { int v; };
template <class T> constexpr bool operator==(const T &, const T &) { return true; }
namespace legacy { inline int other() { return 0; } }
using namespace legacy;
template <class T> struct W { E e; friend bool operator==(const W &, const W &) = default; };
int main() { return W<int>{} == W<int>{} ? 7 : 50; }
",
            ),
            (
                "dep/dep.h",
                "#pragma once
struct E;
namespace acme { constexpr bool operator==(const E &, const E &) { return false; } }
",
            ),
        ],
    },
    Defaulted {
        name: "three-way",
        files: &[
            (
                "m.cpp",
                "#include \"dep/dep.h\"
struct E { int v; };
template <class T> constexpr std::strong_ordering operator<=>(const T &, const T &) { return std::strong_ordering::equal; }
namespace legacy { inline int other() { return 0; } }
using namespace legacy;
template <class T> struct W { E e; std::strong_ordering operator<=>(const W &) const = default; };
int main() { return (W<int>{} <=> W<int>{}) == 0 ? 7 : 50; }
",
            ),
            (
                "dep/dep.h",
                "#pragma once
#include <compare>
struct E;
namespace acme { constexpr std::strong_ordering operator<=>(const E &, const E &) { return std::strong_ordering::less; } }
",
            ),
        ],
    },
];

/// KNOWN WRONG on main too, in every mode (WP-650): the front end selects the
/// operators of a defaulted comparison by argument-dependent lookup alone, so
/// both images have the same one. For the member `==`, see
/// `known_wrong_a_defaulted_comparison_of_a_class_template_is_published`.
#[test]
fn wp730_a_defaulted_comparison_of_a_class_template_known_wrong() {
    for Defaulted { name, files } in &DEFAULTED {
        for standard in ["c++20", "c++23"] {
            for mode in MODES {
                let ran = migrate(&format!("defaulted-{name}"), standard, files, mode);
                assert_eq!(ran.stop(), "refusal_free", "{name} {standard} {mode:?}");
                assert!(ran.before.iter().all(|v| *v == 7), "{:?}", ran.before);
                let after = Some(vec![50; ran.before.len()]);
                assert_eq!(ran.after, after, "{name} {standard} {mode:?}: {}", ran.patch);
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
        ran.withholds("rejected");
        let row = BTreeSet::from(["unverified/DerivedChanged".to_owned()]);
        assert_eq!(ran.refusing(), [("m.cpp".to_owned(), row)], "{standard}");
        migrate("trait", standard, TRAIT, LADDERS).withholds("reader_not_accepted");
        migrate("trait", standard, TRAIT, &[]).publishes(7);
    }
}
