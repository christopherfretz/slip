//! WP-208 FR1 re-check (untracked, `zz_`): side channels on abort-memo hits.

use std::fmt::Write as _;

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

use crate::walk::Walk;
use crate::{Input, ReadOnly};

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

#[test]
fn zz_rule_use_on_key_abort_memo_hit() {
    on_stack(|| {
        let mut src = String::new();
        for i in 1..=205 {
            writeln!(src, "struct D{i} {{").unwrap();
        }
        for _ in 1..=205 {
            src.push_str("};\n");
        }
        let path: Vec<String> = (1..=205).map(|i| format!("D{i}")).collect();
        writeln!(src, "using DT = {};", path.join("::")).unwrap();
        src.push_str("namespace acme { void g(); }\nnamespace legacy { void f(DT*); void h(); }\n");
        let rules = RuleTable::new(vec![Rule {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: Name::Identifier(b"acme".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"legacy".to_vec()),
        }])
        .unwrap();
        let files = [("main.cpp", src.as_str())];
        let snippet =
            slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
        slip_kiln::snippet::parse(&snippet, |p| {
            let pathf = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input { ast: p.ast, sm: p.sm, subject_path: &pathf };
            let find = |w: &Walk<'_>, nm: &str| {
                w.ast
                    .decls
                    .ids()
                    .find(|&d| {
                        let n = w.ast.decls.get(d);
                        n.kind() == DeclKind::Function
                            && matches!(w.ast.names.view(n.name()), DeclNameView::Identifier(s) if w.ast.symbols().as_str(s) == nm)
                    })
                    .unwrap()
            };
            let run = |deep: u32, clear: bool| {
                let mut w = Walk::new(&input, &rules);
                w.read_only = ReadOnly::NO_FILE;
                crate::units::collect(&mut w);
                crate::local::number_all(&mut w);
                w.ensure_ns_table();
                w.rule_use = Some(crate::rule_use::Counting::new(&[]));
                let f = find(&w, "f");
                let h = find(&w, "h");
                let at = |w: &mut Walk<'_>, d: u32, e| {
                    w.depth = d;
                    w.max_depth = d;
                    let r = w.key(e);
                    w.depth = 0;
                    w.max_depth = 0;
                    r
                };
                let r0 = at(&mut w, 0, f);
                let _ = at(&mut w, 0, h);
                let r1 = at(&mut w, deep, f);
                if clear {
                    w.key_abort_memo.clear();
                }
                let r2 = at(&mut w, 0, f);
                let (uses, _) = crate::rule_use::finish(w.rule_use.take());
                format!("{r0:?} | {r1:?} | {r2:?} | {uses:?}")
            };
            for deep in [150, 190, 199, 200] {
                let hit = run(deep, false);
                let cold = run(deep, true);
                eprintln!("ZZKRU deep={deep}\n   hit  {hit}\n   cold {cold}\n   same={}", hit == cold);
            }
        })
        .unwrap();
    });
}
