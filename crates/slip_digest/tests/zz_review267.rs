//! Review probes for WP-267 (independent review, 2026-12-03). Each probe
//! is a pre/post pair whose meaning was checked with clang 19
//! (`.build/review-267/cxx/`). They print what the digest says; the ones
//! that assert are the reviewer's expectations.

#![allow(clippy::too_many_lines, reason = "review probes")]

use std::collections::BTreeMap;

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::kiln::ast::written_refs::SubstKind;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::Group;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_verify::compare::{Exemptions, compare_groups, verdict};

const UNIT_NAME: &str = "bindings in the match of";

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

fn ns_key(ns: &str) -> Digest {
    Key { kind: KeyKind::Namespace, parent: Parent::Root, name: ident(ns), disc: None }.id()
}

/// `n::S::<post>` (post) is `n::S::<pre>` (pre), for a member of kind `kind`.
fn rename_in_s(kind: KeyKind, post: &str, pre: &str) -> RuleTable {
    let cls = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns_key("n")),
        name: ident("S"),
        disc: None,
    }
    .id();
    RuleTable::new(vec![Rule {
        parent: Parent::Unit(cls),
        kind,
        name: ident(post),
        disc: None,
        to_parent: Parent::Unit(cls),
        to_name: ident(pre),
    }])
    .expect("valid rule table")
}

/// `n::<post>` (post) is `n::<pre>` (pre), for a member of kind `kind`.
fn rename_in_n(kind: KeyKind, post: &str, pre: &str) -> RuleTable {
    RuleTable::new(vec![Rule {
        parent: Parent::Unit(ns_key("n")),
        kind,
        name: ident(post),
        disc: None,
        to_parent: Parent::Unit(ns_key("n")),
        to_name: ident(pre),
    }])
    .expect("valid rule table")
}

#[derive(Debug, Default, Clone, Copy)]
struct Table {
    partial_keys: usize,
    keyed_rows: usize,
    other_keys: usize,
}

fn digest_cpp(src: &str, rules: &RuleTable) -> (Output, Table) {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = Extra::default();
    let mut out = None;
    parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors: {}\n{src}", p.diagnostics);
        let refs = &p.ast.written_refs;
        let mut t = Table::default();
        for (id, k) in refs.subst_keys() {
            if k.kind == SubstKind::PartialMatch {
                t.partial_keys += 1;
                t.keyed_rows += refs.subst_rows(id).len();
            } else {
                t.other_keys += 1;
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

/// Runs one pair and prints what each side has.
fn run(name: &str, pre_src: &str, post_src: &str, rules: &RuleTable) -> Pair {
    let (pre, tp) = digest_cpp(pre_src, &RuleTable::empty());
    let (post, tq) = digest_cpp(post_src, rules);
    let p = compare(&pre, &post);
    eprintln!(
        "PROBE {name}: verdict {:?}\n  pre  {tp:?} units {:?}\n  post {tq:?} units {:?}\n  findings {:?}\n  pre causes {:?}\n  post causes {:?}",
        p.kind,
        unit_names(&pre),
        unit_names(&post),
        p.findings,
        causes(&pre),
        causes(&post)
    );
    p
}

fn src(head: &str, body: &str, b: bool) -> String {
    let mut s = String::new();
    if b {
        s.push_str("#define B 1\n");
    }
    s.push_str(head);
    s.push_str(body);
    s
}

/// `n::S` derives from `Base`; `X` is `n::S`'s in the pre, `h` in the post
/// (so `T::X` binds `Base::X`).
const HEAD: &str = "struct Base { struct X { int m; }; static constexpr int k = 0; int pm; template <class> struct Z {}; };\n\
namespace n { struct S : Base {\n\
#ifndef B\n\
  struct X { int m; }; static constexpr int k = 0; int pm; template <class> struct Z {};\n\
#else\n\
  struct h { int m; }; static constexpr int h2 = 0; int h3; template <class> struct Z {};\n\
#endif\n\
}; }\n\
template <class...> using void_t = void;\n\
template <auto> struct W {};\n\
template <const int &> struct WR {};\n";

/// The wrong image renames `X` (a class), `k` (a variable) and `pm` (a
/// field) of `n::S`, so `T::X`, `T::k` and `T::pm` bind `Base`'s.
fn rename_all() -> RuleTable {
    let cls = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns_key("n")),
        name: ident("S"),
        disc: None,
    }
    .id();
    let r = |kind, post: &str, pre: &str| Rule {
        parent: Parent::Unit(cls),
        kind,
        name: ident(post),
        disc: None,
        to_parent: Parent::Unit(cls),
        to_name: ident(pre),
    };
    RuleTable::new(vec![
        r(KeyKind::Class, "h", "X"),
        r(KeyKind::Variable, "h2", "k"),
        r(KeyKind::Field, "h3", "pm"),
    ])
    .expect("valid rule table")
}

/// A binding change that keeps the same partial selected; must not verify.
fn must_reject(name: &str, body: &str) {
    must_reject_in(name, HEAD, body);
}

/// The wrong image must not verify, and the substitution unit itself must
/// be among the findings (the binding change is what verify sees).
fn must_reject_in(name: &str, head: &str, body: &str) {
    let p = run(name, &src(head, body, false), &src(head, body, true), &rename_all());
    assert_ne!(p.kind, VerdictKind::Verified, "{name}: WRONG IMAGE VERIFIED {:?}", p.findings);
    assert!(
        p.findings
            .iter()
            .any(|(k, n)| *k == FindingKind::DerivedChanged && n.starts_with("bindings in the match")),
        "{name}: the substitution unit is not a finding {:?}",
        p.findings
    );
}

/// Control: the rename alone (no use of the renamed members) verifies.
#[test]
fn zz_control_rename_only_verifies() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
        template <class T> struct PS<T, void_t<typename T::Q>> { static constexpr int v = 1; };\n\
        struct Q0 { struct Q {}; };\n\
        int u = PS<n::S>::v + PS<Q0>::v;\n";
    let p = run("control_rename_only", &src(HEAD, body, false), &src(HEAD, body, true), &rename_all());
    assert_eq!(p.kind, VerdictKind::Verified, "{:?}", p.findings);
}

// ---- Q1: partial selection flips ----

/// Partial matched before, the primary after (`v` differs).
#[test]
fn zz_flip_partial_to_primary() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
        template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 1; };\n\
        int u = PS<n::S>::v;\n";
    // Base has an X: make it not have one for this probe.
    let head = HEAD.replace("struct Base { struct X { int m; };", "struct Base {");
    let p = run("flip_partial_to_primary", &src(&head, body, false), &src(&head, body, true), &rename_all());
    assert_ne!(p.kind, VerdictKind::Verified, "{:?}", p.findings);
}

/// Partial matched before, the primary after, the two bodies the same.
#[test]
fn zz_flip_partial_to_primary_same_body() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
        template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
        int u = PS<n::S>::v;\n";
    let head = HEAD.replace("struct Base { struct X { int m; };", "struct Base {");
    let p = run(
        "flip_partial_to_primary_same_body",
        &src(&head, body, false),
        &src(&head, body, true),
        &rename_all(),
    );
    assert_ne!(p.kind, VerdictKind::Verified, "{:?}", p.findings);
}

/// Partial A before, partial B after: `n::S::X` renamed to `Y`.
#[test]
fn zz_flip_partial_a_to_b() {
    let head = "struct Base {};\n\
        namespace n { struct S : Base {\n#ifndef B\n struct X {};\n#else\n struct Y {};\n#endif\n}; }\n\
        template <class> struct E { using type = void; };\n";
    let body = "template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };\n\
        template <class T> struct PS<T, typename E<typename T::X>::type, void> { static constexpr int v = 1; };\n\
        template <class T> struct PS<T, void, typename E<typename T::Y>::type> { static constexpr int v = 1; };\n\
        int u = PS<n::S>::v;\n";
    let p = run(
        "flip_partial_a_to_b",
        &src(head, body, false),
        &src(head, body, true),
        &rename_in_s(KeyKind::Class, "Y", "X"),
    );
    assert_ne!(p.kind, VerdictKind::Verified, "{:?}", p.findings);
}

/// Partial chosen before; after, the more specialised partial written in
/// the same file wins (the pre has it too: only `S` changes).
#[test]
fn zz_flip_to_more_specialised() {
    let head = "struct Base {};\n\
        namespace n { struct S : Base {\n struct X {};\n#ifndef B\n struct W {};\n#else\n struct Z {};\n#endif\n}; }\n";
    let body = "template <class T> concept HX = requires { typename T::X; };\n\
        template <class T> concept HXZ = HX<T> && requires { typename T::Z; };\n\
        template <class T> struct PS { static constexpr int v = 0; };\n\
        template <HX T> struct PS<T> { static constexpr int v = 1; };\n\
        template <HXZ T> struct PS<T> { static constexpr int v = 1; };\n\
        int u = PS<n::S>::v;\n";
    let p = run(
        "flip_to_more_specialised",
        &src(head, body, false),
        &src(head, body, true),
        &rename_in_s(KeyKind::Class, "W", "Z"),
    );
    assert_ne!(p.kind, VerdictKind::Verified, "{:?}", p.findings);
}

/// The specialisation only in an array bound (Kiln keeps a constant
/// bound as a value): the partial flips to the primary, `v` equal.
#[test]
fn zz_flip_only_in_array_bound() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 1; };\n\
        template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 1; static constexpr int w = 5; };\n\
        int arr[PS<n::S>::v];\n";
    let head = HEAD.replace("struct Base { struct X { int m; };", "struct Base {");
    let p = run("flip_only_in_array_bound", &src(&head, body, false), &src(&head, body, true), &rename_all());
    assert_ne!(p.kind, VerdictKind::Verified, "{:?}", p.findings);
}

// ---- Q1: binding changes with the same partial selected ----

#[test]
fn zz_adl_in_partial_args() {
    let head = "namespace b { struct Base {}; int swp(Base &, Base &); }\n\
        namespace n { struct S : b::Base {}; \n#ifndef B\nint swp(S &, S &);\n#else\nint other(S &, S &);\n#endif\n}\n\
        template <class...> using void_t = void;\n\
        template <class T> T &dv();\n";
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
        template <class T> struct PS<T, void_t<decltype(swp(dv<T>(), dv<T>()))>> { static constexpr int v = 0; };\n\
        int u = PS<n::S>::v;\n";
    let p = run(
        "adl_in_partial_args",
        &src(head, body, false),
        &src(head, body, true),
        &rename_in_n(KeyKind::Function, "other", "swp"),
    );
    assert_ne!(p.kind, VerdictKind::Verified, "{:?}", p.findings);
}

#[test]
fn zz_nttp_value_variable() {
    must_reject(
        "nttp_value_variable",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<W<T::k>>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
    );
}

#[test]
fn zz_nttp_bare_expression_slot() {
    must_reject(
        "nttp_bare_expression_slot",
        "template <class T, int = 0> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, int(T::k)> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
    );
}

#[test]
fn zz_nttp_reference() {
    must_reject(
        "nttp_reference",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<WR<T::k>>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
    );
}

#[test]
fn zz_nttp_member_pointer() {
    must_reject(
        "nttp_member_pointer",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<W<&T::pm>>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
    );
}

#[test]
fn zz_member_partial_out_of_line() {
    must_reject(
        "member_partial_out_of_line",
        "template <class Q> struct Host { template <class T, class = void> struct PS { static constexpr int v = 0; }; };\n\
         template <class Q> template <class T> struct Host<Q>::PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = Host<int>::PS<n::S>::v;\n",
    );
}

#[test]
fn zz_static_member_var_partial() {
    must_reject(
        "static_member_var_partial",
        "struct Host { template <class T, class = void> static constexpr int pv = 0;\n\
         template <class T> static constexpr int pv<T, void_t<typename T::X>> = 0; };\n\
         int u = Host::pv<n::S>;\n",
    );
}

#[test]
fn zz_through_alias_template() {
    must_reject(
        "through_alias_template",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class T> using A = PS<T>;\n\
         int u = A<n::S>::v;\n",
    );
}

#[test]
fn zz_through_decltype() {
    must_reject(
        "through_decltype",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         decltype(PS<n::S>::v) u = 0;\n",
    );
}

#[test]
fn zz_only_in_requires_clause() {
    must_reject(
        "only_in_requires_clause",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class T> requires (PS<T>::v == 0) int g() { return 0; }\n\
         int u = g<n::S>();\n",
    );
}

#[test]
fn zz_only_in_noexcept() {
    must_reject(
        "only_in_noexcept",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class T> void g() noexcept(PS<T>::v == 0) {}\n\
         bool u = noexcept(g<n::S>());\n",
    );
}

#[test]
fn zz_only_in_default_argument() {
    must_reject(
        "only_in_default_argument",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class T> int g(int a = PS<T>::v) { return a; }\n\
         int u = g<n::S>();\n",
    );
}

#[test]
fn zz_only_in_default_template_argument() {
    must_reject(
        "only_in_default_template_argument",
        "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         template <class T, int N = PS<T>::v> int g() { return N; }\n\
         int u = g<n::S>();\n",
    );
}

#[test]
fn zz_macro_whole_argument_list() {
    must_reject(
        "macro_whole_argument_list",
        "#define PSARGS(T) T, void_t<typename T::X>\n\
         template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<PSARGS(T)> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
    );
}

#[test]
fn zz_macro_argument_at_use() {
    must_reject(
        "macro_argument_at_use",
        "#define USE(x) PS<x>::v\n\
         template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
         int u = USE(n::S);\n",
    );
}

#[test]
fn zz_template_template_root() {
    // `Z` is renamed only here: a class template's key carries its head
    // as disc, so the shared rule table does not cover it, and the
    // findings also hold `n::S::Z`/`h4`.
    let head = HEAD.replace(
        "int h3; template <class> struct Z {};",
        "int h3; template <class> struct h4 {};",
    );
    must_reject_in(
        "template_template_root",
        &head,
        "template <template <class> class> struct TT {};\n\
         template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<TT<T::template Z>>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
    );
}

#[test]
fn zz_pack_two_slots() {
    must_reject(
        "pack_two_slots",
        "template <class... T> struct L {};\n\
         template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class U, class... T> struct PS<L<U, T...>, void_t<U, typename T::X...>> { static constexpr int v = 0; };\n\
         int u = PS<L<int *, n::S>>::v;\n",
    );
}

#[test]
fn zz_constrained_partial_requires_clause() {
    // The binding is in the partial's requires-clause only: Kiln keys
    // it by `Satisfaction` (a later stage); this pins what happens.
    let body = "template <class T> struct PS { static constexpr int v = 0; };\n\
        template <class T> requires (sizeof(typename T::X) > 0) struct PS<T> { static constexpr int v = 0; };\n\
        int u = PS<n::S>::v;\n";
    let p = run("constrained_partial_requires_clause", &src(HEAD, body, false), &src(HEAD, body, true), &rename_all());
    eprintln!("constrained_partial_requires_clause verdict {:?}", p.kind);
}

/// The bound type only inside an alias's written argument that the alias
/// throws away, nested inside `void_t`'s written arguments.
#[test]
fn zz_nested_alias_sugar() {
    must_reject(
        "nested_alias_sugar",
        "template <class U> using Drop = int;\n\
         template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<Drop<typename T::X>>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
    );
}

/// The bound type only in a `noexcept` operand inside a written alias
/// argument.
#[test]
fn zz_noexcept_operand_in_alias_arg() {
    must_reject(
        "noexcept_operand_in_alias_arg",
        "template <bool> struct B2 {};\n\
         template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
         template <class T> struct PS<T, void_t<B2<noexcept(typename T::X{})>>> { static constexpr int v = 0; };\n\
         int u = PS<n::S>::v;\n",
    );
}

// ---- Q2: every fail-closed path fires ----

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::written_refs::{RootSlot, SubstOutcome, Unrecorded};

/// Digests the V3 case after `edit` changes its written-reference table;
/// the causes of the substitution units and sentinels.
fn fail_closed(edit: &dyn Fn(&mut Ast)) -> Vec<(String, Cause)> {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
        template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
        int u = PS<n::S>::v;\n";
    let text = src(HEAD, body, false);
    let files = [("main.cpp", text.as_str())];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let rules = RuleTable::empty();
    let mut out = None;
    parse_with_tables(&snippet, &Extra::default(), |p| {
        let bytes = slip_kiln::kiln::snap::to_bytes(p.ast);
        let mut ast: Ast = slip_kiln::kiln::snap::from_bytes(&bytes).expect("decode ast");
        ast.written_refs = p.ast.written_refs.clone();
        edit(&mut ast);
        let ro_fn = |_f: slip_kiln::kiln::source::FileId| false;
        let path = |f: slip_kiln::kiln::source::FileId| p.sm.file_name(f).as_bytes().to_vec();
        let input =
            Input { ast: &ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let opts = Options {
            rules: &rules,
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
        out = Some(digest(&input, &opts));
    })
    .expect("snippet parses");
    let o = out.expect("digested");
    causes(&o)
        .into_iter()
        .filter(|(n, _)| n.starts_with(UNIT_NAME) || n.starts_with("<substitution"))
        .collect()
}

fn has(c: &[(String, Cause)], word: &'static str) -> bool {
    c.iter().any(|(_, k)| *k == Cause::Unaccounted(word))
}

#[test]
fn zz_q2_sentinels_fire() {
    let none = fail_closed(&|_| {});
    eprintln!("baseline {none:?}");
    assert!(none.is_empty());

    let c = fail_closed(&|a| a.written_refs.note_unrecorded_keys(Unrecorded::PrefixKeys { files: 1 }));
    eprintln!("prefix-keys {c:?}");
    assert!(has(&c, "substitution/prefix-keys"), "{c:?}");

    let c = fail_closed(&|a| {
        a.written_refs.note_unrecorded_keys(Unrecorded::ModuleKeysLeftOut {
            module: "M".to_owned(),
            keys: 1,
            rows: 0,
        });
    });
    eprintln!("module-keys-left-out {c:?}");
    assert!(has(&c, "substitution/module-keys-left-out"), "{c:?}");

    let c = fail_closed(&|a| a.written_refs.note_unrecorded(Unrecorded::Prefix { files: 1 }));
    eprintln!("prefix (incomplete) {c:?}");
    assert!(has(&c, "substitution/incomplete"), "{c:?}");

    // A key of a kind this stage does not read.
    let c = fail_closed(&|a| {
        let (_, k) = a.written_refs.subst_keys().next().map(|(i, k)| (i, *k)).expect("a key");
        a.written_refs
            .commit_subst(SubstKind::Satisfaction, SubstOutcome::Substituted, k.template, k.args, 0, &[], &[])
            .expect("committed");
    });
    eprintln!("kind {c:?}");
    assert!(has(&c, "substitution/kind"), "{c:?}");

    // A `PartialMatch` key without its deduced list and with slots of
    // other tags, under another `D` (another identity): the primary.
    let c = fail_closed(&|a| {
        let (_, k) = a.written_refs.subst_keys().next().map(|(i, k)| (i, *k)).expect("a key");
        let other = a
            .decls
            .ids()
            .find(|&d| d != k.template && a.decls.get(d).kind() == slip_kiln::kiln::ast::decl::DeclKind::ClassTemplate)
            .expect("the primary");
        a.written_refs
            .commit_subst(
                SubstKind::PartialMatch,
                SubstOutcome::Substituted,
                other,
                k.args,
                0,
                &[],
                &[RootSlot::NOT_REACHED, RootSlot::FAILED],
            )
            .expect("committed");
    });
    eprintln!("root-argument {c:?}");
    assert!(has(&c, "substitution/root-argument"), "{c:?}");
}

// ---- WA: a name in non-alias type sugar (a member typedef of a class
// template specialisation) with the canonical type unchanged ----
// (Kiln writes one `Args` slot per written argument of the partial, a
// pack expansion as its elements: no root at the pin holds
// `ArgView::Pack`, so the mutant `pack-skipped` is equivalent there.)

/// A variadic primary; the binding `T::X` is under `E<...>::type`.
#[test]
fn zz_variadic_primary_member_typedef() {
    must_reject(
        "variadic_primary_member_typedef",
        "template <class> struct E { using type = void; };\n\
         template <class... T> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, typename E<typename T::X>::type> { static constexpr int v = 1; };\n\
         int u = PP<n::S, void>::v;\n",
    );
}

/// Control for the class above: a non-type pack primary whose slot is the
/// expression `int(T::k)` (caught).
#[test]
fn zz_variadic_primary_value() {
    must_reject(
        "variadic_primary_value",
        "template <class T, int... V> struct PQ { static constexpr int v = 0; };\n\
         template <class T> struct PQ<T, int(T::k)> { static constexpr int v = 1; };\n\
         int u = PQ<n::S, 0>::v;\n",
    );
}


/// The same binding through a class template's member typedef, with a
/// primary of two parameters (no pack anywhere).
#[test]
fn zz_member_typedef_of_specialisation() {
    must_reject(
        "member_typedef_of_specialisation",
        "template <class> struct E { using type = void; };\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, typename E<typename T::X>::type> { static constexpr int v = 1; };\n\
         int u = PP<n::S>::v;\n",
    );
}

/// As above through an alias template whose target is a member typedef.
#[test]
fn zz_alias_to_member_typedef() {
    must_reject(
        "alias_to_member_typedef",
        "template <class> struct E { using type = void; };\n\
         template <class U> using E_t = typename E<U>::type;\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, E_t<typename T::X>> { static constexpr int v = 1; };\n\
         int u = PP<n::S>::v;\n",
    );
}

/// `std::enable_if_t`-like: a member typedef of a specialisation whose
/// argument is a value naming `T::k`.
#[test]
fn zz_enable_if_on_member_value() {
    must_reject(
        "enable_if_on_member_value",
        "template <bool, class R = void> struct EI {};\n\
         template <class R> struct EI<true, R> { using type = R; };\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, typename EI<T::k == 0>::type> { static constexpr int v = 1; };\n\
         int u = PP<n::S>::v;\n",
    );
}

/// libc++'s `__common_type_impl` shape: a member typedef of a class
/// template specialisation inside an alias's written arguments.
#[test]
fn zz_alias_arg_member_typedef() {
    must_reject(
        "alias_arg_member_typedef",
        "template <class> struct E { using type = int; };\n\
         template <class T, class = void> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, void_t<typename E<typename T::X>::type>> { static constexpr int v = 1; };\n\
         int u = PP<n::S>::v;\n",
    );
}

/// The member typedef inside an expression root (`sizeof`).
#[test]
fn zz_expr_root_member_typedef() {
    must_reject(
        "expr_root_member_typedef",
        "template <class> struct E { using type = int; };\n\
         template <class T, int = 0> struct PP { static constexpr int v = 0; };\n\
         template <class T> struct PP<T, sizeof(typename E<typename T::X>::type) * 0> { static constexpr int v = 1; };\n\
         int u = PP<n::S>::v;\n",
    );
}

