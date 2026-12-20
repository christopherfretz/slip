//! Exercise the verdict on both images without launching a transform for
//! each refusal. The declared change in each case is a single argument swap.
use super::{Decided, decided_with};

fn swapped(std: &str, lib: &str, user: &str, includes: &[(&str, &str)]) -> Decided {
    let (from, to) =
        [("foo(a, b)", "bar(b, a)"), ("foo(a, 2)", "bar(2, a)"), ("foo(1, 2)", "bar(2, 1)")]
            .into_iter()
            .find(|(call, _)| lib.contains(call))
            .expect("one declared call");
    let decls = if lib.contains(" foo(int") { "" } else { "int foo(int,int); int bar(int,int);" };
    let pre = format!("namespace lib {{ {decls}\n{lib}}}\n{user}");
    let post = pre.replacen(from, to, 1);
    decided_with(std, &pre, from, &post, to, includes)
}

fn refused(name: &str, d: &Decided) {
    assert!(d.accepted.is_empty(), "{name}: {d:?}");
    assert_eq!(d.refused.get("pack"), Some(&1), "{name}: {d:?}");
}

fn assert_pack(name: &str, std: &str, lib: &str, user: &str) {
    refused(name, &swapped(std, lib, user, &[]));
}

const CALL: &str = "int ua() { return lib::each<int, long>(1); }\n";
const FRAGMENT: &str = "template <class... T> int each(int a) {\n  \
                       int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
                       r +=\n#include \"frag.inc\"\n  ;\n  return r + a;\n}\n";

#[test]
fn wp291_pack_named_in_an_included_fragment() {
    let d = swapped("c++17", FRAGMENT, CALL, &[("frag.inc", "int(sizeof...(T))\n")]);
    refused("name in fragment", &d);
}

#[test]
fn wp291_pack_declared_in_an_included_fragment() {
    let lib = "int sink(int, int);\ntemplate <class U> int each(U u) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n\
               #include \"frag.inc\"\n  return r;\n}\n";
    let d = swapped(
        "c++26",
        lib,
        "int ua() { return lib::each(1); }\n",
        &[("frag.inc", "  [](auto...) { return 0; }(1, 2);\n")],
    );
    refused("declaration in fragment", &d);
}

#[test]
fn wp291_nested_fragment_and_macro_expansion() {
    let lib = format!("#define COUNT(X) int(sizeof...(X))\n{FRAGMENT}");
    let includes = [
        ("frag.inc", "#include \"middle.inc\"\n"),
        ("middle.inc", "#include \"last.inc\"\n"),
        ("last.inc", "COUNT(T)\n"),
    ];
    refused("three inclusions", &swapped("c++17", &lib, CALL, &includes));
}

#[test]
fn wp291_pack_in_unrelated_header_and_outside_hull() {
    let includes = [
        ("before.inc", "#include \"p.inc\"\n"),
        ("p.inc", "template<class... U> int other() { return sizeof...(U); }\n"),
        ("frag.inc", "int(sizeof(int))\n"),
        ("after.inc", "template<class... V> struct box {};\n"),
    ];
    let lib = format!("#include \"before.inc\"\n{FRAGMENT}#include \"after.inc\"\n");
    let d = swapped("c++17", &lib, CALL, &includes);
    assert_eq!(d.accepted.len(), 1, "{d:?}");
    assert!(!d.refused.contains_key("pack"), "{d:?}");
}

#[test]
fn wp291_repeated_inclusion_has_two_distinct_entry_points() {
    let lib = "void elsewhere() {\n#include \"frag.inc\"\n}\n\
               template <class U> int each(U u) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n\
               #include \"frag.inc\"\n  return r;\n}\n";
    let d = swapped(
        "c++26",
        lib,
        "int ua() { return lib::each(1); }\n",
        &[("frag.inc", "  [](auto...) { return 0; }(1, 2);\n")],
    );
    refused("same fragment before and inside the hull", &d);
}

const LIST: &str = "template <class... X> struct list { int n = 0; };\n";

#[test]
fn wp291_sibling_lambda_type_expands_a_binding_pack() {
    let lib = format!(
        "{LIST}template <class... T> int each(T... ts) {{\n  \
         int arr[2] = {{1, 2}};\n  auto [...xs] = arr;\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  \
         return r + [&] {{ list<decltype(xs)...> l; return l.n; }}();\n}}\n"
    );
    assert_pack("wp291-sbp", "c++26", &lib, "int ua() { return lib::each(1, 2); }\n");
}

#[test]
fn wp291_site_lambda_type_expands_a_binding_pack() {
    let lib = format!(
        "{LIST}template <class... T> int each(T... ts) {{\n  \
         int arr[2] = {{1, 2}};\n  auto [...xs] = arr;\n  \
         return [&](int a, int b) {{ list<decltype(xs)...> l; (void)l; return foo(a, b); }}(1, 2);\n}}\n"
    );
    assert_pack("wp291-lbp", "c++26", &lib, "int ua() { return lib::each(1, 2); }\n");
}

#[test]
fn wp291_site_lambda_type_pack_not_under_dependent() {
    let lib = format!(
        "{LIST}template <class... T> int each(T... ts) {{\n  \
         return [](int a, int b) {{ list<T...> l; (void)l; return foo(a, b); }}(1, 2);\n}}\n"
    );
    assert_pack("wp291-ltpn", "c++17", &lib, "int ua() { return lib::each(1, 2); }\n");
}

#[test]
fn wp291_class_template_member_sibling_type_pack() {
    let lib = format!(
        "{LIST}template <class... T> struct S {{\n  int each(int a0, int b0) {{\n    \
         int r = [](int a, int b) {{ return foo(a, b); }}(a0, b0);\n    \
         return r + [] {{ list<T...> l; return l.n; }}();\n  }}\n}};\n"
    );
    assert_pack(
        "wp291-cts",
        "c++17",
        &lib,
        "int ua() { return lib::S<int, long>{}.each(1, 2); }\n",
    );
}

#[test]
fn wp291_nttp_pack_sibling_type_expansion() {
    let lib = "template <int... X> struct ilist { int n = 0; };\n\
               template <int... N> int each() {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [] { ilist<N...> l; return l.n; }();\n}\n";
    assert_pack("wp291-nttp", "c++17", lib, "int ua() { return lib::each<1, 2>(); }\n");
}

#[test]
fn wp291_sibling_lambda_type_expands_a_function_parameter_pack() {
    let lib = format!(
        "{LIST}template <class... T> int each(T... ts) {{\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  \
         return r + [&] {{ list<decltype(ts)...> l; return l.n; }}();\n}}\n"
    );
    assert_pack("wp291-sfp", "c++17", &lib, "int ua() { return lib::each(1, 2); }\n");
}

/// Keep the function template non-variadic to isolate a pack declaration
/// in a sibling lambda or a structured binding (M1).
fn local_pack(name: &str, stmt: &str) {
    let lib = format!(
        "{LIST}int sink(int, int);\n\
         template <class U> int each(U u) {{\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  \
         {stmt}\n  return r;\n}}\n"
    );
    assert_pack(name, "c++26", &lib, "int ua() { return lib::each(1); }\n");
}

#[test]
fn wp291_unused_lambda_pack() {
    local_pack("wp291-unused", "[](auto... v) { return 0; }(1, 2);");
}

#[test]
fn wp291_unnamed_lambda_parameter_pack() {
    local_pack("wp291-unnamed", "[](auto...) { return 0; }(1, 2);");
}

#[test]
fn wp291_unnamed_lambda_template_pack() {
    local_pack("wp291-unnamed-template", "[]<class...>() { return 0; }();");
}

#[test]
fn wp291_used_lambda_pack() {
    local_pack("wp291-used", "[](auto... v) { return sink(v...); }(1, 2);");
}

#[test]
fn wp291_unused_binding_pack() {
    local_pack("wp291-unused-binding", "int arr[2] = {1, 2}; auto [...xs] = arr;");
}

#[test]
fn wp291_binding_pack_only_in_a_type() {
    local_pack(
        "wp291-type-binding",
        "int arr[2] = {1, 2}; auto [...xs] = arr; list<decltype(xs)...> l;",
    );
}

#[test]
fn wp291_binding_pack_in_an_expression() {
    local_pack("wp291-expr-binding", "int arr[2] = {1, 2}; auto [...xs] = arr; sink(xs...);");
}

fn parameter_pack(name: &str, stmt: &str) {
    let lib = format!(
        "int sink(int, int);\n\
         template <class... T> int each(int a, int b, T... ts) {{\n  \
         int r = foo(a, b);\n  {stmt}\n  return r;\n}}\n"
    );
    assert_pack(name, "c++20", &lib, "int ua() { return lib::each(1, 2, 3, 4); }\n");
}

#[test]
fn wp291_parameter_pack_with_pack_free_body() {
    parameter_pack("wp291-params-only", "");
}

#[test]
fn wp291_folds_beside_site_without_lambda() {
    parameter_pack("wp291-unary", "r += (... + ts);");
    parameter_pack("wp291-binary", "r += (0 + ... + ts);");
}

#[test]
fn wp291_capture_pack_forms() {
    for (name, lambda) in [
        ("wp291-copy", "[ts...] { return sink(ts...); }"),
        ("wp291-ref", "[&ts...] { return sink(ts...); }"),
        ("wp291-init-copy", "[...xs = ts] { return sink(xs...); }"),
        ("wp291-init-ref", "[&...xs = ts] { return sink(xs...); }"),
        ("wp291-implicit-copy", "[=] { return sink(ts...); }"),
        ("wp291-implicit-ref", "[&] { return sink(ts...); }"),
    ] {
        parameter_pack(name, &format!("r += {lambda}();"));
    }
}

#[test]
fn wp291_lambda_inside_an_expansion_pattern() {
    parameter_pack("wp291-lambda-pattern", "r += sink([&] { return ts; }()...);");
}

#[test]
fn wp291_nested_lambda_outer_capture_alone() {
    parameter_pack("wp291-nested-outer", "r += [ts...] { return [] { return 0; }(); }();");
}

/// T is declared outside the definition. No declaration in the
/// definition is a pack, so only the written use can trip M2.
fn type_pack(name: &str, prefix: &str, signature: &str, stmt: &str) {
    let lib = format!(
        "{prefix}\ntemplate <class... T> {signature} {{\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  \
         {stmt}\n  return r;\n}}\n"
    );
    assert_pack(name, "c++26", &lib, "int ua() { return lib::each<int, long>(1); }\n");
}

const EACH: &str = "int each(int a)";

#[test]
fn wp291_signature_default_argument_only() {
    type_pack("wp291-default-pack", "", "int each(int a, int b = sizeof...(T))", "");
}

#[test]
fn wp291_signature_noexcept_only() {
    type_pack("wp291-noexcept-pack", "", "int each(int a) noexcept(sizeof...(T) > 0)", "");
}

#[test]
fn wp291_signature_trailing_return_type_only() {
    type_pack("wp291-result-pack", "", "auto each(int a) -> decltype(int(sizeof...(T)))", "");
}

#[test]
fn wp291_signature_trailing_requires_only() {
    type_pack("wp291-requires-pack", "", "int each(int a) requires (sizeof...(T) > 0)", "");
}

#[test]
fn wp291_type_index() {
    type_pack("wp291-type-index", "", EACH, "using first = T...[0];");
}

#[test]
fn wp291_sizeof_pack_beside_site_lambda() {
    type_pack("wp291-sizeof-only", "", EACH, "(void)sizeof...(T);");
}

#[test]
fn wp291_nested_lambda_innermost_only() {
    type_pack("wp291-nested-inner", "", EACH, "[] { [] { (void)sizeof...(T); }(); }();");
}

#[test]
fn wp291_pack_macro_argument() {
    type_pack("wp291-macro-arg", "#define COUNT(X) sizeof...(X)", EACH, "(void)COUNT(T);");
}

#[test]
fn wp291_pack_macro_body() {
    type_pack("wp291-macro-body", "#define COUNT sizeof...(T)", EACH, "(void)COUNT;");
}

#[test]
fn wp291_pack_in_local_alias() {
    type_pack("wp291-local-alias", LIST, EACH, "using items = list<T...>;");
}

#[test]
fn wp291_pack_in_nested_local_class() {
    type_pack("wp291-local-class", LIST, EACH, "struct Inner { list<T...> l; };");
}

#[test]
fn wp291_pack_in_mem_initializer() {
    let lib = "template <class... T> struct box {\n  \
               int n;\n  box(int a, int b) : n(sizeof...(T)) { n += foo(a, b); }\n};\n";
    assert_pack(
        "wp291-mem-init",
        "c++17",
        lib,
        "int ua() { return lib::box<int, long>(1, 2).n; }\n",
    );
}

/// Both the base list and using-declaration expand the enclosing pack
/// inside a local class.
#[test]
fn wp291_pack_in_using_declaration() {
    let lib = "struct A { int x; };\n\
               template <class... T> struct box {\n  \
               int each(int a) {\n    struct inner : T... { using T::x...; };\n    return foo(a, 2);\n  }\n};\n";
    assert_pack("wp291-using", "c++17", lib, "int ua() { return lib::box<lib::A>{}.each(1); }\n");
}

/// The instance has zero parameters. Its definition must still cover
/// the pack declaration in the written parameter list.
#[test]
fn wp291_empty_function_parameter_pack() {
    let lib = "template <class... T> int each(T... ts) { return foo(1, 2); }\n";
    assert_pack("wp291-empty-param", "c++17", lib, "int ua() { return lib::each(); }\n");
}

/// The general generic-lambda refusal still applies when no pack exists.
#[test]
fn wp291_control_pack_free_generic_site() {
    let lib = "template <class T> int each(T t) {\n  \
               return [](auto v) { return foo(1, 2); }(t);\n}\n";
    let d = swapped("c++17", lib, "int ua() { return lib::each(1); }\n", &[]);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert!(d.refused.contains_key("generic_lambda"), "{d:?}");
    assert!(!d.refused.contains_key("pack"), "{d:?}");
}

const PARALLEL_USE: &str = "int ua() {\n  int x[6] = {};\n  \
                            return lib::each(x, [](int v) { return v; });\n}\n";

/// WP-291, wrong twin w2: a call containing the hole whose callee changes
/// because the hole's type changed (`bar` returns `long`, so `k` selects
/// `k(long)`). Refused.
#[test]
fn wp291_w2_a_call_around_the_hole_that_resolves_anew_is_refused() {
    let lib = "int foo(int a, int b);\nlong bar(int a, int b);\nint k(int);\nint k(long);\n\
               template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return k(foo(a, b)); }, g);\n}\n";
    let d = swapped("c++17", lib, PARALLEL_USE, &[]);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("holed_differs"), Some(&1), "{d:?}");
}

/// WP-291, wrong twin w3: an implicit conversion appears at the hole's
/// edge (`bar` returns `long`, the lambda returns `int`). The conversion is
/// an implicit node, never a hole (`locate` tie rule 1), so it is compared
/// outside the hole. Refused.
#[test]
fn wp291_w3_a_conversion_at_the_hole_edge_is_refused() {
    let lib = "int foo(int a, int b);\nlong bar(int a, int b);\n\
               template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) -> int { return foo(a, b); }, g);\n}\n";
    let d = swapped("c++17", lib, PARALLEL_USE, &[]);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("holed_differs"), Some(&1), "{d:?}");
}

/// D2. A sibling lambda indexes a function parameter pack.
#[test]
fn wp291_d2_a_body_with_a_pack_index_is_refused() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [](int a, int b) { return foo(a, b); }(1, 2) + \
               [&](int a) { return a + ts...[0]; }(1);\n}\n";
    assert_pack("wp291-d2", "c++26", lib, "int ua() { return lib::each(1, 2); }\n");
}

/// WP-291 variant: the same nested lambda capturing by default (`[&]`).
/// Its implicit captures follow first use, which is inside the site:
/// `bar(b, a)` captures `b` first, so the closure's capture list (outside
/// the hole) differs. Refused, `holed_differs`: a real difference.
#[test]
fn wp291_variant_nested_lambdas_with_default_capture() {
    let lib = "template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return [&] { return foo(a, b); }(); }, g);\n}\n";
    let d = swapped("c++17", lib, PARALLEL_USE, &[]);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("holed_differs"), Some(&1), "{d:?}");
}

/// D2. The non-type template parameter pack is declared outside the definition and indexed inside it.
#[test]
fn wp291_d2_a_body_with_an_nttp_pack_index_is_refused() {
    let lib = "template <int... xs> int each(int a) {\n  \
               return [](int a, int b) { return foo(a, b); }(1, 2) + (a + xs...[0]);\n}\n";
    assert_pack("wp291-d2-nttp", "c++26", lib, "int ua() { return lib::each<1, 2>(3); }\n");
}

#[test]
fn wp291_site_lambda_captures_a_pack() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [ts...](int a, int b) { return foo(a, b); }(1, 2);\n}\n";
    assert_pack("wp291-lcp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
}

#[test]
fn wp291_site_in_a_generic_lambda_with_its_own_pack() {
    let lib = "template <class T> int each(T x) {\n  \
               return [](auto... v) { return foo(1, 2); }(x, x);\n}\n";
    // Both the template and the generic call operator hold the site.
    let d = swapped("c++17", lib, "int ua() { return lib::each(2); }\n", &[]);
    assert!(d.accepted.is_empty(), "{d:?}");
    assert_eq!(d.refused.get("pack"), Some(&2), "{d:?}");
}

#[test]
fn wp291_site_lambda_body_holds_a_fold() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [&](int a, int b) {\n    int r = foo(a, b);\n    \
               return r + (0 + ... + int(ts));\n  }(1, 2);\n}\n";
    assert_pack("wp291-lbf", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
}

#[test]
fn wp291_lambda_pack_elsewhere_in_the_body() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [](auto... v) { return (0 + ... + int(v)); }(ts...);\n}\n";
    assert_pack("wp291-lp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
}

#[test]
fn wp291_lambda_in_fold_elsewhere_in_the_body() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + (0 + ... + [&] { return int(ts); }());\n}\n";
    assert_pack("wp291-lf", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
}

/// A pack need not be expanded in the sibling's body. A declaration
/// or capture alone is enough to make its rebuilt extent untrusted.
#[test]
fn wp291_sibling_lambda_with_an_unused_pack() {
    for (name, sibling) in [
        ("wp291-unused-param", "[](auto... v) { return 0; }(1, 2)"),
        ("wp291-unused-capture", "[ts...] { return 0; }()"),
    ] {
        let lib = format!(
            "template <class... T> int each(T... ts) {{
                int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);
                return r + {sibling};
            }}\n"
        );
        assert_pack(name, "c++17", &lib, "int ua() { return lib::each(1, 2); }\n");
    }
}

/// A non-generic lambda can still declare a pack of the enclosing
/// template's types (`T... xs`).
#[test]
fn wp291_site_lambda_with_an_enclosing_pack_parameter() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               return [](T... xs) { return foo(1, 2); }(ts...);\n}\n";
    assert_pack("wp291-r3-lpp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
}

/// The same lambda as a sibling of the site's lambda.
#[test]
fn wp291_sibling_lambda_with_an_enclosing_pack_parameter() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [](T... xs) { return 0; }(ts...);\n}\n";
    assert_pack("wp291-r3-slpp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
}

/// A type-level pack expansion (`list<T...>`) in the body of the lambda
/// that holds the site ("an expansion ... in a lambda body").
#[test]
fn wp291_site_lambda_body_holds_a_type_pack_expansion() {
    let lib = "template <class... X> struct list { int n = 0; };\n\
               template <class... T> int each(T... ts) {\n  \
               return [](int a, int b) { list<T...> l; return foo(a, b) + l.n; }(1, 2);\n}\n";
    assert_pack("wp291-r3-ltp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
}

/// The same, in a sibling lambda.
#[test]
fn wp291_sibling_lambda_body_holds_a_type_pack_expansion() {
    let lib = "template <class... X> struct list { int n = 0; };\n\
               template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [] { list<T...> l; return l.n; }();\n}\n";
    assert_pack("wp291-r3-sltp", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
}

/// The generic sibling is pack-free, but the enclosing function declares a pack.
#[test]
fn wp291_pack_parameter_outside_a_pack_free_generic_sibling() {
    let lib = "template <class... T> int each(T... ts) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [](auto v) { return v; }(0);\n}\n";
    assert_pack("wp291-r3-gs", "c++17", lib, "int ua() { return lib::each(1, 2); }\n");
}

const INDEX_LIB: &str = "constexpr int foo(int a, int b) { return a; }\n\
                         constexpr int bar(int a, int b) { return a; }\n\
                         template <class U> int each(U u) {\n  \
                         constexpr int i = foo(0, 1);\n\
                         #include \"frag.inc\"\n}\n";

const INDEX_BODY: &str =
    "  int arr[2] = {int(u), int(u) + 1};\n  auto [...xs] = arr;\n  return xs...[i];\n";

fn check_index(lib: &str, includes: &[(&str, &str)]) {
    let pre = format!("namespace lib {{ {lib}}}\nint ua() {{ return lib::each(5); }}\n");
    let post = pre.replace("foo(0, 1)", "bar(1, 0)");
    let d = decided_with("c++26", &pre, "foo(0, 1)", &post, "bar(1, 0)", includes);
    refused("binding pack index", &d);
}

/// The change selects element 1 (6) in place of element 0 (5).
#[test]
fn wp291_included_binding_pack_index_moved_by_the_site() {
    check_index(INDEX_LIB, &[("frag.inc", INDEX_BODY)]);
}

#[test]
fn wp291_control_binding_pack_index_in_the_same_file() {
    check_index(&INDEX_LIB.replace("#include \"frag.inc\"\n", INDEX_BODY), &[]);
}

/// Keep the ordinary parameter and plain site identical while varying
/// whether a pack exists outside the definition's bounds.
fn accepted(name: &str, header: &str, suffix: &str, user: &str, template: &str) {
    let lib = format!("{header} {{\n  return foo(a, 2);\n}}{suffix}\n");
    let d = swapped("c++20", &lib, user, &[]);
    assert_eq!(d.accepted.len(), 1, "{name} {template}: {d:?}");
}

const CALL_EACH: &str = "int ua() { return lib::each<int, long>(1); }\n";
const CALL_MEMBER: &str = "int ua() { return lib::box<int, long>{}.each(1); }\n";

#[test]
fn wp291_control_template_head_only() {
    accepted("wp291-head", "template <class... T> int each(int a)", "", CALL_EACH, "lib::each");
}

#[test]
fn wp291_control_template_head_requires_only() {
    accepted(
        "wp291-head-requires",
        "template <class... T> requires (sizeof...(T) > 0) int each(int a)",
        "",
        CALL_EACH,
        "lib::each",
    );
}

#[test]
fn wp291_control_enclosing_class_pack_only() {
    accepted(
        "wp291-class-pack",
        "template <class... T> struct box { int each(int a)",
        " };",
        CALL_MEMBER,
        "lib::box",
    );
}

#[test]
fn wp291_control_pack_in_sibling_member() {
    accepted(
        "wp291-other-member",
        "template <class... T> struct box { int each(int a)",
        " int other(T... ts) { return sizeof...(ts); } };",
        CALL_MEMBER,
        "lib::box",
    );
}

/// A leading result type belongs to the declaration. Its trailing twin
/// lies between the parameter list and body, inside the definition.
#[test]
fn wp291_control_leading_return_type_only() {
    let lib = "template <class...> struct result { using type = int; };\n\
               template <class... T> typename result<T...>::type each(int a) {\n  \
               return foo(a, 2);\n}\n";
    let d = swapped("c++17", lib, CALL_EACH, &[]);
    assert_eq!(d.accepted.len(), 1, "{d:?}");
}
