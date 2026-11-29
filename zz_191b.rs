//! zz probes for the WP-191 FR1 re-check (untracked; deleted after the review).
mod common;

use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::ids::RawId as _;
use slip_kiln::kiln::ast::written_refs::{RefRole, SPEC_BUILTIN};
use slip_kiln::kiln::source::{Loc, Span};
use slip_kiln::written::{AssocSetResult, OperatorCallee, operator_exprs};
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

fn tree(name: &str) -> PathBuf {
    let dir = common::work_root().join("zz191b").join(name);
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

fn parse_in<R: Send>(dir: &Path, argv: &[String], f: impl FnOnce(&Unit<'_>) -> R + Send) -> Option<R> {
    let mut o = ParseOptions::default();
    o.written = true;
    match parse_observer_with(&observer(dir, argv), Phase::Map, 1, o, f) {
        Ok((shard, r)) if shard.outcome.status == Status::Ok => r,
        Ok((shard, _)) => {
            println!("  PARSE-NOT-OK {:?}", shard.outcome.status);
            None
        }
        Err(e) => {
            println!("  PARSE-ERR {e}");
            None
        }
    }
}

fn with_unit<R: Send>(name: &str, src: &str, f: impl FnOnce(&Unit<'_>) -> R + Send) -> R {
    let dir = tree(name);
    std::fs::write(dir.join("main.cpp"), src).unwrap();
    let argv: Vec<String> =
        ["clang++", "-std=c++20", "-I.", "main.cpp"].iter().map(|s| (*s).to_owned()).collect();
    parse_in(&dir, &argv, f).expect("a parse happened")
}

fn txt(u: &Unit<'_>, span: Span) -> String {
    let sm = u.sm();
    let Some((f, lo)) = sm.offset_of(sm.spelling_loc(span.lo)) else { return "?".into() };
    let Some((_, hi)) = sm.offset_of(sm.spelling_loc(span.hi)) else { return "?".into() };
    let s = sm.text(f);
    if hi < lo || hi as usize > s.len() {
        return format!("<{lo}..{hi}>");
    }
    let t = &s[lo as usize..hi as usize];
    if t.len() > 60 { format!("{}…", &t[..60]) } else { t.to_owned() }
}

fn pos(u: &Unit<'_>, l: Loc) -> String {
    let sm = u.sm();
    match sm.offset_of(sm.spelling_loc(l)) {
        Some((_, o)) => format!("@{o}{}", if l.is_macro() { "m" } else { "" }),
        None => "@?".into(),
    }
}

fn name(u: &Unit<'_>, d: DeclId) -> String {
    let ast = u.ast();
    let n = ast.decls.get(d);
    let mut s = format!("{:?}", n.kind());
    if let Some(i) = n.name().as_ident() {
        s.push(' ');
        s.push_str(ast.symbols().as_str(i));
    }
    if let Some(o) = n.name().as_operator() {
        s.push_str(&format!(" op{o:?}"));
    }
    if let Some(c) = n.ctx() {
        let cn = ast.decls.get(c);
        if let Some(i) = cn.name().as_ident() {
            s.push_str(" in ");
            s.push_str(ast.symbols().as_str(i));
        }
    }
    s
}

fn callee_s(u: &Unit<'_>, c: &OperatorCallee) -> String {
    match c {
        OperatorCallee::Function { decl, how, using_directive, .. } => format!(
            "Function({}, how={how:?}, udir={:?})",
            name(u, *decl),
            using_directive.map(|d| u.ast().using_target(d).map(|t| name(u, t)))
        ),
        c => format!("{c:?}"),
    }
}

fn assoc_s(u: &Unit<'_>, a: &AssocSetResult) -> String {
    match a {
        AssocSetResult::Known(s) => format!(
            "Known(ns={:?}, cls={:?}, en={:?})",
            s.namespaces.iter().map(|&d| name(u, d)).collect::<Vec<_>>(),
            s.classes.iter().map(|&d| name(u, d)).collect::<Vec<_>>(),
            s.enums.iter().map(|&d| name(u, d)).collect::<Vec<_>>()
        ),
        a => format!("{a:?}"),
    }
}

/// Main-table operator row locations and SpecRef (spec, lo) keys.
fn row_keys(u: &Unit<'_>) -> (HashSet<Loc>, HashSet<(DeclId, Loc)>) {
    let t = &u.ast().written_refs;
    let main = t.iter().filter(|(_, e)| e.role == RefRole::Operator).map(|(_, e)| e.range.lo).collect();
    let spec = t
        .specs()
        .filter(|(_, r)| t.get(r.entry).role == RefRole::Operator)
        .map(|(_, r)| (r.spec, t.get(r.entry).range.lo))
        .collect();
    (main, spec)
}

fn dump(label: &str, src: &str) {
    let r = std::panic::catch_unwind(|| {
        with_unit(label, src, |u| {
            println!("===== {label}");
            let t = &u.ast().written_refs;
            for (id, e) in t.iter().filter(|(_, e)| e.role == RefRole::Operator) {
                println!(
                    "  raw `{}`{} ent={:?} flags={} how={:?} adl={:?}",
                    txt(u, e.range),
                    pos(u, e.range.lo),
                    e.entity.map(|d| name(u, d)),
                    e.flags,
                    e.how,
                    t.adl_set(id).map(|a| (a.namespaces().iter().map(|&d| name(u, d)).collect::<Vec<_>>(), a.classes().iter().map(|&d| name(u, d)).collect::<Vec<_>>()))
                );
            }
            for (_, r) in t.specs() {
                let e = t.get(r.entry);
                if e.role != RefRole::Operator {
                    continue;
                }
                println!(
                    "  spec `{}`{} spec={}#{} ent={:?} flags={} how={:?} adl={:?} b={}",
                    txt(u, e.range),
                    pos(u, e.range.lo),
                    name(u, r.spec),
                    r.spec.raw(),
                    r.entity.map(|d| name(u, d)),
                    r.flags,
                    r.how,
                    r.adl.map(|a| { let a = t.adl_set_of(a); (a.namespaces().iter().map(|&d| name(u, d)).collect::<Vec<_>>(), a.classes().iter().map(|&d| name(u, d)).collect::<Vec<_>>()) }),
                    r.flags & SPEC_BUILTIN != 0
                );
            }
            let (main, spec) = row_keys(u);
            for op in operator_exprs(u) {
                let has_row = match op.spec {
                    None => main.contains(&op.op_range.lo),
                    Some(s) => spec.contains(&(s, op.op_range.lo)),
                };
                let fact = matches!(op.callee, OperatorCallee::Function { .. } | OperatorCallee::Builtin)
                    || matches!(op.assoc, AssocSetResult::Known(_));
                println!(
                    "  op{} `{}`{} expr `{}` spec={:?} kind={:?} callee={} assoc={}",
                    if fact && !has_row { " NOROW" } else { "" },
                    txt(u, op.op_range),
                    pos(u, op.op_range.lo),
                    txt(u, op.expr_range),
                    op.spec.map(|s| format!("{}#{}", name(u, s), s.raw())),
                    op.kind,
                    callee_s(u, &op.callee),
                    assoc_s(u, &op.assoc)
                );
            }
        });
    });
    if r.is_err() {
        println!("===== {label} PANICKED");
    }
}

fn run_all(shapes: &[(&str, &str)]) {
    for (l, s) in shapes {
        dump(l, s);
    }
}

const LIB: &str = "namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } A operator+(A x, A) { return x; } enum E { e1, e2 }; }\n";

fn s(body: &str) -> String {
    format!("{LIB}{body}")
}

#[test]
fn zz_first_review_shapes() {
    let old = std::fs::read_to_string("/Volumes/AgentWork/slip-helper/.build/review-191/b/old_shapes.txt").unwrap();
    for chunk in old.split("\n//==== ").skip(1) {
        let (label, src) = chunk.split_once('\n').unwrap();
        dump(label.trim(), src);
    }
}

#[test]
fn zz_new_shapes() {
    let shapes: Vec<(String, String)> = vec![
        ("nested_glam".into(), s("auto g = [](auto x) { return [x](auto y) { return [&](auto z) { return x == y && y == z; }(y); }(x); };\nbool b = g(lib::A{});\n")),
        ("nested_glam_in_tmpl".into(), s("template <class T> bool f(T t) { auto g = [](auto x) { return [](auto y) { return y == y; }(x); }; return g(t); }\nbool b = f(lib::A{});\n")),
        ("glam_darg_tmpl".into(), s("template <class T> bool d(T a, bool b = [](auto x) { return x == x; }(T{})) { return b; }\nbool d1 = d(lib::A{});\n")),
        ("glam_darg_plain".into(), s("bool nd(bool b = [](auto x) { return x == x; }(lib::A{})) { return b; }\nbool n1 = nd();\n")),
        ("lam_nsdmi_nested_ct".into(), s("template <class T> struct O { template <class U> struct I { U u{}; bool c = [this] { return u == u; }(); }; };\nO<int>::I<lib::A> oi;\n")),
        ("glam_nsdmi_nested_ct".into(), s("template <class T> struct O { template <class U> struct I { U u{}; bool c = [](auto x) { return x == x; }(u); }; };\nO<int>::I<lib::A> oi;\n")),
        ("constrained_glam".into(), s("auto cg = [](auto x) requires requires { x == x; } { return x == x; };\nbool cg1 = cg(lib::A{});\n")),
        ("constrained_glam2".into(), s("template <class T> concept Eq = requires(T a) { a == a; };\nauto cg = [](Eq auto x) { return x == x; };\nbool cg1 = cg(lib::A{});\nauto th = []<class T>(T x) requires Eq<T> { return x + x; };\nlib::A th1 = th(lib::A{});\n")),
        ("surrogate_tmpl".into(), s("bool fn(lib::A) { return true; }\nstruct S { using F = bool (*)(lib::A); operator F() const { return fn; } };\ntemplate <class T> bool sc(T s) { return s(lib::A{}); }\nbool s1 = sc(S{});\nbool s2 = S{}(lib::A{});\n")),
        ("recursive_self".into(), s("auto rec = [](auto self, auto x, int n) -> bool { return n == 0 ? x == x : self(self, x, n - 1); };\nbool r1 = rec(rec, lib::A{}, 3);\n")),
        ("call_chain_same".into(), s("struct Q { Q operator()(int) const { return *this; } bool operator==(const Q&) const { return true; } };\ntemplate <class T> bool ff(T t) { return t(1)(2) == t(3); }\nbool f1 = ff(Q{});\ntemplate <class T> bool fe(T t) { return t()() == t(); }\nstruct Z { Z operator()() const { return *this; } bool operator==(const Z&) const { return true; } };\nbool f2 = fe(Z{});\n")),
        ("call_chain_paren".into(), s("struct Q { Q operator()(int) const { return *this; } };\ntemplate <class T> void fp(T t) { (t)(1)(2); ((t))(3); }\ntemplate void fp<Q>(Q);\n")),
        ("call_member_chain".into(), s("struct Q { Q operator()(int) const { return *this; } Q f(int) const { return *this; } };\ntemplate <class T> void fm(T x) { x.f(1)(2); x.f(3)(4)(5); }\ntemplate void fm<Q>(Q);\n")),
        ("call_macro_two".into(), s("struct Q { Q operator()(int) const { return *this; } };\n#define TWICE(f, x) f(x)(x)\n#define INVOKE(f) f(1)\n#define CALLP(f, a) (f)(a)\ntemplate <class T> void fq(T t) { TWICE(t, 1); INVOKE(t); INVOKE(t)(2); CALLP(t, 3); TWICE(INVOKE(t), 4); }\ntemplate void fq<Q>(Q);\n")),
        ("call_default_arg".into(), s("struct Q { bool operator()(int a = 1, int b = 2) const { return a == b; } };\ntemplate <class T> bool fd(T t) { return t() && t(3) && t(4, 5); }\nbool d1 = fd(Q{});\n")),
        ("call_pack".into(), s("struct Q { bool operator()(int) const { return true; } };\nstruct R { bool operator()(int) const { return true; } };\ntemplate <class... T> bool fpk(T... t) { return (t(1) && ...); }\nbool p1 = fpk(Q{}, R{}, Q{});\n")),
        ("static_call_op".into(), s("struct St { static bool operator()(int) { return true; } };\ntemplate <class T> bool fs(T t) { return t(1); }\nbool st1 = fs(St{});\nbool st2 = St{}(2);\n")),
        ("assign_forms".into(), s("struct C { operator int() const { return 1; } operator lib::E() const { return lib::e1; } };\nstruct P { int x; };\nstruct C2 { operator int() const { return 1; } };\nunion U { P p; int i; };\nstruct WithU { union { P q; int j; }; };\nvoid fa() { int i = 0; C c; lib::E e = lib::e1; lib::E& re = e; i = c; i = e; e = lib::e2; re = lib::e2; e = c; U u{}; u.p = P{}; u = U{}; WithU w{}; w.q = P{}; P p1{}, p2{}; p1 = p2; P& rp = p1; rp = p2; int a[2] = {}; a[e] = 1; e[a] = 2; C2 c2; i += c2; i = c2; }\n")),
        ("assign_dependent".into(), s("struct C { operator int() const { return 1; } };\ntemplate <class T, class V> void da(T& a, V v) { a = v; }\ntemplate void da<int, C>(int&, C);\ntemplate void da<lib::E, lib::E>(lib::E&, lib::E);\ntemplate void da<lib::A, lib::A>(lib::A&, lib::A);\n")),
        ("addr_forms".into(), s("struct M { lib::E me; lib::A ma; static lib::A sa; };\nlib::A M::sa{};\nvoid fz() { lib::E e = lib::e1; auto p = &e; auto pm = &M::me; auto pa = &M::ma; auto ps = &M::sa; (void)p; (void)pm; (void)pa; (void)ps; }\n")),
        ("subscript_forms".into(), s("struct CP { operator int*() const { return nullptr; } };\ntemplate <class T> int sub(T t) { return t[0]; }\nint s1 = sub(CP{});\nint s2 = CP{}[1];\n")),
        ("fold_binary_class".into(), s("template <class... T> auto fb(lib::A i, T... x) { return (i + ... + x); }\nlib::A fb1 = fb(lib::A{}, lib::A{}, lib::A{});\ntemplate <class... T> auto fr(lib::A i, T... x) { return (x + ... + i); }\nlib::A fr1 = fr(lib::A{}, lib::A{}, lib::A{});\n")),
        ("fold_enum".into(), s("template <class... T> auto fe(T... x) { return (x + ...); }\nint fe1 = fe(lib::e1, lib::e2, lib::e1);\nint fe2 = fe(lib::e1);\n")),
        ("pack_expand_op".into(), s("struct B { int v; };\nnamespace n1 { struct D1 : B {}; } namespace n2 { struct D2 : B {}; }\nbool operator==(B, B) { return true; }\ntemplate <class... T> void sink(T...) {}\ntemplate <class... T> void pe(T... x) { sink((x == x)...); }\ntemplate void pe<n1::D1, n2::D2>(n1::D1, n2::D2);\n")),
        ("arrow_chain".into(), s("struct P2 { lib::A a; lib::A* operator->() { return &a; } };\nstruct P1 { P2 p; P2& operator->() { return p; } };\ntemplate <class T> int ar(T t) { return t->v; }\nint ar1 = ar(P1{});\nlib::A gA{};\nint ar2 = ar(&gA);\n")),
        ("unshare_tmp".into(), s("struct K { ~K() {} };\nK mk();\ntemplate <class T> void ut(T) { lib::E a = lib::e1; a = (mk(), lib::e2); lib::A x{}; bool b = (mk(), x) == x; (void)b; }\ntemplate void ut<int>(int);\n")),
    ];
    let v: Vec<(&str, &str)> = shapes.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    run_all(&v);
}

/// Q4: one line per walked operator entry, for each TU listed in `ZZ_LIST`.
#[test]
fn zz_count() {
    let Ok(list) = std::env::var("ZZ_LIST") else { return };
    let out_path = std::env::var("ZZ_OUT").unwrap();
    let mut out = std::fs::File::create(out_path).unwrap();
    for line in std::fs::read_to_string(list).unwrap().lines() {
        let mut it = line.split('\t');
        let (dir, cmd, file) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
        let argv: Vec<String> = cmd.split_whitespace().map(str::to_owned).collect();
        let fname = format!("{dir}|{file}");
        let r = std::panic::catch_unwind(|| {
            parse_in(Path::new(dir), &argv, |u| {
                let mut lines = Vec::new();
                let mut by_key: HashMap<String, usize> = HashMap::new();
                let (main, spec) = row_keys(u);
                for op in operator_exprs(u) {
                    let has_row = match op.spec {
                        None => main.contains(&op.op_range.lo),
                        Some(s) => spec.contains(&(s, op.op_range.lo)),
                    };
                    let callee = match op.callee {
                        OperatorCallee::Function { .. } => "Function".to_owned(),
                        OperatorCallee::Builtin => "Builtin".to_owned(),
                        OperatorCallee::Dependent => "Dependent".to_owned(),
                        OperatorCallee::Unknown(c) => format!("Unknown({c})"),
                    };
                    let assoc = match &op.assoc {
                        AssocSetResult::Known(_) => "Known".to_owned(),
                        AssocSetResult::Unknown(c) => format!("Unknown({c:?})"),
                    };
                    let key = format!(
                        "{}\t{}\t{}\t{:?}",
                        op.spec.map_or(0, |s| s.raw()),
                        op.op_range.lo.to_raw(),
                        op.op_range.hi.to_raw(),
                        op.kind
                    );
                    let k = by_key.entry(key.clone()).or_default();
                    *k += 1;
                    lines.push(format!(
                        "{fname}\t{key}#{k}\t{callee}\t{assoc}\t`{}`\t{}\t{}\t{}",
                        txt(u, op.op_range),
                        if has_row { "row" } else { "NOROW" },
                        txt(u, op.expr_range),
                        op.spec.map_or(String::new(), |s| name(u, s))
                    ));
                }
                lines
            })
        });
        match r {
            Ok(Some(lines)) => {
                for l in lines {
                    writeln!(out, "{l}").unwrap();
                }
                writeln!(out, "{fname}\tOK").unwrap();
            }
            Ok(None) => writeln!(out, "{fname}\tSKIP").unwrap(),
            Err(_) => writeln!(out, "{fname}\tPANIC").unwrap(),
        }
    }
}

#[test]
fn zz_more() {
    let base = std::fs::read_to_string("/Volumes/AgentWork/slip-helper/.build/review-191/b/clang/adl_byval.cpp").unwrap();
    dump("adl_byval", &base);
    dump("adl_byref", "struct B { int v; };\nnamespace n1 { struct D1 : B {}; }\nbool operator==(const B&, const B&) { return true; }\ntemplate <class T> auto pe(T x) { return x == x; }\nauto r1 = pe(n1::D1{});\nn1::D1 d;\nauto r2 = d == d;\n");
    dump("adl_byval_member", "struct B { int v; bool operator==(B) const { return true; } };\nnamespace n1 { struct D1 : B {}; }\nn1::D1 d;\nauto r2 = d == d;\n");
    dump("adl_ctor_conv", "namespace n2 { struct S { S(int) {} }; bool operator==(S, S) { return true; } }\nnamespace n3 { struct W { operator n2::S() const { return 1; } }; }\nn2::S s{1};\nn3::W w;\nauto r = s == w;\ntemplate <class T> auto pt(T t) { return s == t; }\nauto r3 = pt(w);\n");
    dump("wp3080", "struct Q { bool operator()(int) const { return true; } };\nstruct H { Q m; };\ntemplate <class T> bool w(T t) { return t.m(1); }\nbool w1 = w(H{});\n");
    dump("ctorinit_pattern", "namespace lib { struct A { int v; }; bool operator==(A, A) { return true; } }\ntemplate <class T> struct CI { bool c; CI(T a) : c(a == a) {} };\nCI<lib::A> ci1{lib::A{}};\nstruct NC { bool c; template <class T> NC(T a) : c(a == a) {} };\nNC nc{lib::A{}};\n");
}

#[test]
fn zz_sf4() {
    dump("sf4_decltype_member", &s("struct CP { operator const int*() const { return nullptr; } };\ntemplate <class T> struct K { auto f() -> decltype(T{}[0]); auto g() -> decltype(T{} == T{}); int h() noexcept(noexcept(T{}[0])) { return 0; } };\nK<CP> k1;\nK<lib::A> k2;\n"));
    dump("sf4_static_member", &s("struct CP { operator const int*() const { return nullptr; } };\nstruct CI { operator int() const { return 1; } };\ntemplate <class T> struct K { static const int v = sizeof(T{}[0]); static const bool w = sizeof(T{} == T{}); };\nint k1 = K<CP>::v + K<lib::A>::w;\n"));
    dump("sf4_assign_class_rhs", &s("struct CI { operator int() const { return 1; } };\ntemplate <class T> struct K { int x; auto f(T t) -> decltype(x = t); };\nK<CI> k1;\n"));
    dump("sf4_enum_anon", &s("template <class T> struct N { enum { w = sizeof(T) * 8 }; static const int d = w - 1; };\nint n1 = N<int>::d;\n"));
}

#[test]
fn zz_coaw() {
    dump("adl_member_byval", r#"struct B { int v; bool operator==(B) const { return true; } };
namespace n1 { struct D1 : B {}; }
B b; n1::D1 d;
auto r1 = b == d;
template <class T> auto pe(B x, T y) { return x == y; }
auto r2 = pe(b, d);
"#);
    dump("coaw_xform", r#"namespace std {
template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
  static coroutine_handle from_address(void*) noexcept { return {}; }
  void* address() const noexcept { return nullptr; }
};
}
struct sa { bool await_ready() noexcept { return true; } template <class H> void await_suspend(H) noexcept {} void await_resume() noexcept {} };
namespace x { struct X { bool await_ready() { return true; } template <class H> void await_suspend(H) {} int await_resume() { return 1; } }; }
namespace d { struct Aw {}; }
struct task { struct promise_type { task get_return_object() { return {}; } sa initial_suspend() noexcept { return {}; } sa final_suspend() noexcept { return {}; } void return_void() {} void unhandled_exception() {}
  x::X await_transform(d::Aw) { return {}; } }; };
task co() { auto r = co_await d::Aw{}; (void)r; }
template <class T> task cot(T t) { auto r = co_await t; (void)r; }
task x2 = cot(d::Aw{});
"#);
    dump("coaw_self", r#"namespace std {
template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
  static coroutine_handle from_address(void*) noexcept { return {}; }
  void* address() const noexcept { return nullptr; }
};
}
struct sa { bool await_ready() noexcept { return true; } template <class H> void await_suspend(H) noexcept {} void await_resume() noexcept {} };
struct task { struct promise_type { task get_return_object() { return {}; } sa initial_suspend() noexcept { return {}; } sa final_suspend() noexcept { return {}; } void return_void() {} void unhandled_exception() {} }; };
namespace b { struct AwB { bool await_ready() { return true; } template <class H> void await_suspend(H) {} int await_resume() { return 1; } }; }
namespace d { struct Aw : b::AwB {}; }
task co() { auto r = co_await d::Aw{}; (void)r; }
template <class T> task cot(T t) { auto r = co_await t; (void)r; }
task x2 = cot(d::Aw{});
"#);
}

#[test]
fn zz_hole() {
    dump("sf4_hole", r#"struct CP { operator const int*() const { return nullptr; } };
struct CI { operator int() const { return 1; } };
template <class T> struct K {
  static_assert(sizeof(T{}[0]) == sizeof(int));
  int arr[sizeof(T{}[0])];
  int bf : sizeof(T{}[0]);
  enum { z = sizeof(T{}[0]) };
  alignas(sizeof(T{}[0])) int al;
  int h() noexcept(noexcept(T{}[0])) { return 0; }
  explicit(sizeof(T{}[0]) == 4) K(int) {}
  K() = default;
  template <int N = sizeof(T{}[0])> int m() { return N; }
  using U = decltype(T{}[0]);
};
K<CP> k1;
int u1 = sizeof(K<CP>::U) + K<CP>::z;
template <class T> constexpr int vt = sizeof(T{}[0]);
int v1 = vt<CP>;
template <class T> requires (sizeof(T{}[0]) == 4) void rq(T) {}
void call_rq() { rq(CP{}); }
"#);
}
