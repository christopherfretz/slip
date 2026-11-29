//! WP-208 FR1 re-check probes (untracked, `zz_`): `const_abort_memo` in
//! computing mode, every depth, warm against cold.

use std::sync::Arc;

use slip_kiln::kiln::ast::consts::{NullKind, PtrBase, Scalar, UnionPath};
use slip_kiln::kiln::ast::types::TypeContext;
use slip_kiln::kiln::ast::{Ast, ConstValueId, QualType};
use slip_kiln::kiln::source::SourceManager;
use slip_kiln::kiln::source::symbol::Interner;
use slip_model::keys::RuleTable;

use super::value;
use crate::Input;
use crate::stream::Stream;
use crate::walk::Walk;

fn on_stack(f: impl FnOnce() + Send) {
    std::thread::scope(|s| {
        std::thread::Builder::new().stack_size(1 << 30).spawn_scoped(s, f).unwrap().join().unwrap();
    });
}

/// c0: a null pointer of a `k`-deep pointer type; c1: `void*` -> c0;
/// c2: `void*` -> c1.
fn build(k: usize) -> (Ast, [ConstValueId; 3]) {
    let mut ast = Ast::new(Arc::new(Interner::new()), TypeContext::default());
    let void_ptr = ast.types.pointer_to(QualType::VOID);
    let mut deep = QualType::VOID;
    for _ in 0..k {
        deep = ast.types.pointer_to(deep);
    }
    let c0 = ast.consts.push_scalar(Scalar::Null { ty: deep, kind: NullKind::Pointer }).unwrap();
    let mk = |ast: &mut Ast, to: ConstValueId| {
        ast.consts
            .push_scalar(Scalar::Pointer {
                ty: void_ptr,
                base: PtrBase::Const(to),
                offset: 0,
                designated: None,
                past: false,
                unions: UnionPath::NONE,
            })
            .unwrap()
    };
    let c1 = mk(&mut ast, c0);
    let c2 = mk(&mut ast, c1);
    (ast, [c0, c1, c2])
}

fn show(s: &Stream) -> String {
    let b = s.as_bytes();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &x in b {
        h = (h ^ u64::from(x)).wrapping_mul(0x100_0000_01b3);
    }
    format!("{:?} {h:016x}", s.cause())
}

fn at(w: &mut Walk<'_>, v: ConstValueId, d: u32) -> String {
    w.depth = d;
    w.max_depth = d;
    let mut s = Stream::new();
    value(w, &mut s, v);
    w.depth = 0;
    w.max_depth = 0;
    show(&s)
}

#[test]
fn zz_const_abort_memo_computing_mode() {
    on_stack(|| {
        let mut problems = Vec::new();
        let mut checked = 0usize;
        for k in [4usize, 10, 30] {
            let (ast, cs) = build(k);
            let sm = SourceManager::new();
            let rules = RuleTable::empty();
            let path = |_| Vec::new();
            let input = Input { ast: &ast, sm: &sm, subject_path: &path };
            let depths: Vec<u32> = (0..=200).collect();
            // Cold: a fresh walk per (constant, depth).
            let mut cold = std::collections::HashMap::new();
            for (ci, &c) in cs.iter().enumerate() {
                for &d in &depths {
                    let mut w = Walk::new(&input, &rules);
                    cold.insert((ci, d), at(&mut w, c, d));
                }
            }
            // Warm: one walk, a warm-up (constant, depth), then every query.
            for (wi, &wc) in cs.iter().enumerate() {
                for wd in (150..=200).chain([0]) {
                    let mut w = Walk::new(&input, &rules);
                    let _ = at(&mut w, wc, wd);
                    for (ci, &c) in cs.iter().enumerate() {
                        for &d in depths.iter().rev() {
                            let got = at(&mut w, c, d);
                            checked += 1;
                            let want = &cold[&(ci, d)];
                            if &got != want {
                                problems.push(format!(
                                    "k={k} warm=(c{wi}@{wd}) query c{ci}@{d}: warm {got} cold {want}"
                                ));
                            }
                        }
                    }
                }
            }
            // Cold causes at a glance.
            for ci in 0..3 {
                let mut line = format!("k={k} c{ci} cold causes:");
                let mut last = String::new();
                for &d in &depths {
                    let c = cold[&(ci, d)].split(' ').next().unwrap_or("").to_owned();
                    if c != last {
                        line.push_str(&format!(" {d}:{c}"));
                        last = c;
                    }
                }
                eprintln!("{line}");
            }
        }
        eprintln!("ZZ checked {checked}, problems {}", problems.len());
        let mut cats: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        for p in &problems {
            let (head, rest) = p.split_once(": warm ").unwrap();
            let k = head.split(' ').next().unwrap();
            let q = head.rsplit(' ').next().unwrap().split('@').next().unwrap();
            let wc = rest.split(' ').next().unwrap();
            let cc = rest.split(" cold ").nth(1).unwrap().split(' ').next().unwrap();
            *cats.entry(format!("{k} {q} warm={wc} cold={cc}")).or_default() += 1;
        }
        for (c, n) in &cats {
            eprintln!("ZZCAT {n:6} {c}");
        }
        for p in problems.iter().filter(|p| p.contains("warm None") || p.contains("cold None")).take(12) {
            eprintln!("ZZN {p}");
        }
        for p in problems.iter().take(0) {
            eprintln!("ZZ {p}");
        }
        assert!(problems.is_empty(), "{} problems", problems.len());
    });
}
