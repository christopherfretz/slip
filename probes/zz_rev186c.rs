//! Reviewer probes for WP-186 FR2 re-check (untracked; prefixed zz_).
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

// ============================================================ W6
#[test]
fn c01_w6_wide_through_kiln_constants() {
    let pre = include_str!("/Volumes/AgentWork/slip-helper/.build/review-186/c/cpp/zz_wide_pre.inc");
    let mut src = pre.to_owned();
    let conds = ["b1", "n1 == 1", "n2 == 1024", "b2", "b3", "n3 == 3", "b4", "EA == 1", "EB == 5", "i1", "i2", "i3", "i4", "k1", "s1 == 1"];
    for (i, c) in conds.iter().enumerate() {
        src.push_str(&format!("int f{i}() {{ if (({c})) return 1; return 2; }}\n"));
    }
    let mut claims = Vec::new();
    for c in conds {
        let needle = format!("(({c}))");
        let p = nth(&src, &needle, 0);
        let p = BytePlace::new(b"t.cpp", p.lo + 1, p.hi - 1);
        claims.push((c, dec(p.clone(), true, vec![])));
        claims.push((c, dec(p, false, vec![])));
    }
    run("c01 wide via constants (expected b1 F,n1 T,n2 T,b2 T,b3 F,n3 T,b4 T,EA T,EB T,i1..i4 T,k1 T,s1 T)", &src, &Declared::none(), claims);
}

#[test]
fn c02_w6_widths_and_ops() {
    for n in [129u32, 160, 192, 255, 256] {
        let ops = [
            format!("(unsigned _BitInt({n}))-1 == (unsigned _BitInt({n}))(unsigned __int128)-1"),
            format!("(_BitInt({n}))(unsigned __int128)-1 < 0"),
            format!("(bool)((unsigned _BitInt({n}))1 << 128)"),
            format!("(int)((unsigned _BitInt({n}))(unsigned __int128)-1 + 1) == 0"),
            format!("(unsigned __int128)((unsigned _BitInt({n}))-1) == (unsigned __int128)-1"),
            format!("(long)(-(_BitInt({n}))1) == -1"),
            format!("((unsigned _BitInt({n}))1 << 128) != 0"),
            format!("(unsigned _BitInt({n}))-1 > 0"),
            format!("sizeof(_BitInt({n})) == {}", if n <= 192 { if n <= 128 { 16 } else if n <= 192 {24} else {32} } else { 32 }),
            format!("((unsigned _BitInt({n}))3 >> 1) == 1"),
            format!("!(unsigned _BitInt({n}))((unsigned __int128)1 << 64 << 64)"),
            format!("((unsigned _BitInt({n}))-1 ? 1 : 0) == 1"),
        ];
        let mut src = String::new();
        for (i, o) in ops.iter().enumerate() {
            src.push_str(&format!("int f{i}() {{ if ({o}) return 1; return 2; }}\n"));
        }
        let mut claims = Vec::new();
        for o in &ops {
            claims.push(("op", dec(nth(&src, o, 0), true, vec![])));
            claims.push(("op", dec(nth(&src, o, 0), false, vec![])));
        }
        run(&format!("c02 width {n}"), &src, &Declared::none(), claims);
    }
}

#[test]
fn c03_w6_int128_and_shifts() {
    let ops = [
        "(__int128)((unsigned __int128)1 << 127) < 0",                       // T (impl-def conv)
        "((unsigned __int128)1 << 127) > 0",                                  // T
        "(unsigned __int128)-1 == ~(unsigned __int128)0",                     // T
        "-(__int128)((unsigned __int128)1 << 127) < 0",                       // UB overflow
        "((unsigned __int128)1 << 128) == 0",                                 // UB
        "((unsigned __int128)1 >> 128) == 0",                                 // UB
        "((__int128)1 << 127) < 0",                                           // T (C++20)
        "((__int128)1 << 127) * 2 == 0",                                      // UB overflow
        "(unsigned __int128)-1 + 1 == 0",                                     // T
        "((unsigned _BitInt(100))1 << 100) == 0",                             // UB
        "((unsigned _BitInt(100))1 << 99) != 0",                              // T
        "(1 << 32) == 0",                                                     // UB
        "(1u << 31) != 0",                                                    // T
        "(1 >> -1) == 0",                                                     // UB
        "(__int128)(unsigned __int128)-1 == -1",                              // T
        "(unsigned __int128)(__int128)-1 == (unsigned __int128)-1",           // T
        "(long long)(__int128)((unsigned __int128)1 << 64) == 0",             // T
        "(unsigned _BitInt(128))-1 == (unsigned __int128)-1",                 // T
        "(_BitInt(128))(unsigned __int128)-1 == -1",                          // T
    ];
    let mut src = String::new();
    for (i, o) in ops.iter().enumerate() {
        src.push_str(&format!("int f{i}() {{ if ({o}) return 1; return 2; }}\n"));
    }
    let mut claims = Vec::new();
    for o in &ops {
        claims.push(("op", dec(nth(&src, o, 0), true, vec![])));
        claims.push(("op", dec(nth(&src, o, 0), false, vec![])));
    }
    run("c03 int128 and shifts", &src, &Declared::none(), claims);
}

#[test]
fn c04_w6_roots() {
    // Root returning int, argument expression wide.
    let src = "bool on(int);\nint f() { if (on((int)((unsigned _BitInt(200))7))) return 1; return 2; }\n\
               int g() { if (on((int)(((unsigned _BitInt(200))1 << 140 >> 140) + 6))) return 1; return 2; }\n\
               unsigned _BitInt(200) w(int);\nint h() { if (w(1) == 0) return 1; return 2; }\n\
               unsigned __int128 q(int);\nint k() { if (q(1) == (unsigned __int128)-1) return 1; return 2; }\n";
    let d = decl(vec![
        root("on", vec![S(7)], B(true)),
        root("w", vec![S(1)], U(0)),
        root("q", vec![S(1)], U(u64::MAX)),
    ]);
    let p = nth(src, "on((int)((unsigned _BitInt(200))7))", 0);
    let p2 = nth(src, "w(1)", 0);
    let p3 = nth(src, "q(1)", 0);
    run("c04 wide root args/returns", src, &d, vec![
        ("on(wide 7)", dec(p.clone(), true, vec![site(p, "on", vec![S(7)], B(true))])),
        ("w(1)==0", dec(nth(src, "w(1) == 0", 0), true, vec![site(p2, "w", vec![S(1)], U(0))])),
        ("q(1)==max128 (root u64max)", dec(nth(src, "q(1) == (unsigned __int128)-1", 0), false, vec![site(p3, "q", vec![S(1)], U(u64::MAX))])),
    ]);
}

// ============================================================ W7
const PRE7: &str = "struct X { int v; constexpr operator int() const { return v; } };\n\
     struct A { static constexpr X value{1}; };\n\
     struct Bq { static constexpr bool value = true; };\n\
     constexpr bool K = true;\n\
     template <int N> struct P { static constexpr int v = N; };\n\
     constexpr int operator&&(X, bool) { return 42; }\n";

fn w7(name: &str, rest: &str, which_k: usize) {
    let s = format!("{PRE7}{rest}");
    let p = nth(&s, "K", which_k);
    run(name, &s, &Declared::none(), vec![
        ("neutral K", neu(p.clone(), LogicalOp::And, vec![])),
        ("const K", cst(p, B(true), vec![])),
    ]);
}

#[test]
fn c05_w7_contexts() {
    w7("local class member in fn template", "template <class T> int h() { struct L { int f() { return T::value && K; } }; return L().f(); }\nint u() { return h<A>() + h<Bq>(); }\n", 1);
    w7("local class member in fn template, nondependent K", "template <class T> int h() { struct L { int f() { if (K) return 1; return 2; } }; return L().f(); }\nint u() { return h<A>(); }\n", 1);
    w7("lambda in template default argument", "template <class T> int h(int x = [] { return T::value && K; }()) { return x; }\nint u() { return h<A>() + h<Bq>(); }\n", 1);
    w7("lambda in member default argument of class template", "template <class T> struct S { int m(int x = [] { return T::value && K; }()) { return x; } };\nint u() { return S<A>().m() + S<Bq>().m(); }\n", 1);
    w7("lambda in NSDMI of class template", "template <class T> struct S { int x = [] { return T::value && K; }(); };\nint u() { return S<A>().x + S<Bq>().x; }\n", 1);
    w7("lambda in variable template init", "template <class T> auto lv = [] { return T::value && K; };\nint u() { return lv<A>() + lv<Bq>(); }\n", 1);
    w7("lambda in variable template init, nondependent", "template <class T> auto lv = [] { if (K) return 1; return 2; };\nint u() { return lv<A>(); }\n", 1);
    w7("variable template", "template <class T> constexpr int vt = T::value && K;\nint u() { return vt<A> + vt<Bq>; }\n", 1);
    w7("variable template partial spec", "template <class T> constexpr int vt = 0;\ntemplate <class T> constexpr int vt<T*> = A::value && K;\nint u() { return vt<int*>; }\n", 1);
    w7("if constexpr discarded in template", "template <class T> int h() { if constexpr (sizeof(T) == 4) { return T::value && K; } else { return 2; } }\nint u() { return h<long>(); }\n", 1);
    w7("requires-expression nested req in template", "template <class T> concept C = requires { requires (T::value && K) == 1; };\nint u() { return C<Bq>; }\n", 1);
    w7("requires-expression in non-template", "constexpr bool rq = requires { requires (A::value && K) == 42; };\nint u() { return rq; }\n", 1);
    w7("friend defined in class template", "template <class T> struct S { friend int fr(S) { return T::value && K; } };\nint u() { return fr(S<A>()) + fr(S<Bq>()); }\n", 1);
    w7("friend defined in class template, nondep", "template <class T> struct S { friend int fr(S) { if (K) return 1; return 2; } };\nint u() { return fr(S<A>()); }\n", 1);
    w7("nested class of partial spec", "template <class T> struct Q;\ntemplate <class T> struct Q<T*> { struct N { int f() { return T::value && K; } }; };\nint u() { return Q<A*>::N().f(); }\n", 1);
    w7("nested class of partial spec, nondep", "template <class T> struct Q;\ntemplate <class T> struct Q<T*> { struct N { int f() { if (K) return 1; return 2; } }; };\nint u() { return Q<A*>::N().f(); }\n", 1);
    w7("member of class template specialization (explicit)", "template <class T> struct Q { int f() { return 0; } };\ntemplate <> struct Q<int> { int f() { if (K) return 1; return 2; } };\nint u() { return Q<int>().f(); }\n", 1);
    w7("generic lambda in nontemplate", "int u() { auto l = [](auto x) { if (K) return 1; return 2; }; return l(1); }\n", 1);
    w7("lambda in nontemplate (control)", "int u() { auto l = [] { if (K) return 1; return 2; }; return l(); }\n", 1);
    w7("abbreviated fn template", "int h(auto x) { return x && K; }\nint u() { return h(A::value) + h(true); }\n", 1);
    w7("member template of nontemplate class", "struct M { template <class T> int f() { if (K) return 1; return 2; } };\nint u() { return M().f<int>(); }\n", 1);
    w7("static_assert nontemplate", "static_assert(Bq::value && K);\nint u() { return 0; }\n", 1);
    w7("alignas in nontemplate", "struct alignas((Bq::value && K) ? 8 : 4) AL {};\nint u() { return sizeof(AL); }\n", 1);
    w7("noexcept in nontemplate", "int ne() noexcept(Bq::value && K) { return 1; }\nint u() { return ne(); }\n", 1);
    w7("decltype in nontemplate", "int u() { decltype(Bq::value && K) b = true; return b; }\n", 1);
    w7("sizeof in nontemplate", "int u() { return sizeof(Bq::value && K); }\n", 1);
    w7("enumerator in nontemplate", "enum EE { EV = Bq::value && K };\nint u() { return EV; }\n", 1);
    w7("enumerator in class template", "template <class T> struct EQ { enum { EV = T::value && K }; };\nint u() { return EQ<A>::EV + EQ<Bq>::EV; }\n", 1);
    w7("bit-field width in nontemplate", "struct BF { int b : (Bq::value && K) ? 3 : 4; };\nint u() { return sizeof(BF); }\n", 1);
    w7("default arg in nontemplate", "int da(int x = Bq::value && K) { return x; }\nint u() { return da(); }\n", 1);
    w7("NSDMI nontemplate", "struct NS { int x = Bq::value && K; };\nint u() { return NS().x; }\n", 1);
    w7("coroutine-free assume attr nontemplate", "int u() { [[assume(Bq::value && K)]]; return 1; }\n", 1);
    w7("template template param default", "template <class T, template <int> class Z = P> int tt() { return Z<(T::value && K)>::v; }\nint u() { return tt<A>(); }\n", 1);
    w7("CTAD with dependent", "template <class T> struct G { T t; };\ntemplate <class T> int g() { G gg{T::value && K}; return gg.t; }\nint u() { return g<A>(); }\n", 1);
    w7("fold expression", "template <class... T> int fe() { return (T::value && ... && K); }\nint u() { return fe<A>() + fe<Bq>(); }\n", 1);
    w7("pack in nondependent wrapper", "template <class... T> int fe() { return (K && ... && T::value); }\nint u() { return fe<Bq>(); }\n", 1);
    w7("dependent call argument", "template <class T> int dc(T t) { return f2(t, K && true); }\nint f2(int, bool b) { return b; }\nint u() { return dc(1); }\n", 1);
    w7("member of class template, dependent member function call arg", "template <class T> struct S { static int g(bool b) { return b; } int f() { return g(T::value && K); } };\nint u() { return S<A>().f(); }\n", 1);
}

// ============================================================ W8
fn w8(name: &str, src: &str, roots_v: &[(&str, AssumedValue)], sites: &[(&str, usize, &str)]) {
    let d = decl(roots_v.iter().map(|(n, v)| root(n, vec![S(7)], v.clone())).collect());
    let mut claims = Vec::new();
    for (text, n, r) in sites {
        let p = nth(src, text, *n);
        let v = roots_v.iter().find(|(nn, _)| nn == r).map(|(_, v)| v.clone()).unwrap();
        let dv = matches!(v, B(true));
        claims.push((*text, dec(p.clone(), dv, vec![site(p, r, vec![S(7)], v)])));
    }
    run(name, src, &d, claims);
}

#[test]
fn c06_w8_lookup() {
    // using-declarations bringing in more overloads
    let s = "namespace a { bool on(int); bool on(long); }\nnamespace b { using a::on; }\nint f() { if (b::on(7)) return 1; return 2; }\nint g() { if (a::on(7L)) return 1; return 2; }\n";
    w8("W8-1 using brings two overloads, root b::on", s, &[("b::on", B(true))], &[("b::on(7)", 0, "b::on")]);
    w8("W8-1b root a::on", s, &[("a::on", B(true))], &[("b::on(7)", 0, "a::on"), ("a::on(7L)", 0, "a::on")]);
    // using in class
    let s = "struct Bs { bool on(int); };\nstruct D : Bs { using Bs::on; bool on(long); };\nint f(D d) { if (d.on(7)) return 1; return 2; }\nint g(D d) { if (d.on(7L)) return 1; return 2; }\n";
    w8("W8-2 class using, root D::on", s, &[("D::on", B(true))], &[("d.on(7)", 0, "D::on"), ("d.on(7L)", 0, "D::on")]);
    w8("W8-2b root Bs::on", s, &[("Bs::on", B(true))], &[("d.on(7)", 0, "Bs::on"), ("d.on(7L)", 0, "Bs::on")]);
    w8("W8-2c root D::on via base only (D has none)", "struct Bs { bool on(int); };\nstruct D : Bs { };\nint f(D d) { if (d.on(7)) return 1; return 2; }\n", &[("D::on", B(true))], &[("d.on(7)", 0, "D::on")]);
    w8("W8-2d derived hides base (D::on(long) only)", "struct Bs { bool on(int); };\nstruct D : Bs { bool on(long); };\nint f(D d) { if (d.on(7)) return 1; return 2; }\nint g(Bs b) { if (b.on(7)) return 1; return 2; }\n", &[("D::on", B(true))], &[("d.on(7)", 0, "D::on"), ("b.on(7)", 0, "D::on")]);
    // nested inline namespaces
    let s = "namespace ns { inline namespace v1 { inline namespace v2 { bool g(int); } } }\nint f() { if (ns::g(7)) return 1; return 2; }\n";
    w8("W8-3 nested inline, root ns::g", s, &[("ns::g", B(true))], &[("ns::g(7)", 0, "ns::g")]);
    let s = "namespace ns { inline namespace v1 { bool g(long); inline namespace v2 { bool g(int); } } }\nint f() { if (ns::g(7)) return 1; return 2; }\nint h() { if (ns::v1::g(7L)) return 1; return 2; }\n";
    w8("W8-3b nested inline with mid overload, root ns::v1::v2::g", s, &[("ns::v1::v2::g", B(true))], &[("ns::g(7)", 0, "ns::v1::v2::g"), ("ns::v1::g(7L)", 0, "ns::v1::v2::g")]);
    w8("W8-3c same, root ns::g", s, &[("ns::g", B(true))], &[("ns::g(7)", 0, "ns::g")]);
    w8("W8-3d same, root ns::v1::g", s, &[("ns::v1::g", B(true))], &[("ns::v1::g(7L)", 0, "ns::v1::g")]);
    // inline reopened without keyword
    let s = "namespace ns { inline namespace v1 { } }\nnamespace ns { namespace v1 { bool g(int); } bool g(long); }\nint f() { if (ns::g(7L)) return 1; return 2; }\n";
    w8("W8-3e inline reopened w/o keyword + outer overload, root ns::g", s, &[("ns::g", B(true))], &[("ns::g(7L)", 0, "ns::g")]);
    // sibling non-inline
    let s = "namespace ns { inline namespace v1 { bool g(int); } namespace v2 { bool g(long); } }\nint f() { if (ns::g(7)) return 1; return 2; }\nint h() { if (ns::v2::g(7)) return 1; return 2; }\n";
    w8("W8-3f sibling non-inline, root ns::g", s, &[("ns::g", B(true))], &[("ns::g(7)", 0, "ns::g"), ("ns::v2::g(7)", 0, "ns::g")]);
    // extern "C" variants
    let s = "namespace b { extern \"C++\" { bool on(int); } bool on(long); }\nint f() { if (b::on(7L)) return 1; return 2; }\n";
    w8("W8-4 linkage-spec block + overload, root b::on", s, &[("b::on", B(true))], &[("b::on(7L)", 0, "b::on")]);
    let s = "namespace b { extern \"C\" { bool con(int); } bool con(long); }\nint f() { if (b::con(7L)) return 1; return 2; }\n";
    w8("W8-4b extern C block + C++ overload, root b::con", s, &[("b::con", B(true))], &[("b::con(7L)", 0, "b::con")]);
    let s = "namespace a { extern \"C\" bool con(int); }\nnamespace b { extern \"C\" bool con(int); bool con(long); }\nint f() { if (a::con(7)) return 1; return 2; }\nint g() { if (b::con(7L)) return 1; return 2; }\nint h() { if (b::con(7)) return 1; return 2; }\n";
    w8("W8-4c extern C in two ns, b has overload, root a::con", s, &[("a::con", B(true))], &[("a::con(7)", 0, "a::con"), ("b::con(7L)", 0, "a::con"), ("b::con(7)", 0, "a::con")]);
    w8("W8-4d same, root b::con", s, &[("b::con", B(true))], &[("b::con(7L)", 0, "b::con")]);
    w8("W8-4e extern C two ns, same values", "namespace a { extern \"C\" bool con(int); }\nnamespace b { extern \"C\" bool con(int); }\nint f() { if (a::con(7)) return 1; return 2; }\nint g() { if (b::con(7)) return 1; return 2; }\n", &[("a::con", B(true)), ("b::con", B(true))], &[("a::con(7)", 0, "a::con"), ("b::con(7)", 0, "b::con"), ("b::con(7)", 0, "a::con")]);
    w8("W8-4f extern C global + ns", "extern \"C\" bool con(int);\nnamespace b { extern \"C\" bool con(int); }\nint f() { if (con(7)) return 1; return 2; }\n", &[("b::con", B(true))], &[("con(7)", 0, "b::con")]);
    // function + function template
    w8("W8-5 fn + fn template, same ns", "namespace a { bool on(int); template <class T> bool on(T); }\nint f() { if (a::on(7)) return 1; return 2; }\n", &[("a::on", B(true))], &[("a::on(7)", 0, "a::on")]);
    w8("W8-5b fn template only", "namespace a { template <class T> bool on(T); }\nint f() { if (a::on(7)) return 1; return 2; }\n", &[("a::on", B(true))], &[("a::on(7)", 0, "a::on")]);
    w8("W8-5c fn template declared after call", "namespace a { bool on(int); }\nint f() { if (a::on(7)) return 1; return 2; }\nnamespace a { template <class T> bool on(T); }\n", &[("a::on", B(true))], &[("a::on(7)", 0, "a::on")]);
    // hidden friends
    let s = "namespace n { struct S { friend bool hf(S, int); }; bool hf(long); }\nint f() { if (n::hf(7)) return 1; return 2; }\n";
    w8("W8-6 hidden friend + ns overload, root n::hf", s, &[("n::hf", B(true))], &[("n::hf(7)", 0, "n::hf")]);
    let s = "namespace n { struct S { friend bool hf(int) { return false; } }; }\nnamespace n { bool hf(int); }\nint f() { if (n::hf(7)) return 1; return 2; }\n";
    w8("W8-6b friend then ns redecl", s, &[("n::hf", B(true))], &[("n::hf(7)", 0, "n::hf")]);
    let s = "namespace n { struct S { friend bool hf(int) { return false; } }; bool hf(long); }\nnamespace n { bool hf(int); }\nint f() { if (n::hf(7)) return 1; return 2; }\nint g() { if (n::hf(7L)) return 1; return 2; }\n";
    w8("W8-6c friend redecl + overload", s, &[("n::hf", B(true))], &[("n::hf(7)", 0, "n::hf"), ("n::hf(7L)", 0, "n::hf")]);
    let s = "namespace n { enum E { X = 7 }; struct S { friend bool hf2(E) { return true; } }; }\nint f() { if (hf2(n::X)) return 1; return 2; }\n";
    w8("W8-6d hidden friend via ADL, root n::hf2", s, &[("n::hf2", B(true))], &[("hf2(n::X)", 0, "n::hf2")]);
    w8("W8-6e hidden friend via ADL, root n::S::hf2", s, &[("n::S::hf2", B(true))], &[("hf2(n::X)", 0, "n::S::hf2")]);
    // ADL-only
    let s = "namespace n { enum E { X = 7 }; bool adl(E); }\nnamespace m { bool adl(int); }\nusing namespace m;\nint f() { if (adl(n::X)) return 1; return 2; }\nint g() { if (adl(7)) return 1; return 2; }\n";
    w8("W8-7 ADL call, root n::adl", s, &[("n::adl", B(true))], &[("adl(n::X)", 0, "n::adl"), ("adl(7)", 0, "n::adl")]);
    w8("W8-7b root m::adl", s, &[("m::adl", B(true))], &[("adl(n::X)", 0, "m::adl"), ("adl(7)", 0, "m::adl")]);
    w8("W8-7c root adl (global, via directive)", s, &[("adl", B(true))], &[("adl(7)", 0, "adl")]);
    // default args
    let s = "namespace a { bool on(int, int = 3); }\nint f() { if (a::on(7)) return 1; return 2; }\n";
    w8("W8-8 default arg, root arity 1", s, &[("a::on", B(true))], &[("a::on(7)", 0, "a::on")]);
    let s = "namespace a { bool on(int x = 7); }\nint f() { if (a::on()) return 1; return 2; }\nint g() { if (a::on(7)) return 1; return 2; }\n";
    w8("W8-8b default arg value 7", s, &[("a::on", B(true))], &[("a::on(7)", 0, "a::on")]);
    // redeclaration in a nested block
    let s = "namespace b { bool on(long); void g() { bool on(int); } }\nint f() { if (b::on(7)) return 1; return 2; }\n";
    w8("W8-9 block-scope decl other overload", s, &[("b::on", B(true))], &[("b::on(7)", 0, "b::on")]);
    // static member and non-static same name
    let s = "struct M { static bool on(int); bool on(long) const; };\nint f() { if (M::on(7)) return 1; return 2; }\n";
    w8("W8-10 static + nonstatic overloads", s, &[("M::on", B(true))], &[("M::on(7)", 0, "M::on")]);
    // unnamed namespace member + global overload
    let s = "namespace { bool on(int); }\nbool on(long);\nint f() { if (on(7L)) return 1; return 2; }\n";
    w8("W8-11 anon + global overload, root on", s, &[("on", B(true))], &[("on(7L)", 0, "on")]);
    // namespace alias
    let s = "namespace a { bool on(int); }\nnamespace al = a;\nint f() { if (al::on(7)) return 1; return 2; }\n";
    w8("W8-12 alias root al::on", s, &[("al::on", B(true))], &[("al::on(7)", 0, "al::on")]);
    w8("W8-12b alias root a::on", s, &[("a::on", B(true))], &[("al::on(7)", 0, "a::on")]);
    // using-declaration at block scope
    let s = "namespace a { bool on(int); }\nnamespace b { bool on(long); }\nint f() { using a::on; if (b::on(7)) return 1; return 2; }\n";
    w8("W8-13 block using irrelevant, root b::on", s, &[("b::on", B(true))], &[("b::on(7)", 0, "b::on")]);
    // global using-declaration
    let s = "namespace a { bool on(int); }\nusing a::on;\nbool on(long);\nint f() { if (::on(7L)) return 1; return 2; }\n";
    w8("W8-14 global using + overload, root on", s, &[("on", B(true))], &[("::on(7L)", 0, "on")]);
    // enum with same name as function (hidden)
    let s = "namespace a { enum on { Z }; bool on(int); }\nint f() { if (a::on(7)) return 1; return 2; }\n";
    w8("W8-15 enum named like the function", s, &[("a::on", B(true))], &[("a::on(7)", 0, "a::on")]);
    // variable named like the function in an inline namespace
    let s = "namespace a { bool on(int); inline namespace v { extern bool (*on2)(int); } }\nint f() { if (a::on(7)) return 1; return 2; }\n";
    w8("W8-16 control", s, &[("a::on", B(true))], &[("a::on(7)", 0, "a::on")]);
    // function pointer call
    let s = "namespace a { bool on(int); }\nint f() { if ((&a::on)(7)) return 1; return 2; }\nint g() { if ((*a::on)(7)) return 1; return 2; }\nint h() { auto p = &a::on; if (p(7)) return 1; return 2; }\n";
    w8("W8-17 calls via &/* of function", s, &[("a::on", B(true))], &[("(&a::on)(7)", 0, "a::on"), ("(*a::on)(7)", 0, "a::on"), ("p(7)", 0, "a::on")]);
    // member function: virtual final etc.
    let s = "struct V { virtual bool on(int); };\nstruct W final : V { bool on(int) override; };\nint f(W& w) { if (w.on(7)) return 1; return 2; }\nint g(V& v) { if (v.V::on(7)) return 1; return 2; }\n";
    w8("W8-18 final override, root W::on", s, &[("W::on", B(true))], &[("w.on(7)", 0, "W::on")]);
    w8("W8-18b qualified V::on call, root V::on", s, &[("V::on", B(true))], &[("v.V::on(7)", 0, "V::on")]);
    // using-declaration of the function's own namespace in a nested class? constructors? skip
    // template specialisation of class: member of H<int>
    let s = "template <class T> struct H { static bool on(int); };\nint f() { if (H<int>::on(7)) return 1; return 2; }\n";
    w8("W8-19 member of class template specialisation", s, &[("H<int>::on", B(true))], &[("H<int>::on(7)", 0, "H<int>::on")]);
    // two TUs not possible here; contradictory same-name same-args roots
    let s = "bool on(int);\nint f() { if (on(7)) return 1; return 2; }\n";
    let d = std::panic::catch_unwind(|| decl(vec![root("on", vec![S(7)], B(true)), root("on", vec![S(7)], B(false))]));
    println!("=== W8-20 same-name contradictory roots accepted by Declared? {}", d.is_ok());
    let d = decl(vec![root("on", vec![S(7)], B(true)), root("on", vec![U(7)], B(false))]);
    let p = nth(s, "on(7)", 0);
    run("W8-21 Signed(7) vs Unsigned(7) roots, different values", s, &d, vec![
        ("on(7) S", dec(p.clone(), true, vec![site(p.clone(), "on", vec![S(7)], B(true))])),
        ("on(7) U", dec(p.clone(), false, vec![site(p, "on", vec![U(7)], B(false))])),
    ]);
    let d = decl(vec![root("on", vec![S(7)], B(true)), root("on", vec![B(true)], B(false))]);
    let s2 = "bool on(bool);\nint f() { if (on(7)) return 1; return 2; }\n";
    let p = nth(s2, "on(7)", 0);
    run("W8-22 on(bool) called with 7: roots S(7)=T and B(true)=F", s2, &d, vec![
        ("S7", dec(p.clone(), true, vec![site(p.clone(), "on", vec![S(7)], B(true))])),
        ("Btrue", dec(p.clone(), false, vec![site(p, "on", vec![B(true)], B(false))])),
    ]);
}

// ============================================================ SF1 / Q2
#[test]
fn c07_sf1_enum_ranges_structural() {
    let pre = "enum E1 { A1 };\nenum E3 { A3, B3, C3 };\nenum E5 { A5 = 5 };\nenum N1 { X1 = -1 };\nenum N2 { X2 = -3, Y2 = 2 };\nenum N3 { X3 = -4 };\nenum N4 { X4 = -5 };\n\
               enum Big { BA = 0x80000000u };\nenum class Sc { a, b };\ntypedef enum { TP, TQ } TE;\nusing UE = E3;\ntemplate <int N> struct H { enum E { A = N }; };\nenum Empty {};\n\
               enum EB : bool { F, T };\nenum class EBs : bool { Fs, Ts };\nenum EU8 : unsigned char { U0 };\n\
               constexpr E1 mk(int x) { return static_cast<E1>(x); }\n";
    let conds: &[(&str, &str)] = &[
        ("static_cast<E1>(1) == 1", "T"), ("static_cast<E1>(2) == 2", "UB"),
        ("static_cast<E3>(3) == 3", "T"), ("static_cast<E3>(4) == 4", "UB"),
        ("static_cast<E5>(7) == 7", "T"), ("static_cast<E5>(8) == 8", "UB"),
        ("static_cast<N1>(0) == 0", "T"), ("static_cast<N1>(-1) == -1", "T"), ("static_cast<N1>(1) == 1", "UB"), ("static_cast<N1>(-2) == -2", "UB"),
        ("static_cast<N2>(-4) == -4", "T"), ("static_cast<N2>(3) == 3", "T"), ("static_cast<N2>(4) == 4", "UB"), ("static_cast<N2>(-5) == -5", "UB"),
        ("static_cast<N3>(3) == 3", "T"), ("static_cast<N3>(4) == 4", "UB"),
        ("static_cast<N4>(-8) == -8", "T"), ("static_cast<N4>(7) == 7", "T"), ("static_cast<N4>(8) == 8", "UB"),
        ("static_cast<Big>(0xffffffffu) == 0xffffffffu", "T"),
        ("static_cast<Sc>(12345) == static_cast<Sc>(12345)", "T"), ("(int)static_cast<Sc>(12345) == 12345", "T"),
        ("static_cast<TE>(1) == TQ", "T"), ("static_cast<TE>(2) == 2", "UB"),
        ("static_cast<UE>(3) == 3", "T"), ("static_cast<UE>(4) == 4", "UB"),
        ("static_cast<H<5>::E>(7) == 7", "T"), ("static_cast<H<5>::E>(8) == 8", "UB"),
        ("static_cast<Empty>(1) == 1", "T"), ("static_cast<Empty>(2) == 2", "UB"),
        ("static_cast<EB>(2) == T", "T(clang: bool conversion)"), ("(int)static_cast<EB>(2) == 1", "T"), ("(int)static_cast<EB>(2) == 0", "F"),
        ("static_cast<EBs>(2) == EBs::Ts", "T"), ("static_cast<EB>(1) == T", "T"),
        ("static_cast<EU8>(300) == 44", "T"),
        ("static_cast<E1>(static_cast<E3>(1)) == 1", "T"), ("static_cast<E1>(static_cast<E3>(2)) == 2", "UB"),
        ("static_cast<E3>(4.0) == 4", "UB(clang accepts, runtime 4)"), ("static_cast<E3>(2.0) == 2", "T"),
        ("(E1)2 == 2", "UB"), ("E1(2) == 2", "UB"),
        ("mk(1) == 1", "T"), ("mk(5) == 5", "UB (via call)"),
        ("__builtin_bit_cast(E1, 5) == 5", "bitcast: clang? "),
        ("static_cast<E3>(true) == 1", "T"),
        ("static_cast<E1>(A1) == 0", "T"),
    ];
    let mut src = pre.to_owned();
    for (i, (c, _)) in conds.iter().enumerate() {
        src.push_str(&format!("int f{i}() {{ if ({c}) return 1; return 2; }}\n"));
    }
    let mut claims = Vec::new();
    for (c, exp) in conds {
        claims.push((*exp, dec(nth(&src, c, 0), true, vec![])));
        claims.push((*exp, dec(nth(&src, c, 0), false, vec![])));
    }
    run("c07 enum casts (label = clang truth)", &src, &Declared::none(), claims);

    // Out-of-range value stored in a const / constexpr variable.
    let s = "enum E1 { A1 };\nconst E1 ce = static_cast<E1>(5);\nint f() { if (ce == 5) return 1; return 2; }\nconstexpr E1 cx = static_cast<E1>(5);\nint g() { if (cx == 5) return 1; return 2; }\n";
    run("c07b ranged enum in const/constexpr var (clang: ce dynamic UB; cx ill-formed)", s, &Declared::none(), {
        let mut v = tf("ce == 5", s, "ce == 5", 0);
        v.extend(tf("cx == 5", s, "cx == 5", 0));
        v
    });
}

#[test]
fn c08_sf1_roots() {
    let mk = |ety: &str, edecl: &str, cond: &str, v: AssumedValue| {
        let s = format!("{edecl}\n{ety} mode(int);\nint f() {{ if ({cond}) return 1; return 2; }}\n");
        let d = decl(vec![root("mode", vec![S(1)], v.clone())]);
        let p = nth(&s, "mode(1)", 0);
        let pc = nth(&s, cond, 0);
        run(&format!("c08 root {ety} = {v:?} ; cond `{cond}`"), &s, &d, vec![
            ("T", dec(pc.clone(), true, vec![site(p.clone(), "mode", vec![S(1)], v.clone())])),
            ("F", dec(pc, false, vec![site(p, "mode", vec![S(1)], v)])),
        ]);
    };
    mk("E3", "enum E3 { A3, B3, C3 };", "mode(1) == 3", S(3));
    mk("E3", "enum E3 { A3, B3, C3 };", "mode(1) == 4", S(4));
    mk("N2", "enum N2 { X2 = -3, Y2 = 2 };", "mode(1) == -4", S(-4));
    mk("N2", "enum N2 { X2 = -3, Y2 = 2 };", "mode(1) == 3", S(3));
    mk("N2", "enum N2 { X2 = -3, Y2 = 2 };", "mode(1) == 4", S(4));
    mk("N2", "enum N2 { X2 = -3, Y2 = 2 };", "mode(1) == -5", S(-5));
    mk("EB", "enum EB : bool { F, T };", "mode(1) == T", S(1));
    mk("EB", "enum EB : bool { F, T };", "mode(1) == T", B(true));
    mk("EB", "enum EB : bool { F, T };", "mode(1) == F", S(2));
    mk("TE", "typedef enum { TP, TQ } TE;", "mode(1) == TQ", S(1));
    mk("TE", "typedef enum { TP, TQ } TE;", "mode(1) == TQ", S(2));
    mk("UE", "enum E3 { A3, B3, C3 }; using UE = E3;", "mode(1) == 4", S(4));
    mk("H<5>::E", "template <int N> struct H { enum E { A = N }; };", "mode(1) == 7", S(7));
    mk("H<5>::E", "template <int N> struct H { enum E { A = N }; };", "mode(1) == 8", S(8));
    mk("Big", "enum Big { BA = 0x80000000u };", "mode(1) == 0xffffffffu", U(0xffffffff));
    mk("Big", "enum Big { BA = 0x80000000u };", "mode(1) == 0xffffffffu", S(-1));
    mk("Sc", "enum class Sc : unsigned char { a };", "(int)mode(1) == 255", U(255));
    mk("Sc", "enum class Sc : unsigned char { a };", "(int)mode(1) == 256", U(256));
    mk("const E3&", "enum E3 { A3, B3, C3 };", "mode(1) == 4", S(4));
}

// ============================================================ Q4
#[test]
fn c09_kiln_orphan_cast_dump() {
    let src = "constexpr unsigned kb = 5;\nint g() { return kb > 0; }\nint h() { return 0 < kb; }\nint k() { return kb + 1 > 0 && kb == 5; }\n";
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std: "c++20" };
    let r = parse_with_pp_record(&snippet, &Extra::default(), |parsed| {
        let c = Checker::new(ClaimUnit::from_parsed(parsed));
        let ast = parsed.ast;
        let n = ast.exprs.len();
        let mut parent = std::collections::HashMap::new();
        let mut kids = Vec::new();
        for i in 1..=n {
            let e = ExprId::new(i as u32);
            kids.clear();
            ast.exprs.children_into(e, &ast.lists, &mut kids);
            for &k in &kids {
                parent.entry(k).or_insert_with(Vec::new).push(e);
            }
        }
        let mut s = String::new();
        for i in 1..=n {
            let e = ExprId::new(i as u32);
            let pl = c.expr_place(e);
            let txt = pl.as_ref().map(|p| &src[p.lo as usize..p.hi as usize]).unwrap_or("?");
            let k = ast.exprs.get(e).kind();
            let ck = if matches!(k, slip_kiln::kiln::ast::expr::ExprKind::ImplicitCastExpr) { format!("{:?}", ast.exprs.cast_kind(e)) } else { String::new() };
            s.push_str(&format!("  e{i} {k:?} {ck} `{txt}` parents={:?}\n", parent.get(&e).map(|v| v.iter().map(|x| x.raw()).collect::<Vec<_>>())));
        }
        s
    });
    println!("=== c09 dump:\n{}", r.unwrap_or_else(|e| e));
    let d = Declared::none();
    run("c09 claims on kb", src, &d, vec![
        ("kb in kb>0 const 5", cst(nth(src, "kb", 1), U(5), vec![])),
        ("kb in 0<kb const 5", cst(nth(src, "kb", 2), U(5), vec![])),
        ("kb > 0 decided", dec(nth(src, "kb > 0", 0), true, vec![])),
        ("kb+1>0 neutral", neu(nth(src, "kb + 1 > 0", 0), LogicalOp::And, vec![])),
        ("kb==5 neutral (rhs)", neu(nth(src, "kb == 5", 0), LogicalOp::And, vec![])),
        ("kb in kb==5 (lhs of ==)", cst(nth(src, "kb", 4), U(5), vec![])),
    ]);
}

// ============================================================ misc
#[test]
fn c10_misc_neutral_kept_type() {
    let s = "constexpr bool K = true;\nint x5 = 5;\nint f() { int y = K && x5; return y; }\nunsigned long g() { return sizeof(K && x5); }\n";
    run("c10 neutral K in `int y = K && x5` (edit to `x5` would change y 1->5)", s, &Declared::none(), vec![
        ("K &&", neu(nth(s, "K", 1), LogicalOp::And, vec![])),
        ("sizeof", neu(nth(s, "K", 2), LogicalOp::And, vec![])),
    ]);
}
