//! Long statement spines (WP-034, `src/stmt.rs` "The walk"): an `else if`
//! chain and a run of `case` labels 20 000 long, and a block of 100 000
//! statements, digest without a unit indeterminate for a cause of their
//! own, in work linear in the length.

mod common;

use std::fmt::Write as _;

use slip_digest::{Cause, Detail, DigestWork, Input, Options, Output};
use slip_model::keys::RuleTable;

/// `if (0) ; else if (1) ; … else ;`, `n` `if`s: each one's `else` is
/// the next. (Kiln's parse of the chain is quadratic, about 1.3 s for
/// 4 000 in the test profile, and slower with a name in each condition;
/// only the walk is timed.)
fn else_ifs(n: usize) -> String {
    let mut s = String::from("void f(int x) {\n");
    for i in 0..n {
        if i > 0 {
            s.push_str(" else ");
        }
        let _ = write!(s, "if ({i}) ;");
    }
    s.push_str(" else ;\n}\n");
    s
}

/// `switch (x) { case 0: case 1: … ; }`, `n` labels: each one's statement
/// is the next.
fn case_labels(n: usize) -> String {
    let mut s = String::from("void f(int x) {\nswitch (x) {\n");
    for i in 0..n {
        let _ = writeln!(s, "case {i}:");
    }
    s.push_str(";\n}\n}\n");
    s
}

/// `{ x = 0; x = 1; … }`, `n` statements in one block.
fn statements(n: usize) -> String {
    let mut s = String::from("void f(int &x) {\n");
    for i in 0..n {
        let _ = writeln!(s, "x = {i};");
    }
    s.push_str("}\n");
    s
}

/// The output of digesting `src` (identical across two walks), its exact
/// [`DigestWork`], and `digest.bytes` (WP-235: no wall-clock timing).
fn digest(src: &str) -> (Output, DigestWork, u64) {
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
                tokens: &[],
                owned_lists: false,
                symbols: false,
            };
            let (out, work) = slip_digest::digest_counted(&input, &options);
            let (out2, work2) = slip_digest::digest_counted(&input, &options);
            assert!(out.digests == out2.digests, "the digests of two walks differ");
            assert_eq!(work, work2, "work counts of two identical walks differ");
            let bytes =
                out.counters.iter().find(|c| c.name == "digest.bytes").map_or(0, |c| c.value);
            (out, work, bytes)
        })
    })
    .expect("parses")
}

/// No unit is indeterminate for a cause other than `Pending`.
fn determinate(o: &Output) {
    let hard: Vec<&Cause> =
        o.causes.iter().map(|(_, c)| c).filter(|c| !matches!(c, Cause::Pending(_))).collect();
    assert!(hard.is_empty(), "indeterminate: {hard:?}");
}

fn linear(make: fn(usize) -> String, small_n: usize) {
    let (small, w_small, b_small) = digest(&make(small_n));
    let (large, w_large, b_large) = digest(&make(small_n * 10));
    determinate(&small);
    determinate(&large);
    // Ten times the length: the bytes written grow by about ten, and the
    // exact walk work by well under the hundred a quadratic walk would take.
    assert!(
        b_large >= b_small * 9 && b_large <= b_small * 11,
        "digest.bytes {b_small} -> {b_large}"
    );
    assert!(w_small.total() > 0 && w_small.stmt_steps > 0);
    assert!(
        w_large.total() <= w_small.total() * 25,
        "total work {} -> {} (small={w_small:?}, large={w_large:?})",
        w_small.total(),
        w_large.total(),
    );
    assert!(
        w_large.stmt_steps <= w_small.stmt_steps * 25,
        "stmt_steps {} -> {}",
        w_small.stmt_steps,
        w_large.stmt_steps,
    );
}

#[test]
fn an_else_if_chain_is_linear() {
    linear(else_ifs, 2_000);
}

#[test]
fn a_run_of_case_labels_is_linear() {
    linear(case_labels, 2_000);
}

#[test]
fn a_long_block_is_linear() {
    linear(statements, 10_000);
}
