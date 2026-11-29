//! Reviewer probes for WP-186 (untracked).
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

#[test]
fn p01_bool_truncation() {
    let src = "int level(int);\nint f() {\n  if (level(1)) return 1;\n  return 0;\n}\nint g() {\n  if ((level(1))) return 1;\n  return 0;\n}\n";
    let d = decl(vec![root("level", vec![S(1)], S(2))]);
    let p0 = nth(src, "level(1)", 0);
    let p1 = nth(src, "level(1)", 1);
    let p1p = nth(src, "(level(1))", 0);
    one("p01 if(level(1)) root=2", "c++20", src, &d, vec![
        dec(p0.clone(), false, vec![site(p0.clone(), "level", vec![S(1)], S(2))]),
        dec(p0.clone(), true, vec![site(p0.clone(), "level", vec![S(1)], S(2))]),
        dec(p1p.clone(), true, vec![site(p1.clone(), "level", vec![S(1)], S(2))]),
    ]);
}

#[test]
fn p02_overloads_and_names() {
    let src = "bool isOn(int);\nbool isOn(long);\nnamespace { bool isOn(short); }\ntemplate <class T> bool tOn(int);\nstruct A; struct Bb;\ntemplate <class T> struct Sw { static bool on(int); };\nnamespace ns { bool nsOn(int); }\nnamespace other { using ns::nsOn; }\nstruct Base { virtual bool von(int); };\nbool f(Base& b) {\n  return isOn(7) && isOn(7L) && isOn((short)7) && tOn<A>(7) && tOn<Bb>(7) && Sw<int>::on(7) && Sw<long>::on(7) && other::nsOn(7) && b.von(7);\n}\n";
    let d = decl(vec![
        root("isOn", vec![S(7)], B(true)),
        root("tOn", vec![S(7)], B(true)),
        root("Sw::on", vec![S(7)], B(true)),
        root("ns::nsOn", vec![S(7)], B(true)),
        root("other::nsOn", vec![S(7)], B(true)),
        root("Base::von", vec![S(7)], B(true)),
    ]);
    println!("src offsets: isOn(7)={:?} isOn(7L)={:?} short={:?} tOn<A>={:?} tOn<Bb>={:?} Sw<int>={:?} Sw<long>={:?} other={:?} von={:?}",
        nth(src,"isOn(7)",0).lo, nth(src,"isOn(7L)",0).lo, nth(src,"isOn((short)7)",0).lo, nth(src,"tOn<A>(7)",0).lo, nth(src,"tOn<Bb>(7)",0).lo, nth(src,"Sw<int>::on(7)",0).lo, nth(src,"Sw<long>::on(7)",0).lo, nth(src,"other::nsOn(7)",0).lo, nth(src,"b.von(7)",0).lo);
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std: "c++20" };
    let r = parse_with_pp_record(&snippet, &Extra::default(), |parsed| {
        let mut c = Checker::new(ClaimUnit::from_parsed(parsed));
        let roots = c.find_root_sites(&d);
        format!("errors={} {}\n{}", parsed.errors, parsed.diagnostics, roots.iter().map(|r| format!("  {}..{} {}", r.place.lo, r.place.hi, r.shape.callee)).collect::<Vec<_>>().join("\n"))
    });
    println!("=== p02 roots: {}", match r { Ok(s) => s, Err(e) => format!("ERR/PANIC: {e}") });
}

#[test]
fn p03_layout_panic_in_callee() {
    let src = "struct P { int a; int b; };\nconstexpr int sum() { P p{1, 2}; return p.a + p.b; }\nbool g() { return sum() == 3; }\n";
    let p = nth(src, "sum() == 3", 0);
    one("p03 layout in callee", "c++20", src, &Declared::none(), vec![cst(p, B(true), vec![])]);
}

#[test]
fn p04_rv_panic() {
    let src = "struct S { int x; };\nS s_glob;\nint g() { return (S(), 1); }\nint h() { return ((void)S{}, 2); }\nint k() { return (S{}, 3); }\n";
    one("p04a comma S()", "c++20", src, &Declared::none(), vec![
        cst(nth(src, "(S(), 1)", 0), S(1), vec![]),
        cst(nth(src, "((void)S{}, 2)", 0), S(2), vec![]),
        cst(nth(src, "(S{}, 3)", 0), S(3), vec![]),
    ]);
    let src2 = "struct T { int x; constexpr T() : x(1) {} };\nT t_glob;\nint g() { return (T(), 1); }\nint h() { return ((void)T(), 2); }\n";
    one("p04b comma T() ctor", "c++20", src2, &Declared::none(), vec![
        cst(nth(src2, "(T(), 1)", 0), S(1), vec![]),
        cst(nth(src2, "((void)T(), 2)", 0), S(2), vec![]),
    ]);
}

#[test]
fn p05_nonconst_reads() {
    let src = "int g = 5;\nconstinit int ci = 5;\nbool flag();\nbool f1() { return g == 5; }\nbool f2() { return ci == 5; }\nbool f3() { return flag() && ci == 5; }\nbool f4() { static int s = 5; s++; return s == 5; }\nbool f5() { return flag() && g == 5; }\n";
    let fp = nth(src, "flag()", 1);
    let fp2 = nth(src, "flag()", 2);
    let d = decl(vec![root("flag", vec![], B(true))]);
    one("p05 non-const reads", "c++20", src, &d, vec![
        cst(nth(src, "g == 5", 0), B(true), vec![]),
        cst(nth(src, "ci == 5", 0), B(true), vec![]),
        cst(nth(src, "flag() && ci == 5", 0), B(true), vec![site(fp, "flag", vec![], B(true))]),
        cst(nth(src, "s == 5", 0), B(true), vec![]),
        cst(nth(src, "flag() && g == 5", 0), B(true), vec![site(fp2, "flag", vec![], B(true))]),
    ]);
}

#[test]
fn p06_do_break_stmt_expr() {
    let src = "int g(int x) {\n  int r = 0;\n  do { ({ if (x) break; 0; }); r = 1; } while (false);\n  return r;\n}\n";
    one("p06 do-while break in stmt-expr", "c++20", src, &Declared::none(), vec![dec(nth(src, "false", 0), false, vec![])]);
}

#[test]
fn p07_side_effects() {
    let src = "struct D { int v; constexpr ~D() {} };\nstruct E { int v; ~E(); };\nbool flag();\nbool f1(bool y) { return (D{1}, true) && y; }\nbool f2(bool y) { return (D{1}.v == 1) && y; }\nbool f3(bool y) { return (E{1}.v == 1) && y; }\n";
    one("p07 temp dtor", "c++20", src, &Declared::none(), vec![
        neu(nth(src, "(D{1}, true)", 0), LogicalOp::And, vec![]),
        neu(nth(src, "(D{1}.v == 1)", 0), LogicalOp::And, vec![]),
        neu(nth(src, "(E{1}.v == 1)", 0), LogicalOp::And, vec![]),
    ]);
}

#[test]
fn p08_float_env() {
    let src = "#pragma STDC FENV_ACCESS ON\nbool f() { return 1.0 / 3.0 == 0.3333333333333333; }\n";
    one("p08 fenv access", "c++20", src, &Declared::none(), vec![cst(nth(src, "1.0 / 3.0 == 0.3333333333333333", 0), B(true), vec![])]);
    let src2 = "bool f() {\n#pragma STDC FENV_ROUND FE_UPWARD\n  return 1.0 / 3.0 == 0.3333333333333333;\n}\n";
    one("p08b fenv round upward", "c++20", src2, &Declared::none(), vec![
        cst(nth(src2, "1.0 / 3.0 == 0.3333333333333333", 0), B(true), vec![]),
        cst(nth(src2, "1.0 / 3.0 == 0.3333333333333333", 0), B(false), vec![]),
    ]);
    let src3 = "bool f() { return 0.1 + 0.2 == 0.3; }\nbool g() { return \"abc\" == \"abc\"; }\n";
    one("p08c float/string", "c++20", src3, &Declared::none(), vec![
        cst(nth(src3, "0.1 + 0.2 == 0.3", 0), B(false), vec![]),
        cst(nth(src3, "\"abc\" == \"abc\"", 0), B(true), vec![]),
        cst(nth(src3, "\"abc\" == \"abc\"", 0), B(false), vec![]),
    ]);
}

#[test]
fn p09_mode_paths() {
    let src = "namespace std { constexpr bool is_constant_evaluated() noexcept { return __builtin_is_constant_evaluated(); } }\nstruct M { int v; constexpr M() : v(std::is_constant_evaluated() ? 1 : 2) {} };\nstruct N { int v = std::is_constant_evaluated() ? 1 : 2; };\nconstexpr int pick(int x = std::is_constant_evaluated() ? 1 : 2) { return x; }\nconstexpr int viaLambda() { return [] { return std::is_constant_evaluated() ? 1 : 2; }(); }\nconsteval int ce() { return std::is_constant_evaluated() ? 1 : 2; }\nint f1() { return M().v; }\nint f2() { return N().v; }\nint f3() { return pick(); }\nint f4() { return viaLambda(); }\nint f5() { return ce(); }\nint f6() { const int k = std::is_constant_evaluated() ? 1 : 2; return k; }\n";
    one("p09 mode", "c++20", src, &Declared::none(), vec![
        cst(nth(src, "M().v", 0), S(2), vec![]),
        cst(nth(src, "N().v", 0), S(2), vec![]),
        cst(nth(src, "pick()", 0), S(2), vec![]),
        cst(nth(src, "viaLambda()", 1), S(2), vec![]),
        cst(nth(src, "ce()", 1), S(1), vec![]),
        cst(nth(src, "return k;", 0).k_only(), S(1), vec![]),
    ]);
}

trait Shrink { fn k_only(&self) -> BytePlace; }
impl Shrink for BytePlace { fn k_only(&self) -> BytePlace { BytePlace::new(self.file.clone(), self.lo + 7, self.lo + 8) } }

#[test]
fn p10_enum_fixed_and_structural() {
    let src = "enum U : signed char { X = -1, Y = 2 };\nenum class E : unsigned char { A = 200, Bq = 1 };\nbool flag();\nbool f1() { return (flag() ? X : Y) == -1; }\nbool f2() { return (flag() ? E::A : E::Bq) == E::A; }\nbool f3() { return (flag() ? 300 : 1) == 300; }\nint lv();\nbool f4() { return lv() < 0u; }\nbool f5() { return ~flag() == -2; }\n";
    let d = decl(vec![root("flag", vec![], B(true)), root("lv", vec![], S(-1))]);
    let f = |n| nth(src, "flag()", n);
    one("p10 enums/structural", "c++20", src, &d, vec![
        cst(nth(src, "(flag() ? X : Y) == -1", 0), B(true), vec![site(f(1), "flag", vec![], B(true))]),
        cst(nth(src, "(flag() ? E::A : E::Bq) == E::A", 0), B(true), vec![site(f(2), "flag", vec![], B(true))]),
        cst(nth(src, "(flag() ? 300 : 1) == 300", 0), B(true), vec![site(f(3), "flag", vec![], B(true))]),
        cst(nth(src, "lv() < 0u", 0), B(false), vec![site(nth(src, "lv()", 1), "lv", vec![], S(-1))]),
        cst(nth(src, "~flag() == -2", 0), B(true), vec![site(f(4), "flag", vec![], B(true))]),
    ]);
}

#[test]
fn p11_labels_goto() {
    let src = "int f(int n) {\n  if (n) goto L;\n  if (false) { L: return 1; }\n  return 0;\n}\nint h(int n) {\n  for (; false; ) { case_lbl: ; }\n  return 0;\n}\n";
    one("p11 goto into dropped", "c++20", src, &Declared::none(), vec![dec(nth(src, "false", 0), false, vec![]), dec(nth(src, "false", 1), false, vec![])]);
}

#[test]
fn p12_same_value() {
    let pre = "constexpr double kA = __builtin_nan(\"1\");\ndouble f() { return kA; }\n";
    let post = "constexpr double kA = __builtin_nan(\"1\");\nconstexpr double kB = __builtin_nan(\"2\");\ndouble f() { return kB; }\n";
    pair("p12a nan payload", pre, post, TypedClaim { kind: ClaimKind::SameValue { landed: BytePlace::new(b"t.cpp", post.rfind("kB").unwrap() as u64, post.rfind("kB").unwrap() as u64 + 2) }, place: BytePlace::new(b"t.cpp", pre.rfind("kA").unwrap() as u64, pre.rfind("kA").unwrap() as u64 + 2), assumed: vec![] });
    let pre = "char f() { return 'a'; }\n";
    let post = "constexpr signed char k = 'a';\nchar f() { return k; }\n";
    pair("p12b char vs schar", pre, post, TypedClaim { kind: ClaimKind::SameValue { landed: BytePlace::new(b"t.cpp", post.rfind('k').unwrap() as u64, post.rfind('k').unwrap() as u64 + 1) }, place: BytePlace::new(b"t.cpp", pre.find("'a'").unwrap() as u64, pre.find("'a'").unwrap() as u64 + 3), assumed: vec![] });
    let pre = "int f() { return true; }\n";
    let post = "constexpr int k = 1;\nint f() { return k; }\n";
    pair("p12c bool vs int", pre, post, TypedClaim { kind: ClaimKind::SameValue { landed: BytePlace::new(b"t.cpp", post.rfind('k').unwrap() as u64, post.rfind('k').unwrap() as u64 + 1) }, place: BytePlace::new(b"t.cpp", pre.find("true").unwrap() as u64, pre.find("true").unwrap() as u64 + 4), assumed: vec![] });
    let pre = "enum Co { R = 1 };\nint f() { return 1; }\n";
    let post = "enum Co { R = 1 };\nint f() { return R; }\n";
    pair("p12d enum vs int", pre, post, TypedClaim { kind: ClaimKind::SameValue { landed: BytePlace::new(b"t.cpp", post.rfind('R').unwrap() as u64, post.rfind('R').unwrap() as u64 + 1) }, place: BytePlace::new(b"t.cpp", pre.rfind('1').unwrap() as u64, pre.rfind('1').unwrap() as u64 + 1), assumed: vec![] });
    let pre = "const volatile int cv = 5;\nint f() { return 5; }\n";
    let post = "const volatile int cv = 5;\nint f() { return cv; }\n";
    pair("p12e const volatile landed", pre, post, TypedClaim { kind: ClaimKind::SameValue { landed: BytePlace::new(b"t.cpp", post.rfind("cv").unwrap() as u64, post.rfind("cv").unwrap() as u64 + 2) }, place: BytePlace::new(b"t.cpp", pre.rfind('5').unwrap() as u64, pre.rfind('5').unwrap() as u64 + 1), assumed: vec![] });
    let pre = "int f() { return 5; }\n";
    let post = "int f() { const int k = 5; return k; }\n";
    pair("p12f local const int landed", pre, post, TypedClaim { kind: ClaimKind::SameValue { landed: BytePlace::new(b"t.cpp", post.rfind('k').unwrap() as u64, post.rfind('k').unwrap() as u64 + 1) }, place: BytePlace::new(b"t.cpp", pre.rfind('5').unwrap() as u64, pre.rfind('5').unwrap() as u64 + 1), assumed: vec![] });
}

#[test]
fn p13_const_vars() {
    let src = "int compute();\nconst int kDyn = compute();\nconst volatile int kCV = 5;\nconstexpr int c5 = 5;\nconst int& r = c5;\nbool flag();\nbool f1() { return kDyn == 0; }\nbool f2() { return kCV == 5; }\nbool f3() { return flag() && r == 5; }\nbool f4() { return flag() && kCV == 5; }\n";
    let d = decl(vec![root("flag", vec![], B(true))]);
    one("p13 const vars", "c++20", src, &d, vec![
        cst(nth(src, "kDyn == 0", 0), B(true), vec![]),
        cst(nth(src, "kCV == 5", 0), B(true), vec![]),
        cst(nth(src, "flag() && r == 5", 0), B(true), vec![site(nth(src, "flag()", 1), "flag", vec![], B(true))]),
        cst(nth(src, "flag() && kCV == 5", 0), B(true), vec![site(nth(src, "flag()", 2), "flag", vec![], B(true))]),
    ]);
}

use slip_kiln::kiln::ast::ExprId;

fn hunt(name: &str, src: &str) {
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std: "c++20" };
    let r = parse_with_pp_record(&snippet, &Extra::default(), |parsed| {
        if parsed.errors != 0 {
            return format!("PARSE ERRORS: {}", parsed.diagnostics);
        }
        let mut out = String::new();
        let n = parsed.ast.exprs.len();
        let mut ok = 0;
        for i in 1..=n {
            let e = ExprId::new(i as u32);
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut c = Checker::new(ClaimUnit::from_parsed(parsed));
                let a = c.kiln_plain_fold(e);
                let b = c.eval_for_differential(e, &HashMap::new()).ok();
                (a, b)
            }));
            match res {
                Ok(_) => ok += 1,
                Err(p) => {
                    let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    let c = Checker::new(ClaimUnit::from_parsed(parsed));
                    let pl = c.expr_place(e).map(|p| src[p.lo as usize..p.hi as usize].to_owned());
                    out.push_str(&format!("  PANIC at expr {:?} kind {:?} text {:?}: {}\n", e, parsed.ast.exprs.get(e).kind(), pl, &msg[..msg.len().min(160)]));
                }
            }
        }
        format!("{ok} exprs ok\n{out}")
    });
    println!("=== hunt {name}: {}", match r { Ok(s) => s, Err(e) => format!("ERR/PANIC: {e}") });
}

#[test]
fn p14_hunt() {
    hunt("local struct", "constexpr int f() { struct L { int a; }; L l{5}; return l.a; }\nbool g() { return f() == 5; }\n");
    hunt("template spec", "template <class T> struct W { T a; };\nconstexpr int f() { W<int> w{4}; return w.a; }\nbool g() { return f() == 4; }\n");
    hunt("derived base", "struct B0 { int b; };\nstruct D0 : B0 { int d; };\nconstexpr int f() { D0 x{{1}, 2}; return x.b + x.d; }\nbool g() { return f() == 3; }\n");
    hunt("lambda", "constexpr int f() { int k = 3; auto l = [k](int a) { return a + k; }; return l(3); }\nbool g() { return f() == 6; }\n");
    hunt("union", "union Un { int i; float f; };\nconstexpr int f() { Un u{7}; return u.i; }\nbool g() { return f() == 7; }\n");
    hunt("discarded ctor in body", "struct S { int a; int b; };\nstruct T { int x; constexpr T() : x(1) {} };\nconstexpr int f() { S(); T(); (void)T(); S(1, 2); (void)S(1, 2); return 1; }\nbool g() { return f() == 1; }\n");
    hunt("paren list init root", "struct S { int a; int b; };\nS s_glob;\nint g() { return (S(1, 2), 1); }\nint h() { return ((void)S(1, 2), 1); }\nint k() { return S(1, 2).a; }\n");
    hunt("bitfield array", "struct Bf { int a : 3; int b[2]; };\nconstexpr int f() { Bf x{1, {2, 3}}; return x.a + x.b[1]; }\nbool g() { return f() == 4; }\n");
    hunt("member call", "struct Q { int v; constexpr int get() const { return v; } };\nconstexpr int f() { Q q{9}; return q.get(); }\nbool g() { return f() == 9; }\n");
    hunt("typeid/init list", "#include <initializer_list>\nconstexpr int f() { std::initializer_list<int> il{1, 2, 3}; return (int)il.size(); }\nbool g() { return f() == 3; }\n");
}

mod raw {
    use slip_kiln::kiln::ast::consts::ConstStore;
    use slip_kiln::kiln::ast::types::RecordLayout;
    use slip_kiln::kiln::ast::{Ast, DeclId, StmtId};
    use slip_kiln::kiln::diag::Diag;
    use slip_kiln::kiln::oven::{Oven, SemaBridge, Subobject, SubobjectId};
    use slip_kiln::kiln::source::SourceManager;
    pub struct Br<'a> { pub ast: &'a Ast, pub sm: &'a SourceManager, pub consts: &'a mut ConstStore, pub y: u32 }
    impl SemaBridge for Br<'_> {
        fn ast(&self) -> &Ast { self.ast }
        fn sources(&self) -> Option<&SourceManager> { Some(self.sm) }
        fn ensure_body(&mut self, f: DeclId, _o: &mut Oven) -> Option<StmtId> { let d = self.ast.definition(f)?; self.ast.decls.function(d)?.body }
        fn cxx_year(&self) -> u32 { self.y }
        fn ensure_layout(&mut self, r: DeclId) -> Option<&RecordLayout> { let f = self.ast.first(r); self.ast.layouts.get(f) }
        fn final_overrider(&mut self, md: DeclId, at: SubobjectId, m: DeclId) -> Option<(DeclId, SubobjectId)> { let f = self.ast.first(md); self.ast.virtuals.get(f)?.final_overrider(at, m) }
        fn subobjects(&mut self, r: DeclId) -> &[Subobject] { let f = self.ast.first(r); self.ast.virtuals.get(f).map_or(&[], |v| &v.subobjects) }
        fn consts(&mut self) -> &mut ConstStore { self.consts }
        fn diag(&mut self, _d: Diag) {}
    }
}

fn rawhunt(name: &str, src: &str) {
    use slip_kiln::kiln::oven::{Budget, Oven};
    use slip_kiln::kiln::snap;
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std: "c++20" };
    let r = parse_with_pp_record(&snippet, &Extra::default(), |parsed| {
        if parsed.errors != 0 { return format!("PARSE ERRORS: {}", parsed.diagnostics); }
        let ast = parsed.unit().ast();
        let mut out = String::new();
        for i in 1..=ast.exprs.len() {
            let e = ExprId::new(i as u32);
            if ast.exprs.get(e).deps().intersects(slip_kiln::kiln::ast::expr::ExprDeps::TYPE | slip_kiln::kiln::ast::expr::ExprDeps::VALUE | slip_kiln::kiln::ast::expr::ExprDeps::INSTANTIATION | slip_kiln::kiln::ast::expr::ExprDeps::ERROR) { continue; }
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let bytes = snap::to_bytes(&ast.consts);
                let mut consts: slip_kiln::kiln::ast::consts::ConstStore = snap::from_bytes(&bytes).unwrap();
                let mut oven = Oven::new(Budget::default());
                oven.set_cxx_year(parsed.unit().oven().cxx_year());
                let mut br = raw::Br { ast, sm: parsed.unit().sm(), consts: &mut consts, y: parsed.unit().oven().cxx_year() };
                oven.try_fold(&mut br, e).is_some()
            }));
            if let Err(p) = res {
                let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                let c = Checker::new(ClaimUnit::from_parsed(parsed));
                let pl = c.expr_place(e).map(|p| src[p.lo as usize..p.hi as usize].to_owned());
                out.push_str(&format!("  RAW PANIC expr {:?} kind {:?} text {:?}: {}\n", e, ast.exprs.get(e).kind(), pl, &msg[..msg.len().min(120)]));
            }
        }
        out
    });
    println!("=== rawhunt {name}: {}", match r { Ok(s) => s, Err(e) => format!("ERR/PANIC: {e}") });
}

#[test]
fn p15_rawhunt() {
    rawhunt("ctor roots", "struct S { int a; int b; };\nstruct T { int x; constexpr T() : x(1) {} };\nint g() { S s{1, 2}; T t; T u = T(); return s.a + t.x + u.x + S(3, 4).a; }\nconstexpr int f() { struct L { int a; }; L l{5}; return l.a; }\nbool h() { return f() == 5; }\n");
}

#[test]
fn p16_reach() {
    let src = "struct T { int x; constexpr T() : x(1) {} };\nconstexpr int f() { T t; return t.x; }\nbool g() { return f() == 1; }\n";
    hunt("ctor-T in callee", src);
    one("p16 constant(f() == 1)", "c++20", src, &Declared::none(), vec![cst(nth(src, "f() == 1", 0), B(true), vec![])]);
    let src2 = "struct T { int x; constexpr T() : x(1) {} };\nconstexpr int f() { T t; return t.x; }\nbool isOn(int);\nbool flag();\nbool g() { return flag() && isOn(f()); }\nbool h() { return flag() && true; }\n";
    let d = decl(vec![root("flag", vec![], B(true)), root("isOn", vec![S(1)], B(true))]);
    one("p16b root arg + unrelated claim", "c++20", src2, &d, vec![neu(nth(src2, "flag()", 2), LogicalOp::And, vec![site(nth(src2, "flag()", 2), "flag", vec![], B(true))])]);
    let src3 = "struct T { int x; constexpr T() : x(1) {} };\nconstexpr T kt{};\nbool g() { return kt.x == 1; }\n";
    hunt("constexpr T var", src3);
    rawhunt("constexpr T var raw", src3);
}

#[test]
fn p17_reach_tmpl() {
    hunt("tmpl callee", "struct T { int x; constexpr T() : x(1) {} };\ntemplate <class U> constexpr int f() { T t; return t.x; }\nbool g() { return f<int>() == 1; }\n");
    hunt("tmpl record", "template <class U> struct T { U x; constexpr T() : x(1) {} };\ntemplate <class U> constexpr int f() { T<U> t; return t.x; }\nbool g() { return f<int>() == 1; }\n");
    hunt("lambda callee", "struct T { int x; constexpr T() : x(1) {} };\nauto l = [] { T t; return t.x; };\nbool g() { return l() == 1; }\n");
    hunt("member fn", "struct T { int x; constexpr T() : x(1) {} constexpr int get() const { return x; } };\nconstexpr int f() { return T().get(); }\nbool g() { return f() == 1; }\n");
    hunt("ctor tmpl rec", "template <class U> struct T { U x; constexpr T() : x(1) {} };\nconstexpr int f() { T<int> t; return t.x; }\nbool g() { return f() == 1; }\n");
}

#[test]
fn p18_templates() {
    let src = "struct A { static constexpr bool value = true; };\nstruct Bq { static constexpr bool value = false; };\ntemplate <class T> bool f(bool y) { return T::value && y; }\ntemplate <class T> int h() { if (T::value) return 1; return 2; }\nbool g(bool y) { return f<A>(y) && f<Bq>(y) && h<A>() && h<Bq>(); }\n";
    one("p18a template pattern place", "c++20", src, &Declared::none(), vec![
        neu(nth(src, "T::value", 0), LogicalOp::And, vec![]),
        dec(nth(src, "T::value", 1), true, vec![]),
        dec(nth(src, "T::value", 1), false, vec![]),
        cst(nth(src, "T::value", 0), B(true), vec![]),
        cst(nth(src, "T::value", 0), B(false), vec![]),
    ]);
    // Reverse instantiation order.
    let src2 = "struct A { static constexpr bool value = true; };\nstruct Bq { static constexpr bool value = false; };\ntemplate <class T> bool f(bool y) { return T::value && y; }\nbool g(bool y) { return f<Bq>(y) && f<A>(y); }\n";
    one("p18b reversed", "c++20", src2, &Declared::none(), vec![
        neu(nth(src2, "T::value", 0), LogicalOp::And, vec![]),
        cst(nth(src2, "T::value", 0), B(true), vec![]),
        cst(nth(src2, "T::value", 0), B(false), vec![]),
    ]);
    // Root in a template with argument depending on T.
    let src3 = "bool isOn(int);\nstruct A { static constexpr int id = 7; };\nstruct Bq { static constexpr int id = 8; };\ntemplate <class T> int h() { if (isOn(T::id)) return 1; return 2; }\nint g() { return h<A>() + h<Bq>(); }\n";
    let d = decl(vec![root("isOn", vec![S(7)], B(true))]);
    let p = nth(src3, "isOn(T::id)", 0);
    one("p18c root in template", "c++20", src3, &d, vec![dec(p.clone(), true, vec![site(p.clone(), "isOn", vec![S(7)], B(true))])]);
    let src4 = "bool isOn(int);\nbool isOn(long);\nint g() { if (isOn(7L)) return 1; return 2; }\n";
    let d4 = decl(vec![root("isOn", vec![S(7)], B(true))]);
    let p4 = nth(src4, "isOn(7L)", 0);
    one("p18d overload end-to-end", "c++20", src4, &d4, vec![dec(p4.clone(), true, vec![site(p4.clone(), "isOn", vec![S(7)], B(true))])]);
}

#[test]
fn p19_mode_gap() {
    let src = "namespace std { constexpr bool is_constant_evaluated() noexcept { return __builtin_is_constant_evaluated(); } }\nstruct M { int v; constexpr M() : v(std::is_constant_evaluated() ? 1 : 2) {} };\nstruct N { int v = std::is_constant_evaluated() ? 1 : 2; };\nconstexpr int pick(int x = std::is_constant_evaluated() ? 1 : 2) { return x; }\nstruct Dd { int* p; constexpr ~Dd() { if (std::is_constant_evaluated()) *p = 1; } };\nconstexpr int viaDtor() { int r = 0; { Dd d{&r}; } return r; }\nint f1() { return M().v; }\nint f2() { return N().v; }\nint f3() { return pick(); }\nint f4() { return viaDtor(); }\n";
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std: "c++20" };
    let r = parse_with_pp_record(&snippet, &Extra::default(), |parsed| {
        if parsed.errors != 0 { return format!("PARSE ERRORS: {}", parsed.diagnostics); }
        let mut c = Checker::new(ClaimUnit::from_parsed(parsed));
        let mut s = String::new();
        for needle in ["M().v", "N().v", "pick()", "viaDtor()"] {
            let n = if needle == "viaDtor()" { 1 } else { 0 };
            let p = nth(src, needle, n);
            let mut found = None;
            for i in 1..=parsed.ast.exprs.len() { let e = ExprId::new(i as u32); if c.expr_place(e) == Some(p.clone()) { found = Some(e); } }
            let e = found.unwrap();
            // take outermost via the last match is fine for a report
            s.push_str(&format!("  {needle}: mode_independent={} kiln={:?} checker={:?}\n", c.is_mode_independent(e), c.kiln_plain_fold(e), c.eval_for_differential(e, &HashMap::new())));
        }
        s
    });
    println!("=== p19 mode gap: {}", match r { Ok(s) => s, Err(e) => format!("ERR/PANIC: {e}") });
}

#[test]
fn p20_min_repros() {
    rawhunt("min 4608", "struct T { int x; };\nT t = T();\n");
    rawhunt("min 6601", "struct T { int x; T(); };\nint g(T& t) { return t.x; }\n");
    rawhunt("min 6601 b", "struct T { int x; };\nint g(T t) { return t.x; }\n");
}
