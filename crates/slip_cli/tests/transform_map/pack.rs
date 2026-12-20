//! Rule S checks the whole definition, including names used only in types.
//! Keep the site plain so that dependence at the site cannot mask a missed pack.
use super::{
    PARALLEL_USE, assert_derived_refused, assert_site_accepted, assert_site_refused,
    check_with_places, example, site_refused, site_run, site_tree, verify_counters,
};

fn assert_pack(name: &str, std: &str, lib: &str, user: &str) {
    let t = site_tree(name, std, lib, user);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_derived_refused(&t, &s, "finding derived_changed");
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
fn wp291_place_widened_to_parentheses() {
    let lib = "template <class R, class F, class G> int reduce(R &&r, F f, G g) {\n  \
               return f(g(r[0]), g(r[5]));\n}\n\
               template <class R, class G> int each(R &&r, G g) {\n  \
               return reduce(r, [](int a, int b) { return (foo(a, b)) + 0; }, g);\n}\n";
    let t = site_tree("wp291-paren", "c++17", lib, PARALLEL_USE);
    let original = t.read("src/lib.h");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    // The accepted run applied the swap: put the pre-image back.
    t.write("src/lib.h", &original);
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:9:47", 2)], "lib::each");
    let lo = original.find("(foo(a, b))").unwrap() as u64;
    let check = check_with_places(&t, &s, |p| {
        p.lo = lo;
        p.hi = lo + "(foo(a, b))".len() as u64;
    });
    assert!(check.has_line("state not_verified"), "{check:?}");
    assert!(check.has_line("finding derived_changed lib::each<"), "{}", check.stdout);
    assert_eq!(verify_counters(&t, "verify.sites.accepted"), [0]);
    assert_eq!(site_refused(&t, "unaligned"), 2);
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
    let t = site_tree(
        "wp291-mem-init",
        "c++17",
        lib,
        "int ua() { return lib::box<int, long>(1, 2).n; }\n",
    );
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert_eq!(site_refused(&t, "pack"), 1);
}

/// Keep the ordinary parameter and plain site identical while varying
/// whether a pack exists outside the definition's bounds.
fn accepted(name: &str, header: &str, suffix: &str, user: &str, template: &str) {
    let lib = format!("{header} {{\n  return foo(a, 2);\n}}{suffix}\n");
    let t = site_tree(name, "c++20", &lib, user);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:6:10", 2)], template);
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

#[test]
fn wp291_control_pack_free_generic_sibling() {
    let lib = "template <class T> int each(T t) {\n  \
               int r = [](int a, int b) { return foo(a, b); }(1, 2);\n  \
               return r + [](auto v) { return v; }(0);\n}\n";
    let t = site_tree("wp291-generic-sibling", "c++17", lib, "int ua() { return lib::each(1); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:6:37", 2)], "lib::each");
}

#[test]
fn wp291_control_alias_expands_outside_member() {
    let lib = format!(
        "{LIST}template <class... T> struct box {{\n  \
         using items = list<T...>;\n  int each(int a) {{\n    \
         items l; (void)l;\n    return foo(a, 2);\n  }}\n}};\n"
    );
    let t = site_tree("wp291-alias-outside", "c++17", &lib, CALL_MEMBER);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:10:12", 2)], "lib::box");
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

/// The general generic-lambda refusal still applies when no pack exists.
#[test]
fn wp291_control_pack_free_generic_site() {
    let lib = "template <class T> int each(T t) {\n  \
               return [](auto v) { return foo(1, 2); }(t);\n}\n";
    let t = site_tree("wp291-generic-site", "c++17", lib, "int ua() { return lib::each(1); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_refused(&t, &s, "finding derived_changed");
    assert!(site_refused(&t, "generic_lambda") > 0, "{}", s.check.stdout);
    assert_eq!(site_refused(&t, "pack"), 0);
}

/// A leading result type belongs to the declaration. Its trailing twin
/// lies between the parameter list and body, inside the definition.
#[test]
fn wp291_control_leading_return_type_only() {
    let lib = "template <class...> struct result { using type = int; };\n\
               template <class... T> typename result<T...>::type each(int a) {\n  \
               return foo(a, 2);\n}\n";
    let t = site_tree("wp291-leading-result", "c++17", lib, CALL_EACH);
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:7:10", 2)], "lib::each");
}

/// The instance has zero parameters. Its definition must still cover
/// the pack declaration in the written parameter list.
#[test]
fn wp291_empty_function_parameter_pack() {
    let lib = "template <class... T> int each(T... ts) { return foo(1, 2); }\n";
    assert_pack("wp291-empty-param", "c++17", lib, "int ua() { return lib::each(); }\n");
}

/// An expansion statement can repeat a local without declaring or
/// naming a pack. Its body is still compared outside the hole.
fn template_for_control(name: &str, body: &str) {
    let lib = format!(
        "struct S {{ int x, y; }};\n\
         template <class Q> int each(Q q) {{\n  \
         int r = [](int a, int b) {{ return foo(a, b); }}(1, 2);\n  \
         template for (auto e : {{1, 2}}) {{ {body} r += p; }}\n  return r;\n}}\n"
    );
    let t = site_tree(name, "c++26", &lib, "int ua() { return lib::each(3); }\n");
    let s = site_run(&t, &example("swap_arguments.cpp"));
    assert_site_accepted(&t, &s, 2, &[("src/lib.h:7:37", 2)], "lib::each");
}

#[test]
fn wp291_template_for_binding_control() {
    template_for_control("wp291-template-for-binding", "auto [p, w] = S{e, int(q)};");
}

#[test]
fn wp291_template_for_plain_local_control() {
    template_for_control("wp291-template-for-plain", "int p = e + int(q);");
}
