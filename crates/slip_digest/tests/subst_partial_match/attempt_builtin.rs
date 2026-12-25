//! WP-298. A failed attempt whose selection place chose a built-in
//! operator (`spec/verify.md` §4 step 3, `spec/landed/verify/WP-298.md`):
//! Kiln records the selection positively, a `Written` row of role
//! `Operator` with no entity, `how` `Builtin` and `REF_BUILTIN` (Kiln
//! `spec/ast.md` §18.13.1), or a specialisation's row with `SPEC_BUILTIN`
//! (§18.13.6). Such a place proves, held as a function's row is.

use super::*;
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::names::{DeclNameView, OverloadedOperator};
use slip_kiln::kiln::ast::written_refs::{
    REF_BUILTIN, REF_DEPENDENT, REF_UNRESOLVED, RefLookup, RefRole, SPEC_BUILTIN, SelectionPlace,
};

/// The brief's program: the `BitmaskEnum.h` shape. `outer::operator~` and
/// `outer::operator|`, constrained on `is_mask<E>`, are tried for the
/// operators on `S`'s unscoped enumeration and fail; the built-in
/// operators are selected.
const MASK: &str = "
namespace kit {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class E> struct is_mask { static constexpr bool value = false; };
}
namespace outer {
template <class E, class = typename kit::enable_if<kit::is_mask<E>::value>::type> E operator~(E);
template <class E, class = typename kit::enable_if<kit::is_mask<E>::value>::type> E operator|(E, E);
namespace legacy {
struct S { enum { A = 1, B = 2 }; unsigned bits;
  void set(bool b) { bits = (bits & ~A) | (b * B); } };
int both() { return S::A | S::B; }
} }
";

/// Whether `d` is an operator function (or template) spelled `op`.
fn is_operator(ast: &Ast, d: DeclId, op: OverloadedOperator) -> bool {
    matches!(ast.names.view(ast.decls.get(d).name()), DeclNameView::Operator(o) if o == op)
}

/// The feed of the deduction unit whose name starts with `prefix`.
fn deduction_feed<'o>(o: &'o Output, prefix: &str) -> &'o slip_model::relaxed::AttemptFeed {
    let keys: Vec<Digest> =
        o.names.iter().filter(|(_, n)| n.starts_with(prefix)).map(|(k, _)| *k).collect();
    let [key] = keys.as_slice() else { panic!("no one unit named {prefix}…: {:?}", o.names) };
    let feeds: Vec<_> = o.attempts.iter().filter(|f| f.key == *key).collect();
    let [f] = feeds.as_slice() else { panic!("no one feed of {prefix}: {:?}", o.attempts) };
    f
}

/// The names of a proving feed's holders, sorted and deduplicated.
fn holder_names(o: &Output, f: &slip_model::relaxed::AttemptFeed) -> Vec<String> {
    let Ok(h) = &f.holders else { panic!("the places prove nothing: {f:?}") };
    let mut names: Vec<String> =
        o.names.iter().filter(|(k, _)| h.contains(k)).map(|(_, n)| n.clone()).collect();
    names.sort();
    names.dedup();
    names
}

/// Every unit of `o` whose key is one of `keys`, as `(key, digest)`, sorted.
fn units_of(o: &Output, keys: &[Digest]) -> Vec<(Digest, Digest)> {
    let mut u: Vec<(Digest, Digest)> = o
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

const TILDE: &str = "bindings in deduction of template <class, class> type-parameter-0-0 \
                     outer::operator~(";
const PIPE: &str = "bindings in deduction of template <class, class> type-parameter-0-0 \
                    outer::operator|(";

/// Step 0 (run at the base, before the rule changed, where the feed's
/// reason was `place/no-selection`): the place of `outer::operator~`'s
/// failed deduction is a `Written` row of role `Operator`, no entity, no
/// `found`, `how` `Builtin`, `REF_BUILTIN`, neither dependent nor
/// unresolved. Pins the row's kind: if Kiln gives the place another way
/// (token-less, a specialisation's entry, a row without the mark), this
/// fails before any rule reads it.
#[test]
fn step0_builtin_operator_place_is_a_written_builtin_row() {
    let mut rows = Vec::new();
    inspect_cpp(MASK, &RuleTable::empty(), &[], |ast| {
        let refs = &ast.written_refs;
        for (id, k) in refs.subst_keys() {
            if k.kind != SubstKind::Deduction
                || !is_operator(ast, k.template, OverloadedOperator::Tilde)
            {
                continue;
            }
            assert!(matches!(k.outcome, SubstOutcome::Failed), "{k:?}");
            assert_eq!(refs.subst_place_incomplete(id), None);
            for &p in refs.subst_attempt_places(id) {
                let SelectionPlace::Written(w) = p else { panic!("not a written row: {p:?}") };
                rows.push(*refs.get(w));
            }
        }
    });
    let [r] = rows.as_slice() else { panic!("no one place: {rows:?}") };
    assert_eq!(r.role, RefRole::Operator, "{r:?}");
    assert_eq!((r.entity, r.found), (None, None), "{r:?}");
    assert_eq!(r.how, RefLookup::Builtin, "{r:?}");
    assert_ne!(r.flags & REF_BUILTIN, 0, "{r:?}");
    assert_eq!(r.flags & (REF_DEPENDENT | REF_UNRESOLVED), 0, "{r:?}");
}

/// Step 0's program: each built-in place proves, held by the function the
/// operator is written in (`S::set` for `~A`, `both` for `S::A | S::B`).
#[test]
fn builtin_operator_place_proves_through_its_holder() {
    let (o, _) = digest_cpp(MASK, &RuleTable::empty(), &[]);
    let tilde = deduction_feed(&o, TILDE);
    assert_eq!(holder_names(&o, tilde), ["outer::legacy::S::set(bool)"], "{tilde:?}");
    assert!(tilde.outers.is_empty(), "{tilde:?}");
    let pipe = deduction_feed(&o, PIPE);
    assert_eq!(holder_names(&o, pipe), ["outer::legacy::both()"], "{pipe:?}");
}

/// A specialisation's place: `~t` in `g<F>` selects the built-in operator
/// after trying `outer::operator~`. Kiln records the specialisation's row
/// with `SPEC_BUILTIN` (§18.13.6); it proves, held by `g<F>` (its own and
/// its definition unit), not by the caller.
#[test]
fn spec_builtin_place_proves_through_the_specialisation() {
    let src = "
namespace kit {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class E> struct is_mask { static constexpr bool value = false; };
}
namespace outer {
template <class E, class = typename kit::enable_if<kit::is_mask<E>::value>::type> E operator~(E);
enum F { A = 1 };
template <class T> int g(T t) { return ~t; }
int use() { return g(A); }
}";
    let mut spec_rows = 0;
    let (o, _) = inspect_cpp(src, &RuleTable::empty(), &[], |ast| {
        let refs = &ast.written_refs;
        for (id, _) in refs.subst_keys().filter(|(_, k)| k.kind == SubstKind::Deduction) {
            for &p in refs.subst_attempt_places(id) {
                let SelectionPlace::Spec(s) = p else {
                    panic!("not a specialisation's row: {p:?}")
                };
                let r = refs.spec(s);
                assert_ne!(r.flags & SPEC_BUILTIN, 0, "{r:?}");
                assert_eq!((r.entity, r.how), (None, RefLookup::Builtin), "{r:?}");
                assert_eq!(refs.get(r.entry).role, RefRole::Operator, "{r:?}");
                spec_rows += 1;
            }
        }
    });
    assert_eq!(spec_rows, 1);
    let f = deduction_feed(&o, TILDE);
    assert_eq!(
        holder_names(&o, f),
        ["outer::g<outer::F>(outer::F)", "outer::g<outer::F>(outer::F)::<definition>"],
        "{f:?}"
    );
}

/// The failing templates the variants try: a unary and binary operator, a
/// compound assignment, a comparison, all constrained on `is_mask`.
const VARIANTS: &str = "
namespace kit {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class E> struct is_mask { static constexpr bool value = false; };
template <class E> using if_mask = typename enable_if<is_mask<E>::value>::type;
}
namespace outer {
template <class E, class = kit::if_mask<E>> E operator~(E);
template <class E, class = kit::if_mask<E>> E operator|(E, E);
template <class L, class R, class = kit::if_mask<R>> L &operator|=(L &, R);
template <class E, class = kit::if_mask<E>> bool operator<(E, E);
enum F { A = 1, B = 2 };
struct C { operator int() const { return 1; } };
BODY
}";

/// `spec/verify.md` §4 step 3 "Why it is sound" (WP-298): a variant of
/// the bug class "a recorded selection read as no selection". Each body
/// tries a failing template where a built-in operator is selected; `alt`
/// declares the function that a wrong image would select instead (the
/// operator, or another conversion function of the operand).
/// `holder` is the name prefix of every holder when the place proves, or
/// the reason it does not.
struct Variant {
    name: &'static str,
    body: &'static str,
    alt: &'static str,
    holder: Result<&'static str, &'static str>,
}

const BUG_CLASS: &[Variant] = &[
    Variant {
        name: "unary",
        body: "ALT int f() { return ~A; }",
        alt: "constexpr int operator~(F) { return 7; }",
        holder: Ok("outer::f()"),
    },
    Variant {
        name: "binary",
        body: "ALT int f() { return A | B; }",
        alt: "constexpr int operator|(F, F) { return 7; }",
        holder: Ok("outer::f()"),
    },
    Variant {
        name: "compound assignment",
        body: "ALT int f() { unsigned u = 0; u |= A; return int(u); }",
        alt: "unsigned &operator|=(unsigned &u, F) { return u; }",
        holder: Ok("outer::f()"),
    },
    Variant {
        name: "comparison",
        body: "ALT int f() { return A < B; }",
        alt: "constexpr bool operator<(F, F) { return false; }",
        holder: Ok("outer::f()"),
    },
    Variant {
        name: "subscript on a class converting to a pointer",
        body: "struct P { int *p; operator int *() const { return p; }\n\
               template <class T, class = kit::if_mask<T>> int &operator[](T) const;\nALT };\n\
               int f() { int a[3] = {1, 2, 3}; P q{a}; return q[A]; }",
        alt: "int &operator[](F) const { return *p; }",
        holder: Ok("outer::f()"),
    },
    Variant {
        name: "class operand converted by a conversion function",
        body: "ALT int f() { C c; return ~c; }",
        alt: "constexpr int operator~(C) { return 7; }",
        holder: Ok("outer::f()"),
    },
    Variant {
        name: "the operand's conversion changes",
        body: "struct K { operator int() const { return 1; }\nALT };\n\
               int f() { K k; return ~k; }",
        alt: "operator int() { return 2; }",
        holder: Ok("outer::f()"),
    },
    Variant {
        name: "in a template specialisation",
        body: "ALT template <class T> int g(T t) { return ~t; }\nint f() { return g(A); }",
        alt: "constexpr int operator~(F) { return 7; }",
        holder: Ok("outer::g<outer::F>(outer::F)"),
    },
    Variant {
        name: "default member initialiser",
        body: "ALT struct D { int m = ~A; };\nint f() { return D{}.m; }",
        alt: "constexpr int operator~(F) { return 7; }",
        holder: Ok("outer::D"),
    },
    Variant {
        name: "enumerator initialiser",
        body: "ALT enum G { X = ~A };\nint f() { return X; }",
        alt: "constexpr int operator~(F) { return 7; }",
        holder: Ok("outer::X"),
    },
    Variant {
        name: "lambda",
        body: "ALT int f() { auto l = [] { return ~A; }; return l(); }",
        alt: "constexpr int operator~(F) { return 7; }",
        holder: Ok("outer::f()"),
    },
    Variant {
        name: "lambda in a variable's initialiser",
        body: "ALT inline int v = [] { return ~A; }();",
        alt: "constexpr int operator~(F) { return 7; }",
        holder: Ok("outer::v"),
    },
    Variant {
        name: "non-dependent operator in a function template",
        body: "ALT template <class T> int h(T) { return ~A; }\nint f() { return h(0); }",
        alt: "constexpr int operator~(F) { return 7; }",
        holder: Ok("template <class> int outer::h("),
    },
];

/// Each variant's built-in place proves or not as `holder` says; where it
/// proves, the holder's units are not the same when the function `alt`
/// is selected instead (§4 step 3 "Why it is sound"): a built-in
/// operator and a selected function are written differently, so the
/// holder's equality is the selection's.
#[test]
fn bug_class_variants_and_the_holder_records_the_selection() {
    let args = ["-fclang-compat=19"];
    for v in BUG_CLASS {
        let builtin = VARIANTS.replace("BODY", &v.body.replace("ALT", ""));
        let function = VARIANTS.replace("BODY", &v.body.replace("ALT", v.alt));
        let (o, _) = digest_cpp(&builtin, &RuleTable::empty(), &args);
        let proving: Vec<_> = o.attempts.iter().filter(|f| f.outers.is_empty()).collect();
        assert!(!proving.is_empty(), "{}: no attempt: {:?}", v.name, o.attempts);
        for f in proving {
            match v.holder {
                Err(why) => assert_eq!(f.holders, Err(why), "{}: {f:?}", v.name),
                Ok(prefix) => {
                    let names = holder_names(&o, f);
                    assert!(names.iter().all(|n| n.starts_with(prefix)), "{}: {names:?}", v.name);
                    let Ok(keys) = &f.holders else { unreachable!("holder_names checked it") };
                    let (p, _) = digest_cpp(&function, &RuleTable::empty(), &args);
                    let (before, after) = (units_of(&o, keys), units_of(&p, keys));
                    assert!(!before.is_empty() && !after.is_empty(), "{}", v.name);
                    assert_ne!(before, after, "{}: the holder is the same", v.name);
                }
            }
        }
    }
}

/// Why a place proves nothing when no unit writes its construct.
const NO_UNIT: &str = "place/no-holder-unit";

/// A place in a declaration that has no unit of its own (WP-800): the name,
/// whether it needs C++20, the body as in [`Variant`], and the units that
/// hold the place. A local declaration is written in place, by the function,
/// variable, field or other declaration whose body or initialiser it is in.
type Place = (&'static str, bool, &'static str, Result<&'static str, &'static str>);

const LOCAL_PLACES: &[Place] = &[
    (
        "prototype parameter of a local alias",
        false,
        "ALT\nint f() { using F = int(char (*)[~A + 9]); F *p = nullptr; return !p; }",
        Ok("outer::f()"),
    ),
    (
        "prototype parameter of a local pointer",
        false,
        "ALT\nint f() { int (*p)(char (*)[~A + 9]) = nullptr; return !p; }",
        Ok("outer::f()"),
    ),
    ("variable", false, "ALT\nint f() { int x = ~A; return x; }", Ok("outer::f()")),
    ("array bound", false, "ALT\nint f() { char x[~A + 9]; return sizeof(x); }", Ok("outer::f()")),
    (
        "alias",
        false,
        "ALT\nint f() { using t = char[~A + 9]; return sizeof(t); }",
        Ok("outer::f()"),
    ),
    ("enumerator", false, "ALT\nint f() { enum { X = ~A }; return X; }", Ok("outer::f()")),
    (
        "static_assert",
        false,
        "ALT\nint f() { static_assert(~A != 0); return 0; }",
        Ok("outer::f()"),
    ),
    (
        "default argument",
        false,
        "ALT\nint g(int i = ~A) { return i; }\nint f() { return g(); }",
        Ok("outer::g(int)"),
    ),
    (
        "parameter type",
        false,
        "ALT\nint g(char (*p)[~A + 9]) { return sizeof(*p); }",
        Ok("outer::g(char (*)[7])"),
    ),
    (
        "lambda variable",
        false,
        "ALT\nint f() { auto l = [] { int x = ~A; return x; }; return l(); }",
        Ok("outer::f()"),
    ),
    (
        "lambda default",
        false,
        "ALT\nint f() { auto l = [](int i = ~A) { return i; }; return l(); }",
        Ok("outer::f()"),
    ),
    (
        "capture",
        false,
        "ALT\nint f() { auto l = [y = ~A] { return y; }; return l(); }",
        Ok("outer::f()"),
    ),
    (
        "lambda return type",
        false,
        "ALT\nint f() { auto l = []() -> decltype(~A) { return 1; }; return l(); }",
        Ok("outer::f()"),
    ),
    (
        "lambda noexcept",
        false,
        "ALT\nint f() { auto l = []() noexcept(~A == -2) { return 1; }; return l(); }",
        Ok("outer::f()"),
    ),
    (
        "generic lambda",
        false,
        "ALT\nint f() { auto l = [](auto a) { return ~A + a; }; return l(1); }",
        Ok("outer::f()"),
    ),
    (
        "generic lambda dependent",
        false,
        "ALT\nint f() { auto l = [](auto a) { return ~a; }; return l(A); }",
        Ok("outer::f()::local(0)::operator()<outer::F>(outer::F) const"),
    ),
    (
        "nested lambda",
        false,
        "ALT\nint f() { return [] { return [] { return ~A; }(); }(); }",
        Ok("outer::f()"),
    ),
    (
        "lambda in default argument",
        false,
        "ALT\nint g(int i = [] { return ~A; }()) { return i; }\nint f() { return g(); }",
        Ok("outer::g(int)"),
    ),
    (
        "lambda in default member",
        false,
        "ALT\nstruct S { int m = [] { return ~A; }(); };\nint f() { return S{}.m; }",
        Ok("outer::S::m"),
    ),
    (
        "lambda in static member",
        false,
        "ALT\nstruct S { static inline int m = [] { return ~A; }(); };",
        Ok("outer::S::m"),
    ),
    (
        "lambda in bitfield",
        false,
        "ALT\nstruct S { int b : [] { return ~A + 9; }(); };",
        Ok("outer::S::b"),
    ),
    ("lambda in alias", false, "ALT\nusing t = char[([] { return ~A + 9; })()];", Ok("outer::t")),
    (
        "lambda in noexcept",
        false,
        "ALT\nvoid g() noexcept([] { return ~A == -2; }());",
        Ok("outer::g()::local(0)"),
    ),
    (
        "lambda in variable template",
        false,
        "ALT\ntemplate <class T> int v = [] { return ~A; }();\nint f() { return v<int>; }",
        Ok("outer::v"),
    ),
    (
        "lambda in ctor init",
        false,
        "ALT\nstruct S { int m; S() : m([] { return ~A; }()) {} };",
        Ok("outer::S::S()"),
    ),
    (
        "lambda in a default template argument",
        true,
        "ALT\ntemplate <int N = ([] { return ~A; })()> struct S {};\nS<> s;",
        Ok("outer::S"),
    ),
    (
        "lambda in deduction guide",
        true,
        "template <class T, int N> struct X { X(T); };\nALT\ntemplate <class T> X(T) -> X<T, [] { return ~A; }()>;",
        Ok("template <class> outer::X"),
    ),
    (
        "lambda in friend default",
        false,
        "ALT\nstruct S { friend int h(S, int i = [] { return ~A; }()) { return i; } };",
        Ok("outer::h(outer::S, int)"),
    ),
    (
        "local class: member",
        false,
        "ALT\nint f() { struct G { int g() { return ~A; } }; return G{}.g(); }",
        Ok("outer::f()"),
    ),
    (
        "local class: field",
        false,
        "ALT\nint f() { struct G { int m = ~A; }; return G{}.m; }",
        Ok("outer::f()"),
    ),
    (
        "local class: bitfield",
        false,
        "ALT\nint f() { struct G { int b : ~A + 9; }; return sizeof(G); }",
        Ok("outer::f()"),
    ),
    (
        "local class: alignas",
        false,
        "ALT\nint f() { struct alignas(~A + 10) G {}; return sizeof(G); }",
        Ok("outer::f()"),
    ),
    (
        "local class: default",
        false,
        "ALT\nint f() { struct G { int g(int i = ~A) { return i; } }; return G{}.g(); }",
        Ok("outer::f()"),
    ),
    (
        "local class: nested",
        false,
        "ALT\nint f() { struct G { struct H { int g() { return ~A; } }; }; return G::H{}.g(); }",
        Ok("outer::f()"),
    ),
    (
        "local class: conversion",
        false,
        "ALT\nint f() { struct G { operator int() { return ~A; } }; return G{}; }",
        Ok("outer::f()"),
    ),
    (
        "local class: ctor",
        false,
        "ALT\nint f() { struct G { int m; G() : m(~A) {} }; return G{}.m; }",
        Ok("outer::f()"),
    ),
    (
        "local class: dtor",
        false,
        "ALT\nint f() { struct G { ~G() { int x = ~A; (void)x; } }; G g; return 0; }",
        Ok("outer::f()"),
    ),
    (
        "local class: in lambda",
        false,
        "ALT\nint f() { return [] { struct G { int g() { return ~A; } }; return G{}.g(); }(); }",
        Ok("outer::f()"),
    ),
    (
        "local class: alias",
        false,
        "ALT\nint f() { struct G { using t = char[~A + 9]; }; return sizeof(G::t); }",
        Ok("outer::f()"),
    ),
    (
        "local class: enum",
        false,
        "ALT\nint f() { struct G { enum { X = ~A }; }; return G::X; }",
        Ok("outer::f()"),
    ),
    (
        "member template",
        false,
        "ALT\ntemplate <class T> struct S { int g() { int x = ~A; return x; } };\nint f() { return S<int>{}.g(); }",
        Ok("outer::S::g()"),
    ),
    (
        "dependent local",
        false,
        "ALT\ntemplate <class T> int g(T t) { int x = ~t; return x; }\nint f() { return g(A); }",
        Ok("outer::g<outer::F>(outer::F)"),
    ),
    (
        "dependent lambda",
        false,
        "ALT\ntemplate <class T> int g(T t) { return [=] { return ~t; }(); }\nint f() { return g(A); }",
        Ok("outer::g<outer::F>(outer::F)"),
    ),
    (
        "dependent uninstantiated",
        false,
        "ALT\ntemplate <class T> int g(T t) { int x = ~A; return x; }",
        Ok("template <class> int outer::g(type-parameter-0-0)"),
    ),
    (
        "concept lambda",
        true,
        "ALT\ntemplate <class T> concept c = [] { return ~A; }() != 0;\nstatic_assert(c<int>);",
        Ok("outer::c"),
    ),
    (
        "local requires-expression",
        true,
        "ALT\nint f() { return requires { ~A; }; }",
        Ok("outer::f()"),
    ),
    (
        "lambda in decltype",
        true,
        "ALT\ndecltype([] { return ~A; }) l;\nint f() { return l(); }",
        Ok("outer::l::local(0)"),
    ),
    (
        "lambda in a template argument",
        true,
        "template <auto> struct Q {};\nALT\nQ<[] { return ~A; }> b;",
        Ok("outer::b::local(0)"),
    ),
];

/// A place in a declaration that is not local. It has units of its own, which
/// write the selection: no class or namespace around it holds it.
const OWN_PLACES: &[Place] = &[
    (
        "block-scope extern array",
        false,
        "ALT\nint f() { extern char x[~A + 9]; return sizeof(x); }",
        Ok("x"),
    ),
    (
        "block-scope extern default",
        false,
        "ALT\nint f() { int g(int = ~A); return g(); }\nint g(int i) { return i; }",
        Ok("g(int)"),
    ),
    (
        "block-scope extern, parameter type",
        false,
        "ALT\nint f() { int g(char (*)[~A + 9]); return g(nullptr); }",
        Ok("g(char (*)[7])"),
    ),
    (
        "namespace-scope binding",
        false,
        "struct P { int a, b; };\nALT\nauto [x, y] = P{~A, 0};",
        Ok("outer::[x, y]"),
    ),
    (
        "namespace-scope union",
        false,
        "ALT\nstatic union { int u = ~A; };",
        Ok("outer::(anonymous union for u)::u"),
    ),
    (
        "namespace-scope static_assert",
        false,
        "ALT\nstatic_assert(~A != 0);",
        Ok("outer::<static_assert>"),
    ),
    ("namespace-scope alias", false, "ALT\nusing t = char[~A + 9];", Ok("outer::t")),
    ("namespace-scope enumerator", false, "ALT\nenum { X = ~A };", Ok("outer::X")),
    ("namespace-scope extern", false, "ALT\nextern char x[~A + 9];", Ok("outer::x")),
    (
        "namespace-scope function type",
        false,
        "ALT\nint g(char (*)[~A + 9]);",
        Ok("outer::g(char (*)[7])"),
    ),
    ("bitfield", false, "ALT\nstruct S { int b : ~A + 9; };", Ok("outer::S::b")),
    ("alignas", false, "ALT\nstruct alignas(~A + 10) S {};", Ok("outer::S")),
    (
        "base clause",
        false,
        "template <int> struct Q {};\nALT\nstruct S : Q<~A> {};",
        Ok("outer::S"),
    ),
    ("noexcept", false, "ALT\nvoid g() noexcept(~A == -2);", Ok("outer::g()")),
    (
        "deduction guide",
        false,
        "template <class T, int N> struct X { X(T); };\nALT\ntemplate <class T> X(T) -> X<T, ~A>;",
        Ok("template <class> outer::X"),
    ),
    (
        "explicit instantiation",
        false,
        "template <int N> struct S {};\nALT\ntemplate struct S<~A>;",
        Ok("outer::S<-2>"),
    ),
    (
        "explicit specialisation",
        false,
        "template <int N> struct S {};\nALT\ntemplate <> struct S<~A> {};",
        Ok("outer::S<-2>"),
    ),
    (
        "friend",
        false,
        "template <int> struct Q {};\nALT\nstruct S { friend int h(Q<~A>); };",
        Ok("outer::h(outer::Q<-2>)"),
    ),
    ("default template argument", false, "ALT\ntemplate <int N = ~A> struct S {};", Ok("outer::S")),
    (
        "implicit member",
        false,
        "ALT\nstruct M { M(int = 0); M(const M &, int = ~A); };\nstruct S { M m; };\nvoid f(S s) { S t = s; }",
        Ok("outer::M::M("),
    ),
    (
        "inherited",
        false,
        "ALT\nstruct B1 { B1(int, int = ~A); };\nstruct S : B1 { using B1::B1; };\nS s(1);",
        Ok("outer::B1::B1("),
    ),
    (
        "requires body",
        true,
        "ALT\ntemplate <class T> concept c = requires { ~A; };\nstatic_assert(c<int>);",
        Ok("outer::c"),
    ),
];

/// What is left: a lambda to which Kiln gives no owner (an
/// enumerator's is one, a local enumeration's too), a parameter in a function
/// type in a declaration that is not local or is at block scope with linkage,
/// and the signature of a friend that names a specialisation. The unit of the
/// function, the class or the namespace around them is not taken for a holder.
const UNHELD_PLACES: &[Place] = &[
    (
        "prototype parameter at namespace scope",
        false,
        "ALT\nextern int (*p)(char (*)[~A + 9]);",
        Err(NO_UNIT),
    ),
    (
        "prototype parameter of an alias",
        false,
        "ALT\nusing Fn = int(char (*)[~A + 9]);",
        Err(NO_UNIT),
    ),
    (
        "prototype parameter of a parameter",
        false,
        "ALT\nint f(int (*p)(char (*)[~A + 9])) { return !p; }",
        Err(NO_UNIT),
    ),
    (
        "prototype parameter in a block-scope function's parameter",
        false,
        "ALT\nint f() { int g(int (*)(char (*)[~A + 9])); return 0; }",
        Err(NO_UNIT),
    ),
    (
        "prototype parameter in a block-scope variable's type",
        false,
        "ALT\nint f() { extern int (*x)(char (*)[~A + 9]); return 0; }",
        Err(NO_UNIT),
    ),
    ("lambda in enumerator", false, "ALT\nenum { X = [] { return ~A; }() };", Err(NO_UNIT)),
    (
        "lambda in a local enumerator",
        false,
        "ALT\nint f() { enum { X = [] { return ~A; }() }; return X; }",
        Err(NO_UNIT),
    ),
    (
        "lambda in a member enumerator",
        false,
        "ALT\nstruct G { enum { X = [] { return ~A; }() }; };",
        Err(NO_UNIT),
    ),
    (
        "lambda in a member static_assert",
        false,
        "ALT\nstruct G { static_assert([] { return ~A; }() != 0); };",
        Err(NO_UNIT),
    ),
    (
        "lambda in base",
        true,
        "template <int> struct Q {};\nALT\nstruct S : Q<[] { return ~A; }()> {};",
        Err(NO_UNIT),
    ),
    (
        "lambda in static_assert",
        false,
        "ALT\nstatic_assert([] { return ~A; }() != 0);",
        Err(NO_UNIT),
    ),
    (
        "lambda in alignas",
        false,
        "ALT\nstruct alignas([] { return ~A + 10; }()) S {};",
        Err(NO_UNIT),
    ),
    (
        "lambda in explicit instantiation",
        true,
        "template <int N> struct S {};\nALT\ntemplate struct S<[] { return ~A; }()>;",
        Err(NO_UNIT),
    ),
    (
        "friend specialisation",
        false,
        "template <int> struct Q {};\ntemplate <class T> int h(T);\nALT\nstruct S { friend int h<>(Q<~A>); };",
        Err(NO_UNIT),
    ),
];

/// The units that hold a place are not the same when the function `ALT` is
/// selected there instead of the built-in operator, so their equality is the
/// selection's. All places of a list are in one source, each with an operator
/// and a namespace of its own. The answer does not depend on the standard; the
/// programs of `derived_rows/local_places.txt` run at all three.
fn the_holder_records_the_selection(places: &[Place], standards: &[&str]) {
    let extra = Extra { args: &["-fclang-compat=19"], ..Extra::default() };
    let alt = "constexpr int operator~(F) { return 6; }";
    for &std in standards {
        let places: Vec<_> = (0..).zip(places).filter(|(_, p)| !p.1 || std != "c++17").collect();
        let digest = |alt: &str| {
            let program = |&(i, p): &(usize, &Place)| {
                let one = VARIANTS.replace("BODY", &p.2.replace("ALT", alt));
                one.replace("namespace outer", &format!("namespace p{i}"))
                    .replace("kit", &format!("kit{i}"))
            };
            let source: String = places.iter().map(program).collect();
            inspect_std(&source, std, &RuleTable::empty(), &extra, |_| ()).0
        };
        let o = digest("");
        let selected = places.iter().any(|(_, p)| p.3.is_ok()).then(|| digest(alt));
        for &(i, &(name, _, _, holder)) in &places {
            let name = format!("{name}, {std}");
            let own = format!("p{i}::operator~(");
            let of_place = |f: &&slip_model::relaxed::AttemptFeed| {
                f.outers.is_empty()
                    && o.names.iter().any(|(key, name)| *key == f.key && name.contains(&own))
            };
            let attempts: Vec<_> = o.attempts.iter().filter(of_place).collect();
            assert!(!attempts.is_empty(), "{name}: no attempt: {:?}", o.attempts);
            for f in attempts {
                let prefix = match holder {
                    Ok(prefix) => prefix.replace("outer::", &format!("p{i}::")),
                    Err(why) => {
                        assert_eq!(f.holders, Err(why), "{name}: {f:?}");
                        continue;
                    }
                };
                let names = holder_names(&o, f);
                assert!(names.iter().all(|n| n.starts_with(&prefix)), "{name}: {names:?}");
                let Ok(keys) = &f.holders else { unreachable!("holder_names checked it") };
                let selected = selected.as_ref().unwrap();
                let (before, after) = (units_of(&o, keys), units_of(selected, keys));
                assert!(!before.is_empty(), "{name}");
                assert_ne!(before, after, "{name}: the holder is the same");
            }
        }
    }
}

#[test]
fn a_local_place_is_held_by_the_unit_that_writes_it() {
    the_holder_records_the_selection(LOCAL_PLACES, &["c++17", "c++23"]);
}

#[test]
fn a_place_that_is_not_local_is_held_by_its_own_units() {
    the_holder_records_the_selection(OWN_PLACES, &["c++23"]);
}

#[test]
fn a_place_that_no_unit_writes_is_not_held() {
    the_holder_records_the_selection(UNHELD_PLACES, &["c++23"]);
}

/// A block-scope function or variable declaration has its type written in the
/// body of `f`. A parameter in a function type in it has no holder today;
/// without the test for a block-scope `extern`, or without `text_owner`, the
/// place is held by `f()`.
#[test]
fn zz_a_place_in_a_block_scope_extern_declaration() {
    the_holder_records_the_selection(&[
        (
            "prototype parameter in a block-scope function's parameter",
            false,
            "ALT\nint f() { int g(int (*)(char (*)[~A + 9])); return 0; }",
            Err(NO_UNIT),
        ),
        (
            "prototype parameter in a block-scope extern variable's type",
            false,
            "ALT\nint f() { extern int (*x)(char (*)[~A + 9]); return 0; }",
            Err(NO_UNIT),
        ),
    ], &["c++17", "c++20", "c++23"]);
}

/// Lambdas that no unit holds and that the text of WP-800 does not name: one is
/// inside the function `f`.
#[test]
fn zz_a_lambda_in_the_enumerator_of_a_local_or_member_enumeration() {
    the_holder_records_the_selection(&[
        (
            "lambda in a local enumerator",
            false,
            "ALT\nint f() { enum { X = [] { return ~A; }() }; return X; }",
            Err(NO_UNIT),
        ),
        (
            "lambda in a member enumerator",
            false,
            "ALT\nstruct G { enum { X = [] { return ~A; }() }; };",
            Err(NO_UNIT),
        ),
        (
            "lambda in a member static_assert",
            false,
            "ALT\nstruct G { static_assert([] { return ~A; }() != 0); };",
            Err(NO_UNIT),
        ),
    ], &["c++17", "c++20", "c++23"]);
}
