//! Reviewer probes for WP-186 FR1 re-check (untracked).
#![allow(clippy::all, unused)]
use std::collections::HashMap;

use slip_digest::claims::{Checker, ClaimUnit};
use slip_kiln::snippet::{Extra, Snippet, parse_pair_with_pp_record, parse_with_pp_record};
use slip_model::claims::{
    AssumedSite, AssumedValue, BytePlace, ClaimKind, FloatFormatTag, LogicalOp, RootAssumption,
    RootShape, TypedClaim,
};
use slip_model::declared::Declared;
use slip_verify::claims::ClaimOutcome;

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

fn one(name: &str, std: &str, src: &str, d: &Declared, claims: Vec<TypedClaim>) {
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std };
    let r = parse_with_pp_record(&snippet, &Extra::default(), |parsed| {
        if parsed.errors != 0 {
            return format!("PARSE ERRORS: {}", parsed.diagnostics);
        }
        let mut c = Checker::new(ClaimUnit::from_parsed(parsed));
        let roots = c.find_root_sites(d);
        let mut s = format!("roots={:?}\n", roots.iter().map(|r| (r.place.lo, r.place.hi)).collect::<Vec<_>>());
        for cl in &claims {
            let out = c.check_claim(cl, d, None);
            s.push_str(&format!("  claim {:?}@{}..{} -> {:?}\n", cl.kind, cl.place.lo, cl.place.hi, out));
        }
        s
    });
    println!("=== {name}: {}", match r { Ok(s) => s, Err(e) => format!("ERR/PANIC: {e}") });
}

fn pair(name: &str, pre: &str, post: &str, claim: TypedClaim) {
    let a = Snippet { files: &[("t.cpp", pre)], main: "t.cpp", include: &[], std: "c++20" };
    let b = Snippet { files: &[("t.cpp", post)], main: "t.cpp", include: &[], std: "c++20" };
    let d = Declared::none();
    let r = parse_pair_with_pp_record(&a, &b, &Extra::default(), |p, q| {
        if p.errors != 0 || q.errors != 0 {
            return format!("PARSE ERRORS: {} {}", p.diagnostics, q.diagnostics);
        }
        let mut pc = Checker::new(ClaimUnit::from_parsed(p));
        let mut qc = Checker::new(ClaimUnit::from_parsed(q));
        format!("{:?}", pc.check_claim(&claim, &d, Some(&mut qc)))
    });
    println!("=== {name}: {}", match r { Ok(s) => s, Err(e) => format!("ERR/PANIC: {e}") });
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
use AssumedValue::{Bool as B, Signed as S};


fn onex(name: &str, files: &[(&str, &str)], args: &[&str], d: &Declared, claims: Vec<TypedClaim>) {
    let snippet = Snippet { files, main: "t.cpp", include: &[], std: "c++20" };
    let extra = Extra { args, target: None };
    let r = parse_with_pp_record(&snippet, &extra, |parsed| {
        if parsed.errors != 0 {
            return format!("PARSE ERRORS: {}", parsed.diagnostics);
        }
        let mut c = Checker::new(ClaimUnit::from_parsed(parsed));
        let roots = c.find_root_sites(d);
        let mut s = format!("roots={:?}\n", roots.iter().map(|r| (r.place.lo, r.place.hi, r.expr_id)).collect::<Vec<_>>());
        for cl in &claims {
            let out = c.check_claim(cl, d, None);
            let short = match &out { ClaimOutcome::Proved(_) => "PROVED".to_owned(), o => format!("{o:?}").chars().take(260).collect() };
            s.push_str(&format!("  claim {:?}@{}..{} -> {}\n", cl.kind, cl.place.lo, cl.place.hi, short));
        }
        if !c.diagnostics().is_empty() { s.push_str(&format!("  DIAG {:?}\n", c.diagnostics())); }
        s
    });
    println!("=== {name}: {}", match r { Ok(s) => s, Err(e) => format!("ERR/PANIC: {e}") });
}
fn one1(name: &str, src: &str, d: &Declared, claims: Vec<TypedClaim>) { onex(name, &[("t.cpp", src)], &[], d, claims) }

// ---------------- W1 variants ----------------
#[test]
fn q01_w1() {
    let pre = "struct A { static constexpr bool value = true; static constexpr int id = 7; };\nstruct Bq { static constexpr bool value = false; static constexpr int id = 8; };\nconstexpr bool K = true;\n";
    // a. non-template calling template (concrete; informative)
    let s = format!("{pre}template <class T> constexpr bool tv() {{ return T::value; }}\nint u() {{ if (tv<A>()) return 1; return 2; }}\n");
    one1("q01a nontemplate calls template", &s, &Declared::none(), vec![dec(nth(&s, "tv<A>()", 0), true, vec![])]);
    // b. class template's non-template member
    let s = format!("{pre}template <class T> struct S {{ int f() {{ if (T::value) return 1; return 2; }} int g() {{ if (K) return 1; return 2; }} int h() {{ return K && T::value; }} }};\nint u() {{ return S<A>().f() + S<Bq>().f() + S<A>().g() + S<Bq>().h(); }}\n");
    one1("q01b class tmpl member", &s, &Declared::none(), vec![
        dec(nth(&s, "T::value", 0), true, vec![]), dec(nth(&s, "K", 1), true, vec![]), neu(nth(&s, "K", 2), LogicalOp::And, vec![])]);
    // c. lambda in a template
    let s = format!("{pre}template <class T> int h() {{ auto l = [] {{ if (T::value) return 1; return 2; }}; return l(); }}\nint u() {{ return h<A>() + h<Bq>(); }}\n");
    one1("q01c lambda in tmpl", &s, &Declared::none(), vec![dec(nth(&s, "T::value", 0), true, vec![]), dec(nth(&s, "T::value", 0), false, vec![])]);
    // d. variable template
    let s = format!("{pre}template <class T> constexpr bool vt = T::value;\nint u() {{ if (vt<A>) return 1; return vt<Bq> ? 3 : 4; }}\n");
    one1("q01d var tmpl", &s, &Declared::none(), vec![cst(nth(&s, "T::value", 0), B(true), vec![]), dec(nth(&s, "vt<A>", 0), true, vec![]), dec(nth(&s, "vt<Bq>", 0), false, vec![])]);
    // e. if constexpr removed branch
    let s = format!("{pre}template <class T> int h() {{ if constexpr (T::value) {{ return 1; }} else {{ if (T::id == 8) return 2; return 3; }} }}\nint u() {{ return h<A>() + h<Bq>(); }}\nint w() {{ if constexpr (true) {{ return 1; }} else {{ if (A::id == 8) return 2; return 3; }} }}\n");
    one1("q01e if constexpr", &s, &Declared::none(), vec![dec(nth(&s, "T::id == 8", 0), true, vec![]), dec(nth(&s, "A::id == 8", 0), false, vec![])]);
    // f. alias template
    let s = format!("{pre}template <bool B> struct P {{ static constexpr int v = B ? 1 : 2; }};\ntemplate <class T> using Sel = P<(T::value && K)>;\nint u() {{ return Sel<A>::v + Sel<Bq>::v; }}\n");
    one1("q01f alias tmpl", &s, &Declared::none(), vec![neu(nth(&s, "K", 1), LogicalOp::And, vec![]), cst(nth(&s, "T::value && K", 0), B(true), vec![])]);
    // g. friend defined in class template (own variant)
    let s = format!("{pre}template <class T> struct S {{ friend int fr(S) {{ if (sizeof(T) == 4) return 1; if (K) return 5; return 2; }} }};\nint u() {{ return fr(S<int>()) + fr(S<long>()); }}\n");
    one1("q01g friend in class tmpl", &s, &Declared::none(), vec![dec(nth(&s, "sizeof(T) == 4", 0), true, vec![]), dec(nth(&s, "K", 1), true, vec![])]);
    // h. local class member in function template
    let s = format!("{pre}template <class T> int h() {{ struct L {{ static int f() {{ if (T::value) return 1; return 2; }} }}; return L::f(); }}\nint u() {{ return h<A>() + h<Bq>(); }}\n");
    one1("q01h local class in tmpl", &s, &Declared::none(), vec![dec(nth(&s, "T::value", 0), true, vec![])]);
    // i. default argument + NSDMI in templates
    let s = format!("{pre}template <class T> int h(bool b = T::value) {{ return b; }}\ntemplate <class T> struct N {{ bool b = T::value; }};\nint u() {{ return h<A>() + h<Bq>() + N<A>().b + N<Bq>().b; }}\n");
    one1("q01i default arg / nsdmi in tmpl", &s, &Declared::none(), vec![cst(nth(&s, "T::value", 0), B(true), vec![]), cst(nth(&s, "T::value", 1), B(true), vec![])]);
    // j. generic lambda captured in non-template; abbreviated template
    let s = format!("{pre}int h(auto x) {{ if (sizeof(x) == 4) return 1; if (K) return 3; return 2; }}\nint u() {{ return h(1) + h(1L); }}\n");
    one1("q01j abbreviated tmpl", &s, &Declared::none(), vec![dec(nth(&s, "sizeof(x) == 4", 0), true, vec![]), dec(nth(&s, "K", 1), true, vec![])]);
    // k. root call inside a template reached from non-template claim (root in tmpl body; claim outside)
    let s = "bool isOn(int);\ntemplate <class T> bool w() { return isOn(7); }\nint u() { if (isOn(7)) return 1; return w<int>(); }\n";
    let d = decl(vec![root("isOn", vec![S(7)], B(true))]);
    let p = nth(s, "isOn(7)", 1);
    one1("q01k root outside tmpl", s, &d, vec![dec(p.clone(), true, vec![site(p.clone(), "isOn", vec![S(7)], B(true))])]);
}

// ---------------- W2 variants ----------------
#[test]
fn q02_w2() {
    // a. enum root
    let s = "enum E { Lo, Hi };\nE mode(int);\nint f() { if (mode(1) == Hi) return 1; return 2; }\nint g() { if (mode(1)) return 1; return 2; }\n";
    let d = decl(vec![root("mode", vec![S(1)], S(1))]);
    let p = nth(s, "mode(1)", 0); let p2 = nth(s, "mode(1)", 1);
    one1("q02a enum root=1", s, &d, vec![dec(nth(s, "mode(1) == Hi", 0), true, vec![site(p.clone(), "mode", vec![S(1)], S(1))]), dec(p2.clone(), true, vec![site(p2.clone(), "mode", vec![S(1)], S(1))])]);
    let d5 = decl(vec![root("mode", vec![S(1)], S(5))]);
    one1("q02a2 enum root=5 (outside enum value range)", s, &d5, vec![dec(nth(s, "mode(1) == Hi", 0), false, vec![site(p.clone(), "mode", vec![S(1)], S(5))])]);
    let dneg = decl(vec![root("mode", vec![S(1)], S(-1))]);
    one1("q02a3 enum root=-1", s, &dneg, vec![dec(nth(s, "mode(1) == Hi", 0), false, vec![site(p.clone(), "mode", vec![S(1)], S(-1))])]);
    // scoped enum : unsigned char, value 300
    let s2 = "enum class Ec : unsigned char { A = 1, B = 200 };\nEc ec(int);\nint f() { if (ec(1) == Ec::B) return 1; return 2; }\n";
    let pp = nth(s2, "ec(1)", 0);
    one1("q02a4 scoped enum uchar 300", s2, &decl(vec![root("ec", vec![S(1)], S(300))]), vec![dec(nth(s2, "ec(1) == Ec::B", 0), true, vec![site(pp.clone(), "ec", vec![S(1)], S(300))])]);
    one1("q02a5 scoped enum uchar 200", s2, &decl(vec![root("ec", vec![S(1)], S(200))]), vec![dec(nth(s2, "ec(1) == Ec::B", 0), true, vec![site(pp.clone(), "ec", vec![S(1)], S(200))])]);
    // enum : bool
    let s3 = "enum Eb : bool { F, T };\nEb eb(int);\nint f() { if (eb(1) == T) return 1; return 2; }\n";
    let p3 = nth(s3, "eb(1)", 0);
    one1("q02a6 enum:bool root Bool(true)", s3, &decl(vec![root("eb", vec![S(1)], B(true))]), vec![dec(nth(s3, "eb(1) == T", 0), true, vec![site(p3.clone(), "eb", vec![S(1)], B(true))])]);
    one1("q02a7 enum:bool root Signed(1)", s3, &decl(vec![root("eb", vec![S(1)], S(1))]), vec![dec(nth(s3, "eb(1) == T", 0), true, vec![site(p3.clone(), "eb", vec![S(1)], S(1))])]);
    // b. reference root
    let s4 = "const int& lvl(int);\nint f() { if (lvl(1) == 2) return 1; return 2; }\nint g() { if (lvl(1)) return 1; return 2; }\nvolatile int& vl(int);\nint h() { if (vl(1) == 2) return 1; return 2; }\n";
    let d4 = decl(vec![root("lvl", vec![S(1)], S(2)), root("vl", vec![S(1)], S(2))]);
    let a = nth(s4, "lvl(1)", 0); let b = nth(s4, "lvl(1)", 1); let c = nth(s4, "vl(1)", 0);
    // careful: "vl(1)" first occurrence is inside "lvl(1)"
    let c = nth(s4, "(vl(1)", 0); let c = BytePlace::new(b"t.cpp", c.lo + 1, c.hi);
    one1("q02b reference root", s4, &d4, vec![
        dec(nth(s4, "lvl(1) == 2", 0), true, vec![site(a.clone(), "lvl", vec![S(1)], S(2))]),
        dec(b.clone(), true, vec![site(b.clone(), "lvl", vec![S(1)], S(2))]),
        dec(nth(s4, "(vl(1) == 2", 0).clone().tap(), true, vec![site(c.clone(), "vl", vec![S(1)], S(2))])]);
    // c. bool in arithmetic
    let s5 = "bool flag(int);\nint f() { if (flag(1) + 1 == 2) return 1; return 2; }\nint g() { if (-flag(1)) return 1; return 2; }\nint h() { if (~flag(1) == -2) return 1; return 2; }\nint k() { if (flag(1) == 1) return 1; return 2; }\n";
    let d5 = decl(vec![root("flag", vec![S(1)], B(true))]);
    let fl = |i| nth(s5, "flag(1)", i);
    one1("q02c bool arithmetic", s5, &d5, vec![
        dec(nth(s5, "flag(1) + 1 == 2", 0), true, vec![site(fl(0), "flag", vec![S(1)], B(true))]),
        dec(nth(s5, "-flag(1)", 0), true, vec![site(fl(1), "flag", vec![S(1)], B(true))]),
        dec(nth(s5, "~flag(1) == -2", 0), true, vec![site(fl(2), "flag", vec![S(1)], B(true))]),
        dec(nth(s5, "flag(1) == 1", 0), true, vec![site(fl(3), "flag", vec![S(1)], B(true))])]);
    // d. class with conversion operator
    let s6 = "struct W { bool b; operator bool() const { return b; } };\nW getw(int);\nint f() { if (getw(1)) return 1; return 2; }\n";
    let p6 = nth(s6, "getw(1)", 0);
    one1("q02d class conv op root", s6, &decl(vec![root("getw", vec![S(1)], B(true))]), vec![dec(p6.clone(), true, vec![site(p6.clone(), "getw", vec![S(1)], B(true))])]);
    let d6b = decl(vec![root("W::operator bool", vec![], B(true))]);
    one1("q02d2 conv operator itself as root", s6, &d6b, vec![dec(p6.clone(), true, vec![site(p6.clone(), "W::operator bool", vec![], B(true))])]);
    // e. root as argument to another call
    let s7 = "bool isOn(int);\nconstexpr bool id(bool b) { return b; }\nint f() { if (id(isOn(7))) return 1; return 2; }\nint g() { if (!isOn(7) == false) return 1; return 2; }\n";
    let d7 = decl(vec![root("isOn", vec![S(7)], B(true))]);
    one1("q02e root as arg", s7, &d7, vec![
        dec(nth(s7, "id(isOn(7))", 0), true, vec![site(nth(s7, "isOn(7)", 0), "isOn", vec![S(7)], B(true))]),
        dec(nth(s7, "!isOn(7) == false", 0), true, vec![site(nth(s7, "isOn(7)", 1), "isOn", vec![S(7)], B(true))])]);
}

trait Tap { fn tap(self) -> BytePlace; }
impl Tap for BytePlace { fn tap(self) -> BytePlace { BytePlace::new(b"t.cpp", self.lo + 1, self.hi) } }

// ---------------- W3 variants ----------------
#[test]
fn q03_w3() {
    // a. using-declaration brings second overload
    let s = "namespace a { bool on(int); }\nnamespace b { using a::on; bool on(long); }\nint f() { if (b::on(7)) return 1; return 2; }\nint g() { if (b::on(7L)) return 1; return 2; }\n";
    let d = decl(vec![root("b::on", vec![S(7)], B(true))]);
    one1("q03a using-decl overload", s, &d, vec![
        dec(nth(s, "b::on(7)", 0), true, vec![site(nth(s, "b::on(7)", 0), "b::on", vec![S(7)], B(true))]),
        dec(nth(s, "b::on(7L)", 0), true, vec![site(nth(s, "b::on(7L)", 0), "b::on", vec![S(7)], B(true))])]);
    // b. function + same-named function template
    let s = "bool on(int);\ntemplate <class T> bool on(T);\nint f() { if (on(7)) return 1; return 2; }\n";
    one1("q03b fn + fn template", s, &decl(vec![root("on", vec![S(7)], B(true))]), vec![dec(nth(s, "on(7)", 0), true, vec![site(nth(s, "on(7)", 0), "on", vec![S(7)], B(true))])]);
    // c. extern "C" in two namespaces: contradictory assumptions on one entity
    let s = "namespace a { extern \"C\" bool con(int); }\nnamespace b { extern \"C\" bool con(int); }\nint f() { if (a::con(7)) return 1; return 2; }\nint g() { if (b::con(7)) return 1; return 2; }\n";
    let d = decl(vec![root("a::con", vec![S(7)], B(true)), root("b::con", vec![S(7)], B(false))]);
    one1("q03c extern C two ns", s, &d, vec![
        dec(nth(s, "a::con(7)", 0), true, vec![site(nth(s, "a::con(7)", 0), "a::con", vec![S(7)], B(true))]),
        dec(nth(s, "b::con(7)", 0), false, vec![site(nth(s, "b::con(7)", 0), "b::con", vec![S(7)], B(false))]),
        dec(nth(s, "b::con(7)", 0), false, vec![site(nth(s, "b::con(7)", 0), "a::con", vec![S(7)], B(true))])]);
    // c2. extern "C" vs global with same name 
    let s = "extern \"C\" bool cg(int);\nnamespace n { extern \"C\" bool cg(int); }\nint f() { if (cg(7)) return 1; return 2; }\nint g() { if (n::cg(7)) return 1; return 2; }\n";
    let d = decl(vec![root("cg", vec![S(7)], B(true)), root("n::cg", vec![S(7)], B(false))]);
    one1("q03c2 extern C global + ns", s, &d, vec![
        dec(nth(s, "cg(7)", 0), true, vec![site(nth(s, "cg(7)", 0), "cg", vec![S(7)], B(true))]),
        dec(nth(s, "n::cg(7)", 0), false, vec![site(nth(s, "n::cg(7)", 0), "n::cg", vec![S(7)], B(false))])]);
    // d. friend defined in-class
    let s = "bool fr(int);\nstruct S { friend bool fr(int) { return false; } };\nint f() { if (fr(7)) return 1; return 2; }\n";
    one1("q03d friend in-class", s, &decl(vec![root("fr", vec![S(7)], B(true))]), vec![dec(nth(s, "fr(7)", 0), true, vec![site(nth(s, "fr(7)", 0), "fr", vec![S(7)], B(true))])]);
    let s = "struct S2 { friend bool fr2(int, S2*) { return false; } };\nbool fr2(int, S2*);\nint f() { if (fr2(7, nullptr)) return 1; return 2; }\n";
    one1("q03d2 friend in-class then ns decl", s, &decl(vec![root("fr2", vec![S(7), AssumedValue::NullPtr], B(true))]), vec![dec(nth(s, "fr2(7, nullptr)", 0), true, vec![site(nth(s, "fr2(7, nullptr)", 0), "fr2", vec![S(7), AssumedValue::NullPtr], B(true))])]);
    // e. default-argument difference (block-scope redeclaration)
    let s = "bool on(int, int = 0);\nint f() { bool on(int, int = 1); if (on(7)) return 1; return 2; }\nint g() { if (on(7)) return 1; return 2; }\n";
    let d = decl(vec![root("on", vec![S(7), S(0)], B(true))]);
    one1("q03e default arg block redecl", s, &d, vec![
        dec(nth(s, "on(7)", 0), true, vec![site(nth(s, "on(7)", 0), "on", vec![S(7), S(0)], B(true))]),
        dec(nth(s, "on(7)", 1), true, vec![site(nth(s, "on(7)", 1), "on", vec![S(7), S(0)], B(true))])]);
    // f. static (internal linkage) function, not anonymous namespace
    let s = "static bool son(int);\nint f() { if (son(7)) return 1; return 2; }\n";
    one1("q03f static fn root", s, &decl(vec![root("son", vec![S(7)], B(true))]), vec![dec(nth(s, "son(7)", 0), true, vec![site(nth(s, "son(7)", 0), "son", vec![S(7)], B(true))])]);
    // g. virtual call via this-> and via member subobject; via *ptr deref
    let s = "struct Base { virtual bool von(int); bool viaThis() { if (von(7)) return 1; return 0; } };\nstruct H { Base m; };\nint f(H& h, Base* p) { if (h.m.von(7)) return 1; if ((*p).von(7)) return 3; return 2; }\nint g() { Base b; if (b.von(7)) return 1; return 2; }\n";
    let d = decl(vec![root("Base::von", vec![S(7)], B(true))]);
    one1("q03g virtual variants", s, &d, vec![
        dec(nth(s, "von(7)", 0), true, vec![site(nth(s, "von(7)", 0), "Base::von", vec![S(7)], B(true))]),
        dec(nth(s, "h.m.von(7)", 0), true, vec![site(nth(s, "h.m.von(7)", 0), "Base::von", vec![S(7)], B(true))]),
        dec(nth(s, "(*p).von(7)", 0), true, vec![site(nth(s, "(*p).von(7)", 0), "Base::von", vec![S(7)], B(true))]),
        dec(nth(s, "b.von(7)", 0), true, vec![site(nth(s, "b.von(7)", 0), "Base::von", vec![S(7)], B(true))])]);
    // h. virtual call on a by-value parameter of reference-to-class type via a cast to reference
    let s = "struct Base { virtual bool von(int); };\nint f(Base b) { if (static_cast<Base&>(b).von(7)) return 1; return 2; }\nint g(Base& r) { Base& x = r; if (((Base&)x).von(7)) return 1; return 2; }\n";
    one1("q03h virtual via casts", s, &decl(vec![root("Base::von", vec![S(7)], B(true))]), vec![
        dec(nth(s, "static_cast<Base&>(b).von(7)", 0), true, vec![site(nth(s, "static_cast<Base&>(b).von(7)", 0), "Base::von", vec![S(7)], B(true))]),
        dec(nth(s, "((Base&)x).von(7)", 0), true, vec![site(nth(s, "((Base&)x).von(7)", 0), "Base::von", vec![S(7)], B(true))])]);
}

// ---------------- W4 variants ----------------
#[test]
fn q04_w4() {
    let c = "1.0 / 3.0 == 0.3333333333333333";
    let s = format!("int f() {{ int r = 0; if ({c}) r = 1; return r; }}\n#pragma STDC FENV_ACCESS ON\nint g() {{ return 0; }}\n");
    one1("q04a pragma after place (file scope)", &s, &Declared::none(), vec![cst(nth(&s, c, 0), B(true), vec![])]);
    let s = format!("#pragma float_control(except, on)\nint f() {{ int r = 0; if ({c}) r = 1; return r; }}\n");
    one1("q04b float_control(except,on)", &s, &Declared::none(), vec![cst(nth(&s, c, 0), B(true), vec![])]);
    let s = format!("#pragma float_control(precise, off)\nint f() {{ int r = 0; if ({c}) r = 1; return r; }}\n");
    one1("q04c float_control(precise,off)", &s, &Declared::none(), vec![cst(nth(&s, c, 0), B(true), vec![])]);
    let s = format!("int f() {{\n#pragma float_control(except, on)\n int r = 0; if ({c}) r = 1; return r; }}\n");
    one1("q04d block float_control(except,on)", &s, &Declared::none(), vec![cst(nth(&s, c, 0), B(true), vec![])]);
    let s = format!("#pragma clang fp exceptions(maytrap)\nint f() {{ int r = 0; if ({c}) r = 1; return r; }}\n");
    one1("q04e clang fp exceptions(maytrap)", &s, &Declared::none(), vec![cst(nth(&s, c, 0), B(true), vec![])]);
    let s = format!("#pragma STDC FENV_ROUND FE_DYNAMIC\nint f() {{ int r = 0; if ({c}) r = 1; return r; }}\n");
    one1("q04f FENV_ROUND FE_DYNAMIC", &s, &Declared::none(), vec![cst(nth(&s, c, 0), B(true), vec![])]);
    // g. FP op in callee in another file (header), header pragma at its file scope
    let h = "#pragma STDC FENV_ACCESS ON\nconstexpr double third() { return 1.0 / 3.0; }\n";
    let s = "#include \"fp.h\"\nint f() { int r = 0; if (third() == 0.3333333333333333) r = 1; return r; }\n";
    onex("q04g header callee + header pragma", &[("t.cpp", s), ("fp.h", h)], &[], &Declared::none(), vec![cst(nth(s, "third() == 0.3333333333333333", 0), B(true), vec![])]);
    // h. header pragma OFF at end of header, callee body under ON
    let h = "#pragma STDC FENV_ACCESS ON\nconstexpr double third() { return 1.0 / 3.0; }\n#pragma STDC FENV_ACCESS OFF\n";
    let s = "#include \"fp.h\"\nint f() { int r = 0; if (third() == 0.3333333333333333) r = 1; return r; }\nconstexpr bool k = third() == 0.3333333333333333;\n";
    onex("q04h header callee ON then OFF", &[("t.cpp", s), ("fp.h", h)], &[], &Declared::none(), vec![cst(nth(s, "third() == 0.3333333333333333", 0), B(true), vec![])]);
    // i. command line flags
    let s = format!("int f() {{ int r = 0; if ({c}) r = 1; return r; }}\n");
    for a in ["-ffp-model=strict", "-ffp-exception-behavior=maytrap", "-frounding-math", "-ffast-math", "-ffp-eval-method=extended", "-mfpmath=387"] {
        onex(&format!("q04i flag {a}"), &[("t.cpp", &s)], &[a], &Declared::none(), vec![cst(nth(&s, c, 0), B(true), vec![])]);
    }
    // j. integer result of FP op under FENV ON inside root argument
    let s = "bool isOn(int);\n#pragma STDC FENV_ACCESS ON\nint f() { int r = 0; if (isOn(1.0 / 3.0 == 0.3333333333333333)) r = 1; return r; }\n";
    let d = decl(vec![root("isOn", vec![S(1)], B(true))]);
    let p = nth(s, "isOn(1.0 / 3.0 == 0.3333333333333333)", 0);
    one1("q04j fp in root arg under FENV ON", s, &d, vec![dec(p.clone(), true, vec![site(p.clone(), "isOn", vec![S(1)], B(true))])]);
}

// ---------------- W5 variants ----------------
#[test]
fn q05_w5() {
    let s = "int f(int x) { int r = 0; for (int i = 0; i < 10; ++i) { do { [&] { ({ if (x) r += 1; 0; }); }(); r = 1; } while (false); } return r; }\n";
    one1("q05a stmt-expr in lambda body inside do", s, &Declared::none(), vec![dec(nth(s, "false", 0), false, vec![])]);
    let s = "int pick(int x = ({ 1; })) { return x; }\nint f() { return pick(); }\n";
    one1("q05b stmt-expr in default arg", s, &Declared::none(), vec![]);
    let s = "template <int N> struct S { static constexpr int v = N; };\nint f(int x) { int r = 0; for (int i = 0; i < 3; ++i) { do { r += S<({ 1; })>::v; } while (false); } return r; }\n";
    one1("q05c stmt-expr in template arg", s, &Declared::none(), vec![dec(nth(s, "false", 0), false, vec![])]);
    let s = "struct D { int v = ({ 2; }); };\nint f(int x) { int r = 0; for (int i = 0; i < 3; ++i) { do { r += D().v; } while (false); } return r; }\n";
    one1("q05d stmt-expr in NSDMI used in do", s, &Declared::none(), vec![dec(nth(s, "false", 0), false, vec![])]);
    let s = "int g(int);\nint f(int x) { int r = 0; if (true || ({ r = 5; 1; })) r += 1; return r; }\n";
    one1("q05e stmt-expr dropped || operand", s, &Declared::none(), vec![neu(nth(s, "({ r = 5; 1; })", 0), LogicalOp::Or, vec![])]);
}

// ---------------- _BitInt wider than 128 (structural path) ----------------
#[test]
fn q06_bitint_wide() {
    let c1 = "(unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1";
    let c2 = "(_BitInt(130))(unsigned __int128)-1 < 0";
    let c3 = "~(unsigned _BitInt(200))0 == (unsigned _BitInt(200))(unsigned __int128)-1";
    let c4 = "-(unsigned _BitInt(200))1 == (unsigned _BitInt(200))(unsigned __int128)-1";
    let c5 = "(_BitInt(128))(unsigned __int128)-1 < 0";
    let s = format!("int f1() {{ if ({c1}) return 1; return 2; }}\nint f2() {{ if ({c2}) return 1; return 2; }}\nint f3() {{ if ({c3}) return 1; return 2; }}\nint f4() {{ if ({c4}) return 1; return 2; }}\nint f5() {{ if ({c5}) return 1; return 2; }}\nbool f6() {{ return {c1}; }}\n");
    one1("q06 bitint>128", &s, &Declared::none(), vec![
        dec(nth(&s, c1, 0), true, vec![]), dec(nth(&s, c1, 0), false, vec![]),
        dec(nth(&s, c2, 0), true, vec![]), dec(nth(&s, c2, 0), false, vec![]),
        dec(nth(&s, c3, 0), true, vec![]), dec(nth(&s, c4, 0), true, vec![]),
        dec(nth(&s, c5, 0), true, vec![]), dec(nth(&s, c5, 0), false, vec![]),
        cst(nth(&s, c1, 1), B(true), vec![]), cst(nth(&s, c1, 1), B(false), vec![])]);
    // with a root override (structural path forced)
    let s = "bool isOn(int);\nint f() { if (isOn(7) && (unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }\n";
    let d = decl(vec![root("isOn", vec![S(7)], B(true))]);
    let p = nth(s, "isOn(7)", 0);
    one1("q06b bitint>128 under override", s, &d, vec![dec(nth(s, "isOn(7) && (unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1", 0), true, vec![site(p.clone(), "isOn", vec![S(7)], B(true))])]);
    // root returning _BitInt(200)
    let s = "unsigned _BitInt(200) big(int);\nint f() { if (big(1) == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }\n";
    let d = decl(vec![root("big", vec![S(1)], AssumedValue::Unsigned(u64::MAX))]);
    let p = nth(s, "big(1)", 0);
    one1("q06c root returning ubi200", s, &d, vec![dec(nth(s, "big(1) == (unsigned _BitInt(200))(unsigned __int128)-1", 0), false, vec![site(p.clone(), "big", vec![S(1)], AssumedValue::Unsigned(u64::MAX))])]);
}

// ---------------- enum (Q3) ----------------
#[test]
fn q07_enum() {
    let s = "enum E0 { A0, B0 };\nenum EN { NA = -1, NB = 1 };\nenum EB { BA = 0x100000000, BB = 1 };\nenum EU { UA = 0xFFFFFFFF };\nenum Eb : bool { F, T };\nstruct BF { E0 e : 1; EN n : 2; };\nconstexpr BF bf{B0, NA};\nconstexpr bool k1 = true;\n\
int f1() { if (B0 > -1) return 1; return 2; }\n\
int f2() { if (UA > 0) return 1; return 2; }\n\
int f3() { if (UA == -1) return 1; return 2; }\n\
int f4() { if (BA > 0xFFFFFFFF) return 1; return 2; }\n\
int f5() { if (NA < 0u) return 1; return 2; }\n\
int f6() { if (T == 1) return 1; return 2; }\n\
int f7() { if (bf.e == B0) return 1; return 2; }\n\
int f8() { if (bf.n == -1) return 1; return 2; }\n\
int f9() { if (static_cast<Eb>(2) == T) return 1; return 2; }\n\
int f10() { if (static_cast<E0>(5) == 5) return 1; return 2; }\n\
int f11() { if (k1 && UA + 1u == 0u) return 1; return 2; }\n\
int f12() { if (A0 - 1 < 0) return 1; return 2; }\n\
int f13() { if (UA == 0xFFFFFFFFu) return 1; return 2; }\n";
    let conds = ["B0 > -1", "UA > 0", "UA == -1", "BA > 0xFFFFFFFF", "NA < 0u", "T == 1", "bf.e == B0", "bf.n == -1", "static_cast<Eb>(2) == T", "static_cast<E0>(5) == 5", "k1 && UA + 1u == 0u", "A0 - 1 < 0", "UA == 0xFFFFFFFFu"];
    let mut cl = Vec::new();
    for c in conds { cl.push(dec(nth(s, c, 0), true, vec![])); cl.push(dec(nth(s, c, 0), false, vec![])); }
    one1("q07 enums", s, &Declared::none(), cl);
    // structural path forced by an override: same conditions with `isOn(7) &&`
    let s2 = "bool isOn(int);\nenum E0 { A0, B0 };\nenum EN { NA = -1, NB = 1 };\nenum EU { UA = 0xFFFFFFFF };\nenum Eb : bool { F, T };\n\
int g1() { if (isOn(7) && B0 > -1) return 1; return 2; }\n\
int g2() { if (isOn(7) && UA > 0) return 1; return 2; }\n\
int g3() { if (isOn(7) && NA < 0u) return 1; return 2; }\n\
int g4() { if (isOn(7) && static_cast<Eb>(2) == T) return 1; return 2; }\n\
int g5() { if (isOn(7) && static_cast<E0>(5) == 5) return 1; return 2; }\n\
int g6() { if (isOn(7) && UA == -1) return 1; return 2; }\n";
    let d = decl(vec![root("isOn", vec![S(7)], B(true))]);
    let mut cl = Vec::new();
    for (i, c) in ["isOn(7) && B0 > -1", "isOn(7) && UA > 0", "isOn(7) && NA < 0u", "isOn(7) && static_cast<Eb>(2) == T", "isOn(7) && static_cast<E0>(5) == 5", "isOn(7) && UA == -1"].iter().enumerate() {
        let st = site(nth(s2, "isOn(7)", i), "isOn", vec![S(7)], B(true));
        cl.push(dec(nth(s2, c, 0), true, vec![st.clone()]));
        cl.push(dec(nth(s2, c, 0), false, vec![st]));
    }
    one1("q07b enums under override", s2, &d, cl);
}

fn who(name: &str, src: &str, needles: &[&str]) {
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std: "c++20" };
    let r = parse_with_pp_record(&snippet, &Extra::default(), |parsed| {
        if parsed.errors != 0 { return format!("PARSE ERRORS: {}", parsed.diagnostics); }
        let mut c = Checker::new(ClaimUnit::from_parsed(parsed));
        let mut out = String::new();
        for n in needles {
            let p = nth(src, n, 0);
            for i in 1..=parsed.ast.exprs.len() {
                let e = slip_kiln::kiln::ast::ExprId::new(i as u32);
                if c.expr_place(e).as_ref() == Some(&p) {
                    let k = c.kiln_plain_fold(e);
                    let st = c.eval_structural_for_differential(e, &HashMap::new());
                    let full = c.eval_for_differential(e, &HashMap::new());
                    out.push_str(&format!("  {n:?} {:?} kiln={k:?} structural={st:?} full={full:?}\n", parsed.ast.exprs.get(e).kind()));
                }
            }
        }
        out
    });
    println!("=== {name}:\n{}", match r { Ok(s) => s, Err(e) => format!("ERR/PANIC: {e}") });
}

#[test]
fn q08_who_folds() {
    let s = "enum E0 { A0, B0 };\nenum Eb : bool { F, T };\nint f9() { if (static_cast<Eb>(2) == T) return 1; return 2; }\nint f10() { if (static_cast<E0>(5) == 5) return 1; return 2; }\nint f11() { if ((unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }\n";
    who("q08 who folds", s, &["static_cast<Eb>(2) == T", "static_cast<E0>(5) == 5", "static_cast<E0>(5)", "(unsigned _BitInt(200))-1 == (unsigned _BitInt(200))(unsigned __int128)-1", "(unsigned _BitInt(200))-1"]);
}

// W1 hole: templated contexts not reached by the decl walk
#[test]
fn q09_w1_uncovered_contexts() {
    let pre = "struct X { int v; constexpr operator int() const { return v; } };\nstruct A { static constexpr X value{1}; };\nstruct Bq { static constexpr bool value = true; };\nconstexpr bool K = true;\ntemplate <int N> struct P { static constexpr int v = N; };\n";
    let post = "constexpr int operator&&(X, bool) { return 42; }\n";
    // alias template
    let s = format!("{pre}template <class T> using Sel = P<(T::value && K)>;\n{post}int u() {{ return Sel<A>::v + Sel<Bq>::v; }}\n");
    one1("q09a alias template", &s, &Declared::none(), vec![neu(nth(&s, "K", 1), LogicalOp::And, vec![])]);
    // default template argument
    let s = format!("{pre}template <class T, int N = (T::value && K)> int dt() {{ return N; }}\n{post}int u() {{ return dt<A>() + dt<Bq>(); }}\n");
    one1("q09b default template arg", &s, &Declared::none(), vec![neu(nth(&s, "K", 1), LogicalOp::And, vec![])]);
    // function template return type
    let s = format!("{pre}template <class T> auto rt(T) -> P<(T::value && K)>;\n{post}int u() {{ return decltype(rt(A()))::v; }}\n");
    one1("q09c fn template return type", &s, &Declared::none(), vec![neu(nth(&s, "K", 1), LogicalOp::And, vec![])]);
    // noexcept specifier of a function template
    let s = format!("{pre}template <class T> int ne() noexcept(T::value && K) {{ return 1; }}\n{post}int u() {{ return ne<Bq>(); }}\n");
    one1("q09d noexcept spec", &s, &Declared::none(), vec![neu(nth(&s, "K", 1), LogicalOp::And, vec![])]);
    // base-specifier of a class template
    let s = format!("{pre}template <class T> struct D : P<(T::value && K)> {{}};\n{post}int u() {{ return D<A>::v + D<Bq>::v; }}\n");
    one1("q09e base specifier", &s, &Declared::none(), vec![neu(nth(&s, "K", 1), LogicalOp::And, vec![])]);
    // member array bound in class template
    let s = format!("{pre}template <class T> struct M {{ char a[(T::value && K) ? 1 : 2]; }};\n{post}int u() {{ return sizeof(M<A>) + sizeof(M<Bq>); }}\n");
    one1("q09f array bound", &s, &Declared::none(), vec![neu(nth(&s, "K", 1), LogicalOp::And, vec![]), dec(nth(&s, "(T::value && K)", 0), true, vec![])]);
    // static_assert in class template / function body template arg
    let s = format!("{pre}template <class T> int fb() {{ return P<(T::value && K)>::v; }}\n{post}int u() {{ return fb<A>() + fb<Bq>(); }}\n");
    one1("q09g template arg inside fn template body (control)", &s, &Declared::none(), vec![neu(nth(&s, "K", 1), LogicalOp::And, vec![])]);
    // same in a non-template (control, no instantiation issue)
    let s = format!("{pre}{post}int u() {{ return P<(A::value && K)>::v; }}\n");
    one1("q09h non-template control", &s, &Declared::none(), vec![neu(nth(&s, "K", 1), LogicalOp::And, vec![])]);
}

#[test]
fn q10_stmt_expr_effects_only() {
    let s = "int g;\nint f() { int x = ({ ++g; 2; }); return x; }\nint h() { if (({ ++g; 1; })) return 1; return 2; }\nint k() { return ({ 3; }) + 0; }\n";
    one1("q10 stmt-expr in constant/decided claims", s, &Declared::none(), vec![
        cst(nth(s, "({ ++g; 2; })", 0), S(2), vec![]),
        dec(nth(s, "({ ++g; 1; })", 0), true, vec![]),
        cst(nth(s, "({ 3; }) + 0", 0), S(3), vec![]),
        cst(nth(s, "({ 3; })", 0), S(3), vec![]),
    ]);
}
