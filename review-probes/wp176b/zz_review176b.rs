//! WP-176 independent review probes (untracked; deleted at the end).
#![allow(dead_code, unused_imports)]

mod common;

use std::path::{Path, PathBuf};

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::{DeclId, QualType};
use slip_kiln::kiln::source::Span;
use slip_kiln::written::{
    AssocSet, AssocSetResult, AssocUnknown, DetailedRef, FoundScope, LocalScope, Lookup, OperatorCallee, OperatorExpr,
    OperatorKind, Role, all_dependent_names, all_instances, all_written_refs, associated_set,
    associated_set_of_types, operator_exprs, written_refs,
};
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

fn tree(name: &str) -> PathBuf {
    let dir = common::work_root().join("zz_review176b").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(&dir).unwrap()
}

fn observer(dir: &Path, argv: &[String]) -> Observer {
    Observer {
        id: Digest([17; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    }
}

fn options() -> ParseOptions<'static> {
    let mut o = ParseOptions::default();
    o.written = true;
    o
}

fn with_unit<R: Send>(name: &str, src: &str, f: impl FnOnce(&Unit<'_>) -> R + Send) -> R {
    let dir = tree(name);
    std::fs::write(dir.join("main.cpp"), src).unwrap();
    let argv: Vec<String> =
        ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| (*s).to_owned()).collect();
    let (shard, r) =
        parse_observer_with(&observer(&dir, &argv), Phase::Map, 1, options(), f).unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{name}: {:?}", shard.outcome);
    let _ = std::fs::remove_dir_all(&dir);
    r.expect("a parse happened")
}

fn span_text<'a>(u: &Unit<'_>, src: &'a str, span: Span) -> &'a str {
    let sm = u.sm();
    let (fl, lo) = sm.offset_of(sm.spelling_loc(span.lo)).expect("lo has a file");
    let (fh, hi) = sm.offset_of(sm.spelling_loc(span.hi)).expect("hi has a file");
    assert_eq!(Some(fl), u.main_file());
    assert_eq!(fl, fh);
    &src[lo as usize..hi as usize]
}

fn off(u: &Unit<'_>, loc: slip_kiln::kiln::source::Loc) -> usize {
    let sm = u.sm();
    sm.offset_of(sm.spelling_loc(loc)).expect("a file location").1 as usize
}

/// Finds a namespace by name at top level (primary context).
fn find_ns(u: &Unit<'_>, name: &str) -> DeclId {
    let ast = u.ast();
    let syms = ast.symbols();
    for raw in 1..=u32::try_from(ast.decls.len()).unwrap() {
        let id = DeclId::new(raw);
        let node = ast.decls.get(id);
        if node.kind() == DeclKind::Namespace
            && node.name().as_ident().is_some_and(|s| syms.as_str(s) == name)
        {
            return ast.primary_context(id);
        }
    }
    panic!("namespace `{name}` not found");
}

/// Finds a declaration of given kind and name (first declaration).
fn find_decl(u: &Unit<'_>, kind: DeclKind, name: &str) -> DeclId {
    let ast = u.ast();
    let syms = ast.symbols();
    for raw in 1..=u32::try_from(ast.decls.len()).unwrap() {
        let id = DeclId::new(raw);
        let node = ast.decls.get(id);
        if node.kind() == kind && node.name().as_ident().is_some_and(|s| syms.as_str(s) == name) {
            return ast.first(id);
        }
    }
    panic!("decl {kind:?} `{name}` not found");
}

/// Finds a variable's type by variable name.
fn var_type(u: &Unit<'_>, name: &str) -> QualType {
    let d = find_decl(u, DeclKind::Var, name);
    u.ast().decls.get(d).ty().expect("var has type")
}

/// Returns all `Role::Operator` detailed refs whose token text equals `tok`.
fn op_refs_with_text(u: &Unit<'_>, src: &str, tok: &str) -> Vec<DetailedRef> {
    all_written_refs(u)
        .into_iter()
        .filter(|r| r.role == Role::Operator && span_text(u, src, r.name) == tok)
        .collect()
}

/// Returns all walked `OperatorExpr`s whose operator token text equals `tok`.
fn walked_with_text(u: &Unit<'_>, src: &str, tok: &str) -> Vec<OperatorExpr> {
    operator_exprs(u).into_iter().filter(|o| span_text(u, src, o.op_range) == tok).collect()
}


fn ty_of_record(u: &Unit<'_>, name: &str) -> QualType {
    let d = find_decl(u, DeclKind::CXXRecord, name);
    u.ast().decls.get(d).ty().expect("record has type")
}

fn ns_names(u: &Unit<'_>, v: &[DeclId]) -> Vec<String> {
    let ast = u.ast();
    let syms = ast.symbols();
    v.iter()
        .map(|&d| {
            if d == ast.tu {
                "<tu>".to_owned()
            } else {
                ast.decls.get(d).name().as_ident().map(|s| syms.as_str(s).to_owned()).unwrap_or_else(|| format!("{d:?}"))
            }
        })
        .collect()
}

fn nm(u: &Unit<'_>, d: DeclId) -> String {
    let ast = u.ast();
    if d == ast.tu {
        return "<tu>".to_owned();
    }
    let syms = ast.symbols();
    let n = ast
        .decls
        .get(d)
        .name()
        .as_ident()
        .map(|s| syms.as_str(s).to_owned())
        .unwrap_or_else(|| "?".to_owned());
    format!("{n}#{d:?}")
}

fn dump_assoc(u: &Unit<'_>, r: &AssocSetResult) -> String {
    match r {
        AssocSetResult::Unknown(c) => format!("Unknown({c:?})"),
        AssocSetResult::Known(s) => format!(
            "Known(ns={:?}, classes={:?}, enums={:?})",
            ns_names(u, &s.namespaces),
            ns_names(u, &s.classes),
            ns_names(u, &s.enums)
        ),
    }
}

/// Order-free key of a result. Unknown causes are not compared.
fn key(u: &Unit<'_>, r: &AssocSetResult) -> String {
    match r {
        AssocSetResult::Unknown(_) => "Unknown".to_owned(),
        AssocSetResult::Known(s) => {
            let f = |v: &[DeclId]| {
                let mut x: Vec<String> = v.iter().map(|&d| nm(u, d)).collect();
                x.sort();
                x
            };
            format!("ns={:?} cls={:?} en={:?}", f(&s.namespaces), f(&s.classes), f(&s.enums))
        }
    }
}

fn union_of(rs: &[AssocSetResult]) -> AssocSetResult {
    let mut out = AssocSet::default();
    for r in rs {
        match r {
            AssocSetResult::Unknown(c) => return AssocSetResult::Unknown(*c),
            AssocSetResult::Known(s) => {
                for &n in &s.namespaces {
                    if !out.namespaces.contains(&n) {
                        out.namespaces.push(n);
                    }
                }
                for &n in &s.classes {
                    if !out.classes.contains(&n) {
                        out.classes.push(n);
                    }
                }
                for &n in &s.enums {
                    if !out.enums.contains(&n) {
                        out.enums.push(n);
                    }
                }
            }
        }
    }
    AssocSetResult::Known(out)
}

fn perms(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut out = Vec::new();
    for p in perms(n - 1) {
        for i in 0..=p.len() {
            let mut q = p.clone();
            q.insert(i, n - 1);
            out.push(q);
        }
    }
    out
}

/// Checks that every permutation of `types` gives the union of the singles.
/// Returns the union on success, a message on failure.
fn order_check(u: &Unit<'_>, types: &[QualType]) -> Result<AssocSetResult, String> {
    let singles: Vec<AssocSetResult> = types.iter().map(|&t| associated_set(u, &[t])).collect();
    let uni = union_of(&singles);
    let ukey = key(u, &uni);
    let mut bad = Vec::new();
    for p in perms(types.len()) {
        let ts: Vec<QualType> = p.iter().map(|&i| types[i]).collect();
        let r = associated_set(u, &ts);
        let k = key(u, &r);
        if k != ukey {
            bad.push(format!("perm {p:?}: {k}"));
        }
        // Also with duplicates (operand repeated).
        let mut dup = ts.clone();
        dup.extend(ts.iter().copied());
        let rd = associated_set(u, &dup);
        if key(u, &rd) != ukey {
            bad.push(format!("dup perm {p:?}: {}", key(u, &rd)));
        }
    }
    if bad.is_empty() {
        Ok(uni)
    } else {
        let sd: Vec<String> = singles.iter().map(|s| dump_assoc(u, s)).collect();
        Err(format!("union of singles {ukey}\nsingles {sd:?}\n{}", bad.join("\n")))
    }
}

fn has_ns(r: &AssocSetResult, ns: DeclId) -> bool {
    match r {
        AssocSetResult::Unknown(_) => true,
        AssocSetResult::Known(s) => s.namespaces.contains(&ns),
    }
}

fn has_cls(r: &AssocSetResult, c: DeclId) -> bool {
    match r {
        AssocSetResult::Unknown(_) => true,
        AssocSetResult::Known(s) => s.classes.contains(&c),
    }
}

fn walked_summary(u: &Unit<'_>, src: &str) -> String {
    operator_exprs(u)
        .iter()
        .map(|w| {
            format!(
                "[{} | {:?} | {:?} | {}]",
                span_text(u, src, w.expr_range),
                w.kind,
                w.callee,
                dump_assoc(u, &w.assoc)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn vt(u: &Unit<'_>, names: &[&str]) -> Vec<QualType> {
    names.iter().map(|n| var_type(u, n)).collect()
}

// ------------------------------------------------------------ first-review probes (re-run)

#[test]
fn zz_a1_enclosing_class_added_first_skips_its_bases() {
    let src = r"
namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { struct Inner {}; }; }
namespace base_ns { int operator+(outer_ns::Outer::Inner, outer_ns::Outer) { return 1; } }
outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
int use_it() { return iv + ov; }
";
    with_unit("zz_a1", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let io = associated_set(u, &vt(u, &["iv", "ov"]));
        let walked = walked_with_text(u, src, "+");
        let msg = format!(
            "set(iv,ov)={} walked={:?} errors={}",
            dump_assoc(u, &io),
            walked.iter().map(|w| (w.callee, dump_assoc(u, &w.assoc))).collect::<Vec<_>>(),
            u.errors()
        );
        assert!(io.as_known().is_some_and(|s| s.namespaces.contains(&base_ns)), "{msg}");
        let o = order_check(u, &vt(u, &["iv", "ov"])).unwrap_or_else(|e| panic!("{e}\n{msg}"));
        assert!(has_ns(&o, base_ns), "{msg}");
        eprintln!("zz_a1 {msg}");
        assert_eq!(walked.len(), 1, "{msg} (Kiln K1/WP-3730 may reject iv+ov)");
        assert!(has_ns(&walked[0].assoc, base_ns), "{msg}");
    });
}

#[test]
fn zz_a2_base_added_first_skips_its_template_args() {
    let src = r"
namespace a { struct X {}; }
namespace w { template <class T> struct W {}; }
namespace d { struct D : w::W<a::X> {}; }
namespace a { int operator-(d::D, w::W<a::X>) { return 2; } }
d::D dv;
w::W<a::X> wv;
int use_it() { return dv - wv; }
";
    with_unit("zz_a2", src, |u| {
        let a = find_ns(u, "a");
        let dw = associated_set(u, &vt(u, &["dv", "wv"]));
        let walked = walked_with_text(u, src, "-");
        let msg = format!(
            "set(dv,wv)={} walked={:?} errors={}",
            dump_assoc(u, &dw),
            walked.iter().map(|w| (w.callee, dump_assoc(u, &w.assoc))).collect::<Vec<_>>(),
            u.errors()
        );
        assert!(dw.as_known().is_some_and(|s| s.namespaces.contains(&a)), "{msg}");
        let o = order_check(u, &vt(u, &["dv", "wv"])).unwrap_or_else(|e| panic!("{e}\n{msg}"));
        assert!(has_ns(&o, a), "{msg}");
        eprintln!("zz_a2 {msg}");
        assert_eq!(walked.len(), 1, "{msg} (Kiln K1/WP-3730 may reject dv-wv)");
        assert!(has_ns(&walked[0].assoc, a), "{msg}");
    });
}

#[test]
fn zz_a3_function_type_single_type() {
    let src = r"
namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { struct Inner {}; }; }
void (*fp)(outer_ns::Outer::Inner, outer_ns::Outer);
void (*fq)(outer_ns::Outer, outer_ns::Outer::Inner);
outer_ns::Outer::Inner (*fr)(outer_ns::Outer);
outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
";
    with_unit("zz_a3", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        for v in ["fp", "fq", "fr"] {
            let s = associated_set(u, &[var_type(u, v)]);
            assert!(s.as_known().is_some_and(|k| k.namespaces.contains(&base_ns)), "set({v}) lacks base_ns: {}", dump_assoc(u, &s));
        }
        order_check(u, &vt(u, &["fp", "iv", "ov"])).unwrap_or_else(|e| panic!("{e}"));
        order_check(u, &vt(u, &["fq", "fr", "iv"])).unwrap_or_else(|e| panic!("{e}"));
    });
}

#[test]
fn zz_a7_template_template_member_then_class() {
    let src = r"
namespace zb { struct Z {}; }
namespace hn { struct Holder : zb::Z { template <class> struct M {}; }; }
namespace tt { template <template <class> class TT> struct S {}; }
tt::S<hn::Holder::M> sv;
hn::Holder hv;
";
    with_unit("zz_a7", src, |u| {
        let zb = find_ns(u, "zb");
        let hn = find_ns(u, "hn");
        let holder = find_decl(u, DeclKind::CXXRecord, "Holder");
        let s1 = associated_set(u, &[var_type(u, "sv")]);
        let s2 = associated_set(u, &vt(u, &["sv", "hv"]));
        let msg = format!("sv={} sv,hv={}", dump_assoc(u, &s1), dump_assoc(u, &s2));
        assert!(s1.as_known().is_some_and(|s| s.namespaces.contains(&hn) && s.classes.contains(&holder)), "{msg}");
        // clang (a7neg.cpp): zb is NOT associated with S<Holder::M> alone.
        assert!(s1.as_known().is_some_and(|s| !s.namespaces.contains(&zb)), "over-inclusion: {msg}");
        assert!(s2.as_known().is_some_and(|s| s.namespaces.contains(&zb)), "{msg}");
        order_check(u, &vt(u, &["sv", "hv"])).unwrap_or_else(|e| panic!("{e}"));
    });
}

#[test]
fn zz_a1w_walk_set_too_small_when_kiln_resolves() {
    let src = r"
namespace base_ns { struct B {}; }
namespace outer_ns {
struct Outer : base_ns::B { struct Inner { operator int() const; }; operator int() const; };
int operator-(Outer::Inner, Outer);
int operator-(Outer, Outer::Inner);
}
outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
int s1 = iv - ov;
int s2 = iv * ov;
int s3 = ov - iv;
int s4 = ov * iv;
int s5 = iv * iv;
int s6 = ov * ov;
";
    with_unit("zz_a1w", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let b = find_decl(u, DeclKind::CXXRecord, "B");
        let s = walked_summary(u, src);
        let w = operator_exprs(u);
        assert_eq!(u.errors(), 0, "{s}");
        assert_eq!(w.len(), 6, "{s}");
        for o in &w[..4] {
            assert!(o.assoc.as_known().is_some_and(|k| k.namespaces.contains(&base_ns) && k.classes.contains(&b)), "walked set lacks base_ns / B:\n{s}");
        }
        // iv*iv: only Inner's set — base_ns must not be there (Outer's bases are not associated with Inner).
        assert!(w[4].assoc.as_known().is_some_and(|k| !k.namespaces.contains(&base_ns)), "over-inclusion iv*iv:\n{s}");
        eprintln!("zz_a1w\n{s}");
    });
}

#[test]
fn zz_a4_uninstantiated_specialisation_bases() {
    let src = r"
namespace bn { struct B {}; }
namespace tn { template <class T> struct H : bn::B {}; }
tn::H<int>* hp;
";
    with_unit("zz_a4", src, |u| {
        let s = associated_set(u, &[var_type(u, "hp")]);
        assert_eq!(s, AssocSetResult::Unknown(AssocUnknown::UninstantiatedSpecialization), "{}", dump_assoc(u, &s));
    });
}

#[test]
fn zz_a4b_uninstantiated_specialisation_in_operator() {
    let src = r"
namespace bn { struct B {}; }
namespace tn { template <class T> struct H : bn::B {}; }
namespace w2 { template <class T> struct Box {}; }
namespace bn { bool operator==(w2::Box<tn::H<long>*>, w2::Box<tn::H<long>*>) { return true; } }
w2::Box<tn::H<long>*> bx;
bool t = bx == bx;
";
    with_unit("zz_a4b", src, |u| {
        let bn = find_ns(u, "bn");
        let walked = walked_with_text(u, src, "==");
        let msg = format!("walked={:?}", walked.iter().map(|w| (w.callee, dump_assoc(u, &w.assoc))).collect::<Vec<_>>());
        assert_eq!(walked.len(), 1, "{msg}");
        assert!(has_ns(&walked[0].assoc, bn), "{msg}");
        eprintln!("zz_a4b {msg}");
    });
}

// ------------------------------------------------------------ Q1 new attacks

#[test]
fn zz_b1_crtp_cycle() {
    let src = r"
namespace bb { struct BB {}; }
namespace cr { template <class D> struct Base : bb::BB {}; struct A : Base<A> { struct N : Base<N> {}; }; }
namespace cr2 { template <class T> struct Wrap {}; }
cr::A ca;
cr::Base<cr::A> cb;
cr::A* cap;
cr::Base<cr::A>* cbp;
cr::A::N cn;
cr2::Wrap<cr::Base<cr::A::N>> wn;
";
    with_unit("zz_b1", src, |u| {
        let bb = find_ns(u, "bb");
        let cr = find_ns(u, "cr");
        let r = order_check(u, &vt(u, &["ca", "cb", "cap", "cbp"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, bb) && has_ns(&r, cr), "{}", dump_assoc(u, &r));
        let r2 = order_check(u, &vt(u, &["cn", "wn", "ca"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(r2.as_known().is_some(), "{}", dump_assoc(u, &r2));
        for v in ["ca", "cb", "cn", "wn"] {
            let s = associated_set(u, &[var_type(u, v)]);
            assert!(s.as_known().is_some_and(|k| k.namespaces.contains(&bb)), "{v}: {}", dump_assoc(u, &s));
        }
    });
}

#[test]
fn zz_b2_deep_nesting() {
    let src = r"
namespace b0 { struct B0 {}; }
namespace b1 { struct B1 {}; }
namespace b2 { struct B2 {}; }
namespace n0 { struct O : b0::B0 { struct M : b1::B1 { struct I : b2::B2 {}; }; }; }
n0::O o; n0::O::M m; n0::O::M::I i;
";
    with_unit("zz_b2", src, |u| {
        let (b0, b1, b2) = (find_ns(u, "b0"), find_ns(u, "b1"), find_ns(u, "b2"));
        let si = associated_set(u, &[var_type(u, "i")]);
        let msg = dump_assoc(u, &si);
        assert!(si.as_known().is_some_and(|k| k.namespaces.contains(&b2) && !k.namespaces.contains(&b1) && !k.namespaces.contains(&b0)), "set(I) {msg}");
        let r = order_check(u, &vt(u, &["i", "m", "o"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, b0) && has_ns(&r, b1) && has_ns(&r, b2), "{}", dump_assoc(u, &r));
        let r = order_check(u, &vt(u, &["i", "o"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, b0) && has_ns(&r, b2), "{}", dump_assoc(u, &r));
    });
}

#[test]
fn zz_b3_derives_from_enclosing_and_arg_is_enclosing() {
    let src = r"
namespace bb { struct B {}; }
namespace on {
struct Outer : bb::B { struct Inner; template <class T> struct M {}; };
struct Outer::Inner : Outer {};
}
on::Outer::Inner iv;
on::Outer::M<on::Outer> mo;
on::Outer::M<int> mi;
";
    with_unit("zz_b3", src, |u| {
        let bb = find_ns(u, "bb");
        let si = associated_set(u, &[var_type(u, "iv")]);
        assert!(si.as_known().is_some_and(|k| k.namespaces.contains(&bb)), "set(Inner : Outer) lacks bb: {}", dump_assoc(u, &si));
        let sm = associated_set(u, &[var_type(u, "mo")]);
        assert!(sm.as_known().is_some_and(|k| k.namespaces.contains(&bb)), "set(Outer::M<Outer>) lacks bb: {}", dump_assoc(u, &sm));
        let smi = associated_set(u, &[var_type(u, "mi")]);
        assert!(smi.as_known().is_some_and(|k| !k.namespaces.contains(&bb)), "over-inclusion set(Outer::M<int>): {}", dump_assoc(u, &smi));
        order_check(u, &vt(u, &["iv", "mo", "mi"])).unwrap_or_else(|e| panic!("{e}"));
    });
}

#[test]
fn zz_b4_function_types_first() {
    let src = r"
namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { struct Inner {}; }; }
namespace a { struct X {}; }
namespace w { template <class T> struct W {}; }
namespace d { struct D : w::W<a::X> {}; }
using P1 = void (*)(outer_ns::Outer::Inner);
using R1 = outer_ns::Outer::Inner (*)();
using P2 = void (*)(d::D);
using R2 = d::D (&)(int);
d::D df(int);
P1 p1; R1 r1; P2 p2; R2 r2 = df;
outer_ns::Outer ov;
w::W<a::X> wv;
void (*pp)(P1, outer_ns::Outer);
";
    with_unit("zz_b4", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let a = find_ns(u, "a");
        let r = order_check(u, &vt(u, &["p1", "r1", "ov"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, base_ns), "{}", dump_assoc(u, &r));
        let r = order_check(u, &vt(u, &["p2", "r2", "wv"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, a), "{}", dump_assoc(u, &r));
        let s = associated_set(u, &[var_type(u, "pp")]);
        assert!(s.as_known().is_some_and(|k| k.namespaces.contains(&base_ns)), "{}", dump_assoc(u, &s));
    });
}

#[test]
fn zz_b5_member_pointers() {
    let src = r"
namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { struct Inner {}; int x; void f(Inner); }; }
namespace a { struct X {}; }
namespace w { template <class T> struct W { int y; }; }
int outer_ns::Outer::* pm = nullptr;
int outer_ns::Outer::Inner::* pim = nullptr;
void (outer_ns::Outer::* pmf)(outer_ns::Outer::Inner) = nullptr;
int w::W<a::X>::* pw = nullptr;
outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
";
    with_unit("zz_b5", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let a = find_ns(u, "a");
        for v in ["pm", "pmf"] {
            let s = associated_set(u, &[var_type(u, v)]);
            assert!(s.as_known().is_some_and(|k| k.namespaces.contains(&base_ns)), "{v}: {}", dump_assoc(u, &s));
        }
        let s = associated_set(u, &[var_type(u, "pw")]);
        assert!(s.as_known().is_some_and(|k| k.namespaces.contains(&a)), "pw: {}", dump_assoc(u, &s));
        let r = order_check(u, &vt(u, &["pim", "ov", "pm"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, base_ns), "{}", dump_assoc(u, &r));
        order_check(u, &vt(u, &["pim", "iv", "pmf", "pw"])).unwrap_or_else(|e| panic!("{e}"));
    });
}

#[test]
fn zz_b6_member_enums() {
    let src = r"
namespace base_ns { struct B {}; }
namespace outer_ns { struct Outer : base_ns::B { enum E { e0 }; enum class F { f0 }; struct Inner { enum G { g0 }; }; }; }
namespace a { struct X {}; }
namespace w { template <class T> struct W { enum H { h0 }; }; }
outer_ns::Outer::E ev;
outer_ns::Outer::F fv;
outer_ns::Outer::Inner::G gv;
outer_ns::Outer ov;
w::W<a::X>::H hv;
w::W<a::X> wv;
";
    with_unit("zz_b6", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let a = find_ns(u, "a");
        let outer = find_decl(u, DeclKind::CXXRecord, "Outer");
        let se = associated_set(u, &[var_type(u, "ev")]);
        assert!(se.as_known().is_some_and(|k| k.classes.contains(&outer) && !k.namespaces.contains(&base_ns)), "E: {}", dump_assoc(u, &se));
        let r = order_check(u, &vt(u, &["ev", "fv", "ov"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, base_ns), "{}", dump_assoc(u, &r));
        let r = order_check(u, &vt(u, &["gv", "ov", "ev"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, base_ns), "{}", dump_assoc(u, &r));
        let sh = associated_set(u, &[var_type(u, "hv")]);
        eprintln!("zz_b6 H={}", dump_assoc(u, &sh));
        let r = order_check(u, &vt(u, &["hv", "wv"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, a), "{}", dump_assoc(u, &r));
    });
}

#[test]
fn zz_b7_lambda_closures() {
    let src = r"
namespace bb { struct B {}; }
namespace lam {
auto l1 = [] {};
struct S : bb::B {
    static constexpr auto l2 = [] {};
    friend int h(decltype(l2)) { return 0; }
    int f() { auto l3 = [] {}; return sizeof(l3); }
};
}
auto lg = [] {};
decltype(lam::l1) v1;
decltype(lam::S::l2) v2 = lam::S::l2;
lam::S sv;
int use_it() { return h(lam::S::l2); }
";
    with_unit("zz_b7", src, |u| {
        let lam = find_ns(u, "lam");
        let s = find_decl(u, DeclKind::CXXRecord, "S");
        let bb = find_ns(u, "bb");
        let s1 = associated_set(u, &[var_type(u, "v1")]);
        let s2 = associated_set(u, &[var_type(u, "v2")]);
        let sg = associated_set(u, &[var_type(u, "lg")]);
        let msg = format!("l1={} l2={} lg={} errors={}", dump_assoc(u, &s1), dump_assoc(u, &s2), dump_assoc(u, &sg), u.errors());
        eprintln!("zz_b7 {msg}");
        assert!(s1.as_known().is_some_and(|k| k.namespaces.contains(&lam)), "{msg}");
        // clang accepts h(lam::S::l2): the closure in class scope has S as associated class.
        assert!(has_cls(&s2, s) && has_ns(&s2, lam), "{msg}");
        assert!(s2.as_known().is_some_and(|k| !k.namespaces.contains(&bb)), "over-inclusion {msg}");
        assert!(sg.as_known().is_some_and(|k| k.namespaces.contains(&u.ast().tu)), "{msg}");
        let r = order_check(u, &vt(u, &["v2", "sv", "v1"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, bb), "{}", dump_assoc(u, &r));
    });
}

#[test]
fn zz_b8_member_class_of_spec_then_spec() {
    let src = r"
namespace a { struct X {}; }
namespace bt { struct BT {}; }
namespace w { template <class T> struct W : bt::BT { struct N {}; }; }
w::W<a::X>::N nv;
w::W<a::X> wv;
";
    with_unit("zz_b8", src, |u| {
        let a = find_ns(u, "a");
        let bt = find_ns(u, "bt");
        let sn = associated_set(u, &[var_type(u, "nv")]);
        eprintln!("zz_b8 N={}", dump_assoc(u, &sn));
        assert!(sn.as_known().is_some_and(|k| !k.namespaces.contains(&a) && !k.namespaces.contains(&bt)), "over-inclusion N: {}", dump_assoc(u, &sn));
        let r = order_check(u, &vt(u, &["nv", "wv"])).unwrap_or_else(|e| panic!("{e}"));
        assert!(has_ns(&r, a) && has_ns(&r, bt), "{}", dump_assoc(u, &r));
    });
}

/// Walk: a shared cache across expressions — the first expression warms the
/// cache with Outer reached as an enclosing class; later ones must still expand it.
#[test]
fn zz_b9_walk_cache_warm_order() {
    let src = r"
namespace base_ns { struct B {}; }
namespace a { struct X {}; }
namespace w { template <class T> struct W {}; }
namespace outer_ns {
struct Outer : base_ns::B, w::W<a::X> { struct Inner { int operator~() const; }; int operator!() const; enum E { e0 }; };
int operator+(Outer::E, Outer);
int operator+(Outer, Outer::E);
}
outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
int s1 = ~iv;
int s2 = outer_ns::Outer::e0 + ov;
int s3 = !ov;
int s4 = ov + outer_ns::Outer::e0;
int s5 = ~iv;
";
    with_unit("zz_b9", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        let a = find_ns(u, "a");
        let s = walked_summary(u, src);
        let w = operator_exprs(u);
        assert_eq!(u.errors(), 0, "{s}");
        assert_eq!(w.len(), 5, "{s}");
        // a: W<a::X> is a base; a base's template arguments are not associated (clang agrees, b9neg.cpp).
        for o in &w[1..4] {
            assert!(o.assoc.as_known().is_some_and(|k| k.namespaces.contains(&base_ns) && !k.namespaces.contains(&a)), "{s}");
        }
        assert_eq!(w[0].assoc, w[4].assoc, "{s}");
        eprintln!("zz_b9\n{s}");
    });
}

// ------------------------------------------------------------ Q2 WA2 attacks

#[test]
fn zz_c1_partial_specialisation() {
    let src = r"
namespace bn { struct B {}; }
namespace tn { template <class T> struct H {}; template <class T> struct H<T*> : bn::B {}; }
tn::H<int*>* up;
tn::H<long*> inst;
";
    with_unit("zz_c1", src, |u| {
        let bn = find_ns(u, "bn");
        let su = associated_set(u, &[var_type(u, "up")]);
        let si = associated_set(u, &[var_type(u, "inst")]);
        let msg = format!("uninst={} inst={}", dump_assoc(u, &su), dump_assoc(u, &si));
        eprintln!("zz_c1 {msg}");
        assert!(su.is_unknown(), "{msg}");
        assert!(si.as_known().is_some_and(|k| k.namespaces.contains(&bn)), "{msg}");
    });
}

#[test]
fn zz_c2_explicit_spec_declared_not_defined() {
    let src = r"
namespace bn { struct B {}; }
namespace a { struct X {}; }
namespace tn { template <class T> struct H : bn::B {}; template <> struct H<char>; template <> struct H<a::X>; }
tn::H<char>* cp;
tn::H<a::X>* xp;
";
    with_unit("zz_c2", src, |u| {
        let bn = find_ns(u, "bn");
        let a = find_ns(u, "a");
        let tn = find_ns(u, "tn");
        let sc = associated_set(u, &[var_type(u, "cp")]);
        let sx = associated_set(u, &[var_type(u, "xp")]);
        let msg = format!("H<char>={} H<X>={}", dump_assoc(u, &sc), dump_assoc(u, &sx));
        eprintln!("zz_c2 {msg}");
        // clang (c2.cpp): incomplete explicit specialisation has no bases.
        assert!(sc.as_known().is_some_and(|k| k.namespaces.contains(&tn) && !k.namespaces.contains(&bn)), "{msg}");
        assert!(sx.as_known().is_some_and(|k| k.namespaces.contains(&a)), "{msg}");
    });
}

#[test]
fn zz_c3_incomplete_class() {
    let src = r"
namespace bn { struct B {}; }
namespace in { struct I; struct J; }
in::I* ip;
in::J* jp;
namespace in { struct J : bn::B {}; }
";
    with_unit("zz_c3", src, |u| {
        let inn = find_ns(u, "in");
        let bn = find_ns(u, "bn");
        let si = associated_set(u, &[var_type(u, "ip")]);
        let sj = associated_set(u, &[var_type(u, "jp")]);
        let msg = format!("I={} J={}", dump_assoc(u, &si), dump_assoc(u, &sj));
        eprintln!("zz_c3 {msg} (J completed later; at end of TU bn is in its set: {})", has_ns(&sj, bn));
        assert!(si.as_known().is_some_and(|k| k.namespaces == vec![inn]), "{msg}");
    });
}

#[test]
fn zz_c4_declared_only_spec_forms() {
    let src = r"
namespace bn { struct B {}; }
namespace tn {
template <class T> struct H : bn::B {};
template <class T> struct W { struct N : bn::B {}; };
}
extern template struct tn::H<short>;
tn::H<short>* sp;
tn::W<int> wi;
tn::W<int>::N* np;
tn::W<long>::N* lp;
";
    with_unit("zz_c4", src, |u| {
        let bn = find_ns(u, "bn");
        let ss = associated_set(u, &[var_type(u, "sp")]);
        let sn = associated_set(u, &[var_type(u, "np")]);
        let sl = associated_set(u, &[var_type(u, "lp")]);
        let msg = format!("extern H<short>={} W<int>::N={} W<long>::N={}", dump_assoc(u, &ss), dump_assoc(u, &sn), dump_assoc(u, &sl));
        eprintln!("zz_c4 {msg}");
        assert!(has_ns(&ss, bn), "{msg}");
        assert!(has_ns(&sn, bn), "{msg}");
        assert!(has_ns(&sl, bn), "{msg}");
    });
}

#[test]
fn zz_c5_uninstantiated_as_template_arg_and_order() {
    let src = r"
namespace bn { struct B {}; }
namespace tn { template <class T> struct H : bn::B {}; }
namespace w2 { template <class T> struct Box {}; }
w2::Box<tn::H<int>*> bx;
tn::H<int>* hp;
int k;
";
    with_unit("zz_c5", src, |u| {
        let sb = associated_set(u, &[var_type(u, "bx")]);
        assert!(sb.is_unknown(), "Box<H<int>*>: {}", dump_assoc(u, &sb));
        for p in [vec!["k", "hp"], vec!["hp", "k"], vec!["bx", "k"], vec!["k", "bx"]] {
            let s = associated_set(u, &vt(u, &p));
            assert!(s.is_unknown(), "{p:?}: {}", dump_assoc(u, &s));
        }
    });
}

#[test]
fn zz_k_kiln_on_clang_yes_files() {
    let dir = "/Volumes/AgentWork/slip-helper/.build/review-176/b/clang";
    let mut out = Vec::new();
    for f in ["a1", "a2", "a3", "a4", "a4op", "a7", "b2yes", "b3yes", "b4yes", "b5yes", "b6yes", "b7yes", "c1yes", "c4yes"] {
        let src = std::fs::read_to_string(format!("{dir}/{f}.cpp")).unwrap();
        let dir2 = tree(&format!("zz_k_{f}"));
        std::fs::write(dir2.join("main.cpp"), &src).unwrap();
        let argv: Vec<String> =
            ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| (*s).to_owned()).collect();
        let (shard, _r) =
            parse_observer_with(&observer(&dir2, &argv), Phase::Map, 1, options(), |u| u.errors()).unwrap();
        out.push(format!("{f}: {:?} {:?}", shard.outcome.status, shard.outcome.message));
        let _ = std::fs::remove_dir_all(&dir2);
    }
    eprintln!("zz_k\n{}", out.join("\n"));
}

#[test]
fn zz_d1_detailed_ref_adl_from_kiln_too_small() {
    let src = r"
namespace base_ns { struct B {}; }
namespace outer_ns {
struct Outer : base_ns::B { struct Inner { operator int() const; }; operator int() const; };
int g(Outer::Inner, Outer);
int operator-(Outer::Inner, Outer);
}
outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
int s1 = g(iv, ov);
int s2 = iv - ov;
";
    with_unit("zz_d1", src, |u| {
        let base_ns = find_ns(u, "base_ns");
        assert_eq!(u.errors(), 0);
        let refs: Vec<DetailedRef> = all_written_refs(u)
            .into_iter()
            .filter(|r| matches!(span_text(u, src, r.name), "g" | "-"))
            .collect();
        let walked = walked_summary(u, src);
        let msg = format!(
            "refs={:?}\nwalked:\n{walked}",
            refs.iter()
                .map(|r| (span_text(u, src, r.name), r.role, r.how, r.adl.as_ref().map(|s| dump_assoc(u, &AssocSetResult::Known(s.clone())))))
                .collect::<Vec<_>>()
        );
        eprintln!("zz_d1 {msg}");
        for r in &refs {
            if let Some(s) = &r.adl {
                assert!(s.namespaces.contains(&base_ns), "DetailedRef.adl (from Kiln) lacks base_ns: {msg}");
            }
        }
    });
}
