//! Review probes for WP-473: Rule S's decision on a specialisation whose
//! body holds a `sizeof...` or a pack index, with an undeclared edit of the
//! same length beside the declared swap. Each shape has a control (the
//! declared swap alone, accepted) and a wrong twin (swap plus an undeclared
//! edit, which must not be accepted).

use std::collections::BTreeMap;

use slip_cli::verify_sites::{Decided, PostSites, PreSites, Sites, decide, pre_sites};
use slip_digest::Input;
use slip_digest::tree::{DeclaredSite, site_place, site_sides};
use slip_kiln::Tokens;
use slip_model::Digest;

fn parsed<R: Send>(
    source: &str,
    std: &str,
    f: impl FnOnce(&Input<'_>, Tokens<'_>) -> R + Send,
) -> R {
    let files = [("main.cpp", source)];
    let snippet =
        slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std };
    let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
    let (r, errors) = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        let paths: Vec<Vec<u8>> =
            p.sm.file_ids()
                .map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default())
                .collect();
        let (ast, sm, inclusions, tokens) = (p.ast, p.sm, p.inclusions(), p.unit().tokens());
        let r = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn_scoped(scope, || {
                    let input = Input {
                        ast,
                        sm,
                        subject_path: &|file| paths.get(file.index()).cloned().unwrap_or_default(),
                        inclusions: Some(inclusions),
                    };
                    f(&input, tokens)
                })
                .expect("a thread for the walk")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        });
        (r, p.errors)
    })
    .expect("the snippet parses");
    assert_eq!(errors, 0, "{source}");
    r
}

fn site(source: &str, needle: &str) -> DeclaredSite {
    let lo = u32::try_from(source.find(needle).expect("the needle")).unwrap();
    let hi = lo + u32::try_from(needle.len()).unwrap();
    DeclaredSite { file: b"main.cpp".to_vec(), lo, hi, write: (lo, hi) }
}

fn derived_parts(input: &Input<'_>) -> Vec<Digest> {
    let rules = slip_model::keys::RuleTable::empty();
    let units = slip_digest::query::walk_units(
        input,
        &rules,
        slip_digest::ReadOnly::EVERY_FILE,
        &[],
        &[],
        &[],
    );
    let mut keys: Vec<Digest> =
        units.iter().filter(|u| u.derived && u.part).map(|u| u.key).collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

fn post_sides(input: &Input<'_>, tokens: Tokens<'_>, pre: &PreSites, sites: &Sites) -> PostSites {
    let keys: Vec<Digest> = pre.sides.iter().filter(|(_, s)| s.is_ok()).map(|(k, _)| *k).collect();
    let bases: BTreeMap<Digest, (u32, u32)> = pre
        .sides
        .iter()
        .filter_map(|(k, s)| {
            s.as_ref().ok().map(|s| {
                (
                    *k,
                    (
                        s.entity.base_offset,
                        s.definition.as_ref().map_or(0, |tree| tree.base_offset),
                    ),
                )
            })
        })
        .collect();
    let back = |_: &[u8], p: u32| p;
    let found = site_sides(input, tokens, &keys, &sites.post, Some((&back, &bases)));
    let places = sites.post.iter().map(|s| site_place(input, tokens, s)).collect();
    (found, places)
}

fn decided(std: &str, pre: &str, post: &str) -> Decided {
    let (pre_site, post_site) = (site(pre, "foo(a, b)"), site(post, "bar(b, a)"));
    assert_eq!((pre_site.lo, pre_site.hi), (post_site.lo, post_site.hi), "an identity map");
    let sites = Sites { pre: vec![pre_site], post: vec![post_site], ..Sites::default() };
    let p = parsed(pre, std, |input, tokens| {
        pre_sites(input, tokens, &derived_parts(input), &sites.pre)
    });
    let q = parsed(post, std, |input, tokens| post_sides(input, tokens, &p, &sites));
    decide(&p, Some(&q), 0)
}

/// `pre` with the swap only (control: accepted), and with the swap plus
/// `from` -> `to` (same length; must not be accepted).
fn control_and_twin(name: &str, std: &str, pre: &str, from: &str, to: &str) {
    assert_eq!(from.len(), to.len(), "{name}: same length");
    assert!(pre.contains(from), "{name}");
    let swap = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let control = decided(std, pre, &swap);
    eprintln!("{name} control: {control:?}");
    assert_eq!(control.accepted.len(), 1, "{name} control: {control:?}");
    let twin = swap.replacen(from, to, 1);
    assert_ne!(twin, swap);
    let d = decided(std, pre, &twin);
    eprintln!("{name} twin: {d:?}");
    assert!(d.accepted.is_empty(), "{name} twin accepted: {d:?}");
    assert!(d.consequences.is_empty(), "{name} twin labelled: {d:?}");
}

const DECLS: &str = "int foo(int a, int b);\nint bar(int a, int b);\n";

/// A parameter pack index changed in the same statement as the swap:
/// `ts...[0]` -> `ts...[1]` (a different element of the instance).
#[test]
fn zz_review_473_param_index_same_statement() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + ts...[0];\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    control_and_twin("param-same", "c++26", &pre, "ts...[0]", "ts...[1]");
}

/// The same in another statement of the body.
#[test]
fn zz_review_473_param_index_other_statement() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         int r = ts...[0];\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + r;\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    control_and_twin("param-other", "c++26", &pre, "ts...[0]", "ts...[1]");
}

/// An NTTP pack index: `xs...[0]` -> `xs...[1]`.
#[test]
fn zz_review_473_nttp_index() {
    let pre = format!(
        "{DECLS}template <int... xs> int each(int a) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + (a + xs...[0]);\n}}\n\
         int ua() {{ return each<1, 2>(3); }}\n"
    );
    control_and_twin("nttp", "c++26", &pre, "xs...[0]", "xs...[1]");
}

/// A type pack index: `T...[0]` -> `T...[1]` (int vs long).
#[test]
fn zz_review_473_type_index() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + int(sizeof(T...[0]));\n}}\n\
         int ua() {{ return each(1, 2LL); }}\n"
    );
    control_and_twin("type", "c++26", &pre, "T...[0]", "T...[1]");
}

/// `sizeof...` of another pack of the same length: `sizeof...(T)` ->
/// `sizeof...(U)`.
#[test]
fn zz_review_473_sizeof_other_pack() {
    let pre = format!(
        "{DECLS}template <class... T> struct P {{}};\n\
         template <class... T, class... U> int each(P<T...>, P<U...>) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + int(sizeof...(T));\n}}\n\
         int ua() {{ return each(P<int, int>{{}}, P<long, long>{{}}); }}\n"
    );
    control_and_twin("sizeof-other", "c++17", &pre, "sizeof...(T)", "sizeof...(U)");
}

/// A structured-binding pack: `xs...[0]` -> `xs...[1]`.
#[test]
fn zz_review_473_structured_binding_index() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         auto [...xs] = q;\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + xs...[0];\n}}\n\
         int ua() {{ return each(S{{1, 2}}); }}\n"
    );
    control_and_twin("binding", "c++26", &pre, "xs...[0]", "xs...[1]");
}

/// A sibling fold outside the lambda: left fold -> right fold of `-`
/// (different values).
#[test]
fn zz_review_473_sibling_fold() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + int(sizeof...(ts)) + (0 - ... - ts);\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    control_and_twin("fold", "c++17", &pre, "(0 - ... - ts)", "(ts - ... - 0)");
}

/// A nested generic lambda whose index depends on its own parameter: the
/// member named in the index changes (`value` 0 -> `other` 1).
#[test]
fn zz_review_473_generic_lambda_own_index() {
    let pre = format!(
        "{DECLS}struct Index {{ static constexpr int value = 0; static constexpr int other = 1; }};\n\
         template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + \
         [&](auto i) {{ return ts...[decltype(i)::value]; }}(Index{{}});\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    control_and_twin("generic", "c++26", &pre, "::value]", "::other]");
}

/// The same lambda holds the swap and an index that changes.
#[test]
fn zz_review_473_index_in_the_same_lambda() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [&](int a, int b) {{ int r = foo(a, b); return r + ts...[0]; }}(1, 2);\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    control_and_twin("same-lambda", "c++26", &pre, "ts...[0]", "ts...[1]");
}

/// The site in a lambda inside a pack index's index expression: the
/// instance keeps no node at the site, so it is refused (`unaligned`)
/// whether or not `packish` lists the pack index.
#[test]
fn zz_review_473_site_inside_a_pack_index() {
    let pre = "constexpr int foo(int a, int b) { return a - b + 1; }\n\
               constexpr int bar(int a, int b) { return b - a + 1; }\n\
               template <class... T> int each(T... ts) {\n  \
               return ts...[[](int a, int b) { return foo(a, b); }(0, 0)];\n}\n\
               int ua() { return each(1, 2); }\n";
    let post = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let d = decided("c++26", pre, &post);
    eprintln!("inside-index: {d:?}");
    assert!(d.accepted.is_empty(), "{d:?}");
    assert!(d.consequences.is_empty(), "{d:?}");
}

// ---- Round 2 probes -------------------------------------------------------

/// A structured-binding pack read through a default capture `[&]` in a
/// sibling lambda.
#[test]
fn zz_review_473_r2_binding_captured_by_ref() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         auto [...xs] = q;\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + [&] {{ return xs...[0]; }}();\n}}\n\
         int ua() {{ return each(S{{1, 2}}); }}\n"
    );
    control_and_twin("bind-cap-ref", "c++26", &pre, "xs...[0]", "xs...[1]");
}

/// The same through `[=]`.
#[test]
fn zz_review_473_r2_binding_captured_by_copy() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         auto [...xs] = q;\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + [=] {{ return xs...[0]; }}();\n}}\n\
         int ua() {{ return each(S{{1, 2}}); }}\n"
    );
    control_and_twin("bind-cap-copy", "c++26", &pre, "xs...[0]", "xs...[1]");
}

/// A binding pack index in the very lambda that holds the swap.
#[test]
fn zz_review_473_r2_binding_index_in_the_same_lambda() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         auto [...xs] = q;\n  \
         return [&](int a, int b) {{ int r = foo(a, b); return r + xs...[0]; }}(1, 2);\n}}\n\
         int ua() {{ return each(S{{1, 2}}); }}\n"
    );
    control_and_twin("bind-same-lambda", "c++26", &pre, "xs...[0]", "xs...[1]");
}

/// A parameter pack index two default-capture lambdas deep.
#[test]
fn zz_review_473_r2_param_index_nested_captures() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + \
         [&] {{ return [&] {{ return ts...[0]; }}(); }}();\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    control_and_twin("param-nested", "c++26", &pre, "ts...[0]", "ts...[1]");
}

/// An abbreviated function template's pack (`auto... ts`).
#[test]
fn zz_review_473_r2_abbreviated_pack() {
    let pre = format!(
        "{DECLS}int each(auto... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + ts...[0];\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    control_and_twin("abbrev", "c++26", &pre, "ts...[0]", "ts...[1]");
}

/// A member function template of a class template.
#[test]
fn zz_review_473_r2_member_template_param_index() {
    let pre = format!(
        "{DECLS}template <class U> struct C {{\n  \
         template <class... T> int each(T... ts) {{\n    \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + ts...[0];\n  }}\n}};\n\
         int ua() {{ return C<int>{{}}.each(1, 2); }}\n"
    );
    control_and_twin("member", "c++26", &pre, "ts...[0]", "ts...[1]");
}

/// A constructor's mem-initializer reads the selected element.
#[test]
fn zz_review_473_r2_ctor_init_param_index() {
    let pre = format!(
        "{DECLS}struct C {{\n  int m;\n  \
         template <class... T> C(T... ts) : m(ts...[0]) {{\n    \
         m += [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  }}\n}};\n\
         int ua() {{ return C(1, 2).m; }}\n"
    );
    control_and_twin("ctor-init", "c++26", &pre, "ts...[0]", "ts...[1]");
}

/// A binding pack declared by a range-for loop variable.
#[test]
fn zz_review_473_r2_range_for_binding_pack() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q (&qs)[2]) {{\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  \
         for (auto [...xs] : qs) r += xs...[0];\n  return r;\n}}\n\
         int ua() {{ S qs[2] = {{{{1, 2}}, {{3, 4}}}}; return each(qs); }}\n"
    );
    control_and_twin("range-for-bind", "c++26", &pre, "xs...[0]", "xs...[1]");
}

/// Control for the binding identity on ORDINARY bindings: a plain
/// decomposition beside the swap still certifies, and changing which
/// binding is read is refused.
#[test]
fn zz_review_473_r2_ordinary_binding() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         auto [p, w] = q;\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + p;\n}}\n\
         int ua() {{ return each(S{{1, 2}}); }}\n"
    );
    control_and_twin("ordinary-bind", "c++17", &pre, "+ p;", "+ w;");
}

/// An ordinary binding inside a `template for` body beside the swap: the
/// expansion statement's copies of one decomposition share Kiln's local
/// index (control only: the swap alone).
#[test]
fn zz_review_473_r2_template_for_binding_control() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  \
         template for (auto e : {{1, 2}}) {{ auto [p, w] = S{{e, int(q)}}; r += p; }}\n  return r;\n}}\n\
         int ua() {{ return each(3); }}\n"
    );
    let swap = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let d = decided("c++26", &pre, &swap);
    eprintln!("template-for control: {d:?}");
    assert_eq!(d.accepted.len(), 1, "template-for control: {d:?}");
}

/// The same with no binding in the expansion statement (a plain local).
#[test]
fn zz_review_473_r2_template_for_plain_local_control() {
    let pre = format!(
        "{DECLS}template <class Q> int each(Q q) {{\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  \
         template for (auto e : {{1, 2}}) {{ int p = e + int(q); r += p; }}\n  return r;\n}}\n\
         int ua() {{ return each(3); }}\n"
    );
    let swap = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let d = decided("c++26", &pre, &swap);
    eprintln!("template-for plain control: {d:?}");
    assert_eq!(d.accepted.len(), 1, "template-for plain control: {d:?}");
}

/// A `sizeof...(T)` query, then a type-only expansion of the same pack
/// (`P<T...>`, no expression node) inside the site's lambda. The
/// WP-291 written-reference hazard must still see the later reference:
/// the operand skip covers the query's own extent only.
#[test]
fn zz_review_473_r2_query_then_type_only_pack_in_the_site_lambda() {
    let pre = format!(
        "{DECLS}template <class... T> struct P {{}};\n\
         template <class... T> int each(T... ts) {{\n  \
         return int(sizeof...(T)) + [](int a, int b) {{ P<T...> p; (void)p; return foo(a, b); }}(1, 2);\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    let swap = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let d = decided("c++17", &pre, &swap);
    eprintln!("query-then-type-only: {d:?}");
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("pack"), Some(&1), "{d:?}");
}

/// Control: the type-only expansion alone, no query before it (WP-291).
#[test]
fn zz_review_473_r2_type_only_pack_in_the_site_lambda_control() {
    let pre = format!(
        "{DECLS}template <class... T> struct P {{}};\n\
         template <class... T> int each(T... ts) {{\n  \
         return int(sizeof(ts...[0])) + [](int a, int b) {{ P<T...> p; (void)p; return foo(a, b); }}(1, 2);\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    let swap = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let d = decided("c++26", &pre, &swap);
    eprintln!("type-only control: {d:?}");
    assert!(d.accepted.is_empty(), "{d:?}");
}
