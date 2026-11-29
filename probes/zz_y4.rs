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
fn y4_bitfield_parent_only() {
    let s = "constexpr bool K = true;\nstruct S { int bf : 4; };\nint x = 1;\nS s{3};\nvolatile int vy = 2;\nint rd(const int& r) { x = 5; return r; }\n\
int b1() { const int& r = K ? x : s.bf; x = 5; return r; }\n\
int b2() { const int& r = K ? s.bf : x; s.bf = 5; return r; }\n\
int b4() { return rd(K ? x : s.bf); }\n";
    let labels = ["b1 cref kept x, parent bf", "b2 cref kept bf", "b4 rd(K ? x : s.bf)"];
    let mut c = Vec::new();
    for (i, l) in labels.iter().enumerate() { c.push((*l, dec(kq(s, "K ?", i), true, vec![]))); }
    run("y4", s, &Declared::none(), c);
}
