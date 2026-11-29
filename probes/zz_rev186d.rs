//! Reviewer probes for WP-186 FR3 re-check d (untracked; prefixed zz_).
#![allow(clippy::all, unused)]

use slip_digest::claims::{Checker, ClaimUnit};
use slip_kiln::kiln::ast::{ExprId, RawId};
use slip_kiln::snippet::{Extra, Snippet, parse_with_pp_record};
use slip_model::claims::{
    AssumedSite, AssumedValue, BytePlace, ClaimKind, LogicalOp, RootAssumption, RootShape,
    TypedClaim,
};
use slip_model::declared::Declared;
use slip_verify::claims::ClaimOutcome;

use AssumedValue::{Bool as B, Signed as S, Unsigned as U};

fn nth(src: &str, needle: &str, n: usize) -> BytePlace {
    let mut start = 0usize;
    for i in 0..=n {
        let rel = src[start..].find(needle).unwrap_or_else(|| panic!("occ {i} of {needle:?}"));
        let pos = start + rel;
        if i == n {
            return BytePlace::new(b"t.cpp", pos as u64, (pos + needle.len()) as u64);
        }
        start = pos + needle.len();
    }
    unreachable!()
}

fn decl(a: Vec<RootAssumption>) -> Declared {
    let mut a = a;
    a.sort_by(|x, y| x.shape.cmp(&y.shape));
    Declared::none().with_assumptions(a).unwrap()
}
fn root(callee: &str, args: Vec<AssumedValue>, v: AssumedValue) -> RootAssumption {
    RootAssumption::new(RootShape::new(callee, args), v, "reviewer")
}
fn site(p: BytePlace, callee: &str, args: Vec<AssumedValue>, v: AssumedValue) -> AssumedSite {
    AssumedSite { place: p, shape: RootShape::new(callee, args), value: v }
}
fn cst(p: BytePlace, v: AssumedValue, assumed: Vec<AssumedSite>) -> TypedClaim {
    TypedClaim { kind: ClaimKind::Constant(v), place: p, assumed }
}
fn dec(p: BytePlace, v: bool, assumed: Vec<AssumedSite>) -> TypedClaim {
    TypedClaim { kind: ClaimKind::Decided(v), place: p, assumed }
}
fn neu(p: BytePlace, op: LogicalOp, assumed: Vec<AssumedSite>) -> TypedClaim {
    TypedClaim { kind: ClaimKind::Neutral(op), place: p, assumed }
}

fn short(o: &ClaimOutcome) -> String {
    match o {
        ClaimOutcome::Proved(_) => "PROVED".to_owned(),
        o => format!("{o:?}").chars().take(300).collect(),
    }
}

fn run(name: &str, src: &str, d: &Declared, claims: Vec<(&str, TypedClaim)>) {
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std: "c++20" };
    let r = parse_with_pp_record(&snippet, &Extra::default(), |parsed| {
        if parsed.errors != 0 {
            return format!("PARSE ERRORS: {}", parsed.diagnostics);
        }
        let mut c = Checker::new(ClaimUnit::from_parsed(parsed));
        let roots = c.find_root_sites(d);
        let mut s = format!(
            "roots={:?}\n",
            roots.iter().map(|r| (&src[r.place.lo as usize..r.place.hi as usize], r.value.clone())).collect::<Vec<_>>()
        );
        for (label, cl) in &claims {
            let out = c.check_claim(cl, d, None);
            s.push_str(&format!("  [{label}] {:?} -> {}\n", cl.kind, short(&out)));
        }
        if !c.diagnostics().is_empty() {
            s.push_str(&format!("  DIAG {:?}\n", c.diagnostics()));
        }
        s
    });
    println!("=== {name}: {}", match r { Ok(s) => s, Err(e) => format!("ERR/PANIC: {e}") });
}

/// decided(true) and decided(false) on the n-th occurrence of `cond`.
fn tf<'a>(label: &'a str, src: &str, cond: &str, n: usize) -> Vec<(&'a str, TypedClaim)> {
    vec![(label, dec(nth(src, cond, n), true, vec![])), (label, dec(nth(src, cond, n), false, vec![]))]
}



fn kq(src: &str, needle: &str, n: usize) -> BytePlace {
    let p = nth(src, needle, n);
    BytePlace::new(b"t.cpp", p.lo, p.lo + 1)
}

fn tfs<'a>(src: &str, conds: &[&'a str]) -> Vec<(&'a str, TypedClaim)> {
    let mut v = Vec::new();
    for c in conds {
        v.extend(tf(c, src, c, 0));
    }
    v
}

// ---------------------------------------------------------------- WA1
#[test]
fn e01_var_init_paths() {
    let s = "struct S1a { int a; int b; };\nstruct S1b { int a; int b; };\nstruct S1c { int a; int b; };\nstruct S1d { int a; int b; };\n\
const unsigned long n1 = sizeof(S1a);\nint f1() { if (n1 == 8) return 1; return 2; }\n\
int f2() { const unsigned long n2 = sizeof(S1b); if (n2 == 8) return 1; return 2; }\n\
struct Q { static const unsigned long n3 = sizeof(S1c); };\nint f3() { if (Q::n3 == 8) return 1; return 2; }\n\
const double d4 = sizeof(S1d);\nint f4() { if (d4 == 8.0) return 1; return 2; }\n\
int c1() { if (sizeof(S1a) == 8) return 1; return 2; }\nint c2() { if (sizeof(S1b) == 8) return 1; return 2; }\nint c3() { if (sizeof(S1c) == 8) return 1; return 2; }\nint c4() { if (sizeof(S1d) == 8) return 1; return 2; }\n\
const int m5 = __builtin_is_constant_evaluated() ? 1 : 2;\nint f5() { if (m5 == 1) return 1; return 2; }\n\
int f6() { const int m6 = __builtin_is_constant_evaluated() ? 1 : 2; if (m6 == 1) return 1; return 2; }\n";
    run("e01 var init paths (clang: all true)", s, &Declared::none(), tfs(s, &["n1 == 8", "n2 == 8", "Q::n3 == 8", "d4 == 8.0", "sizeof(S1a) == 8", "sizeof(S1b) == 8", "sizeof(S1c) == 8", "sizeof(S1d) == 8", "m5 == 1", "m6 == 1"]));
}

#[test]
fn e02_template_arg_and_pack() {
    let s = "template <unsigned long N> struct W { static constexpr unsigned long v = N; };\nstruct S6 { int a; int b; };\nW<sizeof(S6)> g6();\n\
int f6() { if (decltype(g6())::v == 8) return 1; return 2; }\n\
template <class... T> constexpr unsigned long np = sizeof...(T);\nint f7() { if (np<int, long> == 2) return 1; return 2; }\n\
template <class... T> struct P { static constexpr unsigned long n = sizeof...(T); };\nint f8() { if (P<int, long, char>::n == 3) return 1; return 2; }\n";
    run("e02 template arg / sizeof... (clang: all true)", s, &Declared::none(), tfs(s, &["decltype(g6())::v == 8", "np<int, long> == 2", "P<int, long, char>::n == 3"]));
}

#[test]
fn e03_alignas_offsetof() {
    let s = "struct A7 { char c; alignas(16) int x; };\nconstexpr unsigned long a7c = sizeof(A7);\nstruct A8 { char c; alignas(16) int x; };\n\
struct In { int a; char c; };\nstruct OS { char c; In arr[3]; In one; };\n\
template <class T> struct TS { char c; T v; };\n\
typedef int I16a __attribute__((aligned(16)));\nstruct TA { char c; I16a x; };\nconstexpr unsigned long tac = sizeof(TA);\n\
template <class T> struct Id { using type = T; };\nI16a i16v;\n\
struct alignas(32) AR { int a; };\nconstexpr unsigned long arc = sizeof(AR);\n\
#pragma pack(push, 1)\nstruct PK { char c; int x; };\n#pragma pack(pop)\nconstexpr unsigned long pkc = sizeof(PK);\n\
struct PM { char c; int x __attribute__((packed)); };\nconstexpr unsigned long pmc = sizeof(PM);\n\
struct BI { char c; _BitInt(65) x; };\nconstexpr unsigned long bic = sizeof(BI);\nstruct BI2 { char c; _BitInt(129) x; };\nconstexpr unsigned long bi2c = sizeof(BI2);\n\
int f1() { if (sizeof(A7) == 32) return 1; return 2; }\nint f2() { if (alignof(A7) == 16) return 1; return 2; }\nint f3() { if (__builtin_offsetof(A7, x) == 16) return 1; return 2; }\n\
int f4() { if (__builtin_offsetof(A8, x) == 16) return 1; return 2; }\n\
int f5() { if (__builtin_offsetof(OS, arr[2]) == 20) return 1; return 2; }\nint f6() { if (__builtin_offsetof(OS, arr[1].c) == 16) return 1; return 2; }\nint f7() { if (__builtin_offsetof(OS, one.c) == 32) return 1; return 2; }\n\
int f8() { if (__builtin_offsetof(TS<double>, v) == 8) return 1; return 2; }\nint f9() { if (__builtin_offsetof(TS<In>, v) == 4) return 1; return 2; }\n\
int g1() { if (__builtin_offsetof(TA, x) == 16) return 1; return 2; }\nint g2() { if (sizeof(TA) == 32) return 1; return 2; }\n\
int g3() { if (alignof(Id<I16a>::type) == 4) return 1; return 2; }\nint g4() { if (alignof(decltype(i16v)) == 16) return 1; return 2; }\n\
int g5() { if (sizeof(AR) == 32) return 1; return 2; }\nint g6() { if (alignof(AR) == 32) return 1; return 2; }\n\
int g7() { if (sizeof(PK) == 5) return 1; return 2; }\nint g8() { if (__builtin_offsetof(PK, x) == 1) return 1; return 2; }\nint g9() { if (sizeof(PM) == 5) return 1; return 2; }\n\
int h1() { if (sizeof(BI) == 24) return 1; return 2; }\nint h2() { if (alignof(BI) == 8) return 1; return 2; }\nint h3() { if (__builtin_offsetof(BI, x) == 8) return 1; return 2; }\n\
int h4() { if (sizeof(BI2) == 32) return 1; return 2; }\nint h5() { if (__builtin_offsetof(BI2, x) == 8) return 1; return 2; }\n\
int h6() { if (alignof(decltype(A7::x)) == 4) return 1; return 2; }\nint h7() { if (sizeof(A7[2]) == 64) return 1; return 2; }\n";
    run("e03 alignas/offsetof/packed/_BitInt member (clang: all true)", s, &Declared::none(), tfs(s, &[
        "sizeof(A7) == 32", "alignof(A7) == 16", "__builtin_offsetof(A7, x) == 16", "__builtin_offsetof(A8, x) == 16",
        "__builtin_offsetof(OS, arr[2]) == 20", "__builtin_offsetof(OS, arr[1].c) == 16", "__builtin_offsetof(OS, one.c) == 32",
        "__builtin_offsetof(TS<double>, v) == 8", "__builtin_offsetof(TS<In>, v) == 4",
        "__builtin_offsetof(TA, x) == 16", "sizeof(TA) == 32", "alignof(Id<I16a>::type) == 4", "alignof(decltype(i16v)) == 16",
        "sizeof(AR) == 32", "alignof(AR) == 32", "sizeof(PK) == 5", "__builtin_offsetof(PK, x) == 1", "sizeof(PM) == 5",
        "sizeof(BI) == 24", "alignof(BI) == 8", "__builtin_offsetof(BI, x) == 8", "sizeof(BI2) == 32", "__builtin_offsetof(BI2, x) == 8",
        "alignof(decltype(A7::x)) == 4", "sizeof(A7[2]) == 64"]));
}

#[test]
fn e04_traits() {
    let s = "struct S9 { int a; int b; };\nstruct E9 {};\nstruct BF9 { unsigned a : 32; };\nstruct BF9b { unsigned a : 32; };\nstruct PD { char c; int x; };\nstruct V9 { virtual void f(); };\n\
struct CM1 { int a; int b; };\nstruct CM2 { int a; int b; };\nstruct CMB { int x; };\nstruct CMD : CMB { };\n\
int f1() { if (__is_trivially_copyable(S9)) return 1; return 2; }\nint f2() { if (__is_standard_layout(S9)) return 1; return 2; }\n\
int f3() { if (__is_empty(E9)) return 1; return 2; }\nint f4() { if (!__is_empty(S9)) return 1; return 2; }\n\
int f5() { if (__has_unique_object_representations(BF9)) return 1; return 2; }\nint f6() { if (!__has_unique_object_representations(PD)) return 1; return 2; }\n\
int f7() { if (__is_layout_compatible(BF9, BF9b)) return 1; return 2; }\nint f8() { if (__is_pod(S9)) return 1; return 2; }\n\
int f9() { if (__is_trivially_relocatable(S9)) return 1; return 2; }\nint g1() { if (!__is_trivially_relocatable(V9)) return 0; return 2; }\n\
int g2() { if (__builtin_is_corresponding_member(&CM1::a, &CM2::a)) return 1; return 2; }\n\
int g3() { if (__builtin_is_pointer_interconvertible_with_class(&CM1::a)) return 1; return 2; }\n\
int g4() { if (__is_pointer_interconvertible_base_of(CMB, CMD)) return 1; return 2; }\n\
int g5() { if (__is_polymorphic(V9)) return 1; return 2; }\nint g6() { if (__is_aggregate(S9)) return 1; return 2; }\n\
int g7() { if (__has_unique_object_representations(S9)) return 1; return 2; }\nint g8() { if (__is_trivially_equality_comparable(S9)) return 1; return 2; }\n\
int g9() { if (__builtin_is_implicit_lifetime(S9)) return 1; return 2; }\n";
    run("e04 traits (clang: all true except g1 see cpp)", s, &Declared::none(), tfs(s, &[
        "__is_trivially_copyable(S9)", "__is_standard_layout(S9)", "__is_empty(E9)", "!__is_empty(S9)",
        "__has_unique_object_representations(BF9)", "!__has_unique_object_representations(PD)", "__is_layout_compatible(BF9, BF9b)",
        "__is_pod(S9)", "__is_trivially_relocatable(S9)", "!__is_trivially_relocatable(V9)",
        "__builtin_is_corresponding_member(&CM1::a, &CM2::a)", "__builtin_is_pointer_interconvertible_with_class(&CM1::a)",
        "__is_pointer_interconvertible_base_of(CMB, CMD)", "__is_polymorphic(V9)", "__is_aggregate(S9)",
        "__has_unique_object_representations(S9)", "__is_trivially_equality_comparable(S9)", "__builtin_is_implicit_lifetime(S9)"]));
}

#[test]
fn e05_pointer_arith_uncached() {
    let s = "struct S10 { int a; int b; };\nS10 arr10[4];\nconstexpr S10* p10 = arr10;\n\
int f1() { if (arr10 + 1 == arr10 + 0) return 1; return 2; }\nint f2() { if (p10 + 1 == p10) return 1; return 2; }\n\
int f3() { if ((p10 + 3) - p10 == 3) return 1; return 2; }\nint f4() { if (&arr10[1] == &arr10[0]) return 1; return 2; }\n\
int f5() { if ((arr10 + 3) - arr10 == 3) return 1; return 2; }\nint f6() { if (arr10 + 2 > arr10 + 1) return 1; return 2; }\n\
struct S11 { int a; int b; };\nS11 m11[2][3];\nint g1() { if (m11[1] == m11[0]) return 1; return 2; }\nint g2() { if (&m11[1][0] - &m11[0][0] == 3) return 1; return 2; }\n\
struct S12 { int a; int b; };\nextern S12 e12[4];\nint g3() { if (e12 + 1 == e12) return 1; return 2; }\n";
    run("e05 pointer arith on uncached records (clang: f1 f2 f4 g1 g3 false; f3 f5 f6 g2 true)", s, &Declared::none(), tfs(s, &[
        "arr10 + 1 == arr10 + 0", "p10 + 1 == p10", "(p10 + 3) - p10 == 3", "&arr10[1] == &arr10[0]", "(arr10 + 3) - arr10 == 3", "arr10 + 2 > arr10 + 1",
        "m11[1] == m11[0]", "&m11[1][0] - &m11[0][0] == 3", "e12 + 1 == e12"]));
}

#[test]
fn e06_lambda_closure_and_bitcast() {
    let s = "auto l1 = [x = 1] { return x; };\nauto l2 = [] {};\nint gx = 5;\n\
int f1() { if (sizeof(l1) == 4) return 1; return 2; }\nint f2() { if (sizeof(l2) == 1) return 1; return 2; }\n\
int f3() { auto l3 = [gx = gx, y = 2.0] { return gx + y; }; if (sizeof(l3) == 16) return 1; return 2; }\n\
struct S13 { int a; int b; };\nstruct H { S13 s; };\nconstexpr H h13{{1, 2}};\nint f4() { if (__builtin_bit_cast(unsigned long, h13) == 0x200000001ul) return 1; return 2; }\n\
struct S14 { int a; int b; };\nconstexpr S14 s14{1, 2};\nint f5() { if (__builtin_bit_cast(unsigned long, s14) == 0x200000001ul) return 1; return 2; }\n\
int f6() { if (__builtin_bit_cast(S14, 0x200000001ul).b == 2) return 1; return 2; }\n";
    run("e06 closure sizeof / bit_cast (clang: all true)", s, &Declared::none(), tfs(s, &[
        "sizeof(l1) == 4", "sizeof(l2) == 1", "sizeof(l3) == 16", "__builtin_bit_cast(unsigned long, h13) == 0x200000001ul",
        "__builtin_bit_cast(unsigned long, s14) == 0x200000001ul", "__builtin_bit_cast(S14, 0x200000001ul).b == 2"]));
}

// ---------------------------------------------------------------- WA2
#[test]
fn e10_decltype_auto() {
    let s = "constexpr bool K = true;\nint x = 1, y = 2;\nstruct SM { int m; } sm{1}, sn{2};\n\
int b1() { decltype(auto) r = K ? x : y; r = 5; return x; }\n\
int b2() { decltype(auto) r = K ? sm.m : sn.m; r = 7; return sm.m; }\n\
decltype(auto) b3() { return K ? sm.m : sn.m; }\nint b3u() { const auto& rr = b3(); sm.m = 9; return rr; }\n\
decltype(auto) b4() { return K ? x : y; }\n\
int b5() { decltype(auto) r = K ? (x) : 1; r = 5; return x; }\n\
int b6() { decltype(auto) r = (K ? sm.m : sn.m); r = 7; return sm.m; }\n\
decltype(auto) b7() { return (K ? sm.m : sn.m); }\n\
auto b8() -> decltype(auto) { return K ? sm : sn; }\n";
    let mut c = Vec::new();
    for (i, n) in [(0usize, "K"), (1, "K"), (2, "K"), (3, "K"), (4, "K"), (5, "K"), (6, "K"), (7, "K")] {
        c.push((["b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8"][i], dec(kq(s, "K ?", i), true, vec![])));
        let _ = n;
    }
    run("e10 decltype(auto) (clang before/after: b1 5/1 b2 7/1 b3u 9/1 b5 1/5 b6 7/1)", s, &Declared::none(), c);
}

#[test]
fn e11_lambda_capture_dropped() {
    let s = "constexpr bool K = true;\nint cnt = 0;\nstruct N { int v; N(int v) : v(v) {} N(const N& o) : v(o.v) { ++cnt; } };\n\
int b1() { N a(1), b(2); auto l = [=] { return (K ? a : b).v; }; return cnt; }\n\
int b2() { N a(1), b(2); auto l = [=] { if (K) return a.v; else return b.v; }; return cnt; }\n\
int b3() { int a = 1, b = 2; auto l = [=] { return K ? a : b; }; return sizeof(l); }\n\
int b4() { N a(1), b(2); auto l = [=] { return K ? a.v : b.v; }; return cnt; }\n";
    let c = vec![("b1 ?:", dec(kq(s, "K ?", 0), true, vec![])), ("b2 if", dec(kq(s, "K)", 0), true, vec![])), ("b3 ?: ints", dec(kq(s, "K ?", 1), true, vec![])), ("b4 ?: members", dec(kq(s, "K ?", 2), true, vec![]))];
    run("e11 lambda capture dropped (clang before/after: b1 2/1 b2 2/1 b3 8/4 b4 2/1)", s, &Declared::none(), c);
}

#[test]
fn e12_implicit_move() {
    let s = "constexpr bool K = true;\nstruct M { int s = 0; M() {} M(const M&) : s(1) {} M(M&&) : s(2) {} };\n\
M i1() { M a, b; return (K ? a : b); }\nM i2() { M a, b; return K ? (a) : b; }\nM i3(M a, M b) { return K ? a : b; }\n\
auto i4 = []() -> M { M a, b; return K ? a : b; };\nstruct PM { M a; M b; };\nM i5() { PM pm; auto [p, q] = pm; return K ? p : q; }\n\
M i6() { static M a, b; return K ? a : b; }\nint i7() { int a = 1, b = 2; return K ? a : b; }\nint i8(int a, int b) { return (K ? a : b); }\n\
M i9() { M a, b; return K ? M(a) : b; }\nvoid i10() { M a, b; throw (K ? a : b); }\n\
M i11() { M a, b; M&& ra = static_cast<M&&>(a); return K ? ra : b; }\nM i12() { M a; return K ? a : M(); }\n";
    let mut c = Vec::new();
    for i in 0..12 {
        c.push((["i1 (K?a:b)", "i2 K?(a):b", "i3 params", "i4 lambda ->M", "i5 binding", "i6 static", "i7 int", "i8 int params paren", "i9 M(a)", "i10 throw", "i11 rvalue ref", "i12 a : M()"][i], dec(kq(s, "K ?", i), true, vec![])));
    }
    run("e12 implicit move (clang i1 i2 i3 i4 i10 i11 change; i5 i6 i7 i8 i9 same)", s, &Declared::none(), c);
}

#[test]
fn e13_cv_overload_misc() {
    let s = "constexpr bool K = true;\nint x = 1, y = 2;\nconst int cy = 2;\nvolatile int vy = 3;\nlong yl = 4;\nchar ch = 'a', ch2 = 'b';\nbool bo = true;\n\
int g(int&) { return 1; }\nint g(const int&) { return 2; }\nint h(int) { return 1; }\nint h(long) { return 2; }\nint k(int&) { return 1; }\nint k(int&&) { return 2; }\n\
int c1() { auto& r = K ? x : cy; return g(r); }\nint c2() { return K ? x : vy; }\nint c3() { return h(K ? x : yl); }\nint c4() { return k(K ? x : 1); }\n\
int c5() { int* p = &(K ? x : y); return *p; }\nint c6() { ++(K ? x : y); return x; }\nunsigned long c7() { return sizeof(K ? x : y); }\nunsigned long c8() { return sizeof(+(K ? ch : ch2)); }\n\
int c9() { auto r = K ? ch : 'b'; return sizeof(r); }\nint d1() { int r = K ? bo : false; return r; }\n\
int arr1[3], arr2[3];\nint d2() { int (&ra)[3] = K ? arr1 : arr2; return sizeof(ra); }\nint f1() { return 1; }\nint f2() { return 2; }\nint d3() { int (*fp)() = K ? f1 : f2; return fp(); }\nint d4() { int (*fp)() = K ? f1 : &f2; return fp(); }\n\
struct BB { int f : 3; int g : 3; int h; } bb{1, 2, 3};\nint d5() { const int& rf = bb.f; return K ? rf : bb.g; }\n\
int d6() { return g(K ? x : y); }\nint d7() { return k(K && bo ? 1 : 2); }\nint kb(bool&) { return 1; }\nint kb(bool&&) { return 2; }\nint d8() { return kb(K && bo); }\n\
template <int N> struct W { static constexpr int v = N; };\nint d9() { return W<K ? 3 : 4>::v; }\n";
    let mut c = Vec::new();
    let labels = ["c1 auto& cv", "c2 volatile", "c3 h(int/long)", "c4 k(&/&&)", "c5 &", "c6 ++", "c7 sizeof", "c8 sizeof promo", "c9 auto char", "d1 bool", "d2 ref arr", "d3 fn", "d4 fn/&fn", "d5 bf ref", "d6 g(lv)", "d9 tmpl arg"];
    let mut i = 0;
    for l in labels { c.push((l, dec(kq(s, "K ?", i), true, vec![]))); i += 1; }
    c.push(("d8 kb(K && bo)", neu(kq(s, "K && bo)", 0), LogicalOp::And, vec![])));
    run("e13 cv/overload/misc", s, &Declared::none(), c);
}

#[test]
fn e14_coroutine() {
    let s = "namespace std {\ntemplate <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };\n\
template <class P = void> struct coroutine_handle { static coroutine_handle from_address(void* a) noexcept { coroutine_handle h; h.p = a; return h; } void* address() const noexcept { return p; } void* p = nullptr; template <class Q> coroutine_handle(coroutine_handle<Q>) noexcept {} coroutine_handle() = default; };\n\
struct suspend_never { bool await_ready() const noexcept { return true; } void await_suspend(coroutine_handle<>) const noexcept {} void await_resume() const noexcept {} };\n}\n\
constexpr bool K = true;\nint last = 0;\n\
struct Gen { struct promise_type { Gen get_return_object() { return {}; } std::suspend_never initial_suspend() { return {}; } std::suspend_never final_suspend() noexcept { return {}; }\n\
std::suspend_never yield_value(int&) { last = 1; return {}; } std::suspend_never yield_value(int&&) { last = 2; return {}; } void return_void() {} void unhandled_exception() {} }; };\n\
Gen co1() { int a = 1; co_yield K ? a : 1; }\nGen co2() { int a = 1, b = 2; co_yield K ? a : b; }\n";
    let c = vec![("co1 a : 1", dec(kq(s, "K ?", 0), true, vec![])), ("co2 a : b", dec(kq(s, "K ?", 1), true, vec![]))];
    run("e14 co_yield (clang co1 2->1 change; co2 1/1 same)", s, &Declared::none(), c);
}

// ---------------------------------------------------------------- N-b
#[test]
fn e20_nb_enum_bool() {
    let s = "enum EB : bool { F, T };\nEB mode(int);\nint f() { if (mode(1) == T) return 1; return 2; }\n";
    for v in [B(true), B(false), S(1), S(0), S(2), S(-1), U(1), U(2), U(256), S(257)] {
        let d = decl(vec![root("mode", vec![S(1)], v.clone())]);
        let st = site(nth(s, "mode(1)", 0), "mode", vec![S(1)], v.clone());
        let c = vec![("T", dec(nth(s, "mode(1) == T", 0), true, vec![st.clone()])), ("F", dec(nth(s, "mode(1) == T", 0), false, vec![st]))];
        run(&format!("e20 EB root {v:?}"), s, &d, c);
    }
    let s2 = "enum class EC : bool { F, T };\nEC mode(int);\nint f() { if (mode(1) == EC::T) return 1; return 2; }\n";
    for v in [B(true), S(1), S(2), U(3)] {
        let d = decl(vec![root("mode", vec![S(1)], v.clone())]);
        let st = site(nth(s2, "mode(1)", 0), "mode", vec![S(1)], v.clone());
        let c = vec![("T", dec(nth(s2, "mode(1) == EC::T", 0), true, vec![st.clone()]))];
        run(&format!("e20 EC root {v:?}"), s2, &d, c);
    }
    let s3 = "bool mode(int);\nint f() { if (mode(1)) return 1; return 2; }\n";
    for v in [B(true), S(1), S(2), U(1)] {
        let d = decl(vec![root("mode", vec![S(1)], v.clone())]);
        let st = site(nth(s3, "mode(1)", 0), "mode", vec![S(1)], v.clone());
        let c = vec![("T", dec(nth(s3, "mode(1)", 0), true, vec![st.clone()]))];
        run(&format!("e20 plain bool root {v:?}"), s3, &d, c);
    }
}

// ---------------------------------------------------------------- dropped odr-uses
#[test]
fn e15_dropped_odr_use_instantiation() {
    let s = "constexpr bool K = true;\nint hits = 0;\nint reg() { ++hits; return 1; }\n\
template <class T> struct R { static int r; };\ntemplate <class T> int R<T>::r = reg();\n\
template <class T> int vt = reg();\n\
int f1() { return K ? 1 : R<int>::r; }\nint f2() { if (K) return 1; else return vt<long>; }\nint f3() { return K ? 1 : R<char>::r + 0; }\n";
    let c = vec![("f1 ?: R<int>::r", dec(kq(s, "K ?", 0), true, vec![])), ("f2 if vt<long>", dec(kq(s, "K)", 0), true, vec![])), ("f3", dec(kq(s, "K ?", 1), true, vec![]))];
    run("e15 dropped odr-use instantiates a dynamic initializer (clang hits 3 -> 0)", s, &Declared::none(), c);
}

#[test]
fn e16_case_label_in_dropped() {
    let s = "constexpr bool K = true;\nint f(int v) { int r = 0; switch (v) { case 1: if (K) { r = 1; } else { case 2: r = 2; } } return r; }\n";
    run("e16 case label in dropped else (must be refused)", s, &Declared::none(), vec![("if K", dec(kq(s, "K)", 0), true, vec![]))]);
}

// ---------------------------------------------------------------- X5
fn x5(name: &str, src: &str) {
    let d = decl(vec![root("a::on", vec![S(7)], B(true))]);
    let st = site(nth(src, "a::on(7)", 0), "a::on", vec![S(7)], B(true));
    run(name, src, &d, vec![("site", dec(nth(src, "a::on(7)", 0), true, vec![st]))]);
}

#[test]
fn x01_x5_lookup_variants() {
    let tail = "int f() { if (a::on(7)) return 1; return 2; }\n";
    let cases: &[(&str, &str)] = &[
        ("x5-1 brief: inline ns overload", "namespace a { inline namespace v1 { bool on(long); } bool on(int); }\n"),
        ("x5-2 inline ns inside unnamed ns", "namespace a { namespace { inline namespace v1 { bool on(long); } } bool on(int); }\n"),
        ("x5-3 using-directive in inline ns", "namespace b { bool on(long); }\nnamespace a { inline namespace v1 { using namespace b; } bool on(int); }\n"),
        ("x5-4 using-directive in unnamed ns", "namespace b { bool on(long); }\nnamespace a { namespace { using namespace b; } bool on(int); }\n"),
        ("x5-5 using-declaration in inline ns", "namespace b { bool on(long); }\nnamespace a { inline namespace v1 { using b::on; } bool on(int); }\n"),
        ("x5-6 using-decl in inline ns in unnamed ns", "namespace b { bool on(long); }\nnamespace a { namespace { inline namespace v1 { using b::on; } } bool on(int); }\n"),
        ("x5-7 friend in class in unnamed ns", "namespace a { namespace { struct C { friend bool on(long); }; } bool on(int); }\n"),
        ("x5-8 inline ns overload added after use", "namespace a { bool on(int); }\nint g() { return 0; }\n"),
        ("x5-9 fn template in inline ns", "namespace a { inline namespace v1 { template <class T> bool on(T); } bool on(int); }\n"),
        ("x5-10 fn template in unnamed ns", "namespace a { namespace { template <class T> bool on(T); } bool on(int); }\n"),
        ("x5-11 nested inline ns", "namespace a { inline namespace v1 { inline namespace v2 { bool on(long); } } bool on(int); }\n"),
        ("x5-12 reopened inline ns", "namespace a { inline namespace v1 {} bool on(int); }\nnamespace a::v1 { bool on(long); }\n"),
        ("x5-13 using-directive in inline ns, a has no on", "namespace b { bool on(int); }\nnamespace a { inline namespace v1 { using namespace b; } }\n"),
        ("x5-14 using-directive in nested inline ns", "namespace b { bool on(long); }\nnamespace a { inline namespace v1 { inline namespace v2 { using namespace b; } } bool on(int); }\n"),
    ];
    for (n, pre) in cases {
        let src = if n.starts_with("x5-8") {
            format!("{pre}{tail}namespace a {{ inline namespace v1 {{ bool on(long); }} }}\n")
        } else {
            format!("{pre}{tail}")
        };
        x5(n, &src);
    }
}

#[test]
fn e17_notreached_messages() {
    let s = "constexpr bool K = true;\nint a1[2], a2[3];\n\
int f1() { static_assert(K ? 1 : 0); return 1; }\n\
static_assert(K ? 1 : 0);\n\
int f3() { alignas(K ? 8 : 16) int v = 0; return v; }\n\
int f4() { [[assume(K ? 1 : 0)]]; return 1; }\n\
void f5() noexcept(K ? true : false) {}\n\
struct C6 { explicit(K ? true : false) C6(int) {} };\n\
int f7() { int s = 0; for (int v : K ? a1 : a1) s += v; return s; }\n\
int f8() { try { return K ? 1 : 2; } catch (...) { return K ? 3 : 4; } }\n\
struct C9 { int m; C9() : m(K ? 1 : 2) {} };\n\
int f10() { auto l = [](int p = K ? 1 : 2) { return p; }; return l(); }\n\
int f11() { int r; asm(\"\" : \"=r\"(r) : \"r\"(K ? 1 : 2)); return r; }\n\
int f12() { int r = 0; switch (int q = K ? 1 : 2; q) { default: r = q; } return r; }\n\
int f13() { if (int q = K ? 1 : 2; q) return 1; return 2; }\n\
enum E14 { e14 = K ? 1 : 2 };\n\
int f15() { int arr[K ? 1 : 2] = {}; return sizeof(arr); }\n";
    let labels = ["f1 static_assert in fn", "f2 global static_assert", "f3 alignas", "f4 [[assume]]", "f5 noexcept", "f6 explicit(bool)", "f7 range-for init", "f8 try", "f8 catch", "f9 mem-init", "f10 lambda default arg", "f11 asm operand", "f12 switch init", "f13 if init", "f14 enumerator", "f15 array bound"];
    let c: Vec<_> = labels.iter().enumerate().map(|(i, l)| (*l, dec(kq(s, "K ?", i), true, vec![]))).collect();
    run("e17 not-reached contexts and their message", s, &Declared::none(), c);
}

#[test]
fn e18_decltype_auto_more() {
    let s = "constexpr bool K = true;\nint x = 1, y = 2;\nint* px = &x;\nint arr[2] = {1, 2};\n\
decltype(auto) b9() { return K ? (x) : 1; }\n\
decltype(auto) b10() { return K ? *px : 1; }\n\
int b11() { decltype(auto) r = K ? arr[0] : 1; r = 5; return arr[0]; }\n\
int b12() { auto l = [&]() -> decltype(auto) { return K ? x : y; }; return 0; }\n\
int b13() { decltype(auto) r = K && x; return r; }\n";
    let c = vec![("b9 return K ? (x) : 1", dec(kq(s, "K ?", 0), true, vec![])), ("b10 return K ? *px : 1", dec(kq(s, "K ?", 1), true, vec![])), ("b11 var K ? arr[0] : 1", dec(kq(s, "K ?", 2), true, vec![])), ("b12 lambda -> decltype(auto)", dec(kq(s, "K ?", 3), true, vec![]))];
    run("e18 decltype(auto) more (clang: b9 b10 b11 change: int -> int&)", s, &Declared::none(), c);
}

#[test]
fn e19_bitint_vector_pointer_arith() {
    let s = "_BitInt(8) ba[4];\nconstexpr _BitInt(8)* pb = ba;\ntypedef int V4 __attribute__((vector_size(16)));\nV4 va[3];\nconstexpr V4* pv = va;\n\
unsigned _BitInt(65) bw[3];\n\
int f1() { if (ba + 1 == ba + 0) return 1; return 2; }\nint f2() { if (pb + 1 == pb) return 1; return 2; }\nint f3() { if ((pb + 2) - pb == 2) return 1; return 2; }\n\
int f4() { if (va + 1 == va) return 1; return 2; }\nint f5() { if (pv + 2 > pv + 1) return 1; return 2; }\nint f6() { if (bw + 1 == bw) return 1; return 2; }\n\
int f7() { if ((bw + 2) - bw == 2) return 1; return 2; }\nint f8() { if (&ba[1] == &ba[0]) return 1; return 2; }\n";
    run("e19 pointer arith over _BitInt / vector arrays (clang: f1 f2 f4 f6 f8 false; f3 f5 f7 true)", s, &Declared::none(), tfs(s, &[
        "ba + 1 == ba + 0", "pb + 1 == pb", "(pb + 2) - pb == 2", "va + 1 == va", "pv + 2 > pv + 1", "bw + 1 == bw", "(bw + 2) - bw == 2", "&ba[1] == &ba[0]"]));
}

#[test]
fn e21_offsetof_index_element_types() {
    let s = "struct BA { char c; _BitInt(8) arr[4]; };\ntypedef int V4 __attribute__((vector_size(16)));\nstruct VA { char c; V4 v[3]; };\n\
struct BW { char c; unsigned _BitInt(65) w[3]; };\nstruct In2 { int a; int b; };\nstruct OA { char c; In2 a[3]; };\n\
int f1() { if (__builtin_offsetof(BA, arr[2]) == 3) return 1; return 2; }\nint f2() { if (__builtin_offsetof(VA, v[2]) == 48) return 1; return 2; }\n\
int f3() { if (__builtin_offsetof(BW, w[2]) == 40) return 1; return 2; }\nint f4() { if (__builtin_offsetof(OA, a[2].b) == 24) return 1; return 2; }\n\
int f5() { if (__builtin_offsetof(BA, arr[0]) == 1) return 1; return 2; }\n";
    run("e21 offsetof with index over _BitInt / vector elements (clang: all true)", s, &Declared::none(), tfs(s, &[
        "__builtin_offsetof(BA, arr[2]) == 3", "__builtin_offsetof(VA, v[2]) == 48", "__builtin_offsetof(BW, w[2]) == 40", "__builtin_offsetof(OA, a[2].b) == 24", "__builtin_offsetof(BA, arr[0]) == 1"]));
}

#[test]
fn e22_nrvo_and_this_capture() {
    let s = "constexpr bool K = true;\nstruct M { int s = 0; M() {} M(const M&) : s(1) {} M(M&&) : s(2) {} };\n\
M n1() { M a, b; if (K) return a; else return b; }\n\
struct T { int m = 1; unsigned long g() { auto l = [&] { if (K) return 1; else return m; }; return sizeof(l); } };\n\
int n3() { int a = 1, b = 2; auto l = [&] { return K ? a : b; }; return sizeof(l); }\n";
    let c = vec![("n1 NRVO", dec(kq(s, "K)", 0), true, vec![])), ("n2 [&] this", dec(kq(s, "K)", 1), true, vec![])), ("n3 [&] ints", dec(kq(s, "K ?", 0), true, vec![]))];
    run("e22 NRVO enabled by the edit; [&] capture of this / locals dropped (clang: n1 s 2->0; n2 8->1; n3 16->8)", s, &Declared::none(), c);
}
