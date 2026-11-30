//! WP-212: non-type template arguments naming a function, variable, member
//! pointer, template parameter object, or class-type NTTP holding them are
//! keyed by their referent's key and printed by their referent's full identity
//! (both `Output::names` and `display_name`).

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::{Detail, Input, Options, ReadOnly, display_name};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_model::Digest;
use slip_model::digests::GroupClass;
use slip_model::keys::RuleTable;

struct UnitRow {
    class: GroupClass,
    key: Digest,
    digest: Digest,
    name: String,
}

fn digest_src_std(src: &str, std: &str, defines: &[&str]) -> (Vec<UnitRow>, BTreeSet<String>) {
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
            reach_net: false,
            owned_lists: false,
        };
        let out = slip_digest::digest(&input, &opts);
        let names: BTreeMap<Digest, String> = out.names.into_iter().collect();
        let mut rows = Vec::new();
        for g in out.digests.groups {
            for u in g.units.into_iter().flatten() {
                let name = names.get(&u.key).cloned().unwrap_or_default();
                rows.push(UnitRow { class: g.class, key: u.key, digest: u.digest, name });
            }
        }
        let disp: BTreeSet<String> = p
            .ast
            .decls
            .ids()
            .filter(|&d| {
                let k = p.ast.decls.get(d).kind();
                matches!(k, DeclKind::Function | DeclKind::CXXMethod)
                    || (p.ast.decls.record(d).is_some() && p.ast.spec_info(d).is_some())
            })
            .map(|d| display_name(p.ast, d))
            .collect();
        (rows, disp)
    })
    .expect("snippet parses")
}

fn digest_src(src: &str, defines: &[&str]) -> (Vec<UnitRow>, BTreeSet<String>) {
    digest_src_std(src, "c++20", defines)
}

/// Asserts every declared unit in `rows` has a unique `(key, name)` pair
/// (no two distinct keys share a printed name) and every expected name is present.
fn assert_unique_declared(rows: &[UnitRow], expected: &[&str]) {
    let mut by_name: BTreeMap<&str, Digest> = BTreeMap::new();
    let mut all_names: BTreeSet<&str> = BTreeSet::new();
    for r in rows.iter().filter(|r| r.class == GroupClass::Declared) {
        if r.name == "<template_param_object>" {
            continue;
        }
        if let Some(&prev) = by_name.get(r.name.as_str()) {
            assert_eq!(prev, r.key, "two distinct declared keys share printed name `{}`", r.name);
        }
        by_name.insert(r.name.as_str(), r.key);
        all_names.insert(r.name.as_str());
    }
    for want in expected {
        assert!(all_names.contains(want), "missing `{want}` in declared names: {all_names:#?}");
    }
}

const IN_TU_UNIQUENESS_SRC: &str = r"
template <class U> void f(U) {}
template <class U> int f(U) { return 0; }
template <class U> void f(U*) {}
void f(int) {}
void f(long) {}
void g(int) {}

struct C {
    template <class U> void m(U) {}
    void m(int) {}
    void cv() {}
    void cv() const {}
    void rq() & {}
    void rq() && {}
    void operator+(int) {}
    void operator+(long) {}
};

template <class T> int v = 0;

struct A { int x; };
struct B1 : A {};
struct B2 : A {};
struct D : B1, B2 {};

struct BoxFn { void (*p)(int); };
struct BoxMem { void (C::*p)(int); };
struct BoxVar { int* p; };
struct BoxDia { int D::*p; };

struct S { int i; };
template <S V> struct Bt { static constexpr const S* p = &V; };

template <void (*p)(int)> struct Holder { static void k(int) {} };

template <void (*p)(int)> int ei_fp() { return 0; }
template <void (&p)(int)> int ei_fr() { return 0; }
template <void (C::*p)(int)> int ei_mfp() { return 0; }
template <int& r> int ei_vr() { return 0; }
template <auto p> int ei_auto() { return 0; }
template <int D::*p> int ei_dia() { return 0; }
template <BoxFn b> int ei_bfn() { return 0; }
template <BoxMem b> int ei_bmem() { return 0; }
template <BoxVar b> int ei_bvar() { return 0; }
template <BoxDia b> int ei_bdia() { return 0; }
template <void (*...Ps)(int)> int ei_pack() { return 0; }
template <void (*p)(int)> struct Cls { static int call() { return 0; } };

template int ei_fp<f<int>>();
template int ei_fp<f>();
template int ei_fp<nullptr>();
template int ei_fr<f<int>>();
template int ei_fr<f>();
template int ei_mfp<&C::m<int>>();
template int ei_mfp<&C::m>();
template int ei_vr<v<int>>();
template int ei_vr<v<long>>();
template int ei_auto<static_cast<void (*)(int)>(&f<int>)>();
template int ei_auto<static_cast<int (*)(int)>(&f<int>)>();
template int ei_auto<static_cast<void (*)(int*)>(&f<int*>)>();
template int ei_auto<static_cast<void (*)(int*)>(&f<int>)>();
template int ei_auto<static_cast<void (*)(int)>(&f)>();
template int ei_auto<static_cast<void (*)(long)>(&f)>();
template int ei_auto<static_cast<void (C::*)()>(&C::cv)>();
template int ei_auto<static_cast<void (C::*)() const>(&C::cv)>();
template int ei_auto<static_cast<void (C::*)() &>(&C::rq)>();
template int ei_auto<static_cast<void (C::*)() &&>(&C::rq)>();
template int ei_auto<static_cast<void (C::*)(int)>(&C::operator+)>();
template int ei_auto<static_cast<void (C::*)(long)>(&C::operator+)>();
template int ei_auto<Bt<S{1}>::p>();
template int ei_auto<Bt<S{2}>::p>();
template int ei_auto<static_cast<void (*)(int)>(nullptr)>();
template int ei_auto<static_cast<void (*)(long)>(nullptr)>();
template int ei_dia<static_cast<int D::*>(static_cast<int B1::*>(&A::x))>();
template int ei_dia<static_cast<int D::*>(static_cast<int B2::*>(&A::x))>();
template int ei_bfn<BoxFn{f<int>}>();
template int ei_bfn<BoxFn{f}>();
template int ei_bmem<BoxMem{&C::m<int>}>();
template int ei_bmem<BoxMem{&C::m}>();
template int ei_bvar<BoxVar{&v<int>}>();
template int ei_bvar<BoxVar{&v<long>}>();
template int ei_bdia<BoxDia{static_cast<int D::*>(static_cast<int B1::*>(&A::x))}>();
template int ei_bdia<BoxDia{static_cast<int D::*>(static_cast<int B2::*>(&A::x))}>();
template int ei_fp<&Holder<f<int>>::k>();
template int ei_fp<&Holder<f>::k>();
template int ei_pack<f<int>, g>();
template int ei_pack<f, g>();
template struct Cls<f<int>>;
template struct Cls<f>;
";

/// Every referent shape coexisting in a single translation unit must yield
/// distinct keys AND distinct printed names in both `Output::names` and
/// `display_name` (`spec/verify.md` §6.1, WP-212).
#[test]
fn in_tu_uniqueness_across_all_nttp_referent_shapes() {
    let (rows, disp) = digest_src(IN_TU_UNIQUENESS_SRC, &[]);
    let expected = [
        "ei_fp<&(void f<int>(int))>()",
        "ei_fp<&f(int)>()",
        "ei_fp<(void (*)(int))nullptr>()",
        "ei_fr<(void f<int>(int))>()",
        "ei_fr<f(int)>()",
        "ei_mfp<&(void C::m<int>(int))>()",
        "ei_mfp<&C::m(int)>()",
        "ei_vr<v<int>>()",
        "ei_vr<v<long>>()",
        "ei_auto<&(void f<int>(int))>()",
        "ei_auto<&(int f<int>(int))>()",
        "ei_auto<&(void f<int *>(int *))>()",
        "ei_auto<&(void f<int>(int *))>()",
        "ei_auto<&f(int)>()",
        "ei_auto<&f(long)>()",
        "ei_auto<&C::cv()>()",
        "ei_auto<&C::cv() const>()",
        "ei_auto<&C::rq() &>()",
        "ei_auto<&C::rq() &&>()",
        "ei_auto<&C::operator+(int)>()",
        "ei_auto<&C::operator+(long)>()",
        "ei_auto<&S{1}>()",
        "ei_auto<&S{2}>()",
        "ei_auto<(void (*)(int))nullptr>()",
        "ei_auto<(void (*)(long))nullptr>()",
        "ei_dia<&A::x via B1 -> D>()",
        "ei_dia<&A::x via B2 -> D>()",
        "ei_bfn<BoxFn{&(void f<int>(int))}>()",
        "ei_bfn<BoxFn{&f(int)}>()",
        "ei_bmem<BoxMem{&(void C::m<int>(int))}>()",
        "ei_bmem<BoxMem{&C::m(int)}>()",
        "ei_bvar<BoxVar{&v<int>}>()",
        "ei_bvar<BoxVar{&v<long>}>()",
        "ei_bdia<BoxDia{&A::x} [0: via B1 -> D]>()",
        "ei_bdia<BoxDia{&A::x} [0: via B2 -> D]>()",
        "ei_fp<&Holder<&(void f<int>(int))>::k(int)>()",
        "ei_fp<&Holder<&f(int)>::k(int)>()",
        "ei_pack<&(void f<int>(int)), &g(int)>()",
        "ei_pack<&f(int), &g(int)>()",
        "Cls<&(void f<int>(int))>",
        "Cls<&(void f<int>(int))>::call()",
        "Cls<&f(int)>",
        "Cls<&f(int)>::call()",
    ];
    assert_unique_declared(&rows, &expected);
    for want in expected {
        assert!(disp.contains(want), "display_name missing `{want}` in {disp:#?}");
    }
}

/// Inline namespaces, unnamed classes, and enumerators inside NTTP arguments
/// preserve their full walk-qualified names (`spec/verify.md` §6.1).
#[test]
fn inline_namespace_unnamed_class_and_enumerator_in_nttp() {
    let src = r"
namespace legacy {
    inline namespace v2 {
        void fn(int) {}
        enum E { X = 1 };
        enum class F { Y = 2 };
    }
    struct { int m; } u1;
    struct { int m; } u2;
}
template <void (*p)(int)> int ei_fn() { return 0; }
template <auto p> int ei_mp() { return 0; }
template <legacy::v2::E e> int ei_e() { return 0; }
template <legacy::v2::F e> int ei_f() { return 0; }
template int ei_fn<&legacy::v2::fn>();
template int ei_mp<&decltype(legacy::u1)::m>();
template int ei_mp<&decltype(legacy::u2)::m>();
template int ei_e<legacy::v2::X>();
template int ei_f<legacy::v2::F::Y>();
";
    let (rows, _disp) = digest_src(src, &[]);
    assert_unique_declared(
        &rows,
        &[
            "ei_fn<&legacy::v2::fn(int)>()",
            "ei_mp<&legacy::(anonymous struct for u1)::m>()",
            "ei_mp<&legacy::(anonymous struct for u2)::m>()",
            "ei_e<legacy::v2::X>()",
            "ei_f<legacy::v2::F::Y>()",
        ],
    );
}

/// A `constexpr` function-pointer alias `fp = &f` gives the specialisation
/// `ei<fp>()` the exact same key, digest, and printed name as `ei<&f>()`,
/// while `<order>::<operands>` records the written-reference difference.
#[test]
fn constexpr_pointer_alias_shares_spec_key_digest_and_name() {
    let src = r"
void f(int) {}
constexpr void (*fp)(int) = &f;
template <void (*p)(int)> int ei() { return 0; }
#ifdef B
template int ei<fp>();
#else
template int ei<&f>();
#endif
";
    let (a, _) = digest_src(src, &[]);
    let (b, _) = digest_src(src, &["B=1"]);
    let find = |rows: &[UnitRow], name: &str| -> (Digest, Digest) {
        let r = rows.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("missing {name}"));
        (r.key, r.digest)
    };
    let (ka, da) = find(&a, "ei<&f(int)>()");
    let (kb, db) = find(&b, "ei<&f(int)>()");
    assert_eq!(ka, kb, "same referent => same specialisation key");
    assert_eq!(da, db, "same specialisation digest");
    let (_, oa) = find(&a, "<order>::<operands>");
    let (_, ob) = find(&b, "<order>::<operands>");
    assert_ne!(oa, ob, "written name `fp` vs `f` is recorded in <order>::<operands>");
}

/// Explicit object parameters (`this C&`) and trailing `requires`-clauses on
/// NTTP function referents are preserved in printed names.
#[test]
fn explicit_object_and_trailing_requires_in_nttp() {
    let src = r"
struct C {
    void f(this C&) {}
    void f(this const C&) {}
};
template <class T> struct R {
    static void g() requires (sizeof(T) == 1) {}
    static void g() requires (sizeof(T) == 4) {}
};
template <auto p> int ei() { return 0; }
template <void (*p)()> int ei_r() { return 0; }
template int ei<static_cast<void (*)(C&)>(&C::f)>();
template int ei<static_cast<void (*)(const C&)>(&C::f)>();
template int ei_r<&R<char>::g>();
template int ei_r<&R<int>::g>();
";
    let (rows, disp) = digest_src_std(src, "c++23", &[]);
    let expected = [
        "ei<&C::f(this C &)>()",
        "ei<&C::f(this const C &)>()",
        "ei_r<&R<char>::g() requires (sizeof(T) == 1)>()",
        "ei_r<&R<int>::g() requires (sizeof(T) == 4)>()",
    ];
    assert_unique_declared(&rows, &expected);
    for want in expected {
        assert!(disp.contains(want), "display_name missing `{want}` in {disp:#?}");
    }
}

/// Asserts that two sides (`B` unset vs `B=1`, digested with `reach_net = false`)
/// produce declared units `removed_name` (only on A) and `added_name` (only on B)
/// with distinct keys and distinct printed names.
fn assert_ei_pair_differs(label: &str, src: &str, removed_name: &str, added_name: &str) {
    let (a, _) = digest_src(src, &[]);
    let (b, _) = digest_src(src, &["B=1"]);
    let a_decl: BTreeMap<Digest, &str> = a
        .iter()
        .filter(|r| r.class == GroupClass::Declared)
        .map(|r| (r.key, r.name.as_str()))
        .collect();
    let b_decl: BTreeMap<Digest, &str> = b
        .iter()
        .filter(|r| r.class == GroupClass::Declared)
        .map(|r| (r.key, r.name.as_str()))
        .collect();
    let ra: Vec<(Digest, &str)> =
        a_decl.iter().filter(|&(k, _)| !b_decl.contains_key(k)).map(|(&k, &n)| (k, n)).collect();
    let ab: Vec<(Digest, &str)> =
        b_decl.iter().filter(|&(k, _)| !a_decl.contains_key(k)).map(|(&k, &n)| (k, n)).collect();
    let k_rem = ra
        .iter()
        .find(|&&(_, n)| n == removed_name)
        .unwrap_or_else(|| panic!("{label}: missing removed `{removed_name}` in {ra:#?}"))
        .0;
    let k_add = ab
        .iter()
        .find(|&&(_, n)| n == added_name)
        .unwrap_or_else(|| panic!("{label}: missing added `{added_name}` in {ab:#?}"))
        .0;
    assert_ne!(k_rem, k_add, "{label}: keys must differ");
    assert_ne!(removed_name, added_name, "{label}: printed names must differ");
}

const EI_OVERLOAD_PAIRS: [(&str, &str, &str, &str); 7] = [
    // 1. W1: function pointer f<int> in A vs non-template f(int) in B.
    (
        "wp212-w1",
        r"
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (*p)(int)> int ei() { return 0; }
template int ei<f>();
",
        "ei<&(void f<int>(int))>()",
        "ei<&f(int)>()",
    ),
    // 2. Function reference NTTP: f<int> in A vs non-template f(int) in B.
    (
        "wp212-fn-ref",
        r"
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (&p)(int)> int ei() { return 0; }
template int ei<f>();
",
        "ei<(void f<int>(int))>()",
        "ei<f(int)>()",
    ),
    // 3. extern "C" function vs function template specialisation as NTTP.
    (
        "wp212-extern-c-vs-tmpl",
        r#"
template <class U> void f(U) {}
#ifdef B
extern "C" void f(int) {}
#endif
template <void (*p)(int)> int ei() { return 0; }
template int ei<f>();
"#,
        "ei<&(void f<int>(int))>()",
        "ei<&f(int)>()",
    ),
    // 4. Pointer to overloaded member function: C::m<int> in A vs C::m(int) in B.
    (
        "wp212-member-fn-ptr",
        r"
struct C {
    template <class U> void m(U) {}
#ifdef B
    void m(int) {}
#endif
};
template <void (C::*p)(int)> int ei() { return 0; }
template int ei<&C::m>();
",
        "ei<&(void C::m<int>(int))>()",
        "ei<&C::m(int)>()",
    ),
    // 5. Pointer to member function cv-overload: C::m() vs C::m() const.
    (
        "wp212-member-fn-cv",
        r"
struct C {
    void m() {}
    void m() const {}
};
template <auto p> int ei() { return 0; }
#ifdef B
template int ei<static_cast<void (C::*)() const>(&C::m)>();
#else
template int ei<static_cast<void (C::*)()>(&C::m)>();
#endif
",
        "ei<&C::m()>()",
        "ei<&C::m() const>()",
    ),
    // 6. auto NTTP with return-type-overloaded function templates.
    (
        "wp212-auto-ret-overload",
        r"
template <class U> void f(U) {}
template <class U> int f(U) { return 0; }
template <auto p> int ei() { return 0; }
#ifdef B
template int ei<static_cast<int (*)(int)>(&f<int>)>();
#else
template int ei<static_cast<void (*)(int)>(&f<int>)>();
#endif
",
        "ei<&(void f<int>(int))>()",
        "ei<&(int f<int>(int))>()",
    ),
    // 7. Class-type NTTP holding a member function pointer: C::m<int> vs C::m(int).
    (
        "wp212-class-nttp-memptr",
        r"
struct C {
    template <class U> void m(U) {}
#ifdef B
    void m(int) {}
#endif
};
struct Box { void (C::*mp)(int); };
template <Box b> int ei() { return 0; }
template int ei<Box{&C::m}>();
",
        "ei<Box{&(void C::m<int>(int))}>()",
        "ei<Box{&C::m(int)}>()",
    ),
];

/// Moved from `tests/differ/` (WP-212 ruling, Option 2; `reach_net = false`):
/// Kiln resolves the explicit-instantiation NTTP `UnresolvedLookupExpr` directly
/// into `SpecInfo::args` without writing a referent node or `written_refs` entry
/// at the lookup's location, so `reach_gate_all_pairs` flags that expression as
/// unaccounted until the Kiln gap is fixed. Each shape also has a clean
/// class-template-specialisation `tests/differ/_/wp212-*` fixture.
#[test]
fn explicit_instantiation_overload_pairs_differ_with_reach_net_off() {
    for (label, src, removed_name, added_name) in EI_OVERLOAD_PAIRS {
        assert_ei_pair_differs(label, src, removed_name, added_name);
    }
}
