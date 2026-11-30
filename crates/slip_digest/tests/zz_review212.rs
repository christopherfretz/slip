//! Review of WP-212 (independent reviewer probes). Not part of the product.

use std::collections::BTreeMap;

use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::RuleTable;

#[derive(Clone, Debug)]
struct Row {
    class: GroupClass,
    key: Digest,
    digest: Digest,
    flags: u64,
    name: String,
}

fn side(src: &str, std: &str, defines: &[&str], reach_net: bool) -> Vec<Row> {
    let files = [("main.cpp", src)];
    let snippet =
        slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std };
    let extra = slip_kiln::snippet::Extra { defines, ..Default::default() };
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}", p.diagnostics);
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let rules = RuleTable::empty();
        let opts = Options {
            rules: &rules,
            read_only: ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net,
            owned_lists: false,
        };
        let out = slip_digest::digest(&input, &opts);
        let names: BTreeMap<Digest, String> = out.names.into_iter().collect();
        let mut rows = Vec::new();
        for g in out.digests.groups {
            for u in g.units.into_iter().flatten() {
                let name = names.get(&u.key).cloned().unwrap_or_default();
                rows.push(Row { class: g.class, key: u.key, digest: u.digest, flags: u.flags, name });
            }
        }
        rows
    })
    .expect("snippet parses")
}

/// Distinct keys sharing one printed name within one side.
fn collisions(rows: &[Row]) -> Vec<String> {
    let mut by: BTreeMap<&str, Vec<Digest>> = BTreeMap::new();
    for r in rows {
        let v = by.entry(r.name.as_str()).or_default();
        if !v.contains(&r.key) {
            v.push(r.key);
        }
    }
    by.into_iter().filter(|(_, v)| v.len() > 1).map(|(n, _)| n.to_string()).collect()
}

#[derive(Debug, Default)]
struct Diff {
    removed: Vec<String>,
    added: Vec<String>,
    changed: Vec<String>,
    coll_a: Vec<String>,
    coll_b: Vec<String>,
}

fn diff_std(src: &str, std: &str, reach_net: bool) -> Diff {
    let a = side(src, std, &[], reach_net);
    let b = side(src, std, &["B=1"], reach_net);
    let ma: BTreeMap<Digest, &Row> = a.iter().map(|r| (r.key, r)).collect();
    let mb: BTreeMap<Digest, &Row> = b.iter().map(|r| (r.key, r)).collect();
    let mut d = Diff { coll_a: collisions(&a), coll_b: collisions(&b), ..Diff::default() };
    for (k, r) in &ma {
        match mb.get(k) {
            None => d.removed.push(r.name.clone()),
            Some(o) if o.digest != r.digest => d.changed.push(r.name.clone()),
            Some(_) => {}
        }
    }
    for (k, r) in &mb {
        if !ma.contains_key(k) {
            d.added.push(r.name.clone());
        }
    }
    d
}

fn diff(src: &str) -> Diff {
    diff_std(src, "c++20", false)
}

fn show(label: &str, d: &Diff) {
    eprintln!("=== {label}\n  removed {:?}\n  added {:?}\n  changed {:?}\n  coll_a {:?}\n  coll_b {:?}", d.removed, d.added, d.changed, d.coll_a, d.coll_b);
}

/// Asserts the specialisation with `a_name` on A and `b_name` on B are different keys.
fn assert_spec_differs(label: &str, d: &Diff, a_name: &str, b_name: &str) {
    show(label, d);
    assert!(d.removed.iter().any(|n| n == a_name), "{label}: `{a_name}` not removed: {d:#?}");
    assert!(d.added.iter().any(|n| n == b_name), "{label}: `{b_name}` not added: {d:#?}");
    assert!(d.coll_a.is_empty() && d.coll_b.is_empty(), "{label}: name collisions {d:#?}");
}

fn assert_equal(label: &str, d: &Diff) {
    show(label, d);
    assert!(
        d.removed.is_empty() && d.added.is_empty() && d.changed.is_empty(),
        "{label}: expected equal: {d:#?}"
    );
}

fn one(src: &str, std: &str) -> Vec<Row> {
    side(src, std, &[], false)
}

fn names_of(rows: &[Row]) -> Vec<String> {
    let mut v: Vec<String> =
        rows.iter().filter(|r| r.class == GroupClass::Declared).map(|r| r.name.clone()).collect();
    v.sort();
    v.dedup();
    v
}

// ---------------------------------------------------------------- Q1 keys

#[test]
fn q1_w1_explicit_instantiation() {
    let src = r"
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (*p)(int)> int ei() { return 0; }
template int ei<f>();
";
    assert_spec_differs("w1", &diff(src), "ei<&(void f<int>(int))>()", "ei<&f(int)>()");
}

#[test]
fn q1_overloaded_call_operator_member_pointer() {
    let src = r"
struct C {
    template <class U> void operator()(U) {}
#ifdef B
    void operator()(int) {}
#endif
};
template <void (C::*p)(int)> struct S {};
void use(S<&C::operator()>) {}
";
    let d = diff(src);
    assert_spec_differs(
        "op()",
        &d,
        "S<&(void C::operator()<int>(int))>",
        "S<&C::operator()(int)>",
    );
}

#[test]
fn q1_anonymous_vs_named_namespace() {
    let src = r"
#ifdef B
namespace { void f(int) {} }
#else
namespace n { void f(int) {} }
using n::f;
#endif
template <void (*p)(int)> struct S {};
void use(S<&f>) {}
";
    let d = diff(src);
    assert_spec_differs("anon-ns", &d, "S<&n::f(int)>", "S<&(anonymous namespace)::f(int)>");
}

#[test]
fn q1_extern_c_two_namespaces_vs_extern_cxx() {
    let src = r#"
namespace a { extern "C" void f(int); }
#ifdef B
namespace b { extern "C++" void f(int) {} }
#else
namespace b { extern "C" void f(int); }
extern "C" void f(int) {}
#endif
template <void (*p)(int)> struct S {};
void use(S<&b::f>) {}
"#;
    let d = diff(src);
    show("extern-c", &d);
    assert!(d.removed.iter().any(|n| n.starts_with("S<")), "{d:#?}");
    assert!(d.added.iter().any(|n| n.starts_with("S<")), "{d:#?}");
    assert!(d.coll_a.is_empty() && d.coll_b.is_empty(), "{d:#?}");
}

#[test]
fn q1_extern_c_first_decl_order_only() {
    // Only the order of two redeclarations of one extern "C" entity changes.
    let src = r#"
#ifdef B
namespace b { extern "C" void f(int); }
namespace a { extern "C" void f(int); }
#else
namespace a { extern "C" void f(int); }
namespace b { extern "C" void f(int); }
#endif
template <void (*p)(int)> struct S {};
void use(S<&b::f>) {}
"#;
    let d = diff(src);
    show("extern-c-order", &d);
}

#[test]
fn q1_lambda_conversion_to_function_pointer() {
    let src = r"
inline constexpr auto l1 = [](int) {};
inline constexpr auto l2 = [](int) {};
template <void (*p)(int)> struct S {};
#ifdef B
void use(S<+l2>) {}
#else
void use(S<+l1>) {}
#endif
";
    let d = diff(src);
    show("lambda", &d);
    assert!(d.removed.iter().any(|n| n.starts_with("S<")), "{d:#?}");
    assert!(d.added.iter().any(|n| n.starts_with("S<")), "{d:#?}");
}

#[test]
fn q1_lambda_conversion_names_unique_in_one_tu() {
    let src = r"
inline constexpr auto l1 = [](int) {};
inline constexpr auto l2 = [](int) {};
template <void (*p)(int)> struct S {};
void use1(S<+l1>) {}
void use2(S<+l2>) {}
";
    let rows = one(src, "c++20");
    eprintln!("lambda one-tu names {:#?}", names_of(&rows));
    assert!(collisions(&rows).is_empty(), "{:?}", collisions(&rows));
}

#[test]
fn q1_static_member_vs_free_function() {
    let src = r"
template <void (*p)(int)> struct S {};
void f(int) {}
struct C {
#ifdef B
    static void f(int) {}
#endif
    void use(S<&f>) {}
};
";
    assert_spec_differs("static-member", &diff(src), "S<&f(int)>", "S<&C::f(int)>");
}

#[test]
fn q1_subobject_pointers() {
    let src = r"
struct P { int a; int b; } s;
union U { int a; int b; } u;
int arr[4];
template <auto p> struct S {};
#ifdef B
void use1(S<&s.b>) {}
void use2(S<&u.b>) {}
void use3(S<&arr[2]>) {}
void use4(S<arr + 4>) {}
#else
void use1(S<&s.a>) {}
void use2(S<&u.a>) {}
void use3(S<&arr[1]>) {}
void use4(S<&arr[3]>) {}
#endif
";
    let d = diff(src);
    show("subobject", &d);
    for u in ["use1", "use2", "use3", "use4"] {
        assert!(d.removed.iter().any(|n| n.starts_with(u)), "{u}: {d:#?}");
        assert!(d.added.iter().any(|n| n.starts_with(u)), "{u}: {d:#?}");
    }
    assert!(d.coll_a.is_empty() && d.coll_b.is_empty(), "{d:#?}");
}

#[test]
fn q1_subobject_names_unique_in_one_tu() {
    let src = r"
struct P { int a; int b; } s;
union U { int a; int b; } u;
int arr[4];
template <auto p> struct S {};
void use(S<&s.a>) {}
void use(S<&s.b>) {}
void use(S<&u.a>) {}
void use(S<&u.b>) {}
void use(S<&arr[1]>) {}
void use(S<&arr[2]>) {}
void use(S<arr + 4>) {}
void use(S<&s>) {}
";
    let rows = one(src, "c++20");
    eprintln!("subobject names {:#?}", names_of(&rows));
    assert!(collisions(&rows).is_empty(), "{:?}", collisions(&rows));
}

#[test]
fn q1_pointer_type_differs_same_referent_names() {
    // clang: ei<&f> and ei<(void(*)(int))&f> are two specialisations
    // (_Z2eiITnDaXadL_Z1fiEEEiv vs _Z2eiITnDaXcvPFviEadL_Z1fiEEEiv).
    let src = r"
void f(int) noexcept {}
int x;
template <auto p> int ei() { return 0; }
template int ei<&f>();
template int ei<static_cast<void (*)(int)>(&f)>();
template int ei<&x>();
template int ei<static_cast<const int*>(&x)>();
template int ei<static_cast<const void*>(&x)>();
";
    let rows = one(src, "c++20");
    eprintln!("ptr-type names {:#?}", names_of(&rows));
    let keys: std::collections::BTreeSet<Digest> = rows
        .iter()
        .filter(|r| r.class == GroupClass::Declared && r.name.starts_with("ei<"))
        .map(|r| r.key)
        .collect();
    assert_eq!(keys.len(), 5, "five specialisations, five keys");
    assert!(collisions(&rows).is_empty(), "{:?}", collisions(&rows));
}

#[test]
fn q1_tpo_equal_value_different_type() {
    let src = r"
struct X { int i; };
struct Y { int i; };
template <auto V> struct H { static constexpr const auto* p = &V; };
template <const void* p> struct S {};
#ifdef B
void use(S<static_cast<const void*>(H<Y{1}>::p)>) {}
#else
void use(S<static_cast<const void*>(H<X{1}>::p)>) {}
#endif
";
    let d = diff(src);
    show("tpo-type", &d);
    assert!(d.removed.iter().any(|n| n.starts_with("S<")), "{d:#?}");
    assert!(d.added.iter().any(|n| n.starts_with("S<")), "{d:#?}");
    assert!(d.coll_a.is_empty() && d.coll_b.is_empty(), "{d:#?}");
}

#[test]
fn q1_tpo_names_unique_in_one_tu() {
    let src = r"
struct X { int i; };
struct Y { int i; };
template <auto V> struct H { static constexpr const auto* p = &V; };
template <const void* p> struct S {};
template <auto p> struct T {};
void use(S<static_cast<const void*>(H<X{1}>::p)>) {}
void use(S<static_cast<const void*>(H<Y{1}>::p)>) {}
void use(T<H<X{1}>::p>) {}
void use(T<H<Y{1}>::p>) {}
";
    let rows = one(src, "c++20");
    eprintln!("tpo names {:#?}", names_of(&rows));
    let c: Vec<String> =
        collisions(&rows).into_iter().filter(|n| n != "<template_param_object>").collect();
    assert!(c.is_empty(), "{c:?}");
}

#[test]
fn q1_variable_template_nttp() {
    let src = r"
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (*p)(int)> int vt = 0;
int* use() { return &vt<f>; }
";
    let d = diff(src);
    show("var-tmpl", &d);
    assert!(d.removed.iter().any(|n| n.starts_with("vt<")), "{d:#?}");
    assert!(d.added.iter().any(|n| n.starts_with("vt<")), "{d:#?}");
}

#[test]
fn q1_alias_template_nttp() {
    let src = r"
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (*p)(int)> struct S {};
template <void (*p)(int)> using A = S<p>;
void use(A<f>) {}
";
    assert_spec_differs("alias-tmpl", &diff(src), "S<&(void f<int>(int))>", "S<&f(int)>");
}

#[test]
fn q1_concept_id_nttp() {
    let src = r"
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (*p)(int)> concept Cn = p != nullptr;
template <class T> requires Cn<f> void g(T) {}
void h() { g(1); }
";
    let d = diff(src);
    show("concept-id", &d);
    // Same template `g` (same key); its digest changes because `Cn<f>` now
    // names another `f`.
    assert!(d.changed.iter().any(|n| n.contains("void g(")), "{d:#?}");
}

#[test]
fn q1_dependent_arg_in_instantiated_primary() {
    let src = r"
struct P {
    template <class U> static void f(U) {}
#ifdef B
    static void f(int) {}
#endif
};
template <void (*p)(int)> int ei() { return 0; }
template <class T> struct X {
    using Y = decltype(ei<&T::f>());
    int g() { return ei<&T::f>(); }
};
template struct X<P>;
";
    let d = diff(src);
    show("dependent", &d);
    assert!(d.removed.iter().any(|n| n == "ei<&(void P::f<int>(int))>()"), "{d:#?}");
    assert!(d.added.iter().any(|n| n == "ei<&P::f(int)>()"), "{d:#?}");
    assert!(d.changed.iter().any(|n| n.starts_with("X<P>::g")), "{d:#?}");
}

// ---------------------------------------------------------------- Q2 names

#[test]
fn q2_spelling_only_changes_are_equal() {
    let cases: [(&str, &str); 5] = [
        (
            "typedef-param",
            r"
#ifdef B
typedef int I; void f(I) {}
#else
typedef int I; void f(int) {}
#endif
template <void (*p)(int)> struct S {};
void use(S<&f>) {}
",
        ),
        (
            "friend-first",
            r"
#ifdef B
struct K { friend void f(int); };
#endif
void f(int) {}
template <void (*p)(int)> struct S {};
void use(S<&f>) {}
",
        ),
        (
            "noexcept-true-spelling",
            r"
#ifdef B
void f(int) noexcept(true) {}
#else
void f(int) noexcept {}
#endif
template <void (*p)(int) noexcept> struct S {};
void use(S<&f>) {}
",
        ),
        (
            "block-scope-redecl",
            r"
#ifdef B
namespace n { inline void g() { void f(int); } }
#endif
namespace n { void f(int) {} }
template <void (*p)(int)> struct S {};
void use(S<&n::f>) {}
",
        ),
        (
            "using-directive-vs-qualified",
            r"
namespace n { void f(int) {} }
template <void (*p)(int)> struct S {};
#ifdef B
using namespace n;
void use(S<&f>) {}
#else
void use(S<&n::f>) {}
#endif
",
        ),
    ];
    for (label, src) in cases {
        let d = diff(src);
        show(label, &d);
        let spec: Vec<&String> =
            d.removed.iter().chain(&d.added).filter(|n| n.starts_with("S<") || n.starts_with("use")).collect();
        assert!(spec.is_empty(), "{label}: {d:#?}");
    }
}

#[test]
fn q2_noexcept_dependent_true_name() {
    // Same entity spelled noexcept on one side, noexcept(sizeof(int) == 4) on the other.
    let src = r"
#ifdef B
void f(int) noexcept(sizeof(int) == 4) {}
#else
void f(int) noexcept {}
#endif
template <auto p> struct S {};
void use(S<&f>) {}
";
    let d = diff(src);
    show("noexcept-expr", &d);
    assert!(d.removed.iter().chain(&d.added).all(|n| !n.starts_with("S<")), "{d:#?}");
}

#[test]
fn q2_local_class_and_lambda_and_deep_chain() {
    let src = r"
template <void (*p)(int)> struct S {};
template <class T> struct W { template <class U> struct V { static void k(int) {} }; };
auto la = [](int) {};
inline void outer() {
    struct L { static void k(int) {} };
    S<&L::k> s; (void)s;
}
inline void outer2() {
    struct L { static void k(int) {} };
    S<&L::k> s; (void)s;
}
void use1(S<&W<int>::V<long>::k>) {}
void use2(S<&W<long>::V<int>::k>) {}
void use3(S<+la>) {}
";
    let rows = one(src, "c++20");
    eprintln!("local/lambda/deep names {:#?}", names_of(&rows));
    assert!(collisions(&rows).is_empty(), "{:?}", collisions(&rows));
}

#[test]
fn q2_deep_chain_nesting() {
    // Holder<Holder<...<&f>...>::k>: deep NTTP nesting.
    let mut src = String::from("void f(int) {}\ntemplate <void (*p)(int)> struct H { static void k(int) {} };\n");
    let mut arg = String::from("&f");
    for _ in 0..40 {
        arg = format!("&H<{arg}>::k");
    }
    src.push_str(&format!("void use(H<{arg}>) {{}}\n"));
    let t = std::time::Instant::now();
    let rows = one(&src, "c++20");
    let el = t.elapsed();
    let longest = rows.iter().map(|r| r.name.len()).max().unwrap_or(0);
    eprintln!("deep chain: {} rows, longest name {longest}, {el:?}", rows.len());
    assert!(collisions(&rows).is_empty(), "{:?}", collisions(&rows));
}

#[test]
fn q3_w1_reach_net_on_refuses() {
    let src = r"
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (*p)(int)> int ei() { return 0; }
template int ei<f>();
";
    for defs in [&[][..], &["B=1"][..]] {
        let rows = side(src, "c++20", defs, true);
        let ind: Vec<&str> =
            rows.iter().filter(|r| r.flags & 1 != 0).map(|r| r.name.as_str()).collect();
        eprintln!("reach-net {defs:?}: indeterminate {ind:?}");
    }
}

#[test]
fn q2_tpo_nested_in_tpo_and_float() {
    let src = r"
struct In { const int* p; };
struct Out { In i; double d; };
int g1, g2;
template <Out V> struct S {};
void use(S<Out{In{&g1}, 0.5}>) {}
void use(S<Out{In{&g2}, 0.5}>) {}
void use(S<Out{In{&g1}, -0.0}>) {}
void use(S<Out{In{&g1}, 0.0}>) {}
void use(S<Out{In{nullptr}, 0.0}>) {}
";
    let rows = one(src, "c++20");
    eprintln!("tpo nested names {:#?}", names_of(&rows));
    assert!(collisions(&rows).is_empty(), "{:?}", collisions(&rows));
}

#[test]
fn q2_function_names_unique_overload_sets() {
    // Overloads differing only in things a referent print might drop.
    let src = r"
namespace n {
void f(int) {}
void f(int*) {}
void f(const int*) {}
void f(int (&)[2]) {}
void f(int (&)[3]) {}
template <class T> void f(T, int) {}
template <class T> void f(T, long) {}
template <int N> void h() {}
template <long N> void h() {}
struct K { void m() & {} void m() && {} void m() const & {} };
}
template <auto p> struct S {};
void use(S<static_cast<void(*)(int)>(&n::f)>) {}
void use(S<static_cast<void(*)(int*)>(&n::f)>) {}
void use(S<static_cast<void(*)(const int*)>(&n::f)>) {}
void use(S<static_cast<void(*)(int(&)[2])>(&n::f)>) {}
void use(S<static_cast<void(*)(int(&)[3])>(&n::f)>) {}
void use(S<static_cast<void(*)(char, int)>(&n::f<char>)>) {}
void use(S<static_cast<void(*)(char, long)>(&n::f<char>)>) {}
void use(S<static_cast<void(n::K::*)() &>(&n::K::m)>) {}
void use(S<static_cast<void(n::K::*)() &&>(&n::K::m)>) {}
void use(S<static_cast<void(n::K::*)() const &>(&n::K::m)>) {}
";
    let rows = one(src, "c++20");
    eprintln!("overload names {:#?}", names_of(&rows));
    assert!(collisions(&rows).is_empty(), "{:?}", collisions(&rows));
}

#[test]
fn q2_local_class_referents_unique() {
    let src = r"
template <void (*p)(int)> struct S { static int v() { return 0; } };
inline int outer() {
    struct L { static void k(int) {} };
    return S<&L::k>::v();
}
inline int outer2() {
    struct L { static void k(int) {} };
    return S<&L::k>::v();
}
int a = outer() + outer2();
";
    let rows = one(src, "c++20");
    let mut all: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
    all.sort();
    all.dedup();
    eprintln!("local class all names {all:#?}");
    assert!(collisions(&rows).is_empty(), "{:?}", collisions(&rows));
}

#[test]
fn q1_subobject_offsets_and_union_members() {
    // clang: 8 distinct `ei` and 2 distinct `ev` specialisations.
    let src = r"
struct P { int a; int b; } s;
struct Q { union { int a; int b; }; } q;
struct B1 { int i; };
struct D : B1 { B1 m; } d;
struct V { union { int a; int b; } u; };
template <auto p> int ei() { return 0; }
template <V v> int ev() { return 0; }
template int ei<&s.a + 1>();
template int ei<&s.b>();
template int ei<&q.a>();
template int ei<&q.b>();
template int ei<static_cast<B1*>(&d)>();
template int ei<&d.m>();
template int ei<&d.i>();
template int ei<&d.m.i>();
template int ev<V{{.a = 1}}>();
template int ev<V{{.b = 1}}>();
";
    let rows = one(src, "c++20");
    eprintln!("subobject2 names {:#?}", names_of(&rows));
    let keys = |p: &str| -> std::collections::BTreeSet<Digest> {
        rows.iter()
            .filter(|r| r.class == GroupClass::Declared && r.name.starts_with(p) && r.name.ends_with(">()"))
            .map(|r| r.key)
            .collect()
    };
    assert_eq!(keys("ei<").len(), 8, "ei keys");
    assert_eq!(keys("ev<").len(), 2, "ev keys");
    assert!(collisions(&rows).is_empty(), "{:?}", collisions(&rows));
}

#[test]
fn q1_same_pointer_spelled_two_ways_equal() {
    let src = r"
int arr[4];
template <auto p> struct S {};
#ifdef B
void use(S<arr + 1>) {}
#else
void use(S<&arr[1]>) {}
#endif
";
    let d = diff(src);
    show("same-ptr", &d);
    assert!(d.removed.is_empty() && d.added.is_empty(), "{d:#?}");
}

// ---------------------------------------------------------------- Q3 Kiln gap

fn kiln_dump(label: &str, src: &str) {
    let files = [("main.cpp", src)];
    let snippet =
        slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra::default();
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let refs = p.ast.written_refs.dump(p.ast, p.sm, Some(p.main_file));
        eprintln!("##### {label}\n--- written_refs\n{refs}");
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let rules = RuleTable::empty();
        let opts = Options {
            rules: &rules,
            read_only: ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        let rep = slip_digest::reach::audit(&input, &opts);
        for n in &rep.unreached {
            eprintln!("  unreached {}", n.describe());
        }
    })
    .expect("parses");
}

#[test]
fn q3_kiln_gap_dump() {
    kiln_dump(
        "ei-explicit",
        "template <class U> void f(U) {}\nvoid f(int) {}\ntemplate <void (*p)(int)> int ei() { return 0; }\ntemplate int ei<f>();\n",
    );
    kiln_dump(
        "ei-explicit-single-template",
        "template <class U> void f(U) {}\ntemplate <void (*p)(int)> int ei() { return 0; }\ntemplate int ei<f>();\n",
    );
    kiln_dump(
        "ei-explicit-plain",
        "void f(int) {}\ntemplate <void (*p)(int)> int ei() { return 0; }\ntemplate int ei<f>();\n",
    );
    kiln_dump(
        "cls",
        "template <class U> void f(U) {}\nvoid f(int) {}\ntemplate <void (*p)(int)> struct S {};\nvoid use(S<f>) {}\n",
    );
    kiln_dump(
        "call-explicit-args",
        "template <class U> void f(U) {}\nvoid f(int) {}\ntemplate <void (*p)(int)> int ei() { return 0; }\nint x = ei<f>();\n",
    );
}

#[test]
fn q2_deep_chain_innermost_overload_names_unique() {
    // H<&H<...&H<X>::k...>::k>: innermost X = &f<int> (template) or &f (f(int)).
    for depth in [1usize, 4, 8, 12, 16, 24, 32, 48] {
        let mut src = String::from(
            "template <class U> void f(U) {}\nvoid f(int) {}\n\
             template <void (*p)(int)> struct H { static void k(int) {} };\n",
        );
        for (i, inner) in ["&f<int>", "static_cast<void(*)(int)>(&f)"].iter().enumerate() {
            let mut arg = (*inner).to_string();
            for _ in 0..depth {
                arg = format!("&H<{arg}>::k");
            }
            src.push_str(&format!("void use{i}(H<{arg}>) {{}}\n"));
        }
        let t = std::time::Instant::now();
        let rows = one(&src, "c++20");
        let el = t.elapsed();
        let u: Vec<&str> = rows
            .iter()
            .filter(|r| r.name.starts_with("use") && !r.name.contains("::<"))
            .map(|r| r.name.as_str())
            .collect();
        let maxlen = rows.iter().map(|r| r.name.len()).max().unwrap_or(0);
        eprintln!("depth {depth}: {el:?} maxlen {maxlen} use names: {}", u.len());
        if depth <= 2 {
            eprintln!("  {u:?}");
        }
        let names: Vec<String> = u.iter().map(|n| n[4..].to_string()).collect();
        assert!(names.len() == 2 && names[0] != names[1], "depth {depth}: {u:#?}");
        assert!(collisions(&rows).is_empty(), "depth {depth}: {:?}", collisions(&rows));
    }
}

#[test]
fn q1_call_with_explicit_overloaded_nttp_differs() {
    let src = r"
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (*p)(int)> int ei() { return 0; }
int x = ei<f>();
auto q = &ei<f>;
";
    let d = diff(src);
    show("call", &d);
    assert!(d.removed.iter().any(|n| n == "ei<&(void f<int>(int))>()"), "{d:#?}");
    assert!(d.added.iter().any(|n| n == "ei<&f(int)>()"), "{d:#?}");
    assert!(d.changed.iter().any(|n| n == "x"), "{d:#?}");
    assert!(d.changed.iter().any(|n| n == "q"), "{d:#?}");
    let d = diff_std(src, "c++20", true);
    show("call reach-net", &d);
}

#[test]
fn q2_display_name_vs_walk_name() {
    let src = r"
namespace std { using size_t = unsigned long; }
template <class T, bool B = false> struct Pr { using type = T; static void g() {} };
template struct Pr<double>;
template <class R> R sto(R (*conv)(const char*), std::size_t n) {
    struct Chk { static void k() {} };
    Chk::k();
    return conv(nullptr) + R(n);
}
double cv(const char*) { return 0; }
double use() { return sto<double>(cv, 1); }
";
    let files = [("main.cpp", src)];
    let snippet =
        slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra::default();
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let rules = RuleTable::empty();
        let opts = Options {
            rules: &rules,
            read_only: ReadOnly::NO_FILE,
            existing: &[],
            existing_local: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            reach_net: false,
            owned_lists: false,
        };
        let out = slip_digest::digest(&input, &opts);
        let mut walk: Vec<&str> = out.names.iter().map(|(_, n)| n.as_str()).filter(|n| n.contains("Pr<") || n.contains("sto")).collect();
        walk.sort();
        let mut disp: Vec<String> = p
            .ast
            .decls
            .ids()
            .map(|d| slip_digest::display_name(p.ast, d))
            .filter(|n| n.contains("Pr<") || n.contains("sto"))
            .collect();
        disp.sort();
        disp.dedup();
        eprintln!("WALK {walk:#?}\nDISPLAY {disp:#?}");
    })
    .expect("parses");
}

#[test]
fn q2_local_static_referents_unique() {
    let src = r"
template <int* p> struct S { static int v() { return 0; } };
inline int f1() { static int s; return S<&s>::v(); }
inline int f2() { static int s; return S<&s>::v(); }
struct L1 { static void k(int) {} };
template <void (*p)(int)> struct T { static int v() { return 0; } };
inline int g1() { struct L { static void k(int) {} }; return T<&L::k>::v(); }
inline int g2() { struct L { static void k(int) {} }; return T<&L::k>::v(); }
int a = f1() + f2() + g1() + g2();
";
    let files = [("main.cpp", src)];
    let snippet =
        slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    let extra = slip_kiln::snippet::Extra::default();
    let disp = slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let mut disp: Vec<String> = p
            .ast
            .decls
            .ids()
            .filter(|&d| p.ast.spec_info(d).is_some())
            .map(|d| slip_digest::display_name(p.ast, d))
            .collect();
        disp.sort();
        eprintln!("DISPLAY specs {disp:#?}");
        disp
    })
    .expect("parses");
    let rows = one(src, "c++20");
    let mut all: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
    all.sort();
    all.dedup();
    eprintln!("WALK {all:#?}");
    assert!(collisions(&rows).is_empty(), "walk: {:?}", collisions(&rows));
    let mut d2 = disp.clone();
    d2.dedup();
    assert_eq!(d2.len(), disp.len(), "display_name collision among specialisations: {disp:?}");
}

#[test]
fn q1_local_static_referent_keys() {
    let src = r"
template <int* p> struct S { static int v() { return 0; } };
inline int f1() { static int s; static int t; (void)t; (void)s;
#ifdef B
return S<&t>::v();
#else
return S<&s>::v();
#endif
}
inline int f2() { static int s; return S<&s>::v(); }
int a = f1() + f2();
";
    for defs in [&[][..], &["B=1"][..]] {
        let rows = side(src, "c++20", defs, false);
        for r in rows.iter().filter(|r| r.name.starts_with("S<") || r.name.starts_with("f1") || r.name == "a") {
            eprintln!("{defs:?} {} key {:?} flags {}", r.name, r.key, r.flags);
        }
    }
    let d = diff(src);
    show("local-static", &d);
}

#[test]
fn q2_redeclaration_spelling_keeps_the_name() {
    // One extern "C" entity, named through either namespace: one key, one name.
    let src = r#"
namespace a { extern "C" void f(int); }
namespace b { extern "C" void f(int); }
extern "C" void f(int) {}
template <void (*p)(int)> struct S {};
#ifdef B
void use(S<&b::f>) {}
#else
void use(S<&a::f>) {}
#endif
"#;
    let a = side(src, "c++20", &[], false);
    let b = side(src, "c++20", &["B=1"], false);
    for ra in a.iter().filter(|r| r.name.starts_with("S<") || r.name.starts_with("use")) {
        let rb = b.iter().find(|r| r.key == ra.key).unwrap_or_else(|| panic!("{} not in B", ra.name));
        eprintln!("{} | {}", ra.name, rb.name);
        assert_eq!(ra.name, rb.name, "one key, two names");
    }
}
