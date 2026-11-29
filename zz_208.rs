//! WP-208 review probe (untracked): every depth-guarded memo, queried at
//! many starting depths, warm (several orders) against a cold walk.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;

use slip_kiln::kiln::ast::{DeclId, QualType};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_model::Digest;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

use crate::keys::{Role, info};
use crate::walk::Walk;
use crate::{Input, ReadOnly};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Q {
    Key(u32),
    View(u32, bool),
    Probe(u32),
    Existing(u32),
    Listed(u32),
    Ty(u32, bool),
    Content(u32),
}

fn fresh<'a>(input: &Input<'a>, rules: &'a RuleTable, existing: &'a [Digest]) -> Walk<'a> {
    let mut w = Walk::new(input, rules);
    w.read_only = ReadOnly::NO_FILE;
    w.existing = existing;
    crate::units::collect(&mut w);
    crate::local::number_all(&mut w);
    w.ensure_ns_table();
    w
}

fn run(w: &mut Walk<'_>, q: Q, depth: u32, tys: &[QualType]) -> String {
    let id = |i: u32| DeclId::new(i);
    w.depth = depth;
    w.max_depth = depth;
    let r = match q {
        Q::Key(e) => format!("{:?}", w.key(id(e))),
        Q::View(e, b) => format!("{:?}", w.view_key(id(e), b)),
        Q::Probe(e) => format!("{:?}", w.probe_u(id(e))),
        Q::Existing(e) => format!("{:?}", w.existing_res(id(e))),
        Q::Listed(e) => format!("{:?}", w.listed_res(id(e))),
        Q::Ty(t, b) => format!("{:?}", w.type_digest(tys[t as usize], b)),
        Q::Content(e) => format!("{:?}", w.content_hash(id(e))),
    };
    assert_eq!(w.depth, depth, "balanced");
    w.depth = 0;
    w.max_depth = 0;
    r
}

fn shuffle<T: Clone>(v: &[T], seed: u64) -> Vec<T> {
    let mut out = v.to_vec();
    let mut s = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    for i in (1..out.len()).rev() {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let j = usize::try_from(s >> 33).unwrap() % (i + 1);
        out.swap(i, j);
    }
    out
}

fn check(label: &str, src: &str, rules: &RuleTable, existing_names: &[&str], stride: usize) {
    let files = [("main.cpp", src)];
    let snippet =
        slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{label}: {}", p.diagnostics);
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input = Input { ast: p.ast, sm: p.sm, subject_path: &path };
        let mut existing: Vec<Digest> = Vec::new();
        if !existing_names.is_empty() {
            let plain = crate::records::records(
                &input,
                &RuleTable::empty(),
                ReadOnly::EVERY_FILE,
                &[],
                &[],
            )
            .unwrap();
            for n in existing_names {
                existing.push(plain.iter().find(|r| r.name.starts_with(n)).expect(n).id);
            }
            existing.sort();
        }
        let probe_on = !rules.is_empty();
        let w0 = Walk::new(&input, rules);
        let mut tys: Vec<QualType> = Vec::new();
        let mut qs: Vec<Q> = Vec::new();
        let mut seen = HashSet::new();
        for d in p.ast.decls.ids() {
            if let Some(t) = p.ast.decls.get(d).ty() {
                let i = tys.len() as u32;
                tys.push(t);
                qs.push(Q::Ty(i, false));
                qs.push(Q::Ty(i, true));
            }
            let e = w0.entity(d);
            if !seen.insert(e) {
                continue;
            }
            let kind = p.ast.decls.get(e).kind();
            let i = e.index();
            match info(kind).role {
                Role::Content(_) => qs.push(Q::Content(i)),
                Role::Entity(_) => {
                    qs.push(Q::Key(i));
                    if kind == DeclKind::Namespace {
                        qs.push(Q::View(i, false));
                        qs.push(Q::View(i, true));
                        if probe_on {
                            qs.push(Q::Listed(i));
                        }
                    } else if probe_on {
                        qs.push(Q::Probe(i));
                        qs.push(Q::Existing(i));
                    }
                }
                _ => {}
            }
        }
        drop(w0);
        let qs: Vec<Q> = qs.into_iter().step_by(stride).collect();
        let depths = [0u32, 1, 2, 3, 60, 120, 170, 185, 195, 197, 198, 199, 200];
        let mut cold: BTreeMap<(Q, u32), String> = BTreeMap::new();
        for &q in &qs {
            for &d in &depths {
                let mut w = fresh(&input, rules, &existing);
                cold.insert((q, d), run(&mut w, q, d, &tys));
            }
        }
        let mut problems = Vec::new();
        // W1: warm all at 0, then each depth ascending.
        {
            let mut w = fresh(&input, rules, &existing);
            for &q in &qs {
                let _ = run(&mut w, q, 0, &tys);
            }
            for &d in &depths {
                for &q in &qs {
                    let r = run(&mut w, q, d, &tys);
                    if r != cold[&(q, d)] {
                        problems.push(format!("W1 {q:?}@{d}: warm {r} cold {}", cold[&(q, d)]));
                    }
                }
            }
        }
        // W2/W3/W4: (q, d) pairs in shuffled orders; W5: deep first.
        let pairs: Vec<(Q, u32)> = cold.keys().copied().collect();
        let mut orders: Vec<(String, Vec<(Q, u32)>)> = Vec::new();
        for seed in [1u64, 2, 3] {
            orders.push((format!("S{seed}"), shuffle(&pairs, seed)));
        }
        let mut deep_first = pairs.clone();
        deep_first.sort_by_key(|&(q, d)| (std::cmp::Reverse(d), q));
        orders.push(("deep-first".into(), deep_first));
        let mut rev = pairs.clone();
        rev.reverse();
        orders.push(("rev".into(), rev));
        for (label, order) in &orders {
            let mut w = fresh(&input, rules, &existing);
            for &(q, d) in order {
                let r = run(&mut w, q, d, &tys);
                if r != cold[&(q, d)] {
                    problems.push(format!("{label} {q:?}@{d}: warm {r} cold {}", cold[&(q, d)]));
                }
            }
        }
        let n_deep = cold.values().filter(|v| v.contains("walk/depth")).count();
        eprintln!("ZZ {label}: {} queries x {} depths, {n_deep} cold walk/depth results, {} problems", qs.len(), depths.len(), problems.len());
        problems.sort();
        problems.dedup();
        for p in problems.iter().take(40) {
            eprintln!("ZZPROBLEM {label}: {}", &p[..p.len().min(400)]);
        }
        assert!(problems.is_empty(), "{label}: {} problems", problems.len());
    })
    .expect("parses");
}

fn on_stack(f: impl FnOnce() + Send) {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(crate::STACK_SIZE)
            .spawn_scoped(s, f)
            .unwrap()
            .join()
            .unwrap_or_else(|p| std::panic::resume_unwind(p));
    });
}

fn wrap(inner: &str, n: usize) -> String {
    let mut s = inner.to_owned();
    for _ in 0..n {
        s = format!("W<{s}>");
    }
    s
}

fn base_src(dchain: usize) -> (String, String) {
    let mut s = String::from("template <class T> struct W {};\n");
    for i in 1..=dchain {
        writeln!(s, "struct D{i} {{").unwrap();
    }
    s.push_str("static const int v = 1; static int sv;\n");
    for _ in 1..=dchain {
        s.push_str("};\n");
    }
    let mut d = String::from("D1");
    for i in 2..=dchain {
        write!(d, "::D{i}").unwrap();
    }
    writeln!(s, "using DT = {d};").unwrap();
    (s, d)
}

#[test]
fn zz_every_memo_at_every_depth_no_rules() {
    on_stack(|| {
        let (mut s, d) = base_src(100);
        for k in [20usize, 28, 30, 31, 32, 33, 34] {
            let w = wrap("DT", k);
            writeln!(s, "void f{k}({w}); {w}* pv{k};").unwrap();
            writeln!(s, "template <class T = {w}> struct X{k} {{}}; X{k}<> *xx{k};").unwrap();
        }
        // decltype, NTTP pointers, lambdas.
        writeln!(s, "template <class T> auto dt(T t) -> decltype(t + {d}::v);").unwrap();
        s.push_str("template <auto P> struct N {};\n");
        writeln!(s, "N<&{d}::sv> nsv; N<&nsv> nn1; N<&nn1> nn2;").unwrap();
        writeln!(s, "inline auto lam = []({} x) {{ return 0; }};", wrap("DT", 30)).unwrap();
        writeln!(s, "using LT = decltype(lam); void uses_lam(LT, {});", wrap("DT", 31)).unwrap();
        // Namespaces and classes near the limit.
        for i in 1..=202 {
            writeln!(s, "namespace n{i} {{ int m{i}();").unwrap();
        }
        for _ in 1..=202 {
            s.push_str("}\n");
        }
        for i in 1..=202 {
            writeln!(s, "struct C{i} {{ void c{i}();").unwrap();
        }
        for _ in 1..=202 {
            s.push_str("};\n");
        }
        check("norules", &s, &RuleTable::empty(), &[], 1);
    });
}

fn ns_rule(from: &str, to: &str) -> Rule {
    Rule {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(to.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(from.as_bytes().to_vec()),
    }
}

#[test]
fn zz_every_memo_at_every_depth_rules_existing() {
    on_stack(|| {
        let (mut s, _d) = base_src(100);
        s.push_str("namespace acme { int keep(); }\nnamespace other { int y(); }\n");
        for k in [20usize, 30, 32, 33] {
            let w = wrap("DT", k);
            writeln!(s, "namespace acme {{ void p{k}({w}); {w}* v{k}; }}").unwrap();
            writeln!(s, "void out{k}({w});").unwrap();
            writeln!(
                s,
                "namespace acme {{ template <class T> struct TF{k} {{ friend void tf{k}(TF{k}, {w}) {{}} }}; inline void use{k}() {{ tf{k}(TF{k}<int>{{}}, {w}{{}}); }} }}"
            )
            .unwrap();
        }
        s.push_str("namespace acme {\n");
        for i in 1..=201 {
            writeln!(s, "namespace q{i} {{ int m{i}();").unwrap();
        }
        for _ in 1..=201 {
            s.push_str("}\n");
        }
        s.push_str("}\n");
        let rules = RuleTable::new(vec![ns_rule("legacy", "acme")]).unwrap();
        check("rules", &s, &rules, &["acme::keep()", "acme::p30(", "acme::q1::q2::q3::m3("], 1);
    });
}

#[test]
fn zz_sizes() {
    use std::mem::size_of;
    use crate::keys::KeyRes;
    eprintln!(
        "ZZSIZE KeyRes={} (KeyRes,u32)={} TypeRef={} (TypeRef,u32)={} Hashed={} (Hashed,u32)={} ProbeKey={} (ProbeKey,u32)={} listed={} abort_key={}",
        size_of::<KeyRes>(), size_of::<(KeyRes, u32)>(),
        size_of::<crate::types::TypeRef>(), size_of::<(crate::types::TypeRef, u32)>(),
        size_of::<crate::stream::Hashed>(), size_of::<(crate::stream::Hashed, u32)>(),
        size_of::<crate::owned::ProbeKey>(), size_of::<(crate::owned::ProbeKey, u32)>(),
        size_of::<(bool, Option<crate::Cause>, u32)>(),
        size_of::<(u32, bool, u32)>(),
    );
}
