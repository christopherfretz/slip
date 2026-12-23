//! The destination has a candidate that a lookup tries and rejects, and that
//! instantiates a class whose static data member starts
//! (`spec/landed/migrate/WP-631.md`).
//!
//! `touch(legacy::E())` picks `::touch(...)` in both images. After the move it
//! also looks at `acme::touch(const K<int>&)`, rejects it, and in doing so
//! instantiates `K<int>`, which starts `St<int>::v` before `St<long>::v`. No
//! outcome of a lookup differs. g++ 13.3, g++ 14.2 and clang 19.1 change
//! 7 -> 50, at -O0 and -O2, at C++17 (where there are no concepts), C++20 and
//! C++23.

use super::engine::ENGINE;
use super::*;

/// The candidate is declared in the read-only header, or in the unit.
const PLACES: [&str; 2] = ["header", "unit"];

macro_rules! candidate {
    ($carrier:literal) => {
        [
            candidate!($carrier, "namespace acme { int touch(const K<int> &); }\n", ""),
            candidate!($carrier, "", "namespace acme { int touch(const K<int> &); }\n"),
        ]
    };
    ($carrier:literal, $header:literal, $unit:literal) => {
        Program {
            header: concat!(
                "inline int n = 7;
template <class T> struct St { static int v; };
template <class T> int St<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&St<T>::v ? 1 : 2]; };
int touch(...);
template <class T> struct K2 { char c[&St<T *>::v ? 1 : 2]; };
int touch(const K2<int> &);
template <class...> using vt = void;
",
                $header,
                $carrier
            ),
            units: &[(
                "m.cpp",
                concat!(
                    "#include \"dep/d.h\"\n",
                    $unit,
                    "namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
int *b = &St<long>::v;
int *a = &St<int>::v;
int z = sizeof(K<int>);
int main() { return x == 9 ? n : 9; }
"
                ),
            )],
        }
    };
}

/// Where the call stands, and whether that needs C++20.
const CARRIERS: [(&str, bool, [Program; 2]); 7] = [
    (
        "argument-of-a-partial-specialization",
        false,
        candidate!(
            "template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, vt<decltype(touch(T())), T>> { static constexpr int v = 9; };
"
        ),
    ),
    (
        "size-in-a-partial-specialization",
        false,
        candidate!(
            "template <class T, class U = void> struct X { static constexpr int v = 7; };
template <int> struct N { using type = void; };
template <class T> struct X<T, typename N<sizeof(touch(T())) + 4>::type> { static constexpr int v = 9; };
"
        ),
    ),
    (
        "default-type-of-a-function-template",
        false,
        candidate!(
            "template <class T, class = decltype(touch(T())), class = T> constexpr int pick(T *) { return 9; }
template <class T> constexpr int pick(...) { return 7; }
template <class T> struct X { static constexpr int v = pick<T>((T *)0); };
"
        ),
    ),
    (
        "default-value-of-a-function-template",
        false,
        candidate!(
            "template <class T, int = sizeof(touch(T())), class = T> constexpr int pick(T *) { return 9; }
template <class T> constexpr int pick(...) { return 7; }
template <class T> struct X { static constexpr int v = pick<T>((T *)0); };
"
        ),
    ),
    (
        "return-type-of-a-function-template",
        false,
        candidate!(
            "template <class T> constexpr auto pick(T *) -> decltype(touch(T()), int(), 0) { return 9; }
template <class T> constexpr int pick(...) { return 7; }
template <class T> struct X { static constexpr int v = pick<T>((T *)0); };
"
        ),
    ),
    (
        "alias-template",
        false,
        candidate!(
            "template <class T> using R = decltype(touch(T()), int());
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct X<T, vt<R<T>>> { static constexpr int v = 9; };
"
        ),
    ),
    (
        "concept",
        true,
        candidate!(
            "template <class T> concept C = requires (T t) { touch(t); };
template <class T> struct X { static constexpr int v = C<T> ? 9 : 7; };
"
        ),
    ),
];

/// The engine leaves no reader open, so the gate decides there as well.
#[test]
fn a_rejected_candidate_that_starts_a_static_member_is_not_published() {
    for (mode, options) in [("-engine", ENGINE), ("-ladders", LADDERS), ("", &[][..])] {
        for (carrier, from_20, places) in CARRIERS {
            for (place, program) in PLACES.into_iter().zip(places) {
                for standard in STANDARDS {
                    if from_20 && standard == "c++17" {
                        continue;
                    }
                    let tag = format!("candidate-{carrier}-{place}{mode}");
                    let ran = Ran::new(&tag, program, standard, options);
                    ran.assert_refused(ORDER);
                    let started = strs(ran.row(0), "variables");
                    let expected = ["St<int *>::v", "St<int>::v", "St<long>::v"];
                    assert_eq!(started, expected, "{tag} {standard}");
                }
            }
        }
    }
}
