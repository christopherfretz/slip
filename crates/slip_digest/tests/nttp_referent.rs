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
    indeterminate: bool,
}

fn digest_src_full(
    src: &str,
    std: &str,
    defines: &[&str],
    reach_net: bool,
) -> (Vec<UnitRow>, Vec<(Digest, String)>, BTreeSet<String>) {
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
        let raw_names = out.names;
        let names: BTreeMap<Digest, String> = raw_names.iter().cloned().collect();
        let mut rows = Vec::new();
        for g in out.digests.groups {
            for u in g.units.into_iter().flatten() {
                let name = names.get(&u.key).cloned().unwrap_or_default();
                rows.push(UnitRow {
                    class: g.class,
                    key: u.key,
                    digest: u.digest,
                    name,
                    indeterminate: u.is_indeterminate(),
                });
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
        (rows, raw_names, disp)
    })
    .expect("snippet parses")
}

fn digest_src_std(src: &str, std: &str, defines: &[&str]) -> (Vec<UnitRow>, BTreeSet<String>) {
    let (rows, _, disp) = digest_src_full(src, std, defines, false);
    (rows, disp)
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
        "ei_dia<(int D::*)&A::x via B1 -> D>()",
        "ei_dia<(int D::*)&A::x via B2 -> D>()",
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

const POINTER_TYPE_DIFFERS_SRC: &str = r"
void f(int) noexcept {}
int x;
const int &cx = x;
void (&r_noexc)(int) = f;
struct C { void mf() noexcept {} };
struct Base { int a; };
struct Der : Base { int b; };
Der d;
struct A { int x; };
struct B1 : A {};
struct B2 : A {};
struct Dia : B1, B2 {};
Dia dia;
int arr[3];
struct P { int a; int b; } s;
const P cs{1, 2};
struct Tpo { int v; };
template <Tpo V> struct Hold { static constexpr const Tpo *p = &V; };

template <auto p> int ei() { return 0; }
template <auto &r> int er() { return 0; }

// Reviewer MF1 exact reproduction (5 distinct keys & names)
template int ei<&f>();
template int ei<static_cast<void (*)(int)>(&f)>();
template int ei<&x>();
template int ei<static_cast<const int *>(&x)>();
template int ei<static_cast<const void *>(&x)>();
// V1: volatile / cv / void*
template int ei<static_cast<volatile int *>(&x)>();
template int ei<static_cast<const volatile int *>(&x)>();
template int ei<static_cast<void *>(&x)>();
// V2, V3: function & object references
template int er<f>();
template int er<r_noexc>();
template int er<x>();
template int er<cx>();
// V4: member function pointer stripping noexcept
template int ei<&C::mf>();
template int ei<static_cast<void (C::*)()>(&C::mf)>();
// V5: member data pointer cv-cast & base-to-derived cast
template int ei<&Base::a>();
template int ei<static_cast<const int Base::*>(&Base::a)>();
template int ei<static_cast<int Der::*>(&Base::a)>();
// V6: subobject pointer cv-cast & void* cast
template int ei<&s.a>();
template int ei<static_cast<const int *>(&s.a)>();
template int ei<static_cast<void *>(&s.a)>();
template int ei<static_cast<const void *>(&s.a)>();
template int ei<static_cast<void *>(&s)>();
template int ei<static_cast<const void *>(&s)>();
// V7: base-class object pointer vs derived & void* designating base vs derived
template int ei<&d>();
template int ei<static_cast<Base *>(&d)>();
template int ei<static_cast<const Base *>(&d)>();
template int ei<static_cast<const void *>(&d)>();
template int ei<static_cast<const void *>(static_cast<Base *>(&d))>();
// V8: diamond base subobject pointers (offset 0 vs offset 4)
template int ei<static_cast<A *>(static_cast<B1 *>(&dia))>();
template int ei<static_cast<A *>(static_cast<B2 *>(&dia))>();
template int ei<&static_cast<B1 &>(dia).x>();
template int ei<&static_cast<B2 &>(dia).x>();
// V9: array decay vs array pointer vs const array pointer
template int ei<arr>();
template int ei<static_cast<const int *>(arr)>();
template int ei<&arr>();
template int ei<static_cast<const int (*)[3]>(&arr)>();
// V10: TPO pointer vs const void* to same TPO
template int ei<Hold<Tpo{1}>::p>();
template int ei<static_cast<const void *>(Hold<Tpo{1}>::p)>();
// V11: const aggregate subobject (no redundant cast) vs const volatile cast
template int ei<&cs.a>();
template int ei<static_cast<const volatile int *>(&cs.a)>();
";

/// WP-212 FR1 (MF1): same referent with a different pointer, reference, or
/// member-pointer type must yield distinct printed names in both `Output::names`
/// and `display_name` (reviewer reproduction + full bug-class variants).
/// Round 2 re-blessed them to the literal form of the key's fields
/// (`spec/verify.md` §6.1): a pointer that is not plain prints its cast, then
/// ` + N bytes`, ` (past-the-end)`, ` as D` and ` in m` as stored; an array
/// root is never plain (`(int *)&arr`).
#[test]
fn pointer_type_differs_same_referent_names() {
    let (rows, disp) = digest_src(POINTER_TYPE_DIFFERS_SRC, &[]);
    let expected = [
        "ei<&f(int) noexcept>()",
        "ei<(void (*)(int))&f(int) noexcept>()",
        "ei<&x>()",
        "ei<(const int *)&x>()",
        "ei<(const void *)&x as int>()",
        "ei<(volatile int *)&x>()",
        "ei<(const volatile int *)&x>()",
        "ei<(void *)&x as int>()",
        "er<f(int) noexcept>()",
        "er<(void (&)(int))f(int) noexcept>()",
        "er<x>()",
        "er<(const int &)x>()",
        "ei<&C::mf() noexcept>()",
        "ei<(void (C::*)())&C::mf() noexcept>()",
        "ei<&Base::a>()",
        "ei<(const int Base::*)&Base::a>()",
        "ei<(int Der::*)&Base::a via Der>()",
        "ei<(int *)&s>()",
        "ei<(const int *)&s>()",
        "ei<(void *)&s as int>()",
        "ei<(const void *)&s as int>()",
        "ei<(void *)&s as P>()",
        "ei<(const void *)&s as P>()",
        "ei<&d>()",
        "ei<(Base *)&d>()",
        "ei<(const Base *)&d>()",
        "ei<(const void *)&d as Der>()",
        "ei<(const void *)&d as Base>()",
        "ei<(A *)&dia>()",
        "ei<(A *)&dia + 4 bytes>()",
        "ei<(int *)&dia>()",
        "ei<(int *)&dia + 4 bytes>()",
        "ei<(int *)&arr>()",
        "ei<(const int *)&arr>()",
        "ei<(int (*)[3])&arr>()",
        "ei<(const int (*)[3])&arr>()",
        "ei<&Tpo{1}>()",
        "ei<(const void *)&Tpo{1} as Tpo>()",
        "ei<(const int *)&cs>()",
        "ei<(const volatile int *)&cs>()",
    ];
    assert_unique_declared(&rows, &expected);
    for want in expected {
        assert!(disp.contains(want), "display_name missing `{want}` in {disp:#?}");
    }
}

/// WP-212 FR1 (MF2): one-past-the-end subobject pointers (top-level, cv-cast,
/// whole-object vs last-field, array-member end, inside class-type NTTP
/// aggregates, and inside TPO pointers) plus union-member & base/member
/// subobject pointers all produce distinct keys and printed names. Round 2:
/// the names are the literal fields (`(int *)&s + 4 bytes (past-the-end)`,
/// `(int *)&u in U::b`), and inside an aggregate Kiln's value is followed by
/// `[at: <literal form>]` for each pointer that is not plain.
#[test]
fn past_the_end_and_subobject_pointers_unique() {
    let src = r"
struct P { int a; int b; } s;
struct Q { int a[2]; int b; } q;
struct Base { int a; };
struct Der : Base { int b; };
Der d;
struct A { int x; };
struct B1 : A {};
struct B2 : A {};
struct Dia : B1, B2 {};
Dia dia;
struct Box { int *p; };
struct BoxV { const void *p; };
template <Box V> struct HoldB { static constexpr const Box *p = &V; };
union U { int a; int b; } u;
struct V { union { int a; int b; } u; };
struct Inner { int i; };
struct Outer { Inner m; int i; } o;

template <auto p> int ei() { return 0; }
template <Box b> int ebox() { return 0; }
template <BoxV b> int eboxv() { return 0; }
template <V v> int ev() { return 0; }

// Reviewer MF2 exact reproduction
template int ei<&s.a + 1>();
template int ei<&s.b>();
// V12: past-the-end with cv-cast
template int ei<static_cast<const int *>(&s.a + 1)>();
template int ei<static_cast<const int *>(&s.b)>();
// V13: past-the-end of last field vs whole struct (same offset 8, both past)
template int ei<&s.b + 1>();
template int ei<&s + 1>();
// V14: past-the-end of array member vs next field
template int ei<&q.a[2]>();
template int ei<&q.b>();
// V15: past-the-end inside class-type NTTP aggregate
template int ebox<Box{&s.a + 1}>();
template int ebox<Box{&s.b}>();
// V16: past-the-end inside TPO pointer
template int ei<HoldB<Box{&s.a + 1}>::p>();
template int ei<HoldB<Box{&s.b}>::p>();
// V17: union members, union TPOs, nested vs direct member
template int ei<&u.a>();
template int ei<&u.b>();
template int ev<V{{.a = 1}}>();
template int ev<V{{.b = 1}}>();
template int ei<&o.i>();
template int ei<&o.m.i>();
// V18: class-type NTTP aggregate holding void* to base vs derived & diamond subobjects
template int eboxv<BoxV{static_cast<Base *>(&d)}>();
template int eboxv<BoxV{&d}>();
template int ebox<Box{&static_cast<B1 &>(dia).x}>();
template int ebox<Box{&static_cast<B2 &>(dia).x}>();
";
    let (rows, disp) = digest_src(src, &[]);
    let expected = [
        "ei<(int *)&s + 4 bytes (past-the-end)>()",
        "ei<(int *)&s + 4 bytes>()",
        "ei<(const int *)&s + 4 bytes (past-the-end)>()",
        "ei<(const int *)&s + 4 bytes>()",
        "ei<(int *)&s + 8 bytes>()",
        "ei<(P *)&s + 8 bytes>()",
        "ei<(int *)&q + 8 bytes (past-the-end)>()",
        "ei<(int *)&q + 8 bytes>()",
        "ebox<Box{&s.b} [0: (int *)&s + 4 bytes (past-the-end)]>()",
        "ebox<Box{&s.b} [0: (int *)&s + 4 bytes]>()",
        "ei<&Box{&s.b} [0: (int *)&s + 4 bytes (past-the-end)]>()",
        "ei<&Box{&s.b} [0: (int *)&s + 4 bytes]>()",
        "ei<(int *)&u>()",
        "ei<(int *)&u in U::b>()",
        "ev<V{{.a = 1}}>()",
        "ev<V{{.b = 1}}>()",
        "ei<(int *)&o + 4 bytes>()",
        "ei<(int *)&o>()",
        "eboxv<BoxV{&d} [0: (const void *)&d as Base]>()",
        "eboxv<BoxV{&d} [0: (const void *)&d as Der]>()",
        "ebox<Box{&dia.x} [0: (int *)&dia]>()",
        "ebox<Box{&dia.x} [0: (int *)&dia + 4 bytes]>()",
    ];
    assert_unique_declared(&rows, &expected);
    for want in expected {
        assert!(disp.contains(want), "display_name missing `{want}` in {disp:#?}");
    }
}

/// WP-212 FR1 (SF3): local static referents in distinct functions (plain,
/// overloaded, template specialisations, const/non-const member functions)
/// print with their enclosing function scope (`f1()::s` vs `f2()::s`) in both
/// `Output::names` and `display_name`, while block-scope `extern` variables
/// stay namespace-scoped (`&ext_v`). Local static NTTPs remain indeterminate
/// (`key/local-ref`).
#[test]
fn local_static_referents_unique() {
    let src = r"
template <int *p> struct S { static int k() { return *p; } };
template <auto p> struct SA { static auto k() { return *p; } };
int f1() { static int s = 1; return S<&s>::k(); }
int f2() { static int s = 2; return S<&s>::k(); }
int g_ov(int) { static int s = 1; return S<&s>::k(); }
int g_ov(long) { static int s = 2; return S<&s>::k(); }
template <class T> T h_tmpl() { static T s = 1; return SA<&s>::k(); }
long use_h() { return h_tmpl<int>() + h_tmpl<long>(); }
namespace ns {
struct M {
    int m() { static int s = 1; return S<&s>::k(); }
    int m() const { static int s = 2; return S<&s>::k(); }
};
}
int use_m(ns::M &r, const ns::M &cr) { return r.m() + cr.m(); }
int ext_v = 7;
int f_ext() { extern int ext_v; return S<&ext_v>::k(); }
int f_ext2() { return S<&ext_v>::k(); }
int f_ext_first() { extern int ext_v2; return S<&ext_v2>::k(); }
int ext_v2 = 8;
";
    let (rows, raw_names, disp) = digest_src_full(src, "c++20", &[], false);
    let all_names: BTreeSet<&str> = raw_names.iter().map(|(_, n)| n.as_str()).collect();
    let expected = [
        "S<&f1()::s>::k()",
        "S<&f2()::s>::k()",
        "S<&g_ov(int)::s>::k()",
        "S<&g_ov(long)::s>::k()",
        "SA<&h_tmpl<int>()::s>::k()",
        "SA<&h_tmpl<long>()::s>::k()",
        "S<&ns::M::m()::s>::k()",
        "S<&ns::M::m() const::s>::k()",
        "S<&ext_v>::k()",
        "S<&ext_v2>::k()",
    ];
    for want in expected {
        assert!(all_names.contains(want), "Output::names missing `{want}` in {all_names:#?}");
        assert!(disp.contains(want), "display_name missing `{want}` in {disp:#?}");
    }
    // Block-scope `extern` (even when first declared inside a function) must
    // NOT be prefixed with the enclosing function's scope.
    assert!(!all_names.contains("S<&f_ext()::ext_v>::k()"));
    assert!(!disp.contains("S<&f_ext()::ext_v>::k()"));
    assert!(!all_names.contains("S<&f_ext_first()::ext_v2>::k()"));
    assert!(!disp.contains("S<&f_ext_first()::ext_v2>::k()"));
    // Local-static NTTP units remain indeterminate (`key/local-ref`).
    for local_name in ["S<&f1()::s>::k()", "S<&f2()::s>::k()"] {
        let key = raw_names
            .iter()
            .find(|(_, n)| n == local_name)
            .unwrap_or_else(|| panic!("missing `{local_name}`"))
            .0;
        let row = rows.iter().find(|r| r.key == key).expect("local unit present");
        assert!(row.indeterminate, "`{local_name}` must remain indeterminate (key/local-ref)");
    }
    let ext_row = rows.iter().find(|r| r.name == "S<&ext_v>::k()").expect("ext unit present");
    assert!(!ext_row.indeterminate, "`S<&ext_v>::k()` must not be indeterminate");
}

/// WP-212 FR1 (SF2): `For Kiln #3` covers explicit-template-argument calls
/// (`ei<f>()`, `ei<&t>()`) and a single non-overloaded function template
/// (`template int ei<t>();`), not only explicit instantiations. With `reach_net`
/// off, W1 via a call `ei<f>()` reports the exact referent difference; with
/// `reach_net` on, all affected forms fail closed (`indeterminate`), while the
/// class-template control `S<f> s;` stays determinate.
///
/// **This pins a Kiln defect (For Kiln #3):** it asserts that Kiln writes no
/// resolved `written_refs` entry for these template arguments, and that the
/// single-template instantiation is therefore indeterminate under
/// `reach_net`. When Kiln resolves them, this test fails on purpose: flip
/// the `unresolved_lines` and `rows_ei` assertions to "resolved" and
/// "determinate" (review 212 b, N-B3).
#[test]
fn explicit_template_arg_call_and_single_template() {
    let call_w1 = r"
template <class U> void f(U) {}
#ifdef B
void f(int) {}
#endif
template <void (*p)(int)> int ei() { return 0; }
int a = ei<f>();
";
    let (a_rows, a_names, _) = digest_src_full(call_w1, "c++20", &[], false);
    let (b_rows, b_names, _) = digest_src_full(call_w1, "c++20", &["B=1"], false);
    let a_key = a_names
        .iter()
        .find(|(_, n)| n == "ei<&(void f<int>(int))>()")
        .expect("A has ei<&(void f<int>(int))>()")
        .0;
    let b_key = b_names.iter().find(|(_, n)| n == "ei<&f(int)>()").expect("B has ei<&f(int)>()").0;
    assert_ne!(a_key, b_key, "call W1 keys must differ");
    assert!(!b_rows.iter().any(|r| r.key == a_key), "A's ei key must be absent from B");
    assert!(!a_rows.iter().any(|r| r.key == b_key), "B's ei key must be absent from A");
    let da = a_rows.iter().find(|r| r.name == "a").expect("A has a").digest;
    let db = b_rows.iter().find(|r| r.name == "a").expect("B has a").digest;
    assert_ne!(da, db, "caller `a` digest must differ");

    // With reach_net on: single non-overloaded template in explicit
    // instantiation fails closed (`spelling/unreached`, For Kiln #3),
    // whereas class-template specialisation `S<f> s;` is resolved and determinate.
    let single_ei = r"
template <class U> void t(U) {}
template <void (*p)(int)> int ei() { return 0; }
template int ei<t>();
";
    let (rows_ei, _, _) = digest_src_full(single_ei, "c++20", &[], true);
    assert!(
        rows_ei.iter().any(|r| r.indeterminate),
        "For Kiln #3: single-template explicit instantiation must fail closed under reach_net"
    );

    // Standalone For Kiln #3 `written_refs` probe across all 5 affected forms
    // plus the resolved `S<f> s;` control.
    let k3_src = r"template <class U> void f(U) {}
void f(int) {}
template <class U> void t(U) {}
struct C { template <class U> void m(U) {} void m(int) {} };
template <void (*p)(int)> int ei() { return 0; }
template <void (C::*p)(int)> int em() { return 0; }
template <void (*p)(int)> struct S {};
template int ei<f>();
template int ei<t>();
template int em<&C::m>();
int a = ei<f>();
int b = ei<&t>();
S<f> s;
";
    let files = [("main.cpp", k3_src)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra::default();
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}", p.diagnostics);
        let unresolved_lines: BTreeSet<u32> = p
            .ast
            .written_refs
            .iter()
            .filter(|(_, wr)| wr.entity.is_none())
            .filter_map(|(_, wr)| p.sm.line_col(wr.range.lo).map(|lc| lc.line))
            .collect();
        for line in [8, 9, 10, 11, 12] {
            assert!(
                unresolved_lines.contains(&line),
                "expected unresolved written_ref on line {line} (For Kiln #3); got {unresolved_lines:?}"
            );
        }
        assert!(
            !unresolved_lines.contains(&13),
            "control `S<f> s;` on line 13 must be resolved; got {unresolved_lines:?}"
        );
    })
    .expect("k3 parses");

    let control_cls = r"
template <class U> void f(U) {}
void f(int) {}
template <void (*p)(int)> struct S {};
S<f> s;
";
    let (rows_cls, _, _) = digest_src_full(control_cls, "c++20", &[], true);
    assert!(
        rows_cls.iter().all(|r| !r.indeterminate),
        "control `S<f> s;` must stay determinate under reach_net"
    );
}

/// WP-212 FR1 (SF1): `display_name` aligns with `Output::names` on scope
/// specialisations with defaulted template arguments (`Pr<double, false>::Inner`)
/// and members inside function-template scopes (`fn<double>(double)::Inner::m()`).
#[test]
fn display_name_scope_defaulted_args_and_local_scope() {
    let src = r"
template <class T, bool B = false>
struct Pr {
    struct Inner { static int run() { return 0; } };
};
template <class T>
int fn(T) {
    struct RangeChk {
        static bool check() { return true; }
    };
    return RangeChk::check() ? 1 : 0;
}
int use() { return Pr<double>::Inner::run() + fn(1.0); }
";
    let (rows, disp) = digest_src(src, &[]);
    let out_names: BTreeSet<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert!(
        out_names.contains("Pr<double, false>::Inner::run()"),
        "Output::names missing defaulted scope arg: {out_names:#?}"
    );
    assert!(
        disp.contains("Pr<double, false>::Inner::run()"),
        "display_name missing defaulted scope arg: {disp:#?}"
    );
    assert!(
        disp.contains("fn<double>(double)::RangeChk::check()"),
        "display_name missing canonical function scope: {disp:#?}"
    );
}

/// The `display_name` of every function and every class-template
/// specialisation in `src`, one per declaration (a list, so that a name two
/// declarations share shows twice).
fn display_list(src: &str, defines: &[&str]) -> Vec<String> {
    let files = [("main.cpp", src)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    let extra = slip_kiln::snippet::Extra { defines, ..Default::default() };
    slip_kiln::snippet::parse_with_tables(&snippet, &extra, |p| {
        assert_eq!(p.errors, 0, "parse errors:\n{}", p.diagnostics);
        p.ast
            .decls
            .ids()
            .filter(|&d| {
                let k = p.ast.decls.get(d).kind();
                p.ast.first(d) == d
                    && (matches!(k, DeclKind::Function | DeclKind::CXXMethod)
                        || (p.ast.decls.record(d).is_some() && p.ast.spec_info(d).is_some()))
            })
            .map(|d| display_name(p.ast, d))
            .collect()
    })
    .expect("snippet parses")
}

/// The printed names (`Output::names`) of declared units that two or more
/// distinct keys share, each with its number of keys, among the names
/// starting with `prefix`.
fn name_collisions(rows: &[UnitRow], prefix: &str) -> BTreeMap<String, usize> {
    let mut keys: BTreeMap<&str, BTreeSet<Digest>> = BTreeMap::new();
    for r in rows.iter().filter(|r| r.class == GroupClass::Declared && r.name.starts_with(prefix)) {
        keys.entry(r.name.as_str()).or_default().insert(r.key);
    }
    keys.into_iter()
        .filter(|(_, ks)| ks.len() > 1)
        .map(|(n, ks)| (n.to_owned(), ks.len()))
        .collect()
}

/// The declared units of both sides (`B` unset, `B=1`) whose name starts with
/// `prefix`, as `(key, name, indeterminate)`, deduplicated.
fn sides(src: &str, prefix: &str) -> [BTreeSet<(Digest, String, bool)>; 2] {
    [&[][..], &["B=1"][..]].map(|defines| {
        let (rows, _, _) = digest_src_full(src, "c++20", defines, false);
        rows.into_iter()
            .filter(|r| r.class == GroupClass::Declared && r.name.starts_with(prefix))
            .map(|r| (r.key, r.name, r.indeterminate))
            .collect()
    })
}

/// Review 212 b, b5 (WB1). **Tripwire for Kiln K1 (WP-3869):** a pointer past
/// the end of one union member and a pointer past the end of another member
/// at the same offset are one Kiln constant (`ConstValueId`), so Slip gives
/// the two different specialisations ONE key and ONE name, and the
/// comparison is a silent `equal` (clang: `_Z3use1SIXadsoiL_Z1tE4_pEEE`
/// against `…E4_0pEEE`). Kiln's `covers()` excludes `off == at + size`, so
/// the value records no union path. Accepted until K1 (ledger row 97); when
/// Kiln records the member, each form here has two keys and two names, this
/// test fails, and 212-K turns it into a `differ` pair.
#[test]
fn union_member_past_the_end_is_one_key_until_kiln_k1() {
    let in_struct = r"
struct T { union { int a; int b; } u; int c; } t;
template <int *p> struct S {};
#ifdef B
void use(S<&t.u.b + 1>) {}
#else
void use(S<&t.u.a + 1>) {}
#endif
";
    let arrays = r"
union UA { int a[2]; int b[2]; } ua;
template <int *p> struct S {};
#ifdef B
void use(S<ua.b + 2>) {}
#else
void use(S<ua.a + 2>) {}
#endif
";
    for (label, src, name) in [
        ("struct-in-union", in_struct, "use(S<(int *)&t + 4 bytes (past-the-end)>)"),
        // The end of the complete object: Kiln sets no `past` there.
        ("union of arrays", arrays, "use(S<(int *)&ua + 8 bytes>)"),
    ] {
        let [a, b] = sides(src, "use(");
        assert_eq!(a.len(), 1, "{label}: {a:#?}");
        assert_eq!(a, b, "{label}: K1 fixed? the two sides now differ");
        let (_, got, indeterminate) = a.first().expect("one unit");
        assert_eq!(got, name, "{label}");
        assert!(!indeterminate, "{label}");
    }
}

/// Review 212 b, b7 (MF-B2): a `const void *` to a virtual base subobject and
/// one to that base's first member have the same offset; their designated
/// types (`VB`, `int`) keep the two keys and the two names apart, at the top
/// level and inside a class-type argument (clang: `cvPKvadso2VBL_Z2vdE32`
/// against `cvPKvadsoiL_Z2vdE32`). After Kiln's designator record (212-K)
/// the names become `(const void *)&vd.(virtual VB)` and `….v`.
#[test]
fn virtual_base_void_pointer_keeps_designated_type() {
    let src = r"
struct VB { int v; };
struct M1 : virtual VB { int m1; };
struct M2 : virtual VB { int m2; };
struct VD : M1, M2 { int z; } vd;
struct BoxV { const void *p; };
template <auto p> int ei() { return 0; }
template <BoxV b> int eb() { return 0; }
template int ei<static_cast<const void *>(static_cast<VB *>(&vd))>();
template int ei<static_cast<const void *>(&vd.v)>();
template int eb<BoxV{static_cast<VB *>(&vd)}>();
template int eb<BoxV{&vd.v}>();
";
    let (rows, disp) = digest_src(src, &[]);
    let expected = [
        "ei<(const void *)&vd + 32 bytes as VB>()",
        "ei<(const void *)&vd + 32 bytes as int>()",
        "eb<BoxV{&vd+32} [0: (const void *)&vd + 32 bytes as VB]>()",
        "eb<BoxV{&vd+32} [0: (const void *)&vd + 32 bytes as int]>()",
    ];
    assert_unique_declared(&rows, &expected);
    for want in expected {
        assert!(disp.contains(want), "display_name missing `{want}` in {disp:#?}");
    }
}

/// Review 212 b, b9 (SF-B2): one entity, one key, one name, whatever the
/// spelling of its declarations. Side A declares `extern int ua[];` first
/// (and instantiates before the definition), side B does not; the decayed
/// pointer prints `(int *)&ua` on both, because an array root is never
/// plain (its type is the one entity type redeclarations change). The whole
/// array `&ua` prints its cast on both sides too. After 212-K: `&ua[0]`.
#[test]
fn incomplete_array_redeclaration_prints_one_name() {
    let decayed = r"
#ifndef B
extern int ua[];
template <auto p> int ei() { return 0; }
template int ei<ua>();
#endif
int ua[3];
#ifdef B
template <auto p> int ei() { return 0; }
template int ei<ua>();
#endif
";
    let whole = r"
#ifndef B
extern int ua[];
#endif
int ua[3];
template <auto p> int ei() { return 0; }
template int ei<ua>();
template int ei<&ua>();
";
    for (label, src, names) in [
        ("decayed", decayed, &["ei<(int *)&ua>()"][..]),
        ("whole array", whole, &["ei<(int (*)[3])&ua>()", "ei<(int *)&ua>()"][..]),
    ] {
        let [a, b] = sides(src, "ei<");
        assert_eq!(a, b, "{label}: one key and one name on both sides");
        let got: Vec<&str> = a.iter().map(|(_, n, _)| n.as_str()).collect();
        let mut got_sorted = got.clone();
        got_sorted.sort_unstable();
        let mut want = names.to_vec();
        want.sort_unstable();
        assert_eq!(got_sorted, want, "{label}");
    }
}

/// Review 212 b, b1 (MF-B1). **Tripwire for K6 / package 212-L:** a `(T)`
/// cast whose `T` is a local class or a closure type prints that type
/// without its function or closure number, so 9 correct keys carry exactly
/// these 3 name collisions (clang tells them apart: `adsoZ3mk1vE1LL_Z2dlE`
/// against `adsoZ3mk2vE1LL_Z2dlE`, `adso3$_0L…` against `adso3$_1L…`). No
/// verdict reads a name; the cost is in reports and pins. When 212-L names a
/// local type as its own unit is named, the collisions go and this fails.
#[test]
fn local_class_and_closure_casts_collide_by_name_until_212l() {
    let src = r"
inline auto mk1() { struct L {}; return L{}; }
inline auto mk2() { struct L {}; return L{}; }
using L1 = decltype(mk1());
using L2 = decltype(mk2());
auto lam1 = [] {};
auto lam2 = [] {};
using La1 = decltype(lam1);
using La2 = decltype(lam2);
struct DL : L1, L2 { int x; } dl;
struct DLa : La1, La2 { int x; } dla;
namespace { struct E {}; }
namespace n { struct E {}; }
struct DE : E, n::E { int x; } de;
using IP = const int *;
int x;
template <auto p> int ei() { return 0; }
template int ei<static_cast<L1 *>(&dl)>();
template int ei<static_cast<L2 *>(&dl)>();
template int ei<static_cast<La1 *>(&dla)>();
template int ei<static_cast<La2 *>(&dla)>();
template int ei<static_cast<E *>(&de)>();
template int ei<static_cast<n::E *>(&de)>();
template int ei<static_cast<const void *>(static_cast<L1 *>(&dl))>();
template int ei<static_cast<const void *>(static_cast<L2 *>(&dl))>();
template int ei<static_cast<IP>(&x)>();
";
    let (rows, _, _) = digest_src_full(src, "c++20", &[], false);
    let keys: BTreeSet<Digest> = rows
        .iter()
        .filter(|r| r.class == GroupClass::Declared && r.name.starts_with("ei<"))
        .map(|r| r.key)
        .collect();
    assert_eq!(keys.len(), 9, "9 specialisations, 9 keys");
    let want: BTreeMap<String, usize> =
        [("ei<((lambda) *)&dla>()", 2), ("ei<(L *)&dl>()", 2), ("ei<(const void *)&dl as L>()", 2)]
            .into_iter()
            .map(|(n, c)| (n.to_owned(), c))
            .collect();
    assert_eq!(name_collisions(&rows, "ei<"), want, "212-L landed? the collisions changed");
    let disp = display_list(src, &[]);
    for n in want.keys() {
        assert_eq!(disp.iter().filter(|d| d == &n).count(), 2, "display_name of `{n}`: {disp:#?}");
    }
}

/// Review 212 b, b6 (MF-B1, type arguments). **Tripwire for K6 / package
/// 212-L:** `TS<L>` for two different local classes and `TS<(lambda)>` for
/// two different closures have distinct keys but one name each (predates
/// WP-212). When 212-L lands, the names differ and this fails.
#[test]
fn local_class_and_closure_type_arguments_collide_by_name_until_212l() {
    let src = r"
inline auto mk1() { struct L {}; return L{}; }
inline auto mk2() { struct L {}; return L{}; }
auto lam1 = [] {};
auto lam2 = [] {};
template <class T> struct TS {};
void use(TS<decltype(mk1())>) {}
void use(TS<decltype(mk2())>) {}
void use(TS<decltype(lam1)>) {}
void use(TS<decltype(lam2)>) {}
";
    let (rows, _, _) = digest_src_full(src, "c++20", &[], false);
    let keys: BTreeSet<Digest> = rows
        .iter()
        .filter(|r| r.class == GroupClass::Declared && r.name.starts_with("use("))
        .map(|r| r.key)
        .collect();
    assert_eq!(keys.len(), 4, "four functions, four keys");
    let want: BTreeMap<String, usize> = [("use(TS<(lambda)>)", 2), ("use(TS<L>)", 2)]
        .into_iter()
        .map(|(n, c)| (n.to_owned(), c))
        .collect();
    assert_eq!(name_collisions(&rows, "use("), want, "212-L landed? the collisions changed");
}

/// Review 212 b, b4 (SF-B1). Local statics as arguments. The walk side is
/// indeterminate (`key/local-ref`), so verify refuses; its name of a static
/// in a local class's member function writes the scope ONCE
/// (`outer2()::local(0)::m()::s`, fixed in round 2; it was
/// `…::m()::outer2()::local(0)::m::s`). **Tripwire for K6 / package 212-L:**
/// `display_name` still gives the two namespace-scope lambdas' statics one
/// name (clang: `$_1`, `$_2`) and the statics of two sibling blocks one name
/// (clang: `_ZZ6blocksvE1s`, `_ZZ6blocksvE1s_0`).
#[test]
fn local_static_scopes_and_display_collisions_until_212l() {
    let src = r"
template <int *p> struct S { static int k() { return *p; } };
auto l1 = [] { static int s = 1; return S<&s>::k(); };
auto l2 = [] { static int s = 2; return S<&s>::k(); };
struct C {
  C() { static int s = 4; S<&s>::k(); }
  ~C() { static int s = 5; S<&s>::k(); }
};
inline int outer1() {
  struct L { static int m() { static int s = 7; return S<&s>::k(); } };
  return L::m();
}
inline int outer2() {
  struct L { static int m() { static int s = 8; return S<&s>::k(); } };
  return L::m();
}
inline int blocks() {
  int r = 0;
  { static int s = 13; r += S<&s>::k(); }
  { static int s = 14; r += S<&s>::k(); }
  return r;
}
int use() { C c; return l1() + l2() + outer1() + outer2() + blocks(); }
";
    let (rows, names, _) = digest_src_full(src, "c++20", &[], false);
    let walk: BTreeSet<&str> =
        names.iter().map(|(_, n)| n.as_str()).filter(|n| n.starts_with("S<&")).collect();
    assert!(walk.contains("S<&outer2()::local(0)::m()::s>"), "{walk:#?}");
    assert!(walk.iter().all(|n| !n.contains("::m()::outer")), "scope written twice: {walk:#?}");
    for r in rows.iter().filter(|r| r.name.starts_with("S<&")) {
        assert!(r.indeterminate, "`{}` must stay indeterminate (key/local-ref)", r.name);
    }
    let disp = display_list(src, &[]);
    let count = |n: &str| disp.iter().filter(|d| *d == n).count();
    assert_eq!(count("S<&(anonymous class)::operator()() const::s>"), 2, "{disp:#?}");
    assert_eq!(count("S<&blocks()::s>"), 2, "{disp:#?}");
    for n in
        ["S<&outer1()::L::m()::s>", "S<&outer2()::L::m()::s>", "S<&C::C()::s>", "S<&C::~C()::s>"]
    {
        assert_eq!(count(n), 1, "`{n}`: {disp:#?}");
    }
}
