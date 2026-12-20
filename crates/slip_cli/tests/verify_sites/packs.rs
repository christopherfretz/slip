//! A declared swap cannot excuse a pack, even if the two instantiated
//! expressions have equal digests or differ only in the element selected.
use super::{Decided, decided_in};

fn swapped(std: &str, pre: &str, post: &str) -> Decided {
    decided_in(std, pre, "foo(a, b)", post, "bar(b, a)")
}

fn assert_pack(std: &str, pre: &str, post: &str) {
    let d = swapped(std, pre, post);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("pack"), Some(&1), "{d:?}");
}

/// Change only the declared call, then also change the selected element
/// or expansion outside it. The definition must refuse both images.
fn pack_and_twin(std: &str, pre: &str, from: &str, to: &str) {
    assert_eq!(from.len(), to.len());
    let post = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    assert_pack(std, pre, &post);
    let twin = post.replacen(from, to, 1);
    assert_ne!(post, twin);
    assert_pack(std, pre, &twin);
}

const DECLS: &str = "int foo(int a, int b);\nint bar(int a, int b);\n";

/// A parameter pack index changed in the same statement as the swap:
/// `ts...[0]` -> `ts...[1]` (a different element of the instance).
#[test]
fn wp291_param_index_same_statement() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + ts...[0];\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    pack_and_twin("c++26", &pre, "ts...[0]", "ts...[1]");
}

/// The same in another statement of the body.
#[test]
fn wp291_param_index_other_statement() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         int r = ts...[0];\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + r;\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    pack_and_twin("c++26", &pre, "ts...[0]", "ts...[1]");
}

/// An NTTP pack index: `xs...[0]` -> `xs...[1]`.
#[test]
fn wp291_nttp_index() {
    let pre = format!(
        "{DECLS}template <int... xs> int each(int a) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + (a + xs...[0]);\n}}\n\
         int ua() {{ return each<1, 2>(3); }}\n"
    );
    pack_and_twin("c++26", &pre, "xs...[0]", "xs...[1]");
}

/// A type pack index: `T...[0]` -> `T...[1]` (int vs long).
#[test]
fn wp291_type_index() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + int(sizeof(T...[0]));\n}}\n\
         int ua() {{ return each(1, 2LL); }}\n"
    );
    pack_and_twin("c++26", &pre, "T...[0]", "T...[1]");
}

/// `sizeof...` of another pack of the same length: `sizeof...(T)` ->
/// `sizeof...(U)`.
#[test]
fn wp291_sizeof_other_pack() {
    let pre = format!(
        "{DECLS}template <class... T> struct P {{}};\n\
         template <class... T, class... U> int each(P<T...>, P<U...>) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + int(sizeof...(T));\n}}\n\
         int ua() {{ return each(P<int, int>{{}}, P<long, long>{{}}); }}\n"
    );
    pack_and_twin("c++17", &pre, "sizeof...(T)", "sizeof...(U)");
}

/// A structured-binding pack: `xs...[0]` -> `xs...[1]`.
#[test]
fn wp291_structured_binding_index() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         auto [...xs] = q;\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + xs...[0];\n}}\n\
         int ua() {{ return each(S{{1, 2}}); }}\n"
    );
    pack_and_twin("c++26", &pre, "xs...[0]", "xs...[1]");
}

/// A sibling fold outside the lambda: left fold -> right fold of `-`
/// (different values).
#[test]
fn wp291_sibling_fold() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + int(sizeof...(ts)) + (0 - ... - ts);\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    pack_and_twin("c++17", &pre, "(0 - ... - ts)", "(ts - ... - 0)");
}

/// A nested generic lambda whose index depends on its own parameter: the
/// member named in the index changes (`value` 0 -> `other` 1).
#[test]
fn wp291_generic_lambda_own_index() {
    let pre = format!(
        "{DECLS}struct Index {{ static constexpr int value = 0; static constexpr int other = 1; }};\n\
         template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + \
         [&](auto i) {{ return ts...[decltype(i)::value]; }}(Index{{}});\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    pack_and_twin("c++26", &pre, "::value]", "::other]");
}

/// The same lambda holds the swap and an index that changes.
#[test]
fn wp291_index_in_the_same_lambda() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [&](int a, int b) {{ int r = foo(a, b); return r + ts...[0]; }}(1, 2);\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    pack_and_twin("c++26", &pre, "ts...[0]", "ts...[1]");
}

/// The site in a lambda inside a pack index's index expression: the
/// instance keeps no node at the site. It earns no consequence label.
#[test]
fn wp291_site_inside_a_pack_index() {
    let pre = "constexpr int foo(int a, int b) { return a - b + 1; }\n\
               constexpr int bar(int a, int b) { return b - a + 1; }\n\
               template <class... T> int each(T... ts) {\n  \
               return ts...[[](int a, int b) { return foo(a, b); }(0, 0)];\n}\n\
               int ua() { return each(1, 2); }\n";
    let post = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let d = swapped("c++26", pre, &post);
    assert_eq!(d.refused.get("pack"), Some(&1), "{d:?}");
    assert!(d.accepted.is_empty(), "{d:?}");
    assert!(d.consequences.is_empty(), "{d:?}");
}

/// A structured-binding pack read through a default capture `[&]` in a
/// sibling lambda.
#[test]
fn wp291_binding_captured_by_ref() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         auto [...xs] = q;\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + [&] {{ return xs...[0]; }}();\n}}\n\
         int ua() {{ return each(S{{1, 2}}); }}\n"
    );
    pack_and_twin("c++26", &pre, "xs...[0]", "xs...[1]");
}

/// The same through `[=]`.
#[test]
fn wp291_binding_captured_by_copy() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         auto [...xs] = q;\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + [=] {{ return xs...[0]; }}();\n}}\n\
         int ua() {{ return each(S{{1, 2}}); }}\n"
    );
    pack_and_twin("c++26", &pre, "xs...[0]", "xs...[1]");
}

/// A binding pack index in the very lambda that holds the swap.
#[test]
fn wp291_binding_index_in_the_same_lambda() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         auto [...xs] = q;\n  \
         return [&](int a, int b) {{ int r = foo(a, b); return r + xs...[0]; }}(1, 2);\n}}\n\
         int ua() {{ return each(S{{1, 2}}); }}\n"
    );
    pack_and_twin("c++26", &pre, "xs...[0]", "xs...[1]");
}

/// A parameter pack index two default-capture lambdas deep.
#[test]
fn wp291_param_index_nested_captures() {
    let pre = format!(
        "{DECLS}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + \
         [&] {{ return [&] {{ return ts...[0]; }}(); }}();\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    pack_and_twin("c++26", &pre, "ts...[0]", "ts...[1]");
}

/// An abbreviated function template's pack (`auto... ts`).
#[test]
fn wp291_abbreviated_pack() {
    let pre = format!(
        "{DECLS}int each(auto... ts) {{\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + ts...[0];\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    pack_and_twin("c++26", &pre, "ts...[0]", "ts...[1]");
}

/// A member function template of a class template.
#[test]
fn wp291_member_template_param_index() {
    let pre = format!(
        "{DECLS}template <class U> struct C {{\n  \
         template <class... T> int each(T... ts) {{\n    \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + ts...[0];\n  }}\n}};\n\
         int ua() {{ return C<int>{{}}.each(1, 2); }}\n"
    );
    pack_and_twin("c++26", &pre, "ts...[0]", "ts...[1]");
}

/// A constructor's mem-initializer reads the selected element.
#[test]
fn wp291_ctor_init_param_index() {
    let pre = format!(
        "{DECLS}struct C {{\n  int m;\n  \
         template <class... T> C(T... ts) : m(ts...[0]) {{\n    \
         m += [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  }}\n}};\n\
         int ua() {{ return C(1, 2).m; }}\n"
    );
    pack_and_twin("c++26", &pre, "ts...[0]", "ts...[1]");
}

/// A binding pack declared by a range-for loop variable.
#[test]
fn wp291_range_for_binding_pack() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q (&qs)[2]) {{\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  \
         for (auto [...xs] : qs) r += xs...[0];\n  return r;\n}}\n\
         int ua() {{ S qs[2] = {{{{1, 2}}, {{3, 4}}}}; return each(qs); }}\n"
    );
    pack_and_twin("c++26", &pre, "xs...[0]", "xs...[1]");
}

/// Control for the binding identity on ORDINARY bindings: a plain
/// decomposition beside the swap still certifies, and changing which
/// binding is read is refused.
#[test]
fn wp291_ordinary_binding() {
    let pre = format!(
        "{DECLS}struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         auto [p, w] = q;\n  \
         return [](int a, int b) {{ return foo(a, b); }}(1, 2) + p;\n}}\n\
         int ua() {{ return each(S{{1, 2}}); }}\n"
    );
    let post = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    let control = swapped("c++17", &pre, &post);
    assert_eq!(control.accepted.len(), 1, "{control:?}");
    let other = swapped("c++17", &pre, &post.replace("+ p;", "+ w;"));
    assert!(other.accepted.is_empty(), "{other:?}");
    assert_eq!(other.refused.get("holed_differs"), Some(&1), "{other:?}");
}

/// A preceding query cannot exempt a later use that has no expression node.
#[test]
fn wp291_query_then_type_only_pack_in_the_site_lambda() {
    let pre = format!(
        "{DECLS}template <class... T> struct P {{}};\n\
         template <class... T> int each(T... ts) {{\n  \
         return int(sizeof...(T)) + [](int a, int b) {{ P<T...> p; (void)p; return foo(a, b); }}(1, 2);\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    let post = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    assert_pack("c++17", &pre, &post);
}

#[test]
fn wp291_index_then_type_only_pack_in_the_site_lambda() {
    let pre = format!(
        "{DECLS}template <class... T> struct P {{}};\n\
         template <class... T> int each(T... ts) {{\n  \
         return int(sizeof(ts...[0])) + [](int a, int b) {{ P<T...> p; (void)p; return foo(a, b); }}(1, 2);\n}}\n\
         int ua() {{ return each(1, 2); }}\n"
    );
    let post = pre.replacen("foo(a, b)", "bar(b, a)", 1);
    assert_pack("c++26", &pre, &post);
}
