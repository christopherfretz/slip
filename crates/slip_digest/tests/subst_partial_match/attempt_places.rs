//! WP-345. What a failed attempt's selection places prove
//! (`Output::attempts`): the units of the entities that hold the head rows
//! Kiln links the key to (Kiln §18.14.12), or why they prove nothing.

use super::*;
use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::written_refs::{PlaceIncomplete, RefRole, SelectionPlace, TokenLessRole};

/// The one attempt feed of `o`.
fn the_feed(o: &Output) -> &slip_model::relaxed::AttemptFeed {
    let [f] = o.attempts.as_slice() else { panic!("expected one attempt feed: {:?}", o.attempts) };
    f
}

/// The key of the unit named `name`.
fn key_named(o: &Output, name: &str) -> Digest {
    let keys: Vec<Digest> = o.names.iter().filter(|(_, n)| n == name).map(|(k, _)| *k).collect();
    let [k] = keys.as_slice() else { panic!("no one unit named {name}: {:?}", o.names) };
    *k
}

/// The holders of `o`'s one feed; panics when it proves nothing.
fn holders(o: &Output) -> &[Digest] {
    match &the_feed(o).holders {
        Ok(h) => h,
        Err(why) => panic!("the places prove nothing: {why}"),
    }
}

fn why(o: &Output) -> &'static str {
    match &the_feed(o).holders {
        Ok(h) => panic!("the places prove: {h:?}"),
        Err(why) => why,
    }
}

/// The feed is the attempt unit's: its key and digest are a unit's with
/// flag bit 3.
fn assert_is_the_attempt_unit(o: &Output) {
    let f = the_feed(o);
    let found = o.digests.groups.iter().flat_map(|g| g.units.iter().flatten()).any(|u| {
        u.key == f.key
            && u.digest == f.digest
            && u.flags & slip_model::digests::Unit::SUBSTITUTION_ATTEMPT != 0
    });
    assert!(found, "no attempt unit {f:?}");
}

const CONV: &str = "
namespace legacy {
struct A {};
struct Conv {
  template <class C, class = typename C::iterator> Conv(C &&) {}
  Conv(const A &) {}
};
Conv make();
void take(Conv) {}
BODY
}";

fn conv(body: &str) -> String {
    CONV.replace("BODY", body)
}

/// The `raw_ostream` shape (`operator<<(OStream &&, const T &)` constrained
/// on `OStream` not being a reference): the operator row proves, held by
/// the caller.
#[test]
fn operator_row_proves_through_its_caller() {
    let src = "
template <bool B, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class T> struct is_reference { static constexpr bool value = false; };
template <class T> struct is_reference<T &> { static constexpr bool value = true; };
namespace lib { struct stream { stream &operator<<(long) { return *this; } }; }
namespace legacy {
template <class OS, class T>
typename enable_if<!is_reference<OS>::value, OS &&>::type operator<<(OS &&os, const T &) {
  return static_cast<OS &&>(os);
}
int use(lib::stream &o) { o << 7; return 0; }
}";
    let (o, _) = digest_cpp(src, &RuleTable::empty(), &[]);
    assert_is_the_attempt_unit(&o);
    assert!(holders(&o).contains(&key_named(&o, "legacy::use(lib::stream &)")), "{:?}", o.attempts);
}

/// The `function_ref` shape: the converting constructor template, tried for
/// the overload the call does not select, links at the call row.
#[test]
fn call_row_of_a_converting_constructor_proves() {
    let src = "
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> T &&declval();
template <class F> struct function_ref;
template <class R> struct function_ref<R()> {
  template <class C>
  function_ref(C &&, enable_if_t<sizeof(decltype(declval<C>()())) == sizeof(R)> * = nullptr) {}
  function_ref(const function_ref &) = default;
};
struct Meta { int a, b; };
namespace legacy {
void begin(function_ref<int()>) {}
void begin(function_ref<Meta()>) {}
void use(function_ref<int()> d) { begin(d); }
}";
    let (o, _) = digest_cpp(src, &RuleTable::empty(), &[]);
    let use_key = key_named(&o, "legacy::use(function_ref<int ()>)");
    // Two keys: the constructor of each specialisation, both tried at the call.
    assert!(!o.attempts.is_empty());
    for f in &o.attempts {
        let Ok(h) = &f.holders else { panic!("the places prove nothing: {f:?}") };
        assert!(h.contains(&use_key), "{f:?}");
    }
}

/// A converting constructor's token-less row (a copy-initialisation, a
/// return) proves, held by the function it is in.
#[test]
fn converting_constructor_row_proves() {
    let (o, _) = digest_cpp(&conv("Conv r1() { return A{}; }"), &RuleTable::empty(), &[]);
    assert_is_the_attempt_unit(&o);
    let h = holders(&o);
    assert!(h.contains(&key_named(&o, "legacy::r1()")), "{h:?}");
    // Every unit of the holder, and nothing else: its own unit and its
    // operand unit, not the constructor's or the class's.
    assert!(!h.contains(&key_named(&o, "legacy::Conv")), "{h:?}");
}

/// A call inside a function template's specialisation: the place is the
/// specialisation's row, held by the specialisation.
#[test]
fn specialisation_row_proves_through_the_specialisation() {
    let src = "
namespace legacy {
struct X {};
template <class T> auto f(T t, int) -> decltype(probe(t), 1) { return 1; }
template <class T> int f(T, long) { return 2; }
template <class T> int g(T x) { return f(x, 0L); }
int use() { return g(X{}); }
}";
    let (o, _) = digest_cpp(src, &RuleTable::empty(), &[]);
    let h = holders(&o);
    let spec: Vec<Digest> =
        o.names.iter().filter(|(_, n)| n.starts_with("legacy::g<")).map(|(k, _)| *k).collect();
    assert!(!spec.is_empty() && spec.iter().any(|k| h.contains(k)), "{h:?} {:?}", o.names);
    assert!(!h.contains(&key_named(&o, "legacy::use()")), "{h:?}");
}

/// A key Kiln flags `unswept:type-head` (tried at a type-headed
/// construct, `decltype(make())(a)`) proves nothing, though it is also
/// linked at a call row that would.
#[test]
fn unswept_key_proves_nothing() {
    let body = "void use(const A &a) { take(a); auto v = decltype(make())(a); (void)v; }";
    let (o, _) = inspect_cpp(&conv(body), &RuleTable::empty(), &[], |ast| {
        let refs = &ast.written_refs;
        let (id, _) = refs
            .subst_keys()
            .find(|(_, k)| k.kind == SubstKind::Deduction)
            .expect("the constructor's attempt");
        assert!(!refs.subst_attempt_places(id).is_empty(), "linked at the call");
        assert!(refs.subst_place_incomplete(id).is_some_and(PlaceIncomplete::is_unswept));
    });
    assert_eq!(why(&o), "place/unswept");
}

/// Kiln WP-5013 links the new-expression's attempt to a selected constructor.
/// The on-demand constructor row remains outside Slip's proving roles.
#[test]
fn selected_constructor_row_proves_nothing() {
    let body = "Conv *r2(const A &a) { return new Conv(a); }";
    let (o, _) = inspect_cpp(&conv(body), &RuleTable::empty(), &[], |ast| {
        let refs = &ast.written_refs;
        let (id, _) = refs
            .subst_keys()
            .find(|(_, key)| key.kind == SubstKind::Deduction)
            .expect("the constructor's attempt");
        assert_eq!(refs.subst_place_incomplete(id), None);
        assert!(refs.subst_attempt_places(id).iter().any(|&place| {
            matches!(place, SelectionPlace::TokenLess(row) if refs.token_less(row).role == TokenLessRole::SelectedCtor)
        }));
    });
    assert_eq!(why(&o), "place/no-selection");
}

/// A type row among the places (the new-expression's), beside a row that
/// would prove: the type row records the class, not the constructor, so
/// the key proves nothing (its entity is an equal tag at site 9 and in
/// G-pat's `sel`, whatever was selected).
#[test]
fn a_type_row_among_the_places_proves_nothing() {
    let body = "void use(const A &a) { take(a); delete new Conv(a); }";
    let (o, _) = inspect_cpp(&conv(body), &RuleTable::empty(), &[], |ast| {
        let refs = &ast.written_refs;
        let (id, _) = refs
            .subst_keys()
            .find(|(_, k)| k.kind == SubstKind::Deduction)
            .expect("the constructor's attempt");
        assert_eq!(refs.subst_place_incomplete(id), None);
    });
    assert_eq!(why(&o), "place/no-selection");
}

/// The JSON `Value` shape: a converting constructor template of the type
/// a non-member `operator!=` takes, tried while the range-for's implicit
/// `__begin != __end` is resolved. The place is the range-for's token-less
/// inequality row, held by the function the loop is in.
#[test]
fn range_for_inequality_row_proves_through_its_function() {
    let src = "
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
namespace legacy {
struct Val {
  template <class T, class = enable_if_t<sizeof(T) == 1>> Val(const T &) {}
};
bool operator!=(const Val &, const Val &);
template <class K> struct It {
  int i;
  It &operator++() { ++i; return *this; }
  int operator*() const { return i; }
  bool operator!=(const It &o) const { return i != o.i; }
};
struct Box {
  It<Val> begin() const { return {0}; }
  It<Val> end() const { return {3}; }
};
int sum(const Box &b) { int n = 0; for (int x : b) n += x; return n; }
}";
    let (o, _) = digest_cpp(src, &RuleTable::empty(), &[]);
    let key = key_named(
        &o,
        "bindings in deduction of template <class, class> \
         legacy::Val::Val(const type-parameter-0-0 &)<legacy::It<legacy::Val>>",
    );
    let [f] = &o.attempts.iter().filter(|f| f.key == key).collect::<Vec<_>>()[..] else {
        panic!("no one feed of the deduction: {:?}", o.attempts)
    };
    let Ok(h) = &f.holders else { panic!("the places prove nothing: {f:?}") };
    assert_eq!(h, &[key_named(&o, "legacy::sum(const legacy::Box &)")], "{f:?}");
}

/// The JSON `fromJSON(const Value &, std::map<std::string, T> &, Path)`
/// shape: the range-for is in a function template and its range is not
/// dependent, so Kiln places the attempt at the pattern's row. The
/// pattern's units are its template's, which write what the loop's `!=`
/// selected: another selected `!=` gives the template another digest.
#[test]
fn range_for_in_a_function_template_is_held_by_the_template() {
    let src = "
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
namespace legacy {
struct Val {
  template <class T, class = enable_if_t<sizeof(T) == 1>> Val(const T &) {}
};
bool operator!=(const Val &, const Val &);
template <class K> struct It {
  int i;
  It &operator++() { ++i; return *this; }
  int operator*() const { return i; }
  bool operator!=(const It &o) const { return i != o.i; }
  NE
};
struct Box {
  It<Val> begin() const { return {0}; }
  It<Val> end() const { return {3}; }
};
template <class T> int sum(const Box &b, T) { int n = 0; for (int x : b) n += x; return n; }
}";
    let name = "template <class> int legacy::sum(const legacy::Box &, type-parameter-0-0)";
    let (o, _) = digest_cpp(&src.replace("NE", ""), &RuleTable::empty(), &[]);
    let key = key_named(
        &o,
        "bindings in deduction of template <class, class> \
         legacy::Val::Val(const type-parameter-0-0 &)<legacy::It<legacy::Val>>",
    );
    let [f] = &o.attempts.iter().filter(|f| f.key == key).collect::<Vec<_>>()[..] else {
        panic!("no one feed of the deduction: {:?}", o.attempts)
    };
    let sum = key_named(&o, name);
    assert_eq!(f.holders, Ok(vec![sum]), "{f:?}");
    // A better `!=` (no conversion of `this`) is selected instead.
    let (p, _) = digest_cpp(
        &src.replace("NE", "bool operator!=(const It &o) { return i != o.i; }"),
        &RuleTable::empty(),
        &[],
    );
    let unit = |o: &Output| {
        let d = o.digests.groups.iter().flat_map(|g| g.units.iter().flatten());
        d.filter(|u| u.key == sum).map(|u| u.digest).collect::<Vec<_>>()
    };
    assert_eq!(key_named(&p, name), sum);
    assert!(!unit(&o).is_empty());
    assert_ne!(unit(&o), unit(&p));
}

/// The rows Kiln links a key to besides a call's, a member access's or an
/// operator's: an explicit instantiation's or a friend's declarator-id
/// (`SpecTarget`, `Elaborated`) names the function template, not a
/// function, and a specialisation's row is only ever an expression's. So
/// the role check of `written_row_proves` and of the `Spec` arm decides
/// nothing `is_function` does not already (docs/wp/WP-345.md, MI and MO);
/// this pins that premise. A key tried at such a declarator and at a call
/// proves nothing.
#[test]
fn declarator_rows_name_the_template_and_spec_rows_are_expressions() {
    let ab = "
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
namespace legacy {
template <class T, class = enable_if_t<sizeof(T) == 1>> int f(T *) { return 1; }
template <class T> int f(T) { return 2; }
struct M {};
template <class T, class = enable_if_t<sizeof(T) == 1>> int operator+(M, T *) { return 1; }
template <class T> int operator+(M, T) { return 2; }
struct N {
  template <class T, class = enable_if_t<sizeof(T) == 1>> int h(T *) { return 1; }
  template <class T> int h(T) { return 2; }
};
BODY
}";
    let cases = [
        (
            "explicit instantiation",
            "template int f(int *);\nint use() { int x; return f(&x); }",
            true,
        ),
        (
            "friend",
            "struct S { friend int f<>(int *); };\nint use() { int x; return f(&x); }",
            true,
        ),
        (
            "call in a specialisation",
            "template <class T> int g(T t) { return f(t); }\nint use() { int x; return g(&x); }",
            false,
        ),
        (
            "operator in a specialisation",
            "template <class T> int g(T t) { return M{} + t; }\nint use() { int x; return g(&x); }",
            false,
        ),
        (
            "member call in a specialisation",
            "template <class T> int g(T t) { return N{}.h(t); }\nint use() { int x; return g(&x); }",
            false,
        ),
    ];
    for (name, body, declarator) in cases {
        let mut seen = (0, 0);
        let (o, _) = inspect_cpp(&ab.replace("BODY", body), &RuleTable::empty(), &[], |ast| {
            let refs = &ast.written_refs;
            let function =
                |d: Option<DeclId>| d.is_some_and(|d| ast.decls.get(d).kind().is_function());
            let expression =
                |r: RefRole| matches!(r, RefRole::Expr | RefRole::Member | RefRole::Operator);
            for (id, k) in refs.subst_keys() {
                if !matches!(k.kind, SubstKind::Deduction | SubstKind::PartialMatch) {
                    continue;
                }
                for &p in refs.subst_attempt_places(id) {
                    match p {
                        SelectionPlace::Written(w) => {
                            let r = refs.get(w);
                            if !expression(r.role) {
                                seen.0 += 1;
                                assert!(!function(r.entity), "{name}: {r:?}");
                            }
                        }
                        SelectionPlace::Spec(s) => {
                            seen.1 += 1;
                            let role = refs.get(refs.spec(s).entry).role;
                            assert!(expression(role), "{name}: {role:?}");
                        }
                        _ => {}
                    }
                }
            }
        });
        if declarator {
            assert!(seen.0 > 0, "{name}: no declarator row");
            let proving: Vec<_> =
                o.attempts.iter().filter(|f| f.holders.is_ok() && f.outers.is_empty()).collect();
            assert!(proving.is_empty(), "{name}: {proving:?}");
            // The alias of the default template argument is linked to the
            // deduction it was made in (WP-391), which proves nothing.
            for f in o.attempts.iter().filter(|f| !f.outers.is_empty()) {
                for outer in &f.outers {
                    let of: Vec<_> = o.attempts.iter().filter(|g| g.key == *outer).collect();
                    assert!(!of.is_empty(), "{name}: {f:?}");
                    assert!(of.iter().all(|g| g.holders.is_err()), "{name}: {of:?}");
                }
            }
            assert!(
                o.attempts.iter().any(|f| f.holders == Err("place/no-selection")),
                "{name}: {:?}",
                o.attempts
            );
        } else {
            assert!(seen.1 > 0, "{name}: no specialisation row");
        }
    }
}

/// WP-391's probe (the `SupportTests` `HashBuilderTest.cpp` shape) without
/// the standard headers.
const NESTED: &str = "
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> T &&declval();
template <class...> using void_t = void;
struct false_type { static constexpr bool value = false; };
struct true_type { static constexpr bool value = true; };
namespace legacy {
template <class, template <class...> class Op, class... Args> struct detector { using value_t = false_type; };
template <template <class...> class Op, class... Args>
struct detector<void_t<Op<Args...>>, Op, Args...> { using value_t = true_type; };
template <template <class...> class Op, class... Args>
using is_detected = typename detector<void, Op, Args...>::value_t;
template <class T> using HasF = decltype(declval<T>().f());
template <class T> enable_if_t<is_detected<HasF, T>::value, int> h(const T &) { return 1; }
inline int h(int) { return 2; }
inline int use() { return h(3); }
}";

/// A feed by unit name: its holders' names (or why they prove nothing)
/// and its outer keys' names.
type Named = BTreeMap<String, (Result<Vec<String>, &'static str>, Vec<String>)>;

/// The feeds of `o` by unit name: the holders' names (or why they prove
/// nothing) and the outer keys' names.
fn feeds_by_name(o: &Output) -> Named {
    let name = |k: &Digest| {
        let names: Vec<&String> = o.names.iter().filter(|(x, _)| x == k).map(|(_, n)| n).collect();
        let [n] = names.as_slice() else { panic!("no one unit named for {k:?}: {names:?}") };
        (*n).clone()
    };
    o.attempts
        .iter()
        .map(|f| {
            let holders = f.holders.as_ref().map(|h| h.iter().map(name).collect()).map_err(|e| *e);
            (name(&f.key), (holders, f.outers.iter().map(name).collect()))
        })
        .collect()
}

/// WP-391: each attempt made inside another substitution is linked to the
/// key it was made in (`subst:<outer key>`), up to the deduction of
/// `h<int>`, placed at the call in `use()`. The chain passes the alias
/// `is_detected<HasF, int>`, which succeeded: its unit gets a feed too.
/// At `-fclang-compat=22`, `h(int)` is a perfect match and `h` is never
/// deduced: no attempt at all.
#[test]
fn nested_attempts_are_linked_to_the_key_they_were_made_in() {
    let (o, _) = digest_cpp(NESTED, &RuleTable::empty(), &["-fclang-compat=19"]);
    let deduction = "bindings in deduction of template <class> typename \
                     enable_if<is_detected<legacy::HasF, T>::value, int>::type \
                     legacy::h(const type-parameter-0-0 &)<int>";
    let alias = "bindings in alias legacy::is_detected<legacy::HasF, int>";
    let matched = "bindings in the match of legacy::detector<void, template-parameter-0-0, \
                   type-parameter-0-1...> for <void, legacy::HasF, int>";
    let none = || Ok(Vec::new());
    let expected: Named = [
        (deduction, (Ok(vec!["legacy::use()".to_owned()]), vec![])),
        (alias, (none(), vec![deduction.to_owned()])),
        (matched, (none(), vec![alias.to_owned()])),
        ("bindings in alias legacy::HasF<int>", (none(), vec![matched.to_owned()])),
        ("bindings in alias enable_if_t<false, int>", (none(), vec![deduction.to_owned()])),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    assert_eq!(feeds_by_name(&o), expected);
    let (o, _) = digest_cpp(NESTED, &RuleTable::empty(), &["-fclang-compat=22"]);
    assert!(o.attempts.is_empty(), "{:?}", o.attempts);
}

/// WP-391, a broken chain: the alias is made inside the deduction of a
/// generic lambda's call operator, a local template whose key the walk
/// writes no unit for (`substitution/local`). Its outer has no unit, so it
/// proves nothing; the deduction of `pick` it was tried under proves at its
/// call as before.
#[test]
fn an_attempt_made_in_a_local_template_is_a_broken_chain() {
    let src = "
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class F> auto pick(F f) -> decltype(f(0), 1) { return 1; }
inline int pick(...) { return 2; }
namespace legacy {
inline int use() {
  auto l = [](auto x) -> enable_if_t<sizeof(x) == 0, int> { return 0; };
  return pick(l);
}
}";
    let (o, _) = digest_cpp(src, &RuleTable::empty(), &["-fclang-compat=19"]);
    let feeds = feeds_by_name(&o);
    assert_eq!(
        feeds.get("bindings in alias enable_if_t<false, int>"),
        Some(&(Err("place/no-outer-unit"), vec![])),
        "{feeds:?}"
    );
    let pick = feeds
        .iter()
        .find(|(n, _)| {
            n.starts_with("bindings in deduction of template <class> decltype(f(0) , 1) pick")
        })
        .expect("the deduction of pick");
    assert!(pick.1.0.as_ref().is_ok_and(|h| h.contains(&"legacy::use()".to_owned())), "{feeds:?}");
    assert_eq!(feeds.len(), 2, "{feeds:?}");
}

/// WP-391, chains that end at no proving place: the partial match of
/// `detector` fails inside the alias `Det<int>`, which succeeds, and the
/// chain is Kiln's up to `Det<int>` in each case. There it ends at a
/// written template-id (an alias's place names where it was substituted,
/// not a selection), at a key Kiln flags `unswept:spec-replay` (a static
/// data member's or a variable template's initialiser), or at a base
/// clause (placed at class completion since Kiln WP-5479 / WP-548, and
/// still refused as `place/not-selection`). The top of the chain proves
/// nothing, so the comparison proves nothing below it.
#[test]
fn a_chain_that_ends_at_no_proving_place_proves_nothing() {
    let pre = "
template <class T> T &&declval();
template <class...> using void_t = void;
struct false_type { static constexpr bool value = false; };
struct true_type { static constexpr bool value = true; };
template <class, template <class...> class Op, class... Args> struct detector { using value_t = false_type; };
template <template <class...> class Op, class... Args>
struct detector<void_t<Op<Args...>>, Op, Args...> { using value_t = true_type; };
template <class T> using HasF = decltype(declval<T>().f());
template <class T> using Det = typename detector<void, HasF, T>::value_t;
";
    let matched = "bindings in the match of detector<void, template-parameter-0-0, \
                   type-parameter-0-1...> for <void, HasF, int>";
    let det = "bindings in alias Det<int>";
    for (body, top, why) in [
        ("int use() { return Det<int>::value; }", det, "place/not-selection"),
        (
            "template <class T> struct S { static constexpr bool v = Det<T>::value; };\n\
             int use() { return S<int>::v; }",
            det,
            "place/unswept",
        ),
        (
            "template <class T> constexpr bool v = Det<T>::value;\nint use() { return v<int>; }",
            det,
            "place/unswept",
        ),
        (
            "template <class T> struct S : Det<T> {};\nint use() { return S<int>::value; }",
            "bindings in the base-clause of S<int>",
            "place/not-selection",
        ),
    ] {
        let (o, _) =
            digest_cpp(&format!("{pre}{body}"), &RuleTable::empty(), &["-fclang-compat=19"]);
        let feeds = feeds_by_name(&o);
        let link = |name: &str, outer: &str| {
            assert_eq!(
                feeds.get(name),
                Some(&(Ok(vec![]), vec![outer.to_owned()])),
                "{body}: {feeds:?}"
            );
        };
        link("bindings in alias HasF<int>", matched);
        link(matched, det);
        if top != det {
            link(det, top);
        }
        assert_eq!(feeds.get(top), Some(&(Err(why), vec![])), "{body}: {feeds:?}");
    }
}
