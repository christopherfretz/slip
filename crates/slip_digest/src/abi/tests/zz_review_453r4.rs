//! Review probes (WP-453 round 4): the release rule frees an owned
//! declaration without a definition only when no command refers to it. Each
//! source below refers to a declared-only entity whose linkage name changes,
//! so the object needs the old or new name from an unseen provider. Every
//! case must keep the missing-definition refusal.

use super::*;

fn refused(source: &str) {
    let before = format!("namespace legacy {{ {source} }}");
    let after = before.replace("legacy", "acme");
    let found = match try_transition(&before, &after) {
        Ok(found) => found,
        Err(e) => {
            eprintln!("fails closed: {e}");
            return;
        }
    };
    eprintln!("reasons={:?} pins={}", found.reasons, found.pins.len());
    assert!(
        found.reasons.iter().any(|r| r.contains("no definition in closed world")),
        "released while referenced: {source} {found:?}"
    );
    assert!(!found.pins.is_empty(), "{source} {found:?}");
}

/// class operator delete via a virtual destructor defined here
#[test]
fn zz_review_453r4_00_class_operator_delete_via_a_virtual_destructor_defined_here() {
    refused("struct H { virtual ~H(); static void operator delete(void*); }; H::~H() {}");
}

/// class operator delete via a delete expression
#[test]
fn zz_review_453r4_01_class_operator_delete_via_a_delete_expression() {
    refused("struct H { ~H() {} static void operator delete(void*); }; void u(H* h) { delete h; }");
}

/// class operator new via a new expression
#[test]
fn zz_review_453r4_02_class_operator_new_via_a_new_expression() {
    refused(
        "struct H { static void* operator new(decltype(sizeof 0)); }; H* u() { return new H; }",
    );
}

/// virtual member of an implicitly instantiated class template
#[test]
fn zz_review_453r4_03_virtual_member_of_an_implicitly_instantiated_class_template() {
    refused("template<class T> struct V { virtual int call(); }; int u() { V<int> v; return 0; }");
}

/// default argument
#[test]
fn zz_review_453r4_04_default_argument() {
    refused("int call(int); inline int g(int x = call(1)) { return x; } int u() { return g(); }");
}

/// non-type template argument
#[test]
fn zz_review_453r4_05_non_type_template_argument() {
    refused(
        "int call(int); template<int (*F)(int)> int run() { return F(1); } int u() { return run<&call>(); }",
    );
}

/// dependent call in an instantiated template
#[test]
fn zz_review_453r4_06_dependent_call_in_an_instantiated_template() {
    refused(
        "struct T {}; int call(T); template<class U> int t(U x) { return call(x); } int u() { return t(T{}); }",
    );
}

/// non-dependent call in an instantiated template
#[test]
fn zz_review_453r4_07_non_dependent_call_in_an_instantiated_template() {
    refused(
        "int call(int); template<class U> int t(U) { return call(1); } int u() { return t(1); }",
    );
}

/// conversion function
#[test]
fn zz_review_453r4_08_conversion_function() {
    refused("struct H { operator int() const; }; int u(H h) { return h; }");
}

/// overloaded operator
#[test]
fn zz_review_453r4_09_overloaded_operator() {
    refused("struct H {}; int operator+(H, H); int u() { return H{} + H{}; }");
}

/// implicit destructor at scope end
#[test]
fn zz_review_453r4_10_implicit_destructor_at_scope_end() {
    refused("struct H { ~H(); }; void u() { H h; }");
}

/// base constructor from an implicit derived constructor
#[test]
fn zz_review_453r4_11_base_constructor_from_an_implicit_derived_constructor() {
    refused("struct B { B(); }; struct D : B {}; void u() { D d; }");
}

/// inherited constructor
#[test]
fn zz_review_453r4_12_inherited_constructor() {
    refused("struct B { B(int); }; struct D : B { using B::B; }; void u() { D d(1); }");
}

/// default member initializer
#[test]
fn zz_review_453r4_13_default_member_initializer() {
    refused("int call(int); struct S { int x = call(1); }; int u() { S s; return s.x; }");
}

/// range-for begin/end
#[test]
fn zz_review_453r4_14_range_for_begin_end() {
    refused(
        "struct R {}; int* begin(R); int* end(R); int u(R r) { int n = 0; for (int x : r) n += x; return n; }",
    );
}

/// copy constructor for a by-value argument
#[test]
fn zz_review_453r4_15_copy_constructor_for_a_by_value_argument() {
    refused("struct H { H(); H(const H&); }; void take(H); void u(H& h) { take(h); }");
}

/// lambda body
#[test]
fn zz_review_453r4_16_lambda_body() {
    refused("int call(int); inline auto l = [] { return call(1); }; int u() { return l(); }");
}

/// friend found by ADL
#[test]
fn zz_review_453r4_17_friend_found_by_adl() {
    refused("struct H { friend int call(H); }; int u() { return call(H{}); }");
}

/// static member of a class template
#[test]
fn zz_review_453r4_18_static_member_of_a_class_template() {
    refused("template<class T> struct S { static int v; }; int u() { return S<int>::v; }");
}

/// reference binding in a global initializer
#[test]
fn zz_review_453r4_19_reference_binding_in_a_global_initializer() {
    refused("extern int value; int& r = value;");
}

/// structured binding get
#[test]
fn zz_review_453r4_20_structured_binding_get() {
    refused(
        "struct P {}; template<int I> int get(P); } namespace std { template<class> struct tuple_size; template<> struct tuple_size<legacy::P> { static constexpr int value = 1; }; template<decltype(sizeof 0), class> struct tuple_element; template<> struct tuple_element<0, legacy::P> { using type = int; }; } namespace legacy { int u() { auto [a] = P{}; return a; }",
    );
}
