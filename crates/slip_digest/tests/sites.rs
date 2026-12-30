//! Where a row happened (WP-799, `spec/model.md` §8.15): what holds the
//! places of a unit, and why they are not known.
//!
//! A snippet is parsed without the front end's record of uses, so no function
//! that is compiled only where it is used is known here to have no use. That
//! is tested on whole runs (`slip_cli`, `migrate_run/differing_rows.rs`).

mod common;

use slip_digest::trace::trace_with_sites;
use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_kiln::kiln::ast::written_refs::{SpecMiss, SpecMissFrame};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::kiln::source::Loc;
use slip_kiln::snippet::{Extra, Snippet, parse_amended};
use slip_model::Digest;
use slip_model::differing::{HolderKind, RowSites};
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

/// The sites of every unit of `text` whose name `wanted` holds of, with its
/// name, and the names of the units of the holders.
fn sites(
    text: &str,
    wanted: impl Fn(&str) -> bool + Send + Sync,
) -> Vec<(String, RowSites, Vec<String>)> {
    asked(text, wanted, false)
}

/// [`sites`]; with `sets_only` of rows that differ only in what their
/// unresolved lookups could find.
fn asked(
    text: &str,
    wanted: impl Fn(&str) -> bool + Send + Sync,
    sets_only: bool,
) -> Vec<(String, RowSites, Vec<String>)> {
    walked(text, wanted, sets_only, &RuleTable::empty(), |_| {})
}

/// [`asked`] with the rules of a move, of the records as `amend` leaves them.
fn walked(
    text: &str,
    wanted: impl Fn(&str) -> bool + Send + Sync,
    sets_only: bool,
    rules: &RuleTable,
    amend: impl FnOnce(&mut Ast),
) -> Vec<(String, RowSites, Vec<String>)> {
    let files = [("m.cpp", text)];
    let snippet = Snippet { files: &files, main: "m.cpp", include: &[""], std: "c++23" };
    parse_amended(&snippet, &Extra::default(), amend, |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let (ast, sm) = (p.ast, p.sm);
        common::on_walk_stack(|| {
            let path = |_| b"m.cpp".to_vec();
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            let options = Options {
                rules,
                read_only: ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                tokens: &[],
                owned_lists: false,
                symbols: None,
            };
            let names = slip_digest::digest(&input, &options).names;
            let name = |key: &Digest| {
                names.iter().find(|(k, _)| k == key).map_or("<unnamed>", |(_, n)| n).to_owned()
            };
            let mut keys: Vec<Digest> =
                names.iter().filter(|(_, n)| wanted(n)).map(|(k, _)| *k).collect();
            keys.sort_unstable();
            keys.dedup();
            assert!(!keys.is_empty(), "{names:?}");
            let (rows, patterns) =
                if sets_only { (&[][..], &keys[..]) } else { (&keys[..], &[][..]) };
            let run = trace_with_sites(&input, &options, &[], rows, patterns);
            let found = run.sites.into_iter().map(|(key, sites)| {
                let holders = sites.holders.iter().flat_map(|h| &h.units).map(name).collect();
                (name(&key), sites, holders)
            });
            found.collect()
        })
    })
    .expect("the snippet parses")
}

/// The one substitution unit of `text` whose name has `part`: the holders'
/// kinds, lines and units, whether there can be further places, and why they
/// are not known.
fn one(text: &str, part: &str) -> (Vec<(HolderKind, u64, String)>, bool, String) {
    let found = sites(text, |n| n.starts_with("bindings in") && n.contains(part));
    let [(_, sites, names)] = &found[..] else { panic!("{part}: {found:?}") };
    let holders = sites.holders.iter().zip(names);
    let holders = holders.map(|(h, n)| (h.kind, h.line, n.clone())).collect();
    (holders, sites.further, sites.unknown.clone())
}

/// The specialization of `P` matches where `T() % 1` is an expression.
const P: &str = "struct W {}; int operator%(W, int);
template <class T, class = void> struct P { static constexpr int v = 5; };
template <class T> struct P<T, decltype(void(T() % 1))> { static constexpr int v = 11; };
";

/// The match of `P` in `text`, which begins on line 4.
fn matched(text: &str) -> (Vec<(HolderKind, u64, String)>, bool, String) {
    one(&format!("{P}{text}\n"), "the match of P<type-parameter-0-0, decltype")
}

/// The functions and classes that hold the places, each once.
#[test]
fn a_match_happens_where_the_specialization_is_named() {
    let f = |line, name: &str| (HolderKind::Compiled, line, name.to_owned());
    assert_eq!(matched("int f() { return P<W>::v; }"), (vec![f(4, "f()")], true, String::new()));
    // The second use is found again, not matched again, and has a place too.
    let two = matched("int f() { return sizeof(P<W>) + P<W>::v; }\nint g() { return P<W>::v; }");
    let mut holders = two.0;
    holders.sort_by_key(|h| h.1);
    assert_eq!(holders, [f(4, "f()"), f(5, "g()")]);
    // Every call of it is evaluated by the compiler.
    let (holders, ..) = matched("consteval int f() { return P<W>::v; }");
    assert_eq!(holders, [(HolderKind::NotCompiled, 4, "f()".to_owned())]);
    let text =
        "template <class T> struct C { char a[P<T>::v]; };\nint f(C<W> *c) { return sizeof *c; }";
    let (holders, _, why) = matched(text);
    assert_eq!(why, "");
    assert!(holders.iter().all(|(kind, line, _)| (*kind, *line) == (HolderKind::Class, 4)));
    assert!(holders.iter().any(|(_, _, name)| name.starts_with("C<W>")), "{holders:?}");
}

/// A place that is no function and no class of a template is not known.
#[test]
fn a_place_that_is_not_known_says_why() {
    for (text, why) in [
        ("const int n = P<W>::v;", "place/variable"),
        (
            "template <class T> struct C { static constexpr int n = P<T>::v; };\nint f() { return C<W>::n; }",
            "place/variable",
        ),
        ("struct N { char c[P<W>::v]; };", "place/namespace"),
    ] {
        assert_eq!(matched(text), (Vec::new(), true, why.to_owned()), "{text}");
    }
}

/// Only the body of a function that is emitted whether or not something uses it
/// is known to be compiled. That a function is named says nothing: neither does
/// a default argument that nobody needs, nor a declaration beside the body.
#[test]
fn only_the_body_of_a_function_that_is_always_emitted_is_compiled() {
    const HERE: HolderKind = HolderKind::Compiled;
    const OPEN: HolderKind = HolderKind::NotRecorded;
    let bodies = "template <class T> struct A { int m() { return P<T>::v; } };\n";
    let nested = "struct O { O(int); int o; };\n";
    for (text, kind) in [
        ("int f() { return P<W>::v; }".to_owned(), HERE),
        ("int f() {\n  return P<W>::v;\n}".to_owned(), HERE),
        ("int f();\nint f() { return P<W>::v; }\nint f();".to_owned(), HERE),
        ("#define GET P<W>::v\nint f() { return GET; }".to_owned(), HERE),
        ("#define BEGIN {\nint f() BEGIN return P<W>::v; }".to_owned(), HERE),
        ("#define END }\nint f() { return P<W>::v; END".to_owned(), HERE),
        (format!("{bodies}template struct A<W>;"), HERE),
        ("static int f() { return P<W>::v; }".to_owned(), OPEN),
        ("inline int f() { return P<W>::v; }\nint g() { return f(); }".to_owned(), OPEN),
        ("constexpr int f() { return P<W>::v; }\nstatic_assert(f() > 0);".to_owned(), OPEN),
        ("template <class T> int f(T) { return P<W>::v; }".to_owned(), OPEN),
        (
            "template <class T> int f(T) { return P<T>::v; }\nint g() { return f(W()); }"
                .to_owned(),
            OPEN,
        ),
        ("int f() { return [] { return P<W>::v; }(); }".to_owned(), OPEN),
        ("int f(int n = P<W>::v) { return 3; }".to_owned(), OPEN),
        ("int f(int n = P<W>::v) { return n; }\nint g() { return f(); }".to_owned(), OPEN),
        ("int f(int n);\nint f(int n) { return 3; }\nint f(int n = P<W>::v);".to_owned(), OPEN),
        ("int f() noexcept(P<W>::v > 0) { return 3; }".to_owned(), OPEN),
        // One macro writes the place and the brace.
        ("#define F return P<W>::v; }\nint f() { F".to_owned(), OPEN),
        ("#define F int f(int n = P<W>::v) {\nF return 3; }".to_owned(), OPEN),
        ("#define F } int f(int n = P<W>::v);\nint f(int n) { return 3; F".to_owned(), OPEN),
        (format!("{nested}O::O(int) : o(P<W>::v) {{ }}"), OPEN),
        ("int f() try { return P<W>::v; } catch (...) { return 0; }".to_owned(), OPEN),
    ] {
        let (holders, _, why) = matched(&text);
        assert_eq!(why, "", "{text}");
        assert!(!holders.is_empty() && holders.iter().all(|h| h.0 == kind), "{text}: {holders:?}");
    }
}

/// Clang 22 emits a specialization that is written in its class where it is
/// used, an earlier one with the explicit instantiation of the class. The front
/// end has both rules and does not say which compiler builds the unit.
#[test]
fn a_function_that_the_compiler_versions_class_apart_is_not_classed() {
    let class = |head: &str| {
        format!(
            "template <class T> struct A {{
  template <class U> int m(U) {{ return 1; }}
  {head} {{ return P<T>::v; }}
}};
template struct A<W>;
int g(A<W> &a) {{ return a.m(1); }}"
        )
    };
    let (holders, _, why) = matched(&class("template <> int m(int)"));
    assert_eq!((holders, &*why), (Vec::new(), "emission/unknown"));
    let (holders, _, why) = matched(&class("int m(int)"));
    assert_eq!((holders.len(), holders[0].0, &*why), (1, HolderKind::Compiled, ""));
}

/// Another row's place is its own entity, and that of a template is the
/// function that it declares.
#[test]
fn a_row_of_an_entity_happened_in_it() {
    let text = "template <class T> int t(T) { return 1; }\nint f() { return 1; }\n";
    let found = sites(text, |n| n == "f()" || n.starts_with("template <class> int t("));
    assert_eq!(found.len(), 2, "{found:?}");
    for (name, sites, _) in found {
        assert!(!sites.further, "{name}");
        assert_eq!(sites.unknown, "", "{name}");
        // The row is the whole function, and no place in its body.
        assert!(sites.holders.iter().all(|h| h.kind == HolderKind::NotRecorded), "{name}");
    }
}

/// THE condition for places that the front end does not record: a match of a
/// partial specialization, or the check of its constraints, on the chain of
/// places. A deduction in an ordinary function has none.
#[test]
fn a_match_of_a_partial_specialization_can_have_further_places() {
    // `put(Out, K)` is a candidate and fails: `K` has no `+`.
    let put = "namespace o { struct Os {}; template <class T> int put(Os, const T &); }
namespace n { struct Out {}; struct K {};
template <class T, class = decltype(T() + 1)> int put(Out, T); }
";
    let deduced = |uses: &str| one(&format!("{put}{uses}\n"), "deduction of");
    // The place is another match, whose place is `f`.
    let chain = "template <class T, class = void> struct R { static constexpr int v = 0; };
template <class T> struct R<T, decltype(void(put(o::Os(), T())))> { static constexpr int v = 1; };
int f() { return R<n::K>::v; }";
    let in_f = |line| vec![(HolderKind::Compiled, line, "f()".to_owned())];
    assert_eq!(deduced(chain), (in_f(6), true, String::new()));
    // The place is the check of the constraints of `R<T>`, whose place is `f`.
    let constrained = |concept: &str, by: &str| {
        format!(
            "{put}{concept}template <class T> struct R {{ static constexpr int v = 0; }};
template <class T> requires {by} struct R<T> {{ static constexpr int v = 1; }};
int f() {{ return R<n::K>::v; }}
"
        )
    };
    let asks = "requires { put(o::Os(), T()); }";
    let concept = format!("template <class T> concept puts = {asks};\n");
    let named = one(&constrained(&concept, "puts<T>"), "satisfaction of puts");
    assert_eq!(named, (in_f(7), true, String::new()));
    // Written there itself, its place is the partial specialization, which is
    // no class that a use makes: not known, and a loss.
    let written = one(&constrained("", asks), "deduction of");
    assert_eq!(written, (Vec::new(), false, "place/class".to_owned()));
    let plain = "int f() { return put(o::Os(), n::K()); }";
    assert_eq!(deduced(plain), (in_f(4), false, String::new()));
}

/// A deduction against `P<T *> &` needs the match of `P<int *>`. The front end
/// lists the function that names the specialization, also through the type of
/// its parameter.
#[test]
fn a_deduction_against_a_specialization() {
    let text = "template <class T> struct P<T *, void> { };
template <class T> int d(const P<T *> &) { return 1; }
int f(P<int *> &s) { return d(s); }
int g() { P<int *> s; return sizeof s; }
";
    let (mut holders, further, why) = one(&format!("{P}{text}"), "P<type-parameter-0-0 *, void>");
    holders.sort_by_key(|h| h.1);
    let f = |line, name: &str| (HolderKind::Compiled, line, name.to_owned());
    assert_eq!((holders, further, &*why), (vec![f(6, "f(P<int *> &)"), f(7, "g()")], true, ""));
}

/// The implicit copy constructor of `C<W>` selects one of `A`. The only place
/// of the attempt against `A(U)` is the base in the class, a row that names no
/// selected function: the place is known, and there can be further ones.
#[test]
fn a_place_that_names_no_selected_function_is_marked() {
    let text = "struct W {}; int operator+(W, int);
struct A { A(); A(const A &); template <class U, class = decltype(U() + 1)> A(U); };
template <class T> struct C : A { T t; };
int f(C<W> &c) { C<W> d(c); return sizeof d; }
";
    let (holders, further, why) = one(text, "deduction of");
    assert_eq!((further, &*why), (true, ""));
    let [(HolderKind::Class, 3, name)] = &holders[..] else { panic!("{holders:?}") };
    assert!(name.starts_with("C<W>"), "{name}");
}

/// The kinds, lines and units of the holders of the one pattern of `text` whose
/// name is `name`, or why they are not known (WP-875).
fn pattern(text: &str, name: &str) -> Result<Vec<(HolderKind, u64, Vec<String>)>, String> {
    amended(text, name, |_| {})
}

/// [`pattern`] of the records as `amend` leaves them.
fn amended(
    text: &str,
    name: &str,
    amend: impl FnOnce(&mut Ast),
) -> Result<Vec<(HolderKind, u64, Vec<String>)>, String> {
    let found = walked(text, |n| n == name, true, &RuleTable::empty(), amend);
    let [(_, sites, names)] = &found[..] else { panic!("{name}: {found:?}") };
    assert!(!sites.further, "{name}");
    let mut names = names.iter().cloned();
    let holder = |h: &slip_model::differing::RowHolder| {
        (h.kind, h.line, names.by_ref().take(h.units.len()).collect())
    };
    let holders: Vec<_> = sites.holders.iter().map(holder).collect();
    if sites.unknown.is_empty() { Ok(holders) } else { Err(sites.unknown.clone()) }
}

/// How a unit of a holder shows that is a lookup.
const LOOKUP: &str = "<unnamed>";

const PUT: &str = "struct S {}; int put(S, int); int put(int, int);\n";

/// The places of a pattern are the specializations for which a selection is
/// recorded at one of its lookups. The identity of the lookup, which names no
/// unit, stands with the units of each of them. With no such record the lookup is
/// a place that is not compiled here.
#[test]
fn pattern_places_are_its_specializations() {
    use HolderKind::{Compiled, NotCompiled, NotRecorded};
    let f = "template <class T> int f(T t) { return put(t, 1); }\n";
    let name = "template <class> int f(type-parameter-0-0)";
    // Its derived units (`::<definition>`, `::<operands>`) are left out here.
    let of = |t: &str| vec![LOOKUP.to_owned(), format!("f<{t}>({t})")];
    let places = |rest: &str| {
        let mut found = pattern(&format!("{PUT}{f}{rest}"), name).unwrap();
        for (_, _, units) in &mut found {
            units.retain(|unit| !unit.contains("::<"));
            units.sort();
        }
        found.sort_by(|a, b| a.2.cmp(&b.2));
        found
    };
    assert_eq!(places("int g() { return f(S()); }"), [(NotRecorded, 2, of("S"))]);
    assert_eq!(places("template int f(S);"), [(Compiled, 2, of("S"))]);
    let two = "template int f(S); int g() { return f(1); }";
    assert_eq!(places(two), [(Compiled, 2, of("S")), (NotRecorded, 2, of("int"))]);
    assert_eq!(places(""), [(NotCompiled, 2, vec![LOOKUP.to_owned()])]);

    // A member of a class template, and a lambda inside a function.
    let class = "template <class T> struct C { int m() { return put(T(), 1); } };\n";
    let used = pattern(&format!("{PUT}{class}int g() {{ return C<S>().m(); }}"), "C::m()").unwrap();
    let [(NotRecorded, 2, units)] = &used[..] else { panic!("{used:?}") };
    assert!(units.iter().any(|unit| unit == "C<S>::m()"), "{units:?}");
    let lambda = "int g() { auto l = [](auto t) { return put(t, 1); }; return l(S()); }";
    let inside = pattern(&format!("{PUT}{lambda}"), "g()").unwrap();
    let [(NotRecorded, 2, units)] = &inside[..] else { panic!("{inside:?}") };
    assert!(units.iter().any(|unit| unit.contains("operator()<S>")), "{units:?}");
}

/// The places of an assertion are the specializations of its class with a
/// selection at a lookup in the assertion, also in a lambda there, and not in a
/// member function. With none it is a place that is not compiled here (WP-877).
#[test]
fn assertion_places_are_the_specializations_of_its_class() {
    let class = "template <class T> struct C { static_assert(sizeof(put(T(), 1)) == 4); };\n";
    let name = "C::<static_assert>";
    let used = pattern(&format!("{PUT}{class}int g() {{ return sizeof(C<S>); }}"), name).unwrap();
    let [(HolderKind::Class, 2, units)] = &used[..] else { panic!("{used:?}") };
    assert!(units.iter().any(|unit| unit == "C<S>"), "{units:?}");
    let unused = pattern(&format!("{PUT}{class}"), name).unwrap();
    let [(HolderKind::NotCompiled, 2, units)] = &unused[..] else { panic!("{unused:?}") };
    assert_eq!(units[..], [LOOKUP.to_owned()]);

    let lambda = "constexpr int two(S) { return 2; }
template <class T> struct C { static_assert([] { return two(T()); }() == 2); };
int g() { return sizeof(C<S>); }";
    let inside = pattern(&format!("{PUT}{lambda}"), name).unwrap();
    assert!(inside.iter().all(|h| h.0 != HolderKind::NotCompiled), "{inside:?}");

    let member = "template <class T> struct C {
  static_assert(sizeof(put(T(), 1)) == 4);
  int m() { return put(T(), 1); }
};
int g() { return C<S>().m(); }";
    let beside = pattern(&format!("{PUT}{member}"), name).unwrap();
    assert!(matches!(beside[..], [(HolderKind::Class, 3, _)]), "{beside:?}");
}

/// What has no code of its own has no place here: the initializer of a member
/// and a variable template. Their rows are held.
#[test]
fn a_lookup_outside_a_function_has_no_known_place() {
    let member =
        "template <class T> struct C { int m = put(T(), 1); };\nint g() { return C<S>().m; }";
    assert_eq!(pattern(&format!("{PUT}{member}"), "C::m").unwrap_err(), "place/namespace");
    let variable = "template <class T> int v = put(T(), 1);\nint g() { return v<S>; }";
    assert_eq!(pattern(&format!("{PUT}{variable}"), "v").unwrap_err(), "place/variable");
}

/// A selection that the front end says it did not record (`spec_misses`): the
/// places of the template it belongs to are not known. The attempt that makes
/// a closure is the one of `template_head_spec_rows.rs` `DISCARDED_SRC`.
#[test]
fn spec_miss_is_not_known() {
    let text = format!(
        "{PUT}struct Agg {{ using X = Agg; }};
template <class T, int N = [] {{ return 1; }}()> auto miss(int) -> typename T::missing;
template <class T> long miss(...);
int m = sizeof(miss<Agg>(0));
"
    );
    let missed = "template <class, int> typename type-parameter-0-0::missing miss(int)";
    assert_eq!(pattern(&text, missed).unwrap_err(), "selection/missed");
    // The other template of the name has no missed selection.
    let other = "template <class> long miss(...)";
    let places = pattern(&text, other).unwrap();
    assert_eq!(places, [(HolderKind::NotCompiled, 4, vec![other.to_owned()])]);
}

/// A range-for writes no name for what its instantiations select, so no entry
/// names them. Its operators are a lookup like any other. The array has nothing but
/// built-in operators (WP-876).
#[test]
fn token_less_specialization_is_a_place() {
    use HolderKind::{Compiled, NotCompiled, NotRecorded};
    let f = "template <class C> void loop(C &c) { for (auto x : c) (void)x; }\n";
    let name = "template <class> void loop(type-parameter-0-0 &)";
    let places = |rest: &str| pattern(&format!("{f}{rest}"), name);
    let used = places("void g(int (&a)[2]) { loop(a); }").unwrap();
    let [(NotRecorded, 1, units)] = &used[..] else { panic!("{used:?}") };
    let has = |part: &str| units.iter().any(|unit| unit == part);
    assert!(has("loop<int[2]>(int (&)[2])") && has(LOOKUP), "{units:?}");
    let explicit = places("template void loop(int (&)[2]);").unwrap();
    assert!(matches!(explicit[..], [(Compiled, 1, _)]), "{explicit:?}");
    assert_eq!(places("").unwrap(), [(NotCompiled, 1, vec![LOOKUP.to_owned()])]);

    // One in a lambda of a default argument is a lookup of the function too.
    let of_default = |rest: &str| {
        let f = "template <class C> int def(C *c, int n = [] { for (auto x : C()) (void)x; return 1; }())
{ return n; }";
        let range = "struct A { int a[2]; const int *begin() const; const int *end() const; };";
        pattern(
            &format!("{range}\n{f}\n{rest}"),
            "template <class> int def(type-parameter-0-0 *, int)",
        )
    };
    let needed = of_default("int g(A *a) { return def(a); }").unwrap();
    let [(NotRecorded, 2, units)] = &needed[..] else { panic!("{needed:?}") };
    assert!(units.iter().any(|unit| unit == LOOKUP), "{units:?}");
    assert_eq!(of_default("").unwrap(), [(NotCompiled, 2, vec![LOOKUP.to_owned()])]);

    // A loop that does not depend on the parameter has no list and says nothing.
    let plain = "template <class T> void two(T &c) {
  int b[2] = {}; for (auto x : b) (void)x; for (auto x : c) (void)x;
}
void g(int (&a)[2]) { two(a); }";
    let two = pattern(plain, "template <class> void two(type-parameter-0-0 &)").unwrap();
    assert!(matches!(two[..], [(NotRecorded, 2, _)]), "{two:?}");
    // `begin` is no function: the front end marks the rows as not complete.
    let called = "struct Fn { int *p; int *operator()() const { return p; } };
struct R { int a[2] = {}; Fn begin{a}; Fn end{a + 2}; };
void g(R &r) { loop(r); }";
    assert_eq!(places(called).unwrap_err(), "selection/range-for");
}

/// The kind, the line and the lookups of each holder of the one row of `text`
/// with sets that is named `name`.
fn lookups(text: &str, name: &str) -> Vec<(HolderKind, u64, Vec<Digest>)> {
    let found = asked(text, |n| n == name, true);
    let [(_, sites, names)] = &found[..] else { panic!("{name}: {found:?}") };
    assert_eq!(sites.unknown, "", "{text}");
    let mut names = names.iter();
    let holder = |h: &slip_model::differing::RowHolder| {
        let units = h.units.iter().zip(names.by_ref().take(h.units.len()));
        let mine: Vec<Digest> = units.filter(|(_, n)| *n == LOOKUP).map(|(u, _)| *u).collect();
        (h.kind, h.line, mine)
    };
    sites.holders.iter().map(holder).collect()
}

/// A lookup without a selection is a place of its own beside a specialization
/// with another lookup. A reader that compiles that one names the same lookup,
/// and no reader that compiles only the other does.
#[test]
fn each_lookup_without_a_selection_is_a_place() {
    use HolderKind::{Compiled, NotCompiled, NotRecorded};
    // Two lookups on one line, of one name and with one set.
    let f = "template <class T> int f(T t) {
  if constexpr (sizeof(T) == 1) return put(t, 1); else return put(t, 2); }\n";
    let name = "template <class> int f(type-parameter-0-0)";
    let of = |uses: &str| lookups(&format!("{PUT}{f}{uses}"), name);
    let small = of("template int f(S);");
    let [(Compiled, 3, here), (NotCompiled, 3, not)] = &small[..] else { panic!("{small:?}") };
    assert_eq!((here.len(), not.len()), (1, 1));
    assert_ne!(here, not);
    let large = of("template int f(int);");
    assert_eq!(large, [(Compiled, 3, not.clone()), (NotCompiled, 3, here.clone())]);
    let both = of("template int f(S); template int f(int);");
    assert!(both.iter().all(|h| h.0 == Compiled), "{both:?}");
    assert_eq!(both.len(), 2, "{both:?}");
    let none = of("");
    assert!(none.iter().all(|h| h.0 == NotCompiled), "{none:?}");
    assert_eq!(none.len(), 2, "{none:?}");
    // The key of another pattern makes other identities.
    let other =
        lookups(&format!("{PUT}{}", f.replace("int f(", "int g(")), &name.replace("f(", "g("));
    assert!(other.iter().all(|h| none.iter().all(|n| n.2 != h.2)), "{other:?} {none:?}");

    // One specialization with both has both and the operator between them, and one
    // place.
    let two = "template <class T> int f(T t) { return put(t, 1) +\nput(t, 2); }\n";
    let two = lookups(&format!("{PUT}{two}template int f(S);"), name);
    let [(Compiled, 2, found)] = &two[..] else { panic!("{two:?}") };
    assert_eq!(found.len(), 3);

    // Both operators of a fold are one lookup. That one over nothing applies none
    // is a selection that the front end records.
    let fold = "struct S {}; int operator+(S, S); int operator+(int, S);
template <class... T> int f(T... t) { return (1 + ... + t); }\n";
    let name = "template <class...> int f(type-parameter-0-0...)";
    for (uses, kind) in
        [("template int f(S);", Compiled), ("template int f();", Compiled), ("", NotCompiled)]
    {
        let found = lookups(&format!("{fold}{uses}"), name);
        let one = matches!(&found[..], [(k, 2, one)] if *k == kind && one.len() == 1);
        assert!(one, "{uses}: {found:?}");
    }

    // The set in the head of a partial specialization has no selection, although
    // a member of it has one and is compiled here.
    let head = "template <class T, class = void> struct P { };
template <class T> struct P<T, decltype(void(put(T(), 1)))> {
  int m() { return put(T(), 2); } };
template struct P<S>;";
    let found = asked(&format!("{PUT}{head}"), |n| n.starts_with("P<type"), true);
    assert!(!found.is_empty());
    for (name, sites, _) in found.iter().filter(|(name, ..)| !name.contains("m()")) {
        let not = sites.holders.iter().any(|h| (h.kind, h.line) == (NotCompiled, 3));
        assert!(not, "{name}: {sites:?}");
    }
    // An unused default argument, and one that a call needs.
    let argument = "template <class T> int f(T t, int n = put(T(), 1)) { return put(t, n); }\n";
    let name = "template <class> int f(type-parameter-0-0, int)";
    let of = |uses: &str| {
        let found = lookups(&format!("{PUT}{argument}{uses}"), name);
        found.into_iter().map(|h| h.0).collect::<Vec<_>>()
    };
    assert_eq!(of("template int f(S, int);"), [Compiled, NotCompiled]);
    assert_eq!(of("template int f(S, int); int g() { return f(S()); }"), [Compiled, NotRecorded]);
}

/// A range-for that no specialization reaches is a place of its own beside a lookup
/// that one selects at, and the other way round (WP-876).
#[test]
fn a_range_for_without_a_selection_is_a_place() {
    use HolderKind::{Compiled, NotCompiled};
    let f = "struct R { int a[2]; };
template <class T> int f(T t) {
  if constexpr (sizeof(T) == 1) return put(t, 1);
  else { for (auto x : t.a) (void)x; return 0; } }\n";
    let name = "template <class> int f(type-parameter-0-0)";
    let of = |uses: &str| lookups(&format!("{PUT}{f}{uses}"), name);
    let small = of("template int f(S);");
    let [(Compiled, 4, put), (NotCompiled, 5, range)] = &small[..] else { panic!("{small:?}") };
    assert_eq!((put.len(), range.len()), (1, 1));
    assert_ne!(put, range);
    let large = of("template int f(R);");
    assert_eq!(large, [(Compiled, 5, range.clone()), (NotCompiled, 4, put.clone())]);
}

/// The callee of a dependent call is a lookup of the row with the path of a namespace
/// as it is without one. With the path of a class, or not as a callee, it is none (WP-973).
#[test]
fn a_callee_with_the_path_of_a_namespace_is_a_place() {
    let lib = "struct S {};
namespace n { template <class X, class T> int put(T, int) { return 1; }
struct Q { template <class X, class T> static int put(T, int) { return 1; } }; }
using namespace n;\n";
    let name = "template <class> int f(type-parameter-0-0)";
    let of = |callee: &str| {
        let f = format!("template <class T> int f(T t) {{ return {callee}(t, 1); }}\n");
        lookups(&format!("{lib}{f}template int f(S);"), name)
    };
    for callee in ["put<S>", "n::put<S>", "::n::put<S>"] {
        let found = of(callee);
        let [(HolderKind::Compiled, 5, units)] = &found[..] else { panic!("{callee}: {found:?}") };
        assert_eq!(units.len(), 1, "{callee}");
    }
    for callee in ["n::Q::put<S>", "(n::put<S>)"] {
        assert!(of(callee).iter().all(|h| h.2.is_empty()), "{callee}: {:?}", of(callee));
    }
}

/// A lambda in a specialization, and a member of a class in it, are functions of
/// their own. That the one around them is compiled does not say that they are.
#[test]
fn a_lookup_in_a_lambda_is_not_in_the_function_around_it() {
    use HolderKind::{Compiled, NotRecorded};
    let name = "template <class> int f(type-parameter-0-0)";
    for (body, kinds) in [
        ("auto l = [t] { return put(t, 1); }; return 3;", &[NotRecorded][..]),
        // The call of it is in `f`.
        ("return [t] { return put(t, 1); }();", &[Compiled, NotRecorded]),
        ("struct L { int m() { return put(T(), 1); } }; return 3;", &[NotRecorded]),
        ("auto l = [t] { return put(t, 1); }; return put(t, 2);", &[Compiled, NotRecorded]),
        ("return put(t, 1);", &[Compiled]),
    ] {
        let text = format!("{PUT}template <class T> int f(T t) {{ {body} }}\ntemplate int f(S);");
        let found = lookups(&text, name);
        assert_eq!(found.iter().map(|h| h.0).collect::<Vec<_>>(), kinds, "{body}: {found:?}");
    }
}

/// The first declaration for which `is` holds.
#[track_caller]
fn declared(ast: &Ast, is: impl Fn(DeclId) -> bool) -> DeclId {
    ast.decls.ids().find(|&d| is(d)).expect("a declaration")
}

fn named(ast: &Ast, d: DeclId, name: &str) -> bool {
    slip_digest::display_name(ast, d).split('(').next() == Some(name)
}

/// A miss of `spec` at `at`.
fn miss(ast: &mut Ast, spec: DeclId, at: Loc) {
    ast.written_refs.note_spec_miss(SpecMiss { spec, at, frame: SpecMissFrame::Unknown });
}

/// Where no name is written.
const NOWHERE: u32 = u32::MAX - 1;

const F_AND_G: &str = "template <class T> int f(T t) { return put(t, 1); }
template <class T> int g(T t) { return put(t, 2); }
int use() { return f(S()) + g(S()); }
";
const F: &str = "template <class> int f(type-parameter-0-0)";
const G: &str = "template <class> int g(type-parameter-0-0)";

/// A miss without an owner can be of every pattern of the reader. No program is
/// known whose record has one, so it is made by hand.
#[test]
fn a_miss_without_an_owner_is_one_of_every_row() {
    let text = format!("{PUT}{F_AND_G}");
    for name in [F, G] {
        assert!(pattern(&text, name).is_ok());
        let amend = |ast: &mut Ast| miss(ast, ast.tu, Loc::from_raw(NOWHERE));
        assert_eq!(amended(&text, name, amend).unwrap_err(), "selection/missed", "{name}");
    }
}

/// Each of the three ways by which a miss is one of a pattern, alone: its owner is
/// in the pattern, the template of its owner is, or a name at its place is. The
/// records are made by hand, for the front end's mostly have more than one.
#[test]
fn a_miss_is_one_of_the_pattern_it_belongs_to() {
    let text = format!("{PUT}{F_AND_G}");
    let nowhere = Loc::from_raw(NOWHERE);
    // `f<S>` is in no pattern, and its template is `f`.
    let of_template = |ast: &mut Ast| {
        let spec = declared(ast, |d| {
            ast.spec_info(d).is_some() && named(ast, ast.spec_info(d).unwrap().1.template, "f")
        });
        miss(ast, spec, nowhere);
    };
    assert_eq!(amended(&text, F, of_template).unwrap_err(), "selection/missed");
    assert!(amended(&text, G, of_template).is_ok());
    // `use` has nothing to do with `f`, and the name at the place is in `f`.
    let at_name = |ast: &mut Ast| {
        let entry = ast.written_refs.specs().find_map(|(_, s)| {
            let (_, info) = ast.spec_info(s.spec)?;
            named(ast, info.template, "f").then_some(s.entry)
        });
        let at = ast.written_refs.get(entry.expect("a selection in f")).range.lo;
        let user = declared(ast, |d| named(ast, d, "use"));
        miss(ast, user, at);
    };
    assert_eq!(amended(&text, F, at_name).unwrap_err(), "selection/missed");
    assert!(amended(&text, G, at_name).is_ok());
    // The template of `C<S>` is `C`, and the row is that of `C<S>`.
    let written = format!(
        "{PUT}template <class T> struct C {{ }};
template <> struct C<S> {{ template <class U> int m(U u) {{ return put(u, 1); }} }};
int use() {{ return C<S>().m(S()); }}
"
    );
    let owner = |ast: &mut Ast| {
        let spec = declared(ast, |d| {
            ast.spec_info(d).is_some() && ast.decls.record(d).is_some() && named(ast, d, "C<S>")
        });
        miss(ast, spec, nowhere);
    };
    assert!(pattern(&written, "C<S>").is_ok());
    assert_eq!(amended(&written, "C<S>", owner).unwrap_err(), "selection/missed");
}

/// Two entities that the move gives one key: which of them the row is of is not
/// known, although the places of each are.
#[test]
fn a_row_of_two_entities_is_not_known() {
    let f = "template <class T> int f(T t) { return put(t, 1); }";
    let text = format!(
        "{PUT}namespace old {{ {f} }}\nnamespace fresh {{ {f} }}
int use() {{ return old::f(S()) + fresh::f(S()); }}
"
    );
    let ident = |name: &str| Name::Identifier(name.as_bytes().to_vec());
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("fresh"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("old"),
    };
    let is_f = |name: &str| name.starts_with("template <class> int ") && name.contains("::f(");
    let apart = asked(&text, is_f, true);
    assert_eq!(apart.len(), 2, "{apart:?}");
    assert!(apart.iter().all(|(_, sites, _)| sites.unknown.is_empty()), "{apart:?}");
    let one = walked(&text, is_f, true, &RuleTable::new(vec![rule]).unwrap(), |_| {});
    let [(_, sites, _)] = &one[..] else { panic!("{one:?}") };
    assert_eq!((&*sites.unknown, sites.holders.len()), ("row/no-entity", 0));
}

/// A lookup is in the class that it is written in, also in a friend, which is a
/// member of the namespace, and in the class that it is a member of, also written
/// outside of it.
#[test]
fn a_lookup_is_in_the_class_it_is_written_in_and_the_one_it_belongs_to() {
    use HolderKind::{Compiled, NotCompiled, NotRecorded};
    let friend = "template <class T> struct A { friend int h(A) { return put(T(), 1); } };\n";
    let used = lookups(&format!("{PUT}{friend}int g() {{ return h(A<S>()); }}"), "A");
    assert!(matches!(&used[..], [(NotRecorded, 2, one)] if one.len() == 1), "{used:?}");
    let not = lookups(&format!("{PUT}{friend}"), "A");
    assert!(matches!(&not[..], [(NotCompiled, 2, one)] if one.len() == 1), "{not:?}");
    let member = "template <class T> struct A { int m(); };
template <class T> int A<T>::m() { return put(T(), 1); }\n";
    let used = lookups(&format!("{PUT}{member}template struct A<S>;"), "A");
    assert!(matches!(&used[..], [(Compiled, 3, one)] if one.len() == 1), "{used:?}");
}
