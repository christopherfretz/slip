//! Rule S's decision at the call site in verify
//! (`slip_cli::verify_sites::decide`, `spec/verify.md` §4.5, WP-291), on
//! parsed snippets: the pre-image and the post-image of one edit. One test
//! per mutant of the call site that a snippet can show.

use std::collections::BTreeMap;

use slip_cli::verify_sites::{Decided, ONE_SIDED, PostSites, PreSites, Sites, decide, pre_sites};
use slip_digest::Input;
use slip_digest::tree::{DeclaredSite, site_place, site_sides};
use slip_kiln::Tokens;
use slip_model::Digest;

/// Parses `source` as `main.cpp` and gives `f` the input and its
/// tokens on a stack the walk can use.
fn parsed<R: Send>(source: &str, f: impl FnOnce(&Input<'_>, Tokens<'_>) -> R + Send) -> R {
    parsed_as(source, "c++20", f)
}

fn parsed_as<R: Send>(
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

/// The site of `needle` (its first occurrence) in `source`.
fn site(source: &str, needle: &str) -> DeclaredSite {
    let lo = u32::try_from(source.find(needle).expect("the needle")).unwrap();
    let hi = lo + u32::try_from(needle.len()).unwrap();
    DeclaredSite { file: b"main.cpp".to_vec(), lo, hi, write: (lo, hi) }
}

/// Every derived part key of `input`'s walk, ascending.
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

/// Rule S's decision for the edit `pre` -> `post`, the declared site
/// being `from` in `pre` and `to` in `post` (each of the same length
/// and at the same offset, so the offset map is the identity).
fn decided(pre: &str, from: &str, post: &str, to: &str) -> Decided {
    decided_as("c++20", pre, from, post, to)
}

fn decided_as(std: &str, pre: &str, from: &str, post: &str, to: &str) -> Decided {
    let (pre_site, post_site) = (site(pre, from), site(post, to));
    assert_eq!((pre_site.lo, pre_site.hi), (post_site.lo, post_site.hi), "an identity map");
    let sites = Sites { pre: vec![pre_site], post: vec![post_site], ..Sites::default() };
    let p = parsed_as(pre, std, |input, tokens| {
        pre_sites(input, tokens, &derived_parts(input), &sites.pre)
    });
    let q = parsed_as(post, std, |input, tokens| post_sides(input, tokens, &p, &sites));
    decide(&p, Some(&q), 0)
}

/// `post_sites` with the identity offset map.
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

const LAMBDA: &str = "int foo(int a, int b);\nint bar(int a, int b);\n\
                      template <class T> int each(T x) {\n  \
                      return [](int a, int b) { return foo(a, b); }(1, 2) + int(x);\n}\n\
                      int ua() { return each(2); }\n";

/// The control: the swap in a lambda of a function template is
/// accepted for the one specialisation.
#[test]
fn rule_s_accepts_a_specialisation_that_differs_only_at_the_site() {
    let post = LAMBDA.replace("foo(a, b)", "bar(b, a)");
    let d = decided(LAMBDA, "foo(a, b)", &post, "bar(b, a)");
    assert_eq!(d.accepted.len(), 1, "{d:?}");
    assert_eq!(d.consequences, Vec::<Digest>::new());
}

/// Exact alignment on both images still permits a larger expression.
/// An atomic swap spans the arguments and needs the call, but never
/// the addition to either side of it.
#[test]
fn rule_s_requires_a_smallest_node_for_the_atomic_write() {
    for expr in ["1 + foo(a, b)", "foo(a, b) + 1"] {
        let pre = LAMBDA.replace("foo(a, b)", expr);
        let post = pre.replace("foo(a, b)", "foo(b, a)");
        for part in ["foo(a, b)", expr] {
            let mut before = site(&pre, part);
            before.write = site(&pre, "a, b").write;
            let after = site(&post, &part.replace("a, b", "b, a"));
            let sites = Sites { pre: vec![before], post: vec![after], ..Sites::default() };
            let p = parsed(&pre, |input, tokens| {
                pre_sites(input, tokens, &derived_parts(input), &sites.pre)
            });
            let q = parsed(&post, |input, tokens| post_sides(input, tokens, &p, &sites));
            let d = decide(&p, Some(&q), 0);
            if part == expr {
                assert!(d.accepted.is_empty(), "{d:?}");
                assert_eq!(d.refused.get("unaligned"), Some(&1), "{d:?}");
                assert!(d.consequences.is_empty(), "{d:?}");
            } else {
                assert_eq!(d.accepted.len(), 1, "{d:?}");
            }
        }
    }
}

/// Condition 5: the same pair, in an observer whose derived keys
/// differ in their set (a specialisation on one side only), is not
/// accepted, and not labelled.
#[test]
fn rule_s_refuses_while_a_specialisation_is_on_one_side_only() {
    let post = LAMBDA.replace("foo(a, b)", "bar(b, a)");
    let (pre_site, post_site) = (site(LAMBDA, "foo(a, b)"), site(&post, "bar(b, a)"));
    let sites = Sites { pre: vec![pre_site], post: vec![post_site], ..Sites::default() };
    let p =
        parsed(LAMBDA, |input, tokens| pre_sites(input, tokens, &derived_parts(input), &sites.pre));
    let q = parsed(&post, |input, tokens| post_sides(input, tokens, &p, &sites));
    let d = decide(&p, Some(&q), 1);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get(ONE_SIDED), Some(&1), "{d:?}");
    assert_eq!(d.consequences, Vec::<Digest>::new());
}

/// Mutant "accept Mispaired": the post side is the pre-image's own
/// side (one image on both sides). Refused, `mispaired`.
#[test]
fn rule_s_refuses_a_side_paired_with_itself() {
    let sites = Sites {
        pre: vec![site(LAMBDA, "foo(a, b)")],
        post: vec![site(LAMBDA, "foo(a, b)")],
        ..Sites::default()
    };
    let p =
        parsed(LAMBDA, |input, tokens| pre_sites(input, tokens, &derived_parts(input), &sites.pre));
    let q = parsed(LAMBDA, |input, tokens| post_sides(input, tokens, &p, &sites));
    let d = decide(&p, Some(&q), 0);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("mispaired"), Some(&1), "{d:?}");
}

/// A difference outside the hole: refused, `holed_differs`, no label.
#[test]
fn rule_s_refuses_a_difference_outside_the_hole() {
    let post = LAMBDA.replace("foo(a, b)", "bar(b, a)").replace("(1, 2)", "(1, 3)");
    let d = decided(LAMBDA, "foo(a, b)", &post, "bar(b, a)");
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("holed_differs"), Some(&1), "{d:?}");
    assert!(d.consequences.is_empty(), "{d:?}");
}

/// Mutant "drop condition 4": a site under a dependent expression is
/// aligned, but its place refuses; labelled, never accepted.
#[test]
fn rule_s_refuses_a_site_under_a_dependent_expression() {
    let pre = "int foo(int a, int b);\nint bar(int a, int b);\n\
               template <class T> int g(T, int) { return 0; }\n\
               template <class T> int each(T t) { return g(t, foo(1, 2)); }\n\
               int ua() { return each(2); }\n";
    let post = pre.replace("foo(1, 2)", "bar(2, 1)");
    let d = decided(pre, "foo(1, 2)", &post, "bar(2, 1)");
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("under_dependent"), Some(&1), "{d:?}");
    assert_eq!(d.consequences.len(), 1, "{d:?}");
}

/// Mutant "drop condition 3", its indeterminate half: a lambda in a
/// generic lambda's requires-clause beside the site makes the
/// specialisation's units `undeclared_local` (SF-E1), so its side is
/// indeterminate. In a run such a finding is `derived_indeterminate`
/// and never a candidate; here the side is given to [`decide`]
/// directly. Refused, never labelled.
#[test]
fn rule_s_refuses_an_indeterminate_specialisation() {
    let pre = "int foo(int a, int b);\nint bar(int a, int b);\n\
               template <class T> int each(T x) {\n  \
               return []<class U>(U a) requires ([] { return sizeof(U) > 0; }()) \
               { return a; }(1) + [](int a, int b) { return foo(a, b); }(1, 2) + int(x);\n}\n\
               int ua() { return each(2); }\n";
    let post = pre.replace("foo(a, b)", "bar(b, a)");
    let d = decided(pre, "foo(a, b)", &post, "bar(b, a)");
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("indeterminate"), Some(&1), "{d:?}");
    assert!(d.consequences.is_empty(), "{d:?}");
}

/// Mutants "drop condition 3" and "accept DerivedDiffers": an
/// undeclared edit adds `make(int)` (in place of `mak2(int)`, so every
/// offset stays), and `decltype(make(1))` outside the site now names
/// it. The type is `int` either way, so both trees are equal; only the
/// operand unit under the specialisation's definition differs.
/// Refused, `derived_differs`, never labelled.
#[test]
fn rule_s_refuses_a_derived_unit_that_differs_outside_the_tree() {
    let pre = "int foo(int a, int b);\nint bar(int a, int b);\n\
               int make(long);\nint mak2(int);\n\
               template <class T> int each(T x) {\n  \
               decltype(make(1)) y = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return y + int(x);\n}\n\
               int ua() { return each(2); }\n";
    let post = pre.replace("foo(a, b)", "bar(b, a)").replace("mak2(int)", "make(int)");
    let d = decided(pre, "foo(a, b)", &post, "bar(b, a)");
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("derived_differs"), Some(&1), "{d:?}");
    assert!(d.consequences.is_empty(), "{d:?}");
}

/// Variant: the site is an unevaluated operand (`decltype`). The
/// definition tree has no node of the site's extent: refused,
/// `unaligned`.
#[test]
fn rule_s_refuses_a_site_in_an_unevaluated_operand() {
    let pre = "int foo(int a, int b);\nint bar(int a, int b);\n\
               template <class T> int each(T x) {\n  \
               decltype(foo(1, 2)) y = int(x);\n  return y;\n}\n\
               int ua() { return each(2); }\n";
    let post = pre.replace("foo(1, 2)", "bar(2, 1)");
    let d = decided(pre, "foo(1, 2)", &post, "bar(2, 1)");
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("unaligned"), Some(&1), "{d:?}");
    assert!(d.consequences.is_empty(), "{d:?}");
}

/// Mutant "drop condition 5": the specialisation that holds the site
/// exists on the pre-image only (the caller now instantiates
/// `each<long>`). Refused.
#[test]
fn rule_s_refuses_a_specialisation_on_one_side_only() {
    let post = LAMBDA.replace("foo(a, b)", "bar(b, a)").replace("each(2)", "each(2L)");
    let d = decided(LAMBDA, "foo(a, b)", &post, "bar(b, a)");
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("not_definition"), Some(&1), "{d:?}");
}

/// WP-291. The definition and the site have independent checks. Pin the
/// latter directly too, even when the definition would also refuse.
#[test]
fn wp291_lambda_place_refuses_pack_captures_generic_parameters_and_folds() {
    use slip_digest::tree::PlaceRefusal::{GenericLambda, Pack};
    for (lambda, reason) in [
        ("[ts...] { return foo(1, 2); }()", GenericLambda),
        ("[](auto... v) { return foo(1, 2); }(ts...)", GenericLambda),
        ("[&] { int r = foo(1, 2); return r + (0 + ... + int(ts)); }()", Pack),
    ] {
        let source = format!(
            "int foo(int,int); template<class... T> int each(T... ts) {{ return {lambda}; }}
            int u() {{ return each(1, 2); }}"
        );
        parsed(&source, |input, tokens| {
            assert_eq!(
                site_place(input, tokens, &site(&source, "foo(1, 2)")),
                Err(reason),
                "{lambda}"
            );
        });
    }
}

/// Simulate a truncated instance node *after* Kiln has provided the
/// ordinary, aligned pair. Only the post-image specialization is changed.
/// No pattern node or enclosing node may substitute for the missing extent.
#[test]
fn wp473_lambda_and_pack_require_exact_instance_extent() {
    let pre = "int foo(int, int); int bar(int, int);
               template<class... T> int each(T... ts) {
                   return [](int a, int b) { return foo(a, b); }(1, 2) + int(sizeof...(ts));
               }
               int ua() { return each(1, 2); }";
    let post = pre.replace("foo(a, b)", "bar(b, a)");
    let sites = Sites {
        pre: vec![site(pre, "foo(a, b)")],
        post: vec![site(&post, "bar(b, a)")],
        ..Sites::default()
    };
    let p =
        parsed(pre, |input, tokens| pre_sites(input, tokens, &derived_parts(input), &sites.pre));
    let mut q = parsed(&post, |input, tokens| post_sides(input, tokens, &p, &sites));
    let d = decide(&p, Some(&q), 0);
    assert_eq!(d.accepted.len(), 1, "{d:?}");
    let side =
        q.0.iter_mut().find(|(key, _)| d.accepted.contains_key(key)).unwrap().1.as_mut().unwrap();
    let (_, place) = side.held[0];
    let mut stack = vec![&mut side.definition.as_mut().unwrap().root];
    let mut changed = false;
    while let Some(node) = stack.pop() {
        if let Some(extent) = &mut node.extent
            && extent.range() == place
        {
            extent.len -= 1;
            changed = true;
        }
        stack.extend(&mut node.children);
    }
    assert!(changed);
    let d = decide(&p, Some(&q), 0);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("unaligned"), Some(&1), "{d:?}");
    assert!(d.consequences.is_empty());
}

/// The new extents do not make a pack query a non-dependent edit site.
#[test]
fn wp473_pack_query_at_the_place_is_still_dependent() {
    use slip_digest::tree::PlaceRefusal::Dependent;
    let pre = "template<class... T> int each(T... ts) { return int(sizeof...(ts)); }
               int ua() { return each(1, 2); }";
    parsed(pre, |input, tokens| {
        for name in ["sizeof...(ts)", "int(sizeof...(ts))"] {
            assert_eq!(site_place(input, tokens, &site(pre, name)), Err(Dependent), "{name}");
        }
    });
}

/// `pre` with the swap only (control: accepted), and with the swap plus
/// `from` -> `to` (same length; must not be accepted).
fn control_and_twin(name: &str, std: &str, pre: &str, from: &str, to: &str) {
    assert_eq!(from.len(), to.len(), "{name}: same length");
    assert!(pre.contains(from), "{name}");
    let swap = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let control = decided_as(std, pre, "foo(a, b)", &swap, "bar(b, a)");
    assert_eq!(control.accepted.len(), 1, "{name} control: {control:?}");
    let twin = swap.replacen(from, to, 1);
    assert_ne!(twin, swap);
    let d = decided_as(std, pre, "foo(a, b)", &twin, "bar(b, a)");
    assert!(d.accepted.is_empty(), "{name} twin accepted: {d:?}");
    assert_eq!(d.refused.get("holed_differs"), Some(&1), "{name}: {d:?}");
    assert!(d.consequences.is_empty(), "{name} twin labelled: {d:?}");
}

const DECLS: &str = "int foo(int a, int b);\nint bar(int a, int b);\n";

/// A parameter pack index changed in the same statement as the swap:
/// `ts...[0]` -> `ts...[1]` (a different element of the instance).
#[test]
fn wp473_param_index_same_statement() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + ts...[0];\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    control_and_twin("param-same", "c++26", &pre, "ts...[0]", "ts...[1]");
}

/// The same in another statement of the body.
#[test]
fn wp473_param_index_other_statement() {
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
fn wp473_nttp_index() {
    let pre = format!(
        "{DECLS}template <int... xs> int each(int a) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + (a + xs...[0]);\n}}\n\
         int ua() {{ return each<1, 2>(3); }}\n"
    );
    control_and_twin("nttp", "c++26", &pre, "xs...[0]", "xs...[1]");
}

/// A type pack index: `T...[0]` -> `T...[1]` (int vs long).
#[test]
fn wp473_type_index() {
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
fn wp473_sizeof_other_pack() {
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
fn wp473_structured_binding_index() {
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
fn wp473_sibling_fold() {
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
fn wp473_generic_lambda_own_index() {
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
fn wp473_index_in_the_same_lambda() {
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
fn wp473_site_inside_a_pack_index() {
    let pre = "constexpr int foo(int a, int b) { return a - b + 1; }\n\
               constexpr int bar(int a, int b) { return b - a + 1; }\n\
               template <class... T> int each(T... ts) {\n  \
               return ts...[[](int a, int b) { return foo(a, b); }(0, 0)];\n}\n\
               int ua() { return each(1, 2); }\n";
    let post = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let d = decided_as("c++26", pre, "foo(a, b)", &post, "bar(b, a)");
    assert_eq!(d.refused.get("unaligned"), Some(&1), "{d:?}");
    assert!(d.accepted.is_empty(), "{d:?}");
    assert!(d.consequences.is_empty(), "{d:?}");
}

/// A default capture of the parameter pack is admissible. The element
/// selected by the sibling lambda is still part of the comparison.
#[test]
fn wp473_captured_parameter_index() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + \
         [=] {{ return ts...[0]; }}();\n}}\nint ua() {{ return each(1, 2); }}\n"
    );
    control_and_twin("captured", "c++26", &pre, "ts...[0]", "ts...[1]");
}

/// An explicit pack capture or pack init-capture has its own definition-wide
/// guard. Even the swap alone cannot certify that lambda.
#[test]
fn wp473_explicit_pack_captures_and_init_captures_still_refuse_both_images() {
    for (capture, name) in
        [("ts...", "ts"), ("&ts...", "ts"), ("...xs = ts", "xs"), ("&...xs = ts", "xs")]
    {
        let pre = format!(
            "{DECLS}template <class... T> int each(T... ts) {{\n  \
             return [{capture}](int a, int b) {{ return foo(a, b) + {name}...[0]; }}(1, 2);\n}}\n\
             int ua() {{ return each(1, 2); }}\n"
        );
        let swap = pre.replace("foo(a, b)", "bar(b, a)");
        for post in [swap.clone(), swap.replace("...[0]", "...[1]")] {
            let d = decided_as("c++26", &pre, "foo(a, b)", &post, "bar(b, a)");
            assert!(d.accepted.is_empty(), "{post}: {d:?}");
            let reason =
                if name == "ts" && post != swap { "holed_differs" } else { "generic_lambda" };
            assert_eq!(d.refused.get(reason), Some(&1), "{post}: {d:?}");
        }
    }
}

/// The use and its written index are byte-identical. Only Kiln's selection
/// differs. In each case there is also a preceding non-pack declaration.
#[test]
fn wp473_the_selected_element_matters_even_with_an_unchanged_index_expression() {
    for (name, body) in [
        ("parameter", "template<class... T> int each(int p, T... ts) { return [](int a, int b) { return foo(a, b); }(1, 2) + ts...[pick]; }
            int ua() { return each(0, 1, 2); }"),
        ("binding", "struct S { int a, b, c; };
            template<class Q> int each(Q q) { auto [p, ...xs] = q; return [](int a, int b) { return foo(a, b); }(1, 2) + xs...[pick]; }
            int ua() { return each(S{0, 1, 2}); }")
    ] {
        let pre = format!("{DECLS}constexpr int pick = 0;\n{body}\n");
        control_and_twin(name, "c++26", &pre, "pick = 0", "pick = 1");
    }
}

#[test]
fn wp473_ordinary_and_pack_bindings_share_one_decomposition() {
    let pre = format!(
        "{DECLS}struct S {{ int a, b, c, d; }};
         template<class Q> int each(Q q) {{
           auto [x, ...xs, y] = q;
           return [](int a, int b) {{ return foo(a, b); }}(1, 2) + xs...[0] + x;
         }}
         int ua() {{ return each(S{{0, 1, 2, 3}}); }}\n"
    );
    control_and_twin("first-last", "c++26", &pre, "+ x;", "+ y;");
    control_and_twin("middle", "c++26", &pre, "xs...[0]", "xs...[1]");
}
