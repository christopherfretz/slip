//! WP-267 FR1 re-check probes (reviewer; not for landing as is).
//! Each case: pre (no `B`) and wrong image (`-DB`, renames under `n::S`
//! so `T::X`/`T::Z`/`T::K` bind `Base`'s), clang 19 proofs in
//! `.build/review-267/r1/cxx/`. The control relocates `n` to `m`.

#![allow(clippy::too_many_lines)]

use std::collections::BTreeMap;

use slip_digest::{Cause, Detail, Input, Options, Output, ReadOnly, digest};
use slip_kiln::kiln::ast::written_refs::SubstKind;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::digests::Group;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::verdict::{FindingKind, VerdictKind};
use slip_verify::compare::{Exemptions, compare_groups, verdict};

const HEAD: &str = "struct B0 { using type = void; static constexpr int value = 0; };\n\
template <class> struct F : B0 {};\n\
template <template <class> class> struct FT : B0 {};\n\
template <auto> struct W {};\n\
struct Base { struct X { template <class> struct Z : B0 {}; int m; }; enum K { k0 }; static constexpr int k = 0; };\n\
namespace n { struct S : Base {\n\
#ifndef B\n\
  struct X { template <class> struct Z : B0 {}; int m; };\n\
#else\n\
  struct h { template <class> struct Z : B0 {}; int m; };\n\
#endif\n\
#ifndef BV\n\
  static constexpr int k = 0;\n\
#else\n\
  static constexpr int h7 = 0;\n\
#endif\n\
#ifndef BK\n\
  enum K { k0 };\n\
#else\n\
  enum h6 { k0 };\n\
#endif\n\
}; }\n\
template <class...> using void_t = void;\n";

const UNIT_NAME: &str = "bindings in the match of";

fn ident(s: &str) -> Name {
    Name::Identifier(s.as_bytes().to_vec())
}

fn ns_key(ns: &str) -> Digest {
    Key { kind: KeyKind::Namespace, parent: Parent::Root, name: ident(ns), disc: None }.id()
}

fn rename_rule() -> RuleTable {
    let cls = Key {
        kind: KeyKind::Class,
        parent: Parent::Unit(ns_key("n")),
        name: ident("S"),
        disc: None,
    }
    .id();
    let r = |kind, from: &str, to: &str| Rule {
        parent: Parent::Unit(cls),
        kind,
        name: ident(from),
        disc: None,
        to_parent: Parent::Unit(cls),
        to_name: ident(to),
    };
    RuleTable::new(vec![
        r(KeyKind::Class, "h", "X"),
        r(KeyKind::Enumeration, "h6", "K"),
        r(KeyKind::Variable, "h7", "k"),
    ])
    .expect("valid rule table")
}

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

fn digest_cpp(src: &str, rules: &RuleTable, args: &[&str]) -> (Output, usize) {
    let files = [("main.cpp", src)];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = Extra { args, ..Extra::default() };
    let mut out = None;
    parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors: {}\n{src}", p.diagnostics);
        let keys = p
            .ast
            .written_refs
            .subst_keys()
            .filter(|(_, k)| k.kind == SubstKind::PartialMatch)
            .count();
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
        out = Some((digest(&input, &opts), keys));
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

fn compare(pre: &Output, post: &Output) -> (VerdictKind, Vec<(FindingKind, String)>) {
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
    (v.kind, findings)
}

/// `body` uses `n::S`. Asserts one unit, no fail-closed cause, the wrong
/// image rejected (any finding), the relocation control verified.
fn case(name: &str, body: &str) {
    case_with(name, body, "B");
}

fn case_with(name: &str, body: &str, flag: &str) {
    let pre_src = format!("{HEAD}{body}");
    let (pre, keys) = digest_cpp(&pre_src, &RuleTable::empty(), &[]);
    eprintln!("{name}: keys {keys} units {:?}", unit_names(&pre));
    let bad: Vec<_> = causes(&pre)
        .into_iter()
        .filter(|(n, _)| n.starts_with(UNIT_NAME) || n.starts_with("<substitution"))
        .collect();
    eprintln!("{name}: pre causes {bad:?}");
    let (post, _) = digest_cpp(&format!("#define {flag} 1\n{pre_src}"), &rename_rule(), &[]);
    let wrong = compare(&pre, &post);
    eprintln!("{name}: wrong {wrong:?}");
    let reloc = pre_src.replace("namespace n ", "namespace m ").replace("n::S", "m::S");
    let (ctl, _) = digest_cpp(&reloc, &relocate_rule(), &[]);
    let control = compare(&pre, &ctl);
    eprintln!("{name}: control {control:?}");
    assert_eq!(unit_names(&pre).len(), 1, "{name}: units");
    assert!(bad.is_empty(), "{name}: fail-closed {bad:?}");
    assert_eq!(control.0, VerdictKind::Verified, "{name}: control {control:?}");
    assert_ne!(wrong.0, VerdictKind::Verified, "{name}: WRONG IMAGE VERIFIED");
    assert!(
        wrong.1.iter().any(|(k, n)| *k == FindingKind::DerivedChanged && n.starts_with(UNIT_NAME)),
        "{name}: no substitution unit among {:?}",
        wrong.1
    );
}

fn partial(args: &str, prim: &str) -> String {
    format!(
        "template <class T, {prim}> struct PP {{ static constexpr int v = 0; }};\n\
         template <class T> struct PP<T, {args}> {{ static constexpr int v = 1; }};\n"
    )
}

const SZ: &str = "decltype(sizeof 0) = 0";

#[test]
fn zz_r2r1_template_template_in_qualifier() {
    case("ttq", &(partial("typename FT<T::X::template Z>::type", "class = void") + "int u = PP<n::S>::v;\n"));
}

#[test]
fn zz_r2r1_template_name_in_qualifier() {
    case("tnq", &(partial("typename T::X::template Z<int>::type", "class = void") + "int u = PP<n::S>::v;\n"));
}

#[test]
fn zz_r2r1_template_template_in_alias_arg_qualifier() {
    case(
        "ttaq",
        &(partial("void_t<typename FT<T::X::template Z>::type>", "class = void") + "int u = PP<n::S>::v;\n"),
    );
}

#[test]
fn zz_r2r1_expr_qualifier_base_member() {
    case(
        "eqb",
        &(partial("sizeof(char[1 + F<typename T::X>::value]) * 0", SZ) + "int u = PP<n::S>::v;\n"),
    );
}

#[test]
fn zz_r2r1_expr_qualifier_template_template() {
    case(
        "eqtt",
        &(partial("sizeof(char[1 + FT<T::X::template Z>::value]) * 0", SZ) + "int u = PP<n::S>::v;\n"),
    );
}

#[test]
fn zz_r2r1_decltype_in_alias_arg() {
    case(
        "dla",
        &(partial("void_t<decltype(typename F<typename T::X>::type())>", "class = void")
            + "int u = PP<n::S>::v;\n"),
    );
}

#[test]
fn zz_r2r1_enum_in_qualifier_arg() {
    case_with("enum", &(partial("typename F<typename T::K>::type", "class = void") + "int u = PP<n::S>::v;\n"), "BK");
}

#[test]
fn zz_r2r1_using_decl_dependent_base() {
    case(
        "udb",
        &("template <class U> struct G : U { using typename U::X; };\n".to_owned()
            + &partial("typename F<typename G<T>::X>::type", "class = void")
            + "int u = PP<n::S>::v;\n"),
    );
}

#[test]
fn zz_r2r1_alias_underlying_holds_binding() {
    case(
        "aub",
        &("template <class U> using A1 = typename F<typename U::X>::type;\n".to_owned()
            + &partial("A1<T>", "class = void")
            + "int u = PP<n::S>::v;\n"),
    );
}

#[test]
fn zz_r2r1_nested_alias_underlying() {
    case(
        "nau",
        &("template <class U> using A1 = typename F<typename U::X>::type;\n\
           template <class U> using A2 = A1<U>;\n"
            .to_owned()
            + &partial("void_t<A2<T>>", "class = void")
            + "int u = PP<n::S>::v;\n"),
    );
}

#[test]
fn zz_r2r1_member_typedef_underlying_holds_binding() {
    case(
        "mtu",
        &("template <class U> struct E3 { using type = typename F<typename U::X>::type; };\n".to_owned()
            + &partial("typename E3<T>::type", "class = void")
            + "int u = PP<n::S>::v;\n"),
    );
}

#[test]
fn zz_r2r1_var_template_auto_expr_root() {
    case(
        "vta",
        &("template <class U> constexpr auto vt = F<U>::value;\n".to_owned()
            + &partial("sizeof(char[1 + vt<typename T::X>]) * 0", SZ)
            + "int u = PP<n::S>::v;\n"),
    );
}

// ---- Q3: the causes with no test of their own (pack-root, local,
// sugar-depth) fired through Kiln's public hooks or a real image.

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::written_refs::{RootSlot, SubstOutcome};

fn fire(body: &str, edit: &dyn Fn(&mut Ast)) -> Vec<(String, Cause)> {
    let text = format!("{HEAD}{body}");
    let files = [("main.cpp", text.as_str())];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let rules = RuleTable::empty();
    let mut out = None;
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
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

/// A variadic primary: the key's canonical list is `[Pack(...)]`. A
/// committed key whose root slot is that list holds an `ArgView::Pack`.
#[test]
fn zz_r2r1_q3_pack_root_fires() {
    let body = "template <class> struct E { using type = void; };\n\
        template <class... T> struct PV { static constexpr int v = 0; };\n\
        template <class T> struct PV<T, typename E<typename T::X>::type> { static constexpr int v = 1; };\n\
        int u = PV<n::S, void>::v;\n";
    let c = fire(body, &|a| {
        let (_, k) = a.written_refs.subst_keys().next().map(|(i, k)| (i, *k)).expect("a key");
        let other = a
            .decls
            .ids()
            .find(|&d| {
                d != k.template
                    && a.decls.get(d).kind() == slip_kiln::kiln::ast::decl::DeclKind::ClassTemplate
            })
            .expect("another class template");
        a.written_refs
            .commit_subst(
                SubstKind::PartialMatch,
                SubstOutcome::Substituted,
                other,
                k.args,
                k.extra,
                &[],
                &[RootSlot::args(k.args)],
            )
            .expect("committed");
    });
    eprintln!("pack-root: {c:?}");
    assert!(has(&c, "substitution/pack-root"), "{c:?}");
}

/// A key under a local `D` (a local class).
#[test]
fn zz_r2r1_q3_local_fires() {
    let body = "template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
        template <class T> struct PS<T, void_t<typename T::X>> { static constexpr int v = 0; };\n\
        int u = PS<n::S>::v;\n\
        inline int g() { auto l = [] { return 1; }; return l(); }\n";
    let c = fire(body, &|a| {
        let k = a.written_refs.subst_keys().next().map(|(_, k)| *k).expect("a key");
        let loc = a
            .decls
            .ids()
            .find(|&d| a.decls.record(d).is_some_and(|r| r.lambda.is_some()))
            .expect("a closure type");
        a.written_refs
            .commit_subst(
                SubstKind::PartialMatch,
                SubstOutcome::Substituted,
                loc,
                k.args,
                k.extra,
                &[],
                &[],
            )
            .expect("committed");
    });
    eprintln!("local: {c:?}");
    assert!(has(&c, "substitution/local"), "{c:?}");
}

/// A root whose sugar nests deeper than the operand walk's bound (512).
#[test]
fn zz_r2r1_q3_sugar_depth_fires() {
    // Shallow canonical type (`void`), deep sugar: nested qualifiers.
    let mut ty = "typename T::X".to_owned();
    for _ in 0..200 {
        ty = format!("typename E<{ty}>::type");
    }
    let body = format!(
        "template <class> struct E {{ using type = void; }};\n\
         template <class T, class = void> struct PS {{ static constexpr int v = 0; }};\n\
         template <class T> struct PS<T, {ty}> {{ static constexpr int v = 1; }};\n\
         int u = PS<n::S>::v;\n"
    );
    let c = fire(&body, &|_| {});
    eprintln!("sugar-depth: {c:?}");
    assert!(has(&c, "substitution/sugar-depth"), "{c:?}");
}

/// The qualifier of a qualified template name: `E4<T::X>::template Z<int>`.
#[test]
fn zz_r2r1_qualified_template_name_qualifier_arg() {
    case(
        "qtn",
        &("template <class> struct E4 { template <class> struct Z : B0 {}; };\n".to_owned()
            + &partial("typename E4<typename T::X>::template Z<int>::type", "class = void")
            + "int u = PP<n::S>::v;\n"),
    );
}

/// Array-bound hole, simplest: `T::X` only in a `sizeof`'s array bound.
#[test]
fn zz_r2r1_array_bound_sizeof_member() {
    case("abs", &(partial("sizeof(char[sizeof(typename T::X)]) * 0", SZ) + "int u = PP<n::S>::v;\n"));
}

/// Control for `eqb`: the same qualifier in a template argument, no bound.
#[test]
fn zz_r2r1_expr_qualifier_in_targ_no_bound() {
    case("eqn", &(partial("sizeof(W<F<typename T::X>::value>) * 0", SZ) + "int u = PP<n::S>::v;\n"));
}

/// Template-template hole in an expression root, no array bound.
#[test]
fn zz_r2r1_template_template_expr_no_bound() {
    case(
        "ttx",
        &(partial("sizeof(typename FT<T::X::template Z>::type *) * 0", SZ) + "int u = PP<n::S>::v;\n"),
    );
}

/// Array bound in a type root: `void_t<char[sizeof(typename T::X)]>` is an
/// alias argument (site 8); `E<char[sizeof(T::X)]>::type` is not.
#[test]
fn zz_r2r1_array_bound_in_type_root() {
    case(
        "abt",
        &("template <class> struct E5 { using type = void; };\n".to_owned()
            + &partial("typename E5<char[sizeof(typename T::X)]>::type", "class = void")
            + "int u = PP<n::S>::v;\n"),
    );
}

/// Array-bound hole with a value binding: `T::k` finds `Base::k` (both 0).
#[test]
fn zz_r2r1_array_bound_value_binding() {
    case_with("abk", &(partial("sizeof(char[1 + T::k]) * 0", SZ) + "int u = PP<n::S>::v;\n"), "BV");
}

/// Control: the same value binding outside a bound is read.
#[test]
fn zz_r2r1_value_binding_no_bound() {
    case_with("vk", &(partial("sizeof(W<T::k>) * 0", SZ) + "int u = PP<n::S>::v;\n"), "BV");
}

/// Kills `names-first-only`: the root's first name (`B0`) is the same on
/// both sides; only a later one (`T::X`) differs.
#[test]
fn zz_r2r1_second_name_differs() {
    case(
        "snd",
        &("template <class, class> struct E2 { using type = void; };\n".to_owned()
            + &partial("typename E2<B0, typename T::X>::type", "class = void")
            + "int u = PP<n::S>::v;\n"),
    );
}
