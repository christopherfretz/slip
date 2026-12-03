//! Permanent tests for WP-267 (WP-153 stage a, `spec/digest.md` §2.5):
//! one substitution unit per committed `PartialMatch` key, its stream the
//! walk of the key's root (Form R).
//!
//! Every case is a partial specialisation whose argument list names
//! `typename T::X`, matched with `T = NS::S`. `NS::S` derives from `Base`,
//! which has its own `X`.
//!
//! - **Wrong image**: the post renames `NS::S::X` to `h` (rule `h -> X`)
//!   and leaves the pattern alone, so the post's `T::X` binds `Base::X`.
//!   The specialisation matches on both sides with the same arguments;
//!   only the root of the match differs. The substitution unit must
//!   reject it (V3 of WP-231 review b; design 231r §3.2).
//! - **Control**: the post relocates `NS` from `n` to `m` (rule `m -> n`),
//!   a refactor that keeps every binding. It must verify.
//!
//! `tw1` is the case with no keyed row at all: only the root can see it.

#![allow(clippy::too_many_lines, reason = "integration test suite with C++ fixtures")]

use std::collections::BTreeMap;

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::kiln::ast::written_refs::SubstKind;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::Group;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_verify::compare::{Exemptions, compare_groups, verdict};

/// `Base::X` exists; `NS::S` declares `MEMBER` (`X` in the pre, `h` in
/// the wrong image's post).
const HEAD: &str = "struct Base { struct X { int m; }; template <class> struct Z { int m; }; };\n\
namespace NS { struct S : Base { struct MEMBER { int m; }; }; }\n\
template <class...> using void_t = void;\n\
#define MX(a) a\n\
#define TX(T) typename T::X\n";

/// The prefix of a substitution unit's name (`names.rs`).
const UNIT_NAME: &str = "bindings in the match of";

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

fn ns_key(ns: &str) -> Digest {
    Key { kind: KeyKind::Namespace, parent: Parent::Root, name: ident(ns), disc: None }.id()
}

/// `n::S::h` (post) is `n::S::X` (pre).
fn rename_rule() -> RuleTable {
    let cls = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns_key("n")),
        name: ident("S"),
        disc: None,
    }
    .id();
    RuleTable::new(vec![Rule {
        parent: Parent::Unit(cls),
        kind: KeyKind::Class,
        name: ident("h"),
        disc: None,
        to_parent: Parent::Unit(cls),
        to_name: ident("X"),
    }])
    .expect("valid rule table")
}

/// `m` (post) is `n` (pre).
fn relocate_rule() -> RuleTable {
    RuleTable::new(vec![Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: ident("m"),
        disc: None,
        to_parent: Parent::Root,
        to_name: ident("n"),
    }])
    .expect("valid rule table")
}

/// The front end's own count of what the case is about: committed
/// `PartialMatch` keys and their keyed rows.
#[derive(Debug, Default, Clone, Copy)]
struct Table {
    partial_keys: usize,
    keyed_rows: usize,
}

fn digest_cpp(src: &str, rules: &RuleTable, args: &[&str]) -> (Output, Table) {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = Extra { args, ..Extra::default() };
    let mut out = None;
    parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors: {}\n{src}", p.diagnostics);
        let refs = &p.ast.written_refs;
        let mut t = Table::default();
        for (id, k) in refs.subst_keys() {
            if k.kind == SubstKind::PartialMatch {
                t.partial_keys += 1;
                t.keyed_rows += refs.subst_rows(id).len();
            }
        }
        let ro_fn = |_f: slip_kiln::kiln::source::FileId| false;
        let path = |f: slip_kiln::kiln::source::FileId| p.sm.file_name(f).as_bytes().to_vec();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules,
            read_only: ReadOnly::new(&ro_fn),
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        out = Some((digest(&input, &opts), t));
    })
    .expect("snippet parses");
    out.expect("digest produced")
}

fn source(body: &str, ns: &str, member: &str) -> String {
    format!("{HEAD}{body}").replace("NS", ns).replace("MEMBER", member)
}

fn counter(o: &Output, name: &str) -> u64 {
    o.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
}

fn unit_names(o: &Output) -> Vec<&str> {
    o.names.iter().map(|(_, n)| n.as_str()).filter(|n| n.starts_with(UNIT_NAME)).collect()
}

fn causes(o: &Output) -> Vec<(String, Cause)> {
    let names: BTreeMap<Digest, &str> = o.names.iter().map(|(k, n)| (*k, n.as_str())).collect();
    o.causes.iter().map(|(k, c)| ((*names.get(k).unwrap_or(&"?")).to_owned(), *c)).collect()
}

#[derive(Debug)]
struct Pair {
    kind: VerdictKind,
    findings: Vec<(FindingKind, String)>,
}

fn compare(pre: &Output, post: &Output) -> Pair {
    let pg: Vec<&Group> = pre.digests.groups.iter().collect();
    let qg: Vec<&Group> = post.digests.groups.iter().collect();
    let cmp = compare_groups(&pg, &qg, &Exemptions::default()).expect("comparable");
    let zero = Digest([0; 32]);
    let v = verdict(cmp, zero, zero, 64);
    let names: BTreeMap<Digest, &str> =
        pre.names.iter().chain(post.names.iter()).map(|(k, n)| (*k, n.as_str())).collect();
    let findings = v
        .findings
        .iter()
        .map(|f| (f.kind, f.key.and_then(|k| names.get(&k).copied()).unwrap_or("?").to_owned()))
        .collect();
    Pair { kind: v.kind, findings }
}

/// Runs the wrong image and the control of one case and checks both.
/// `units` is how many substitution units the pre has; `rows`, how many
/// keyed rows Kiln records for its matches (0: only the root sees the
/// binding, design 231r KR-B).
fn case(name: &str, body: &str, units: usize, rows: usize) {
    let empty = RuleTable::empty();

    // The pre: a unit per committed `PartialMatch` key, no fail-closed cause.
    let (pre, table) = digest_cpp(&source(body, "n", "X"), &empty, &[]);
    assert_eq!(unit_names(&pre).len(), units, "{name}: units {:?}", unit_names(&pre));
    assert!(table.partial_keys >= units, "{name}: {table:?}");
    assert_eq!(
        counter(&pre, "digest.substitution.units.partial_match"),
        u64::try_from(units).unwrap(),
        "{name}"
    );
    assert_eq!(table.keyed_rows, rows, "{name}: {table:?}");
    let bad: Vec<_> = causes(&pre)
        .into_iter()
        .filter(|(n, _)| n.starts_with(UNIT_NAME) || n.starts_with("<substitution"))
        .collect();
    assert!(bad.is_empty(), "{name}: fail-closed substitution causes {bad:?}");

    // The wrong image: rejected by a substitution unit.
    let (post, _) = digest_cpp(&source(body, "n", "h"), &rename_rule(), &[]);
    let wrong = compare(&pre, &post);
    assert_ne!(wrong.kind, VerdictKind::Verified, "{name}: wrong image verified");
    assert!(
        wrong
            .findings
            .iter()
            .any(|(k, n)| *k == FindingKind::DerivedChanged && n.starts_with(UNIT_NAME)),
        "{name}: no substitution unit among the findings {:?}",
        wrong.findings
    );

    // The control: the relocation verifies.
    let (post, _) = digest_cpp(&source(body, "m", "X"), &relocate_rule(), &[]);
    let control = compare(&pre, &post);
    assert_eq!(control.kind, VerdictKind::Verified, "{name}: control {:?}", control.findings);
}

// ---- The four V3 repros of WP-231 review b ----

#[test]
fn v3_p_partial_spec_args() {
    case(
        "p_partial_spec_args",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
    );
}

#[test]
fn v3_p_var_partial_spec_args() {
    case(
        "p_var_partial_spec_args",
        "template <class T, class = void> constexpr int pv = 0;\n\
         template <class T> constexpr int pv<T, void_t<typename T::X>> = 0;\n\
         int u = pv<NS::S>;\n",
        1,
        1,
    );
}

#[test]
fn v3_c2_partial_spec_args_member_of_class_tmpl() {
    case(
        "c2",
        "template <class P> struct O { template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; }; };\n\
         int u = O<int>::PS<NS::S>::v;\n",
        1,
        1,
    );
}

#[test]
fn v3_c3_partial_spec_args_used_in_fn_tmpl() {
    case(
        "c3",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class T> int g() { return PS<T>::v; }\n\
         int u = g<NS::S>();\n",
        1,
        1,
    );
}

// ---- Design 231r's `ps_*` cases ----

#[test]
fn ps_class() {
    case(
        "ps_class",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
    );
}

#[test]
fn ps_var() {
    case(
        "ps_var",
        "template <class T, class = void> constexpr int pv = 0;\n\
         template <class T> constexpr int pv<T, void_t<typename T::X>> = 0;\n\
         int u = pv<NS::S>;\n",
        1,
        1,
    );
}

#[test]
fn ps_member() {
    case(
        "ps_member",
        "template <class Q> struct Host {\n\
           template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
           template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         };\n\
         int u = Host<int>::PS<NS::S>::v;\n",
        1,
        1,
    );
}

#[test]
fn ps_in_fn() {
    case(
        "ps_in_fn",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class U> int f() { return PS<U>::v; }\n\
         int u = f<NS::S>();\n",
        1,
        1,
    );
}

#[test]
fn ps_macro() {
    case(
        "ps_macro",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<MX(typename T::X)>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
    );
}

#[test]
fn ps_macro_twice() {
    case(
        "ps_macro_twice",
        "template <class T, class = void, class = void> struct PS3 { static constexpr int v = 0; };\n\
         template <class T> struct PS3<T, void_t<MX(typename T::X)>, void_t<MX(typename T::X)>> { static constexpr int v = 0; };\n\
         int u = PS3<NS::S>::v;\n",
        1,
        0,
    );
}

// ---- Design 231r's probes ----

/// A type written twice: Kiln records no keyed row and no miss (231r
/// KR-B), so only the root sees the binding. A unit made from rows would
/// verify the wrong image.
#[test]
fn probe_tw1_roots_not_rows() {
    case(
        "tw1",
        "template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        0,
    );
}

#[test]
fn probe_tw2() {
    case(
        "tw2",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X, typename T::X *, decltype(sizeof(typename T::X))>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
    );
}

#[test]
fn probe_tw3() {
    case(
        "tw3",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { typename T::X m; static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        0,
    );
}

#[test]
fn probe_pm1() {
    case(
        "pm1",
        "template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<MX(typename T::X)>, void_t<MX(typename T::X)>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        0,
    );
}

#[test]
fn probe_pm2() {
    case(
        "pm2",
        "template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<TX(T)>, void_t<TX(T) *>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        0,
    );
}

// ---- Variants of the implementer (WP-267 handback) ----

/// A partial at namespace scope, in a namespace of its own.
#[test]
fn variant_namespace_scope() {
    case(
        "namespace_scope",
        "namespace lib { template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; }; }\n\
         int u = lib::PS<NS::S>::v;\n",
        1,
        1,
    );
}

/// A partial of a member template of a plain class.
#[test]
fn variant_class_scope() {
    case(
        "class_scope",
        "struct Host { template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; }; };\n\
         int u = Host::PS<NS::S>::v;\n",
        1,
        1,
    );
}

/// A variable partial whose argument is a pointer to the bound type.
#[test]
fn variant_var_pointer() {
    case(
        "var_pointer",
        "template <class T, class = void> constexpr int pv = 0;\n\
         template <class T> constexpr int pv<T, void_t<typename T::X *>> = 1;\n\
         int u = pv<NS::S>;\n",
        1,
        1,
    );
}

/// A partial matched inside another partial's member: two matches.
#[test]
fn variant_nested() {
    case(
        "nested",
        "template <class T, class = void> struct In { static constexpr int v = 0; };\n\
         template <class T> struct In<T, void_t<typename T::X>> { static constexpr int v = 1; };\n\
         template <class T, class = void> struct Out { static constexpr int v = 0; };\n\
         template <class T> struct Out<T, void_t<typename T::X>> { static constexpr int v = In<T>::v; };\n\
         int u = Out<NS::S>::v;\n",
        2,
        2,
    );
}

/// The match reached only from a function template's instantiation,
/// deduced from a call.
#[test]
fn variant_from_deduced_fn_template() {
    case(
        "from_deduced_fn_template",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class U> int f(U) { return PS<U>::v; }\n\
         int u = f(NS::S{});\n",
        1,
        1,
    );
}

/// The bound type written by a macro that spells the whole name.
#[test]
fn variant_macro_whole_name() {
    case(
        "macro_whole_name",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<TX(T)>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
    );
}

/// The bound type written three times, in three arguments.
#[test]
fn variant_written_three_times() {
    case(
        "written_three_times",
        "template <class T, class = void, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>, void_t<typename T::X>, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        0,
    );
}

/// The bound type written twice in one argument.
#[test]
fn variant_written_twice_one_argument() {
    case(
        "written_twice_one_argument",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X, typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        0,
    );
}

/// Two uses of one specialisation: one key, one unit.
#[test]
fn variant_two_uses_one_key() {
    case(
        "two_uses_one_key",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n\
         int w = PS<NS::S>::v + 1;\n",
        1,
        1,
    );
}

/// A pack in the partial's arguments.
#[test]
fn variant_pack() {
    case(
        "pack",
        "template <class... T> struct L {};\n\
         template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class... T> struct PS<L<T...>, void_t<typename T::X...>> { static constexpr int v = 0; };\n\
         int u = PS<L<NS::S, NS::S>>::v;\n",
        1,
        1,
    );
}

/// A non-type argument: the slot holds the deduced value; the bound type
/// is under `sizeof`.
#[test]
fn variant_nttp_value() {
    case(
        "nttp_value",
        "template <class T, int = 0> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, sizeof(typename T::X) * 0> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n",
        1,
        1,
    );
}

/// No partial matches (`Nope`): no key, no unit; the image of a match
/// that never happens is not this test's.
#[test]
fn nope_no_unit() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::Nope>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n";
    let (pre, table) = digest_cpp(&source(body, "n", "X"), &RuleTable::empty(), &[]);
    assert_eq!(table.partial_keys, 0, "{table:?}");
    assert!(unit_names(&pre).is_empty(), "{:?}", unit_names(&pre));
}

/// The unit's own name and the counters of the keys.
#[test]
fn unit_name_and_counters() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = PS<NS::S>::v;\n";
    let (pre, _) = digest_cpp(&source(body, "n", "X"), &RuleTable::empty(), &[]);
    assert_eq!(
        unit_names(&pre),
        ["bindings in the match of PS<type-parameter-0-0, void> for <n::S, void>"]
    );
    assert_eq!(counter(&pre, "digest.substitution.keys.partial_match"), 1);
    assert_eq!(counter(&pre, "digest.substitution.units.partial_match"), 1);
    assert_eq!(counter(&pre, "digest.substitution.sentinels"), 0);
}

/// A match whose argument is a class local to a function: the partial
/// (`D`) is not local (no partial specialisation can be), so the key has
/// a unit, keyed under `D`; WP-153 §6.4's local `D` is not reachable for
/// `PartialMatch`.
#[test]
fn local_argument_has_unit() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int f() { struct L { using X = int; }; return PS<L>::v; }\n";
    let (pre, table) = digest_cpp(&source(body, "n", "X"), &RuleTable::empty(), &[]);
    assert_eq!(table.partial_keys, 1, "{table:?}");
    assert_eq!(counter(&pre, "digest.substitution.local"), 0, "the partial is not local");
    assert_eq!(unit_names(&pre).len(), 1, "{:?}", unit_names(&pre));
}

/// A substitution unit one image only has is no finding (WP-153 §3.9):
/// an ambiguous probe commits a key per matched partial on the side that
/// probes, and the pairs `differ/_/subst-failed-class-partial-ambiguity*`
/// (moved from `equal` by WP-267) still verify.
#[test]
fn one_sided_units_verify() {
    let head = "namespace a {\n\
        struct S {};\n\
        template <class T, class U> struct X {};\n\
        template <class T> struct X<T, S> { using t = int; };\n\
        template <class U> struct X<S, U> { using t = int; };\n\
        template <class T> auto probe(T) -> typename X<T, S>::t;\n\
        }\n\
        int probe(...);\n";
    for tail in [
        "",
        "template <> struct a::X<a::S, a::S> { using t = int; };\na::X<a::S, a::S>::t after = 0;\n",
    ] {
        let side = |call: &str| format!("{head}int u() {{ return {call}(a::S{{}}); }}\n{tail}");
        let empty = RuleTable::empty();
        let (pre, _) = digest_cpp(&side("probe"), &empty, &[]);
        let (post, _) = digest_cpp(&side("::probe"), &empty, &[]);
        assert_eq!(unit_names(&pre).len(), 2, "{:?}", unit_names(&pre));
        assert!(unit_names(&post).is_empty(), "{:?}", unit_names(&post));
        let pair = compare(&pre, &post);
        assert_eq!(pair.kind, VerdictKind::Verified, "{tail}: {:?}", pair.findings);
    }
}
