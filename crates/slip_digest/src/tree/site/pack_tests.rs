//! Rule S condition 4. Test the instantiated definition, even for a pack
//! used only in a pattern, in an unused default, or behind an inclusion.
use std::collections::BTreeMap;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::{DeclNameView, OverloadedOperator};
use slip_kiln::kiln::ast::{Ast, DeclId};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};

use super::{PackHolders, pattern_origin};

/// Unique function names within each snippet. A constructor takes its
/// class name. Only a generic lambda has a specialised call operator in
/// the two inclusion fixtures that check the operator itself.
fn row(ast: &Ast, d: DeclId) -> Option<&str> {
    let node = ast.decls.get(d);
    if !node.kind().is_function() || !node.misc().is_definition() || pattern_origin(ast, d) == d {
        return None;
    }
    let name = if node.kind() == DeclKind::CXXConstructor {
        ast.decls.get(node.ctx()?).name()
    } else if matches!(
        ast.names.view(node.name()),
        DeclNameView::Operator(OverloadedOperator::Call)
    ) {
        ast.spec_info(d)?;
        return Some("operator()");
    } else {
        node.name()
    };
    Some(ast.symbols().as_str(name.as_ident()?))
}

/// Every named row must have at least one definition. Check all of them
/// and report every disagreement together so a missed row is visible even
/// when another row fails for the same reason.
fn matrix(std: &str, files: &[(&str, &str)], free: bool, unplaced: bool, names: &str) {
    let snippet = Snippet { files, main: "main.cpp", include: &[""], std };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let packs = PackHolders::of(p.ast);
        let mut answers = BTreeMap::<_, Vec<bool>>::new();
        for d in p.ast.decls.ids() {
            if let Some(name) = row(p.ast, d) {
                answers.entry(name).or_default().push(packs.pack_free(p.ast, d));
            }
        }
        if names.split_whitespace().any(|name| name == "operator()") {
            assert_eq!(answers.get("operator()").map(Vec::len), Some(2), "{answers:?}");
        }
        let wrong = names
            .split_whitespace()
            .filter(|&name| {
                !answers.get(name).is_some_and(|values| values.iter().all(|&v| v == free))
            })
            .collect::<Vec<_>>();
        assert!(wrong.is_empty(), "expected pack_free={free} for {wrong:?}, got {answers:?}");
        assert_eq!(packs.unplaced, unplaced, "{names}");
    })
    .expect("parse matrix");
}

#[test]
fn wp291_pack_missing_holder_refuses_plain_function() {
    let files = [("main.cpp", "template<class T> int plain(T t) { return t; } int n = plain(1);")];
    let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++17" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let d = p.ast.decls.ids().find(|&d| row(p.ast, d) == Some("plain")).unwrap();
        let mut packs = PackHolders::of(p.ast);
        assert!(packs.pack_free(p.ast, d));
        packs.seed_row(&mut Vec::new(), None);
        assert!(packs.unplaced);
        assert!(!packs.pack_free(p.ast, d));
    })
    .expect("parse");
}

#[test]
fn wp291_pack_lambda_in_head_refuses_whole_image() {
    for (name, definition) in [
        (
            "w1_own_head_default",
            "template<class U, int N = []<class... X>() { return 0; }()> int w1_own_head_default(U u) { return N; }",
        ),
        (
            "w1_head_in_head",
            "template<class U> int w1_head_in_head(U u, int d = []<int N = [](auto... w) { return 0; }(1)>() { return N; }()) { return d; }",
        ),
    ] {
        let source = format!(
            "{definition}
            template<class T> int plain(T t) {{ return t; }}
            int use() {{ return plain(2) + {name}(1); }}"
        );
        matrix("c++20", &[("main.cpp", &source)], false, true, &format!("plain {name}"));
    }
}

#[test]
fn wp291_pack_in_included_tail_and_fragment() {
    let source = r#"
template<class... T> int f10a(int a) {
#include "name-tail.inc"
template<class U> int f10b(U u) {
#include "decl-tail.inc"
template<class... T> int r4a(int a) {
    return a +
#include "fragment.inc"
    ;
}
template<class U> int r4b(U u) {
#include "decl.inc"
    return u;
}
int use() { return f10a<int,long>(1) + f10b(1) + r4a<int,long>(1) + r4b(1); }
"#;
    let files = [
        ("main.cpp", source),
        ("name-tail.inc", "return a + int(sizeof...(T));\n}\n"),
        ("decl-tail.inc", "return [](auto... v){return 0;}(u);\n}\n"),
        ("fragment.inc", "#include \"middle.inc\"\n"),
        ("middle.inc", "#include \"last.inc\"\n"),
        ("last.inc", "#define COUNT(X) int(sizeof...(X))\nCOUNT(T)\n"),
        ("decl.inc", "[](auto...) { return 0; }(1, 2);\n"),
    ];
    matrix("c++20", &files, false, false, "f10a f10b r4a r4b operator()");
}

#[test]
fn wp291_pack_prototype_parameters_and_declarations() {
    let source = r"
template<class...> struct list {};
struct K {};
void sink(int, long);
template<class... T> int p01_nested(int a, void (*cb)(void (*)(T...)) = nullptr) { return a; }
template<class... T> int p02_array(int a, int (*arr[2])(T...) = nullptr) { return a; }
template<class... T> int p03_memptr(int a, void (K::*pm)(T...) = nullptr) { return a; }
template<class... T> int p04_ref(int a, void (&r)(T...)) { return a; }
template<class... T> int p05_targ(int a, list<void(T...)> x = {}) { return a; }
template<class... T> auto p06_trailing(int a) -> void (*)(T...) { return nullptr; }
template<class... T> int p07_body_nested(int a) { void (*cb)(void (*)(T... p)) = nullptr; return a; }
template<class... T> int p08_named_inner(int a, void (*cb)(T... inner) = nullptr) { return a; }
template<class... T> int p09_fn_param(int a, void cb(T...)) { return a; }
template<class... T> int p10_defarg_cast(int a, int d = int(sizeof(void (*)(T...)))) { return a; }
template<class... T> int p11_lambda_param(int a) {
    return [](int x, void (*cb)(T...)) { return x; }(a, nullptr);
}
template<class... T> int p12_noexcept_proto(int a, void (*cb)() noexcept(sizeof...(T) > 0) = nullptr) { return a; }
template<class... T> int alias_proto() { using F = int(T... p); return sizeof(F *); }
template<class... T> int targ_proto() { list<int(T... p)> x; return sizeof(x); }
template<class... T> int sizeof_proto() { return int(sizeof(int (*)(T... p))); }
template<class... T> void cast_proto() { (void)static_cast<int (*)(T... p)>(nullptr); }
template<class... T> int group() { list<T...> x, y; return 0; }
template<class... T> int fwd(int a, int b = int(sizeof...(T)));
template<class... T> int fwd(int a, int b) { return a+b; }
template<class... T> int sibling_fold(T... ts) { return (0 - ... - ts); }
template<class... T> int unary_fold(T... ts) { return (... + ts); }
template<class... T> int empty(T... ts) { return 0; }
template<class... T, class... U> int other_size(list<T...>, list<U...>) { return sizeof...(T); }
template<class... T> struct C {
    int m;
    C(int n) : m(sizeof...(T)) {}
    int member_type() { return [] { list<T...> l; return 1; }(); }
};
struct Base { int x; };
template<class... T> struct WithUsing {
    int using_decl() { struct Inner : T... { using T::x...; }; return 0; }
};
template<class... T> struct ool { int outside(); };
template<class... T> int ool<T...>::outside() { return 0; }
template<class... T> struct Outer { template<class U> struct Inner { int twice(); }; };
template<class... T> template<class U> int Outer<T...>::Inner<U>::twice() { return 0; }
#define COUNT(X) int(sizeof...(X))
#define NAMES_T int(sizeof...(T))
template<class... T> int macro_arg() { return COUNT(T); }
template<class... T> int macro_body() { return NAMES_T; }
template<class... T> int block_fn() { void local(T...); return 0; }
template<class... T> int extern_var() { extern list<T...> ev; return 0; }
template<class... T> int in_enum() { enum { N = sizeof...(T) }; return N; }
template<class... T> int in_assert() { static_assert(sizeof...(T) >= 0); return 1; }
template<class... T> int in_alias() { using Items = list<T...>; return 1; }
template<class... T> int local_field() { struct L { list<T...> x; }; return 1; }
template<class... T> int nested_local() { struct L { struct M { int h() { return sizeof...(T); } }; }; return 1; }
template<class... T> int handler() { try {} catch (list<T...>&) {} return 0; }
template<class... T> int alignment() { alignas(T...) char buf[64]; return 1; }
template<class... T> struct TryCtor {
    int m;
    TryCtor(int a) try : m(sizeof...(T)) {} catch (list<T...>&) {}
};
template<class... T> struct BaseCtor : list<T>... { BaseCtor() : list<T>()... {} };
template<class... T> int allocation() { auto *p = new list<T...>(); delete p; return sizeof(list<T...>); }
template<class... T> int constexpr_if() { if constexpr (sizeof...(T) > 1) return 2; return 0; }
template<class... T> int static_local() { static int k = sizeof...(T); return k; }
template<class... T> int thread_local_var() { thread_local int k = sizeof...(T); return k; }
template<class... T> int condition() { if (int y = sizeof...(T); y) return 1; return 0; }
template<class... T> int repeated() { return int(sizeof...(T)) + int(sizeof...(T)); }
void use() {
    TryCtor<int> tc(1); BaseCtor<int,long> bc; allocation<int>(); constexpr_if<int>(); static_local<int>();
    thread_local_var<int>(); condition<int>(); repeated<int>();
    p01_nested<int,long>(1); p02_array<int,long>(1); p03_memptr<int,long>(1);
    p04_ref<int,long>(1,sink); p05_targ<int,long>(1); p06_trailing<int,long>(1);
    p07_body_nested<int,long>(1); p08_named_inner<int,long>(1); p09_fn_param<int,long>(1,sink);
    p10_defarg_cast<int,long>(1); p11_lambda_param<int,long>(1); p12_noexcept_proto<int,long>(1);
    alias_proto<int>(); targ_proto<int>(); sizeof_proto<int>(); cast_proto<int>();
    group<int>(); fwd<int,long>(1); sibling_fold(1,2); unary_fold(1,2); empty();
    other_size(list<int>{},list<char>{}); C<int> c(1); c.member_type();
    WithUsing<Base>{}.using_decl(); ool<int>{}.outside(); Outer<int>::Inner<int>{}.twice();
    macro_arg<int>(); macro_body<int>(); block_fn<int>(); extern_var<int>(); in_enum<int>();
    in_assert<int>(); in_alias<int>(); local_field<int>(); nested_local<int>(); handler<int>(); alignment<int>();
}
";
    matrix("c++17", &[("main.cpp", source)], false, false,
        "p01_nested p02_array p03_memptr p04_ref p05_targ p06_trailing p07_body_nested
         p08_named_inner p09_fn_param p10_defarg_cast p11_lambda_param p12_noexcept_proto
         alias_proto targ_proto sizeof_proto cast_proto group fwd sibling_fold unary_fold empty
         other_size C member_type using_decl outside twice macro_arg macro_body block_fn extern_var
         in_enum in_assert in_alias local_field nested_local handler alignment TryCtor BaseCtor allocation
         constexpr_if static_local thread_local_var condition repeated");
}

#[test]
fn wp291_pack_signatures_nested_heads_and_captures() {
    let source = r"
template<class...> struct list {};
template<int...> struct ints {};
template<class C> concept Any = true;
template<class... T> requires (sizeof...(T) > 0) int constrained(int a) { return a; }
template<class... T, int N = sizeof...(T)> int defarg_names(int a) { return a; }
template<class... T, list<T...>* P = nullptr> int param_type(int a) { return a; }
template<class... T> list<T...>* leading(int a) { return nullptr; }
template<class... T> auto trailing(int a) -> list<T...>* { return nullptr; }
template<class... T> int noex(int a) noexcept(sizeof...(T) > 0) { return a; }
template<class... T> int defarg(int a, int b = sizeof...(T)) { return a + b; }
template<class... T> int trail_req(int a) requires (sizeof...(T) > 0) { return a; }
template<class... T> int req_param(int a) { bool b = requires(T... ts) { 1; }; return a; }
template<class... T> int req_expr(int a) { return requires { sizeof...(T); }; }
template<class U> int defarg_name(U u, int d = [](auto... w) { return int(sizeof...(w)); }(1)) { return 1; }
template<class U> int defarg_head_unused(U u, int d = []<class... X>() { return 0; }()) { return 1; }
template<class U> int defarg_ttp_unused(U u, int d = sizeof([]<template<class...> class TT>() {return 0;})) { return 1; }
template<class U> int w1_ttp(U u, int d = []<template<class...> class TT>() { return 0; }()) { return 1; }
template<class U> int w1_defarg_constrained(U u, int d = []<Any... X>() { return 0; }()) { return d; }
template<class U> auto w1_trailing(U u) -> decltype([]<class... X>() { return 0; }()) { return 1; }
template<class U> int w1_noexcept(U u) noexcept(noexcept([]<class... X>() { return 0; }())) { return 1; }
template<class U> int deep_ttp(U u, int d = sizeof([]<template<template<class...> class> class TT>() { return 0; })) { return 1; }
template<class U> int nested_default(U u, int d = [] { return [](auto... args) { return 0; }(1); }()) { return d; }
template<class U> int prior_lambda(U u, int d = [](auto... v) { return 0; }(1));
template<class U> int prior_lambda(U u, int d) { return d; }
template<class U> int unnamed_lambda_head(U u) { return []<class...>() { return 0; }(); }
template<class U> int nttp_head(U u) { return []<int... I>() { return 0; }(); }
template<class U> int unnamed_param(U u) { return [](auto...) { return 0; }(1, 2); }
template<class U> int local_fn(U u) {
    struct L { static int f(int a) { return [](auto... w) { return 0; }(a); } };
    return L::f(1);
}
template<class U> int lambda_type(U u) { list<decltype([](auto... w) {return 0;})> x; return 0; }
template<class U> int lambda_cond(U u) { if (auto l = [](auto... w) { return 1; }; l(1)) return 2; return 0; }
template<class U> int lambda_req(U u) requires requires { [](auto... w) { return 0; }; } { return 0; }
int abbreviated(auto... v) { return 0; }
template<class... T> int nested_lambda() { return [] { return [] { return sizeof...(T); }(); }(); }
template<class... T> int captured_type() { return [] { list<T...> l; return 1; }(); }
template<int... X> int captured_nttp() { return [] { ints<X...> l; return 1; }(); }
template<class... T> int copy_capture(T... ts) { return [ts...] { return 1; }(); }
template<class... T> int ref_capture(T... ts) { return [&ts...] { return 1; }(); }
template<class... T> int init_copy(T... ts) { return [...xs = ts] { return (0 + ... + xs); }(); }
template<class... T> int init_ref(T... ts) { return [&...xs = ts] { return (0 + ... + xs); }(); }
template<class... T> int implicit_copy(T... ts) { return [=] { return (0 + ... + ts); }(); }
template<class... T> int implicit_ref(T... ts) { return [&] { return (0 + ... + ts); }(); }
template<class... T> int outer_only(T... ts) { return [ts...] { return [] { return 0; }(); }(); }
template<class... T> int inner_capture(T... ts) { return [n = [&] { return sizeof...(ts); }()] { return n; }(); }
template<class... T> int capture_type(T... ts) { return [&] { list<decltype(ts)...> l; return 1; }(); }
template<class... T> int lambda_param(T... ts) { return [](T... xs) { return 1; }(ts...); }
// No parameter pack on these members. The only pack name is inside a lambda.
template<class... T> struct Holder {
    int member_init() { return [n = sizeof...(T)] { return n; }(); }
    int member_nested() { return [] { return [n = sizeof...(T)] { return n; }(); }(); }
    int member_type_only() { return [](int n){ list<T...> l; return n; }(0); }
    int member_param() { return [](list<T...>*) { return 0; }(nullptr); }
    int member_default() { return [](int n = sizeof...(T)) { return n; }(); }
    int member_unevaluated() { return sizeof([] { return sizeof...(T); }); }
};
template<class... T> int lambda_in_fold(T... ts) { return (0 + ... + [&] { return int(ts); }()); }
template<class... T> int sibling_lambda(T... ts) { return [](auto... v) { return (0 + ... + int(v)); }(ts...); }
template<class... T> int nsdmi() { struct L { int f = [] { return sizeof...(T); }(); }; return 0; }
template<class... T> int local_static() { struct L { static int g() { return sizeof...(T); } }; return L::g(); }
template<class... T> int decltype_lambda() { decltype([](T... t) { return 0; }) x; return 0; }
template<class... T> int new_lambda_body() { return [](int) { return int(sizeof...(T)); }(1); }
template<class... T> int lambda_return() { return [](int q) -> decltype(sizeof...(T)) { return 0; }(1); }
template<class... T> int lambda_noex() { return [](int q) noexcept(sizeof...(T) > 0) { return q; }(1); }
template<class... T> int lambda_default() { return [](int q = sizeof...(T)) { return q; }(); }
void use() {
    deep_ttp(1,2); nested_default(1,2); prior_lambda(1,2); local_static<int>(); decltype_lambda<int>(); new_lambda_body<int>();
    constrained<int>(1); defarg_names<int>(1); param_type<int>(1); leading<int>(1); trailing<int>(1);
    noex<int>(1); defarg<int>(1); trail_req<int>(1); req_param<int>(1); req_expr<int>(1);
    defarg_name(1,2); defarg_head_unused(1,2); defarg_ttp_unused(1,2); w1_ttp(1,2);
    w1_defarg_constrained(1); w1_trailing(1); w1_noexcept(1); unnamed_lambda_head(1); nttp_head(1);
    unnamed_param(1); local_fn(1); lambda_type(1); lambda_cond(1); lambda_req(1); abbreviated(1,2);
    nested_lambda<int>(); captured_type<int>(); captured_nttp<1,2>(); copy_capture(1,2); ref_capture(1,2);
    init_copy(1,2); init_ref(1,2); implicit_copy(1,2); implicit_ref(1,2);
    outer_only(1,2); inner_capture(1,2); capture_type(1,2); lambda_param(1,2);
    Holder<int,long> h;
    h.member_init(); h.member_nested(); h.member_type_only(); h.member_param();
    h.member_default(); h.member_unevaluated();
    lambda_in_fold(1,2); sibling_lambda(1,2); nsdmi<int>(); lambda_return<int>(); lambda_noex<int>(); lambda_default<int>();
}
";
    matrix("c++20", &[("main.cpp", source)], false, false,
        "constrained defarg_names param_type leading trailing noex defarg trail_req req_param req_expr
         defarg_name defarg_head_unused defarg_ttp_unused w1_ttp w1_defarg_constrained w1_trailing
         w1_noexcept unnamed_lambda_head nttp_head unnamed_param local_fn lambda_type lambda_cond
         lambda_req abbreviated nested_lambda captured_type captured_nttp copy_capture ref_capture init_copy
         init_ref implicit_copy implicit_ref outer_only inner_capture capture_type lambda_param
         member_init member_nested member_type_only member_param member_default member_unevaluated lambda_in_fold
         sibling_lambda nsdmi lambda_return lambda_noex lambda_default deep_ttp nested_default prior_lambda
         local_static decltype_lambda new_lambda_body");
}

#[test]
fn wp291_pack_bindings_and_pack_indexing() {
    let source = r"
template<class...> struct list {};
struct Pair { int a, b; };
struct Index { static constexpr int value = 1; };
constexpr int site(int a, int b) { return a-b+1; }
template<class U> int bind_unused(U u) { Pair p{1,2}; auto [first,...rest] = p; return first; }
template<class U> int bind_type(U u) { auto [...xs] = u; list<decltype(xs)...> l; return 0; }
template<class U> int bind_sibling(U u) {
    auto [...xs] = u;
    return [&] { list<decltype(xs)...> l; return 1; }();
}
template<class U> int bind_expression(U u) { auto [...xs] = u; return site(xs...); }
template<class U> int bind_lambda(U u) { return [&] { auto [a,...rest] = u; return a; }(); }
template<class U> int bind_index(U u) { auto [...xs] = u; return site(1,2) + xs...[0]; }
template<class U> int bind_copy(U u) { auto [...xs] = u; return [=] { return xs...[0]; }(); }
template<class U> int bind_ref(U u) { auto [...xs] = u; return [&] { return xs...[0]; }(); }
template<class U> int bind_inside(U u) {
    auto [...xs] = u;
    return [&](int a, int b) { return site(a,b) + xs...[0]; }(1,2);
}
template<class U> int bind_range(U (&qs)[2]) { int n = 0; for (auto [...xs] : qs) n += xs...[0]; return n; }
template<class... T> int param_index(T... ts) { return site(1,2) + ts...[0]; }
template<class... T> int other_statement(T... ts) { int n = ts...[0]; return site(1,2) + n; }
template<int... xs> int nttp_index() { return xs...[1]; }
template<class... T> int type_index() { using First = T...[0]; return sizeof(First); }
template<class... T> int generic_index(T... ts) {
    return [&](auto i) { return ts...[decltype(i)::value]; }(Index{});
}
template<class... T> int same_lambda(T... ts) { return [&] { return site(1,2) + ts...[0]; }(); }
template<class... T> int inside_index(T... ts) { return ts...[[](int a,int b) { return site(a,b); }(0,0)]; }
template<class... T> int nested_capture(T... ts) { return [&] { return [&] { return ts...[0]; }(); }(); }
int abbrev_index(auto... ts) { return ts...[0]; }
struct S {
    template<class... T> int member_index(T... ts) { return site(1,2) + ts...[0]; }
};
struct Ctor { int m; template<class... T> Ctor(T... ts) : m(ts...[0]) {} };
template<class... T> int query_type(T... ts) {
    return int(sizeof...(T)) + [](int a,int b){ list<T...> l; return site(a,b); }(1,2);
}
template<class... T> int index_type(T... ts) {
    return int(sizeof(ts...[0])) + [](int a,int b){ list<T...> l; return site(a,b); }(1,2);
}
void use() {
    Pair p{1,2}, qs[2] = {{1,2},{3,4}};
    bind_unused(1); bind_type(p); bind_sibling(p); bind_expression(p); bind_lambda(p);
    bind_index(p); bind_copy(p); bind_ref(p); bind_inside(p); bind_range(qs);
    param_index(1,2); other_statement(1,2); nttp_index<1,2>(); type_index<int,long>();
    generic_index(1,2); same_lambda(1,2); inside_index(1,2); nested_capture(1,2); abbrev_index(1,2);
    S{}.member_index(1,2); Ctor c(1,2); query_type(1,2); index_type(1,2);
}
";
    matrix("c++26", &[("main.cpp", source)], false, false,
        "bind_unused bind_type bind_sibling bind_expression bind_lambda bind_index bind_copy bind_ref
         bind_inside bind_range param_index other_statement nttp_index type_index generic_index same_lambda
         inside_index nested_capture abbrev_index member_index Ctor query_type index_type");
}

#[test]
fn wp291_pack_free_controls() {
    let source = r#"
template<class...> struct list {};
template<class... T> int head(int a) { return a; }
template<class... T> int headdef(int a, int b = 3);
template<class... T> int headdef(int a, int b) { return a + b; }
template<class... T> struct box { int in_class(int a) { return a; } };
template<class... T> struct sibling {
    int beside_variadic(int a) { return a; }
    int other(T... ts) { return sizeof...(ts); }
};
template<class... T> struct alias {
    using items = list<T...>;
    int uses_alias(int a) { items l; return a; }
};
template<class U> struct Spec;
template<class... T> struct Spec<list<T...>> { int partial(int a) { return a; } };
template<class U> struct HasPartial {
    template<class A, class B = void> struct In {};
    template<class... X> struct In<list<X...>> {};
    int beside_partial(int a) { return a; }
};
template<class U> struct HasFriend {
    template<class... X> friend int fr(X... x);
    int beside_friend(int a) { return a; }
};
template<class U> struct Defaults {
    int x = [](auto... w) { return 0; }(1);
    int beside_initializer(int a) { return a; }
};
template<class... T> struct mt {
    template<class U> int each(U u) { return u; }
    template<class... V> int var(V... v) { return 0; }
};
template<class T> struct member { int get() { return 1; } T t; };
template<class T> int generic(T t) {
    int r = [](int a, int b) { return a + b; }(1, 2);
    return r + [](auto v) { return v; }(0);
}
template<class... T> int fragment(int a) {
    return a +
#include "ordinary.inc"
    ;
}
template<class U> int clean_with_local(U u) {
    struct L { int local_member(int a) { return a; } };
    return L{}.local_member(1);
}
template<class U> int k4_clean(U u) { return 1; }
template<class T, T... v> struct seq {};
template<class U> int uses_builtin(U u) {
    __make_integer_seq<seq, int, 3> s;
    __type_pack_element<0, int, long> x = 0;
    return x;
}
template<class U> int ordinary_binding(U u) { auto [a,b] = u; return a+b; }
struct Pair { int a,b; };
void use() {
    head<int,long>(1); headdef<int>(1); box<int>{}.in_class(1); sibling<int>{}.beside_variadic(1);
    alias<int>{}.uses_alias(1); Spec<list<int>>{}.partial(1); HasPartial<int>{}.beside_partial(1);
    HasFriend<int>{}.beside_friend(1); Defaults<int>{}.beside_initializer(1);
    mt<int>{}.each(1); member<int>{}.get(); generic(1); fragment<int>(1);
    clean_with_local(1); k4_clean(1); uses_builtin(1); ordinary_binding(Pair{1,2});
}
"#;
    let files = [("main.cpp", source), ("ordinary.inc", "int(sizeof(int))\n")];
    matrix("c++20", &files, true, false,
        "head headdef in_class beside_variadic uses_alias partial beside_partial beside_friend
         beside_initializer each get generic fragment clean_with_local local_member k4_clean uses_builtin
         ordinary_binding");
}

/// The nested pack is unnamed. No use in the argument list produces a
/// pack reference, and the primary template declares no pack.
#[test]
fn wp291_pack_declared_only_in_partial_head() {
    let source = r"
template<class U> struct Outer {
    template<class A> struct Inner {};
    template<template<class...> class X> struct Inner<X<int>> {};
};
Outer<int> object;
";
    let snippet =
        Snippet { files: &[("main.cpp", source)], main: "main.cpp", include: &[""], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let ast = p.ast;
        let packs = PackHolders::of(ast);
        assert!(!packs.unplaced);
        let outer = ast
            .decls
            .ids()
            .find(|&d| {
                let n = ast.decls.get(d);
                n.kind() == DeclKind::CXXRecord
                    && n.misc().is_definition()
                    && n.name().as_ident().is_some_and(|s| ast.symbols().as_str(s) == "Outer")
                    && pattern_origin(ast, d) != d
            })
            .expect("instantiated Outer");
        assert!(!packs.pack_free(ast, outer));
    })
    .expect("parse");
}

/// A synthetic missing edge, distinct from a missing written-row holder.
/// The declaration itself is a pack, but its walk stops below the unit.
#[test]
fn wp291_pack_walk_ending_below_unit_is_unplaced() {
    use slip_kiln::kiln::ast::QualType;
    use slip_kiln::kiln::ast::decl::{DeclFlags, DeclMisc, NewDecl, ParamData, Payload};
    use slip_kiln::kiln::ast::names::DeclName;
    use slip_kiln::kiln::ast::types::TypeContext;
    use slip_kiln::kiln::source::Loc;
    use slip_kiln::kiln::source::symbol::Interner;
    use std::sync::Arc;

    let mut ast = Ast::new(Arc::new(Interner::new()), TypeContext::default());
    assert!(!PackHolders::of(&ast).unplaced);
    let ty = ast.types.pack_expansion(QualType::INT, None);
    let orphan = ast.decls.push(
        NewDecl {
            kind: DeclKind::ParmVar,
            flags: DeclFlags::default(),
            misc: DeclMisc::default(),
            name: DeclName::EMPTY,
            ctx: None,
            loc: Loc::INVALID,
            ty: Some(ty),
        },
        Payload::Param(ParamData {
            default_arg: None,
            original_ty: None,
            index: 0,
            flags: ParamData::PACK,
        }),
    );
    let packs = PackHolders::of(&ast);
    assert!(packs.holders.contains(&orphan));
    assert!(packs.unplaced);
}

/// Kiln request for an instantiated closure and call operator link to the
/// written pattern. Until that link exists the outer function is a holder
/// but the rebuilt operator template is distinct from the written one.
/// Rule S must still refuse the site independently in `site_place`.
#[test]
fn wp291_generic_call_operator_naming_the_enclosing_pack() {
    for lambda in [
        "[](auto v) { return int(sizeof...(T)) + v; }(1)",
        "[]<int N = int(sizeof...(T))>() { return N; }()",
    ] {
        let source = format!(
            "template<class... T> int each() {{ return {lambda}; }}
             int use() {{ return each<int, long>(); }}"
        );
        let files = [("main.cpp", source.as_str())];
        let snippet = Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let packs = PackHolders::of(p.ast);
            assert!(!packs.unplaced);
            for (name, free) in [("each", false), ("operator()", true)] {
                let answers: Vec<_> = p
                    .ast
                    .decls
                    .ids()
                    .filter(|&d| row(p.ast, d) == Some(name))
                    .map(|d| packs.pack_free(p.ast, d))
                    .collect();
                assert_eq!(answers, [free], "{lambda}: {name}");
            }
        })
        .expect("parse");
    }
}
