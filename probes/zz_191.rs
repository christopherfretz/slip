//! zz probes for the WP-191 review (untracked; deleted after the review).
mod common;

use std::path::{Path, PathBuf};

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::Span;
use slip_kiln::written::{Role, all_written_refs, operator_exprs};
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

fn tree(name: &str) -> PathBuf {
    let dir = common::work_root().join("zz191").join(name);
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

fn with_unit<R: Send>(name: &str, src: &str, f: impl FnOnce(&Unit<'_>) -> R + Send) -> R {
    let dir = tree(name);
    std::fs::write(dir.join("main.cpp"), src).unwrap();
    let argv: Vec<String> =
        ["clang++", "-std=c++20", "-I.", "main.cpp"].iter().map(|s| (*s).to_owned()).collect();
    let mut o = ParseOptions::default();
    o.written = true;
    let (shard, r) = parse_observer_with(&observer(&dir, &argv), Phase::Map, 1, o, f).unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{name}: {:?}", shard.outcome);
    r.expect("a parse happened")
}

fn txt(u: &Unit<'_>, src: &str, span: Span) -> String {
    let sm = u.sm();
    let Some((_, lo)) = sm.offset_of(sm.spelling_loc(span.lo)) else { return "?".into() };
    let Some((_, hi)) = sm.offset_of(sm.spelling_loc(span.hi)) else { return "?".into() };
    if hi < lo || hi as usize > src.len() { return format!("<{lo}..{hi}>"); }
    src[lo as usize..hi as usize].to_owned()
}

fn name(u: &Unit<'_>, d: DeclId) -> String {
    let ast = u.ast();
    let n = ast.decls.get(d);
    let mut s = format!("{:?}", n.kind());
    if let Some(i) = n.name().as_ident() { s.push(' '); s.push_str(ast.symbols().as_str(i)); }
    if let Some(o) = n.name().as_operator() { s.push_str(&format!(" op{o:?}")); }
    if let Some(c) = n.ctx() {
        let cn = ast.decls.get(c);
        if let Some(i) = cn.name().as_ident() { s.push_str(" in "); s.push_str(ast.symbols().as_str(i)); }
    }
    s
}

fn dump(label: &str, src: &str) {
    with_unit(label, src, |u| {
        println!("===== {label}");
        for (_, r) in u.ast().written_refs.specs() {
            let e = u.ast().written_refs.get(r.entry);
            if e.role != slip_kiln::kiln::ast::written_refs::RefRole::Operator { continue; }
            println!("  pre-spec `{}` spec={} ent={:?} flags={} how={:?} adl={}", txt(u, src, e.range), name(u, r.spec), r.entity.map(|d| name(u, d)), r.flags, r.how, r.adl.is_some());
        }
        for op in operator_exprs(u) {
            let callee = match &op.callee {
                slip_kiln::written::OperatorCallee::Function { decl, how, using_directive, found_in, .. } => {
                    format!("Function({}, how={how:?}, udir={:?}, found={found_in:?})", name(u, *decl), using_directive.map(|d| u.ast().using_target(d).map(|t| name(u, t))))
                }
                c => format!("{c:?}"),
            };
            let assoc = match &op.assoc {
                slip_kiln::written::AssocSetResult::Known(s) => format!(
                    "Known(ns={:?}, cls={:?}, en={:?})",
                    s.namespaces.iter().map(|&d| name(u, d)).collect::<Vec<_>>(),
                    s.classes.iter().map(|&d| name(u, d)).collect::<Vec<_>>(),
                    s.enums.iter().map(|&d| name(u, d)).collect::<Vec<_>>()
                ),
                a => format!("{a:?}"),
            };
            println!(
                "  op `{}` expr `{}` spec={:?} kind={:?} callee={callee} assoc={assoc}",
                txt(u, src, op.op_range),
                txt(u, src, op.expr_range),
                op.spec.map(|s| name(u, s)),
                op.kind
            );
        }
        for r in all_written_refs(u).into_iter().filter(|r| r.role == Role::Operator || r.role == Role::Label) {
            println!("  ref {:?} `{}` -> {} how={:?} found={:?}", r.role, txt(u, src, r.name), name(u, r.referent), r.how, r.found_in);
        }
        let raw: Vec<_> = u.ast().written_refs.iter().filter(|(_, e)| e.role == slip_kiln::kiln::ast::written_refs::RefRole::Operator).map(|(_, e)| format!("`{}` ent={:?} flags={} how={:?}", txt(u, src, e.range), e.entity.map(|d| name(u, d)), e.flags, e.how)).collect();
        for r in raw { println!("  raw {r}"); }
        for (_, r) in u.ast().written_refs.specs() {
            let e = u.ast().written_refs.get(r.entry);
            if e.role != slip_kiln::kiln::ast::written_refs::RefRole::Operator { continue; }
            println!("  spec `{}` spec={} ent={:?} flags={} how={:?} udir={:?}", txt(u, src, e.range), name(u, r.spec), r.entity.map(|d| name(u, d)), r.flags, r.how, r.udir.map(|d| u.ast().using_target(d).map(|t| name(u, t))));
        }
    });
}

const OPS: &str = r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } }
namespace app {
struct H { int v; friend bool operator<(H, H) { return true; } };
struct M { int v; bool operator+(M) const { return true; } };
bool operator+(M, int) { return false; }
enum class E { a, b };
enum U { u1, u2 };
struct C { operator int() const { return 1; } };
#define ADD(x, y) ((x) + (y))
bool t1(lib::A a, lib::A b) { return a == b; }
bool t2(H a, H b) { return a < b; }
bool t3(M a, M b) { return a + b; }
bool t4(M a) { return a + 1; }
bool t5(E a, E b) { return a == b; }
int t6(C c) { return c + 1; }
int t7(C c) { return ADD(c, 2); }
template <class... T> auto t8(T... x) { return (x + ...); }
int u9 = t8(u1, u2, u1);
}
";

#[test]
fn zz_ops() {
    dump("ops", OPS);
}

const UDIR: &str = r"namespace other { struct P { int v; }; }
namespace legacy {
namespace ops { bool operator==(other::P, other::P) { return true; } }
using namespace ops;
struct Box {
    int x;
    bool operator==(const Box&) const { return true; }
    bool inl(other::P a, other::P b) const { return a == b; }
    bool ool(other::P a, other::P b) const;
    struct Nested { bool n(other::P a, other::P b) const { return a == b; } };
    bool lam(other::P a, other::P b) const { return [&] { return a == b; }(); }
    template <class T> bool tm(T a, T b) const { return a == b; }
};
bool Box::ool(other::P a, other::P b) const { return a == b; }
bool use = Box{}.tm(other::P{}, other::P{});
}
";

#[test]
fn zz_udir() {
    dump("udir", UDIR);
}

const FOLD_CLASS: &str = r"namespace lib { struct A { int v; }; A operator+(A x, A) { return x; } }
template <class... T> auto t8(T... x) { return (x + ...); }
lib::A u8 = t8(lib::A{}, lib::A{}, lib::A{});
";

#[test]
fn zz_fold_class() {
    dump("fold_class", FOLD_CLASS);
}

const FOLD_CLASS_ONE: &str = r"namespace lib { struct A { int v; }; A operator+(A x, A) { return x; } }
template <class... T> auto t8(T... x) { return (x + ...); }
lib::A u8 = t8(lib::A{});
";

#[test]
fn zz_fold_class_one() {
    dump("fold_class_one", FOLD_CLASS_ONE);
}

const SHAPES: &str = r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> struct W { T a{}; bool c = (a == a); };
W<lib::A> w1;
template <class T> bool lam(T a) { return [&] { return a == a; }(); }
bool l1 = lam(lib::A{});
auto g = [](auto x) { return x == x; };
bool g1 = g(lib::A{});
template <class T> struct V { static inline bool b = T{} == T{}; };
bool v1 = V<lib::A>::b;
template <class T> bool vt = T{} == T{};
bool vt1 = vt<lib::A>;
template <class T> bool d(T a, bool b = T{} == T{}) { return b; }
bool d1 = d(lib::A{});
template <class T> struct O { template <class U> bool m(T t, U u) { return t == u; } };
bool o1 = O<lib::A>{}.m(lib::A{}, lib::A{});
template <class T> bool lc(T t) { struct L { static bool k(T a) { return a == a; } }; return L::k(t); }
bool lc1 = lc(lib::A{});
template <class T> bool rw(T a, T b) { return a != b; }
bool rw1 = rw(lib::A{}, lib::A{});
template <class T> bool ei(T a) { return a == a; }
template bool ei<lib::A>(lib::A);
template <class T> bool en(T a) { return a == a; }
bool en1 = en(lib::e1);
";

#[test]
fn zz_shapes() {
    dump("shapes", SHAPES);
}

#[test]
fn zz_shape_nsdmi() {
    dump("shape_nsdmi", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> struct W { T a{}; bool c = (a == a); };
W<lib::A> w1;
");
}

#[test]
fn zz_shape_lam() {
    dump("shape_lam", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> bool lam(T a) { return [&] { return a == a; }(); }
bool l1 = lam(lib::A{});
");
}

#[test]
fn zz_shape_glam() {
    dump("shape_glam", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
auto g = [](auto x) { return x == x; };
bool g1 = g(lib::A{});
");
}

#[test]
fn zz_shape_sdm() {
    dump("shape_sdm", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> struct V { static inline bool b = T{} == T{}; };
bool v1 = V<lib::A>::b;
");
}

#[test]
fn zz_shape_vt() {
    dump("shape_vt", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> bool vt = T{} == T{};
bool vt1 = vt<lib::A>;
");
}

#[test]
fn zz_shape_darg() {
    dump("shape_darg", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> bool d(T a, bool b = T{} == T{}) { return b; }
bool d1 = d(lib::A{});
");
}

#[test]
fn zz_shape_mtmpl() {
    dump("shape_mtmpl", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> struct O { template <class U> bool m(T t, U u) { return t == u; } };
bool o1 = O<lib::A>{}.m(lib::A{}, lib::A{});
");
}

#[test]
fn zz_shape_lclass() {
    dump("shape_lclass", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> bool lc(T t) { struct L { static bool k(T a) { return a == a; } }; return L::k(t); }
bool lc1 = lc(lib::A{});
");
}

#[test]
fn zz_shape_rw() {
    dump("shape_rw", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> bool rw(T a, T b) { return a != b; }
bool rw1 = rw(lib::A{}, lib::A{});
");
}

#[test]
fn zz_shape_ei() {
    dump("shape_ei", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> bool ei(T a) { return a == a; }
template bool ei<lib::A>(lib::A);
");
}

#[test]
fn zz_shape_en() {
    dump("shape_en", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> bool en(T a) { return a == a; }
bool en1 = en(lib::e1);
");
}

#[test]
fn zz_shape_ctorinit() {
    dump("shape_ctorinit", r"namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } enum E { e1 }; }
template <class T> struct CI { bool c; CI(T a) : c(a == a) {} };
CI<lib::A> ci1{lib::A{}};
");
}
