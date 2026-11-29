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


#[test]
fn d01_bitint_layout() {
    let mut src = String::new();
    let ws = [8u32, 9, 17, 33, 64, 65, 100, 128, 129, 192, 200, 256, 257];
    for w in ws {
        src.push_str(&format!("unsigned long s{w}() {{ return sizeof(_BitInt({w})); }}\nunsigned long a{w}() {{ return alignof(_BitInt({w})); }}\n"));
    }
    let mut claims = Vec::new();
    for w in ws {
        claims.push(("sizeof", cst(nth(&src, &format!("sizeof(_BitInt({w}))"), 0), U(0), vec![])));
        claims.push(("alignof", cst(nth(&src, &format!("alignof(_BitInt({w}))"), 0), U(0), vec![])));
    }
    run("d01 _BitInt sizeof/alignof (value in Finding)", &src, &Declared::none(), claims);
    let s = "struct SB { char c; _BitInt(129) b; };\nunsigned long f() { return sizeof(SB); }\nunsigned long g() { return __builtin_offsetof(SB, b); }\nint h() { if (sizeof(_BitInt(129)) == 24) return 1; return 2; }\n";
    run("d01b struct with _BitInt(129)", s, &Declared::none(), vec![
        ("sizeof SB", cst(nth(s, "sizeof(SB)", 0), U(0), vec![])),
        ("offsetof", cst(nth(s, "__builtin_offsetof(SB, b)", 0), U(0), vec![])),
        ("decided sizeof==24 true", dec(nth(s, "sizeof(_BitInt(129)) == 24", 0), true, vec![])),
        ("decided sizeof==24 false", dec(nth(s, "sizeof(_BitInt(129)) == 24", 0), false, vec![])),
    ]);
}

#[test]
fn d02_kept_type_changes() {
    let s = "constexpr bool K = true;\nint x5 = 5;\nlong long z() { long long r = K ? -1 : 1u; return r; }\n\
             double d() { auto r = K ? 1 : 2.5; return r / 2; }\nint y() { int r = K && x5; return r; }\n\
             int w() { int r = !K || x5; return r; }\nunsigned long s() { return sizeof(K ? 'a' : 1); }\n";
    run("d02 kept operand type differs from the replaced expression", s, &Declared::none(), vec![
        ("?: -1 : 1u decided(true)", dec(nth(s, "K", 1), true, vec![])),
        ("?: 1 : 2.5 decided(true)", dec(nth(s, "K", 2), true, vec![])),
        ("K && x5 neutral", neu(nth(s, "K", 3), LogicalOp::And, vec![])),
        ("!K || x5 neutral", neu(nth(s, "!K", 0), LogicalOp::Or, vec![])),
        ("sizeof(K ? 'a' : 1) decided(true)", dec(nth(s, "K", 5), true, vec![])),
    ]);
}

#[test]
fn d03_hidden_friend_and_linkage() {
    let s = "namespace n { struct S { enum E { X = 7 }; friend bool hf2(E) { return true; } }; }\nint f() { if (hf2(n::S::X)) return 1; return 2; }\n";
    for r in ["n::hf2", "n::S::hf2", "hf2"] {
        let p = nth(s, "hf2(n::S::X)", 0);
        let d = decl(vec![root(r, vec![S(7)], B(true))]);
        run(&format!("d03 hidden friend via ADL, root {r}"), s, &d, vec![("site", dec(p.clone(), true, vec![site(p, r, vec![S(7)], B(true))]))]);
    }
    let cases = [
        ("static then plain redecl", "static bool on(int);\nbool on(int);\nint f() { if (on(7)) return 1; return 2; }\n", "on", "on(7)"),
        ("ns inside anon", "namespace { namespace in { bool on(int); } }\nint f() { if (in::on(7)) return 1; return 2; }\n", "in::on", "in::on(7)"),
        ("local class member", "int f() { struct L { static bool on(int); }; if (L::on(7)) return 1; return 2; }\n", "L::on", "L::on(7)"),
        ("inline fn (external)", "inline bool on(int) { return false; }\nint f() { if (on(7)) return 1; return 2; }\n", "on", "on(7)"),
        ("extern C static", "extern \"C\" { static bool on(int); }\nint f() { if (on(7)) return 1; return 2; }\n", "on", "on(7)"),
        ("member of class in anon ns via typedef", "namespace { struct Q { static bool on(int); }; }\ntypedef Q TQ;\nint f() { if (TQ::on(7)) return 1; return 2; }\n", "Q::on", "TQ::on(7)"),
        ("member of unnamed class typedef", "typedef struct { static bool on(int); } TU;\nint f() { if (TU::on(7)) return 1; return 2; }\n", "TU::on", "TU::on(7)"),
    ];
    for (name, s, r, call) in cases {
        let p = nth(s, call, 0);
        let d = decl(vec![root(r, vec![S(7)], B(true))]);
        run(&format!("d03 linkage: {name}"), s, &d, vec![("site", dec(p.clone(), true, vec![site(p, r, vec![S(7)], B(true))]))]);
    }
}

#[test]
fn d04_orphan_casts_more() {
    let src = "constexpr unsigned kb = 5;\nconstexpr unsigned kc = 6;\nbool on(unsigned);\nint g() { return kb < kc; }\nint h() { return on(kb); }\nint k() { if (kb) return 1; return 2; }\nint m() { return -kb; }\nint n() { return kb ? 1 : 2; }\nint p() { int x = 0; x += kb; return x; }\n";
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
    println!("=== d04 dump:\n{}", r.unwrap_or_else(|e| e));
}

#[test]
fn d05_sizeof_shapes() {
    let exprs = [
        "sizeof(_BitInt(8))", "sizeof(unsigned _BitInt(65))", "sizeof(B8)", "sizeof(bv)", "sizeof(_BitInt(8)[3])", "alignof(_BitInt(65))",
        "sizeof(__int128)", "sizeof(long double)", "sizeof(int[3])", "sizeof(SBF)", "alignof(long double)", "sizeof(SB)", "sizeof(SB::b)",
        "sizeof(bv + 1)", "sizeof(EB8)", "sizeof(_Complex double)", "sizeof(V4)", "alignof(SB)",
    ];
    let mut src = String::from("typedef _BitInt(8) B8;\n_BitInt(8) bv;\nstruct SBF { int a : 3; int b : 30; };\nstruct SB { char c; _BitInt(65) b; };\nenum EB8 : unsigned char { Q };\ntypedef int V4 __attribute__((vector_size(16)));\n");
    for (i, e) in exprs.iter().enumerate() {
        src.push_str(&format!("unsigned long q{i}() {{ return {e}; }}\n"));
    }
    let claims = exprs.iter().map(|e| (*e, cst(nth(&src, &format!("return {e};"), 0), U(0), vec![]))).map(|(e, mut c)| { c.place.lo += 7; c.place.hi -= 1; (e, c) }).collect();
    run("d05 sizeof shapes (constant 0; actual in Finding)", &src, &Declared::none(), claims);
    let s = "static_assert(sizeof(_BitInt(8)) == 1);\nstatic_assert(alignof(_BitInt(65)) == 8);\nint f() { return 0; }\n";
    run("d05b Kiln static_assert on _BitInt sizeof", s, &Declared::none(), vec![]);
    let s = "static_assert(sizeof(_BitInt(8)) == 0);\nint f() { return 0; }\n";
    run("d05c Kiln static_assert sizeof(_BitInt(8)) == 0 (must be an error)", s, &Declared::none(), vec![]);
}

#[test]
fn d06_sizeof_record_conditions() {
    let s = "struct S { int a; int b; };\nint f() { if (sizeof(S) == 8) return 1; return 2; }\n\
             struct T { int a; int b; };\nT tglob;\nint g() { if (sizeof(T) == 8) return 1; return 2; }\n\
             struct U { int a; int b; };\nconstexpr int us = sizeof(U);\nint h() { if (sizeof(U) == 8) return 1; return 2; }\n\
             struct W { long a; char c; };\nint k() { return alignof(W) == 8 ? 1 : 2; }\n\
             int m() { if (sizeof(int[4]) == 16) return 1; return 2; }\n\
             int n() { if (sizeof(_BitInt(8)) == 1) return 1; return 2; }\n";
    let mut claims = Vec::new();
    for c in ["sizeof(S) == 8", "sizeof(T) == 8", "sizeof(U) == 8", "alignof(W) == 8", "sizeof(int[4]) == 16", "sizeof(_BitInt(8)) == 1"] {
        claims.extend(tf(c, s, c, 0));
    }
    run("d06 sizeof/alignof in conditions (clang: all true)", s, &Declared::none(), claims);
}
