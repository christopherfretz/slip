//! WP-267 (WP-153 stage a): Slip parses with Kiln's substitution keys on
//! (`-fkiln-written-ref-keys`, Kiln `spec/ast.md` §18.14) whenever it
//! asks for the written-reference table, and the front end's verdict on
//! the "Nope twins" of the digest's substitution-unit cases
//! (`slip_digest/tests/subst_partial_match.rs`).
//!
//! A Nope twin names a member `T::Nope` that `n::S` does not have, where
//! the case names `T::X`. clang accepts every twin here (SFINAE: the
//! partial does not match, the primary is used; design 231r
//! `nope-results.txt`), and so must Kiln, with no committed
//! `PartialMatch` key: a match that failed has nothing to root. The case
//! itself commits one key per match.

use slip_kiln::kiln::ast::written_refs::{SubstKind, SubstOutcome};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

const HEAD: &str = "struct Base { struct X { int m; }; };\n\
namespace n { struct S : Base { struct X { int m; }; }; }\n\
template <class...> using void_t = void;\n\
#define MX(a) a\n\
#define TX(T) typename T::X\n";

/// `(name, body, matches)`: the bodies of the digest's cases, `T::X`
/// spelled `T::@`.
const CASES: &[(&str, &str, usize)] = &[
    (
        "p_partial_spec_args",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::@>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
        1,
    ),
    (
        "p_var_partial_spec_args",
        "template <class T, class = void> constexpr int pv = 0;\n\
         template <class T> constexpr int pv<T, void_t<typename T::@>> = 0;\n\
         int u = pv<n::S>;\n",
        1,
    ),
    (
        "c2",
        "template <class P> struct O { template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::@>> { static constexpr int v = 0; }; };\n\
         int u = O<int>::PS<n::S>::v;\n",
        1,
    ),
    (
        "c3",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::@>> { static constexpr int v = 0; };\n\
         template <class T> int g() { return PS<T>::v; }\n\
         int u = g<n::S>();\n",
        1,
    ),
    (
        "ps_member",
        "template <class Q> struct Host {\n\
           template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
           template <class T> struct PS<T, void_t<typename T::@>> { static constexpr int v = 0; };\n\
         };\n\
         int u = Host<int>::PS<n::S>::v;\n",
        1,
    ),
    (
        "ps_in_fn",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::@>> { static constexpr int v = 0; };\n\
         template <class U> int f() { return PS<U>::v; }\n\
         int u = f<n::S>();\n",
        1,
    ),
    (
        "ps_macro",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<MX(typename T::@)>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
        1,
    ),
    (
        "ps_macro_twice",
        "template <class T, class = void, class = void> struct PS3 { static constexpr int v = 0; };\n\
         template <class T> struct PS3<T, void_t<MX(typename T::@)>, void_t<MX(typename T::@)>> { static constexpr int v = 0; };\n\
         int u = PS3<n::S>::v;\n",
        1,
    ),
    (
        "tw1",
        "template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::@>, void_t<typename T::@>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
        1,
    ),
    (
        "tw2",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::@, typename T::@ *, decltype(sizeof(typename T::@))>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
        1,
    ),
    (
        "tw3",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::@>> { typename T::@ m; static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
        1,
    ),
    (
        "pm1",
        "template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<MX(typename T::@)>, void_t<MX(typename T::@)>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
        1,
    ),
    (
        "nested",
        "template <class T, class = void> struct In { static constexpr int v = 0; };\n\
         template <class T> struct In<T, void_t<typename T::@>> { static constexpr int v = 1; };\n\
         template <class T, class = void> struct Out { static constexpr int v = 0; };\n\
         template <class T> struct Out<T, void_t<typename T::@>> { static constexpr int v = In<T>::v; };\n\
         int u = Out<n::S>::v;\n",
        2,
    ),
    (
        "pack",
        "template <class... T> struct L {};\n\
         template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class... T> struct PS<L<T...>, void_t<typename T::@...>> { static constexpr int v = 0; };\n\
         int u = PS<L<n::S, n::S>>::v;\n",
        1,
    ),
];

/// `(accepted, keys on, keys complete, substituted PartialMatch keys)`.
fn front_end(body: &str) -> (bool, bool, bool, usize) {
    let src = format!("{HEAD}{body}");
    let files = [("main.cpp", src.as_str())];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        let refs = &p.ast.written_refs;
        let keys = refs
            .subst_keys()
            .filter(|(_, k)| {
                k.kind == SubstKind::PartialMatch && k.outcome == SubstOutcome::Substituted
            })
            .count();
        (p.errors == 0, refs.subst_keys_on(), refs.subst_keys_complete(), keys)
    })
    .expect("snippet parses")
}

#[test]
fn keys_are_on_with_the_tables() {
    let (accepted, on, complete, _) = front_end("int u = 0;\n");
    assert!(accepted);
    assert!(on, "Slip parses with -fkiln-written-ref-keys whenever written refs are on");
    assert!(complete);
}

#[test]
fn cases_commit_one_key_per_match() {
    for (name, body, matches) in CASES {
        let (accepted, on, complete, keys) = front_end(&body.replace('@', "X"));
        assert!(accepted, "{name}");
        assert!(on && complete, "{name}");
        assert_eq!(keys, *matches, "{name}");
    }
}

#[test]
fn nope_twins_accepted_without_key() {
    for (name, body, _) in CASES {
        let (accepted, on, complete, keys) = front_end(&body.replace('@', "Nope"));
        assert!(accepted, "{name}: clang accepts the Nope twin (SFINAE)");
        assert!(on && complete, "{name}");
        assert_eq!(keys, 0, "{name}: a failed match commits no key");
    }
}

/// The WA-1 fixtures' bodies (`slip_digest/tests/subst_partial_match.rs`),
/// for the keys on/off comparison below.
const WA1: &[&str] = &[
    "template <class T> struct E { typedef void type; };\n\
     template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
     template <class T> struct PP<T, typename E<typename T::X>::type> { static constexpr int v = 1; };\n\
     int u = PP<n::S>::v;\n",
    "template <class T> struct E { typedef void type; };\n\
     template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
     template <class T> struct PP<T, void_t<typename E<typename T::X>::type>> { static constexpr int v = 1; };\n\
     int u = PP<n::S>::v;\n",
    "template <class T> struct E { typedef int type; };\n\
     template <class T, int = 0> struct PP { static constexpr int v = 0; };\n\
     template <class T> struct PP<T, sizeof(typename E<typename T::X>::type) * 0> { static constexpr int v = 1; };\n\
     int u = PP<n::S>::v;\n",
    "template <class T> struct E { typedef void type; };\n\
     template <class... T> struct PP { static constexpr int v = 0; };\n\
     template <class T> struct PP<T, typename E<typename T::X>::type> { static constexpr int v = 1; };\n\
     int u = PP<n::S, void>::v;\n",
];

/// Every live `specs()` row (§18.9), as text, and whether keys were on.
fn specs(body: &str, keys_off: bool) -> (bool, Vec<String>) {
    let src = format!("{HEAD}{body}");
    let files = [("main.cpp", src.as_str())];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = Extra { subst_keys_off: keys_off, ..Extra::default() };
    parse_with_tables(&snippet, &extra, |p| {
        let refs = &p.ast.written_refs;
        let rows = refs.specs().map(|(id, r)| format!("{id:?} {r:?}")).collect();
        (refs.subst_keys_on(), rows)
    })
    .expect("snippet parses")
}

/// N-4 (review of WP-267): turning the substitution keys on changes no
/// `specs()` row, so the digest's spec-reading paths (relocate's
/// `is_adl`, §2.5 limit `substitution-rows-not-read-by-relocate`) see the
/// same table either way. PCH is out of reach: an observer with a PCH is
/// refused before any unit is made (`check.rs`).
#[test]
fn specs_equal_with_keys_on_and_off() {
    let bodies = CASES
        .iter()
        .flat_map(|(_, b, _)| [b.replace('@', "X"), b.replace('@', "Nope")])
        .chain(WA1.iter().map(ToString::to_string));
    let mut seen = 0;
    for body in bodies {
        let (on, with) = specs(&body, false);
        let (off_on, without) = specs(&body, true);
        assert!(on && !off_on, "{body}");
        assert_eq!(with, without, "{body}");
        seen += with.len();
    }
    assert!(seen > 0, "the fixtures have specialization rows");
}
