//! Re-check c of WP-235 FR2 (copy of re-check b's probe plus a redeclaration
//! chain and a flat block, for `ChainList` and `stmt::child`; measurement only,
//! never asserts on time):
//! the digest walk's wall time on three shapes the metered `WorkStack` sits
//! under (expression stack, statement child lists, local records), minimum
//! of REPS runs, printed as `PERF <shape> min_us=<..>`. Built at the commit
//! before FR1 and after it, to see whether the meters cost anything.

mod common;

use std::fmt::Write as _;

use slip_digest::{Detail, Input, Options};
use slip_model::keys::RuleTable;

const REPS: usize = 15;

fn operators(n: usize) -> String {
    let mut s = String::from("int a;\nint v = a");
    for _ in 0..n {
        s.push_str(" + a");
    }
    s.push_str(";\n");
    s
}

fn block(n: usize) -> String {
    let mut s = String::from("void f(int &x) {\n");
    for i in 0..n {
        let _ = writeln!(s, "  if (x) {{ x = {i}; }} else {{ x += 1; }}");
    }
    s.push_str("}\n");
    s
}

fn chained(n: usize) -> String {
    let mut s = String::from("int f() {\n  auto l0 = [] { return 0; };\n");
    for i in 1..n {
        let _ = writeln!(s, "  auto l{i} = [&] {{ return l{}() + 1; }};", i - 1);
    }
    let _ = write!(s, "  return l{}();\n}}\n", n - 1);
    s
}

fn redecls(n: usize) -> String {
    let mut s = String::new();
    for i in 0..n {
        let _ = writeln!(s, "extern int x{i};\nextern int x{i};\nint x{i} = 1;");
    }
    s
}

fn flat(n: usize) -> String {
    let mut s = String::from("void f(int &x) {\n");
    for i in 0..n {
        let _ = writeln!(s, "  x = {i};");
    }
    s.push_str("}\n");
    s
}

fn time(shape: &str, src: &str) {
    let files = [("main.cpp", src)];
    let snippet = slip_kiln::snippet::Snippet {
        files: &files,
        main: "main.cpp",
        include: &[""],
        std: "c++20",
    };
    slip_kiln::snippet::parse_with_tables(&snippet, &slip_kiln::snippet::Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let (ast, sm) = (p.ast, p.sm);
        common::on_walk_stack(|| {
            let path = |_| Vec::new();
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            let rules = RuleTable::empty();
            let options = Options {
                rules: &rules,
                read_only: slip_digest::ReadOnly::NO_FILE,
                existing: &[],
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: false,
                reach_net: false,
                owned_lists: false,
            };
            let mut best = u128::MAX;
            for _ in 0..REPS {
                let t0 = std::time::Instant::now();
                let out = slip_digest::digest(&input, &options);
                let dt = t0.elapsed().as_micros();
                std::hint::black_box(out);
                best = best.min(dt);
            }
            eprintln!("PERF {shape} min_us={best}");
        });
    })
    .expect("parses");
}

#[test]
fn zz_review_235c_perf() {
    time("redecl_chains_3x5000", &redecls(5_000));
    time("stmt_flat_block_20000", &flat(20_000));
    time("expr_ops_20000", &operators(20_000));
    time("stmt_if_block_5000", &block(5_000));
    time("local_chained_lambdas_2000", &chained(2_000));
}
