//! WP-641. A failed attempt made in a declaration that has no unit of its own
//! is held by the nearest unit around that declaration, by Kiln's record of
//! what holds what: a local variable's initialiser, a parameter's default
//! argument, a lambda, and each of them inside another.

use std::collections::BTreeSet;

use super::*;

const PROGRAM: &str = "
namespace kit {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class E> struct is_mask { static constexpr bool value = false; };
}
namespace outer {
template <class E, class = typename kit::enable_if<kit::is_mask<E>::value>::type>
constexpr int operator|(E, E) { return 1; }
enum F { A = 1, B = 2 };
ALT
BODY
}";

/// What a wrong image selects instead of the built-in operator.
const ALT: &str = "constexpr int operator|(F, F) { return 7; }";

/// A name, the standards, the program, and its `A | B`'s holder: the name of
/// the one entity whose units they are, or why the place proves nothing.
type Holder =
    (&'static str, &'static [&'static str], &'static str, Result<&'static str, &'static str>);

const ALL: &[&str] = &["c++17", "c++20", "c++23"];
/// Lambdas in unevaluated operands and in types.
const NEW: &[&str] = &["c++20", "c++23"];
const NONE: Result<&str, &str> = Err("place/no-holder-unit");

const HOLDERS: &[Holder] = &[
    (
        "a parameter's type",
        ALL,
        "int f(char (&)[A | B]) { return 0; }",
        Ok("outer::f(char (&)[3])"),
    ),
    (
        "a parameter of a parameter's type",
        ALL,
        "int f(int (*)(char (&)[A | B])) { return 0; }",
        Ok("outer::f(int (*)(char (&)[3]))"),
    ),
    ("a parameter of an alias's type", ALL, "using X = int(char (&)[A | B]);", Ok("outer::X")),
    (
        "a lambda's return type",
        ALL,
        "int f() { auto l = []() -> char (*)[A | B] { return nullptr; }; return sizeof(*l()); }",
        Ok("outer::f()"),
    ),
    (
        "a template parameter of a generic lambda",
        NEW,
        "int f() { return []<int N = (A | B)>() { return N; }(); }",
        Ok("outer::f()"),
    ),
    (
        "a default argument of a block-scope declaration",
        ALL,
        "int f() { int g(int v = A | B); return g(); }",
        Ok("g(int)"),
    ),
    (
        "a default argument of a block-scope declaration in a template",
        ALL,
        "template <class T> int g() { int h(int v = A | B); return h(); }\nint f() { return g<int>(); }",
        Ok("template <class> int outer::g()"),
    ),
    ("a function", ALL, "int f() { return A | B; }", Ok("outer::f()")),
    ("a local variable", ALL, "int f() { int v = A | B; return v; }", Ok("outer::f()")),
    (
        "a static local variable",
        ALL,
        "int f() { static int v = A | B; return v; }",
        Ok("outer::f()"),
    ),
    ("a local enumerator", ALL, "int f() { enum { V = A | B }; return V; }", Ok("outer::f()")),
    (
        "a local alias",
        ALL,
        "int f() { using V = char[A | B]; return sizeof(V); }",
        Ok("outer::f()"),
    ),
    (
        "the declaration of a condition",
        ALL,
        "int f() { if (int v = A | B) return v; return 0; }",
        Ok("outer::f()"),
    ),
    ("a loop's variable", ALL, "int f() { for (int v = A | B;;) return v; }", Ok("outer::f()")),
    ("a default argument", ALL, "int f(int v = A | B) { return v; }", Ok("outer::f(int)")),
    (
        "a default argument of a member",
        ALL,
        "struct S { int f(int v = A | B) { return v; } };",
        Ok("outer::S::f(int)"),
    ),
    ("a lambda", ALL, "int f() { return [] { return A | B; }(); }", Ok("outer::f()")),
    (
        "a local variable's lambda",
        ALL,
        "int f() { auto l = [] { return A | B; }; return l(); }",
        Ok("outer::f()"),
    ),
    (
        "a local variable in a lambda",
        ALL,
        "int f() { return [] { int v = A | B; return v; }(); }",
        Ok("outer::f()"),
    ),
    (
        "a lambda in a lambda",
        ALL,
        "int f() { return [] { return [] { return A | B; }(); }(); }",
        Ok("outer::f()"),
    ),
    (
        "a local variable in a lambda in a lambda",
        ALL,
        "int f() { return [] { return [] { int v = A | B; return v; }(); }(); }",
        Ok("outer::f()"),
    ),
    (
        "a generic lambda",
        ALL,
        "int f() { return [](auto) { return A | B; }(0); }",
        Ok("outer::f()"),
    ),
    (
        "a local variable in a generic lambda",
        ALL,
        "int f() { return [](auto) { int v = A | B; return v; }(0); }",
        Ok("outer::f()"),
    ),
    (
        "a lambda in a generic lambda",
        ALL,
        "int f() { return [](auto) { return [] { return A | B; }(); }(0); }",
        Ok("outer::f()"),
    ),
    (
        "a generic lambda's specialisation",
        ALL,
        "int f() { return [](auto a) { return a | B; }(A); }",
        Ok("outer::f()::local(0)::operator()<outer::F>(outer::F) const"),
    ),
    (
        "a local variable in a generic lambda's specialisation",
        ALL,
        "int f() { return [](auto a) { int v = a | B; return v; }(A); }",
        Ok("outer::f()::local(0)::operator()<outer::F>(outer::F) const"),
    ),
    ("an init-capture", ALL, "int f() { return [v = A | B] { return v; }(); }", Ok("outer::f()")),
    (
        "a lambda's default argument",
        ALL,
        "int f() { return [](int v = A | B) { return v; }(); }",
        Ok("outer::f()"),
    ),
    (
        "a lambda in a default member initialiser",
        ALL,
        "struct S { int v = [] { return A | B; }(); };",
        Ok("outer::S::v"),
    ),
    (
        "a local variable in a lambda in a default member initialiser",
        ALL,
        "struct S { int v = [] { int w = A | B; return w; }(); };",
        Ok("outer::S::v"),
    ),
    (
        "a lambda in a default argument",
        ALL,
        "int f(int v = [] { return A | B; }()) { return v; }",
        Ok("outer::f(int)"),
    ),
    (
        "a lambda in a constructor",
        ALL,
        "struct S { int v; S() { auto l = [] { return A | B; }; v = l(); } };",
        Ok("outer::S::S()"),
    ),
    (
        "a lambda in a constructor's initialiser",
        ALL,
        "struct S { int v; S() : v([] { return A | B; }()) {} };",
        Ok("outer::S::S()"),
    ),
    (
        "a local variable in a constructor",
        ALL,
        "struct S { int v; S() { int w = A | B; v = w; } };",
        Ok("outer::S::S()"),
    ),
    (
        "a lambda in a variable's initialiser",
        ALL,
        "inline int v = [] { return A | B; }();",
        Ok("outer::v"),
    ),
    (
        "a lambda in a static data member's initialiser",
        ALL,
        "struct S { static inline int v = [] { return A | B; }(); };",
        Ok("outer::S::v"),
    ),
    (
        "a lambda in a function template",
        ALL,
        "template <class T> int g() { return [] { return A | B; }(); }\nint f() { return g<int>() + g<char>(); }",
        Ok("template <class> int outer::g()"),
    ),
    (
        "a local variable in a function template",
        ALL,
        "template <class T> int g() { int v = A | B; return v; }\nint f() { return g<int>() + g<char>(); }",
        Ok("template <class> int outer::g()"),
    ),
    (
        "a lambda in a function template's specialisation",
        ALL,
        "template <class T> int g(T a) { return [=] { return a | T(2); }(); }\nint f() { return g(A); }",
        Ok("outer::g<outer::F>(outer::F)"),
    ),
    (
        "a local variable in a lambda in a function template's specialisation",
        ALL,
        "template <class T> int g(T a) { return [=] { int v = a | T(2); return v; }(); }\nint f() { return g(A); }",
        Ok("outer::g<outer::F>(outer::F)"),
    ),
    (
        "a lambda in a class template's member",
        ALL,
        "template <class T> struct S { int g(T a) { return [=] { return a | T(2); }(); } };\nint f() { return S<F>().g(A); }",
        Ok("outer::S<outer::F>::g(outer::F)"),
    ),
    (
        "a lambda in a class template's default member initialiser",
        ALL,
        "template <class T> struct S { int v = [] { return T(1) | T(2); }(); };\nint f() { return S<F>().v; }",
        Ok("outer::S<outer::F>::v"),
    ),
    (
        "a lambda in the type of an alias",
        NEW,
        "using X = decltype([] { return A | B; });\nint f() { return X{}(); }",
        Ok("outer::X"),
    ),
    (
        "a lambda in the type of a local alias",
        NEW,
        "int f() { using X = decltype([] { return A | B; }); return X{}(); }",
        Ok("outer::f()"),
    ),
    (
        "a lambda in the type of a data member",
        NEW,
        "struct S { decltype([] { return A | B; }) x; };",
        Ok("outer::S::x"),
    ),
    (
        "a lambda in the type of a variable",
        NEW,
        "inline decltype([] { return A | B; }) x;",
        Ok("outer::x"),
    ),
    (
        "a lambda in a template argument",
        NEW,
        "template <class T> struct S { T x; };\nint f() { return S<decltype([] { return A | B; })>().x(); }",
        Ok("outer::f()"),
    ),
    (
        "a lambda in a noexcept-specifier",
        NEW,
        "int f() noexcept([] { return (A | B) == 3; }()) { return 0; }",
        Ok("outer::f()"),
    ),
    ("a lambda in a base", NEW, "struct S : decltype([] { return A | B; }) {};", NONE),
    ("a lambda in an enumerator", NEW, "enum E { V = [] { return A | B; }() };", NONE),
    (
        "a lambda in the type of an alias template",
        NEW,
        "template <class T> using X = decltype([] { return A | B; });\nint f() { return X<int>{}(); }",
        NONE,
    ),
    (
        "a lambda in a constraint",
        NEW,
        "template <class T> requires ([] { return (A | B) == 3; }()) int f(T) { return 7; }",
        Ok("template <class> requires (...()) int outer::f(type-parameter-0-0)"),
    ),
    (
        "a lambda in a concept",
        NEW,
        "template <class T> concept C = [] { return (A | B) == 3; }();\nint f() { return C<int>; }",
        Ok("outer::C"),
    ),
    (
        "a lambda in a default template argument",
        NEW,
        "template <class T, int N = [] { return A | B; }()> int g() { return N; }\nint f() { return g<int>(); }",
        Ok("template <class, int> int outer::g()"),
    ),
    (
        "a default template argument",
        ALL,
        "template <int N = (A | B)> int g() { return N; }\nint f() { return g<>(); }",
        Ok("template <int> int outer::g()"),
    ),
    (
        "a lambda in an array bound",
        ALL,
        "int f() { char a[([] { return A | B; }())]; return sizeof(a); }",
        NONE,
    ),
    (
        "a member of a local class",
        ALL,
        "int f() { struct S { int g() { return A | B; } }; return S().g(); }",
        NONE,
    ),
    (
        "a local variable in a member of a local class",
        ALL,
        "int f() { struct S { int g() { int v = A | B; return v; } }; return S().g(); }",
        NONE,
    ),
    (
        "a lambda in a member of a local class",
        ALL,
        "int f() { struct S { int g() { return [] { return A | B; }(); } }; return S().g(); }",
        NONE,
    ),
    (
        "a member of a class in a local class",
        ALL,
        "int f() { struct S { struct U { int g() { return A | B; } }; }; return S::U().g(); }",
        NONE,
    ),
    (
        "a default member initialiser of a local class",
        ALL,
        "int f() { struct S { int v = A | B; }; return S().v; }",
        NONE,
    ),
    (
        "a lambda in a default member initialiser of a local class",
        ALL,
        "int f() { struct S { int v = [] { return A | B; }(); }; return S().v; }",
        Ok("outer::f()::local(0)::(anonymous class)"),
    ),
    (
        "a constructor of a local class",
        ALL,
        "int f() { struct S { int v; S() : v(A | B) {} }; return S().v; }",
        NONE,
    ),
    (
        "a member of a local class in a lambda",
        ALL,
        "int f() { return [] { struct S { int g() { return A | B; } }; return S().g(); }(); }",
        NONE,
    ),
];

/// Every place of `A | B` proves through the units of the named entity and of
/// no other. A wrong image selects another function there, of the same type,
/// and then those units are not the same: that is what the proof rests on.
#[test]
fn a_place_in_an_entity_without_a_unit_is_held_by_the_unit_around_it() {
    let mut wrong = Vec::new();
    for &(name, standards, body, holder) in HOLDERS {
        for standard in standards {
            let digest = |alt: &str| {
                let src = PROGRAM.replace("ALT", alt).replace("BODY", body);
                inspect_std(&src, standard, &RuleTable::empty(), &Extra::default(), |_| ()).0
            };
            let (before, after) = (digest(""), digest(ALT));
            let feeds: Vec<_> = before.attempts.iter().filter(|f| f.outers.is_empty()).collect();
            assert!(!feeds.is_empty(), "{name}, {standard}: no attempt");
            for f in feeds {
                let found = match &f.holders {
                    Err(why) => Err(*why),
                    Ok(keys) => {
                        let names: BTreeSet<&str> = before
                            .names
                            .iter()
                            .filter(|(k, _)| keys.contains(k))
                            .map(|(_, n)| n.split("::<").next().unwrap())
                            .collect();
                        assert_ne!(
                            units(&before, keys),
                            units(&after, keys),
                            "{name}, {standard}: the units are the same"
                        );
                        Ok(names)
                    }
                };
                if found != holder.map(|h| BTreeSet::from([h])) {
                    wrong.push(format!("{name}, {standard}: {found:?}, not {holder:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The units of `o` with one of `keys`, as `(key, digest)`, sorted.
fn units(o: &Output, keys: &[Digest]) -> Vec<(Digest, Digest)> {
    let mut u: Vec<_> = o
        .digests
        .groups
        .iter()
        .flat_map(|g| g.units.iter().flatten())
        .filter(|u| keys.contains(&u.key))
        .map(|u| (u.key, u.digest))
        .collect();
    u.sort_unstable();
    u
}
