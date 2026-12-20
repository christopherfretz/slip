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
        holder: Err("place/no-holder-unit"),
    },
    Variant {
        name: "lambda in a variable's initialiser",
        body: "ALT inline int v = [] { return ~A; }();",
        alt: "constexpr int operator~(F) { return 7; }",
        holder: Err("place/no-holder-unit"),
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
