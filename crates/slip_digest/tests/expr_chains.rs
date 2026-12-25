//! Long chains (WP-031 "What bounds the stack", `lib.rs` "What bounds the
//! stack"): an operator chain 20 000 levels deep and a member-call chain
//! 4 000 deep digest without a unit indeterminate for a cause of their
//! own, in work linear in the length. (The member-call chain was 20 000
//! deep until WP-047: Kiln's parse of it is quadratic.)

mod common;

use slip_digest::{Cause, Detail, DigestWork, Input, Options, Output};
use slip_model::keys::RuleTable;

/// `a + a + … + a`, `n` operators: a left spine `n` levels deep.
fn operators(n: usize) -> String {
    let mut s = String::from("int a;\nint v = a");
    for _ in 0..n {
        s.push_str(" + a");
    }
    s.push_str(";\n");
    s
}

/// `c.f().f()…f()`, `n` calls: each call's object is the call before it.
fn member_calls(n: usize) -> String {
    let mut s = String::from("struct C { C &f(); };\nC c;\nC &v = c");
    for _ in 0..n {
        s.push_str(".f()");
    }
    s.push_str(";\n");
    s
}

/// `((a ?: a) ?: a) …`, `n` operators: each one's common expression is
/// the one before it, which an opaque value names again (§7 "Opaque
/// values"). Parenthesised: Kiln limits bracket nesting, so `n` stays
/// small.
fn left_conditionals(n: usize) -> String {
    let mut e = String::from("a");
    for _ in 0..n {
        e = format!("({e} ?: a)");
    }
    format!("int a;\nint v = {e};\n")
}

/// `a ?: a ?: … ?: a`, `n` operators: each one's false arm is the next.
fn right_conditionals(n: usize) -> String {
    let mut s = String::from("int a;\nint v = a");
    for _ in 0..n {
        s.push_str(" ?: a");
    }
    s.push_str(";\n");
    s
}

/// The output of digesting `src`, its exact [`DigestWork`], and `digest.bytes`
/// (WP-235: no wall-clock timing).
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

/// The chain of `small_n` and of `small_n * factor` links: the bytes
/// written grow by `factor` (within one either way), and the exact walk
/// work grows linearly (at most `2.5 * factor`, well under `factor²`).
fn linear(make: fn(usize) -> String, small_n: usize, factor: u64) {
    let large_n = small_n * usize::try_from(factor).expect("a small factor");
    let (small, w_small, b_small) = digest(&make(small_n));
    let (large, w_large, b_large) = digest(&make(large_n));
    determinate(&small);
    determinate(&large);
    assert!(
        b_large >= b_small * (factor - 1) && b_large <= b_small * (factor + 1),
        "digest.bytes {b_small} -> {b_large}"
    );
    assert!(w_small.total() > 0 && w_small.expr_steps > 0);
    let max_total = w_small.total() * (factor * 5 / 2);
    assert!(
        w_large.total() <= max_total,
        "total work {} -> {} (limit <= {max_total}; small={w_small:?}, large={w_large:?})",
        w_small.total(),
        w_large.total(),
    );
    let max_expr = w_small.expr_steps * (factor * 5 / 2);
    assert!(
        w_large.expr_steps <= max_expr,
        "expr_steps {} -> {} (limit <= {max_expr})",
        w_small.expr_steps,
        w_large.expr_steps,
    );
}

#[test]
fn an_operator_chain_is_linear() {
    linear(operators, 2_000, 10);
}

#[test]
fn a_member_call_chain_is_linear() {
    // 1 000 and 4 000 calls: Kiln's parse of the chain is quadratic (20 000
    // took about 25 s of the suite), so the chain is four times, not ten,
    // and shorter (WP-047).
    linear(member_calls, 1_000, 4);
}

#[test]
fn left_nested_conditionals_are_linear() {
    linear(left_conditionals, 20, 10);
}

#[test]
fn right_nested_conditionals_are_linear() {
    linear(right_conditionals, 2_000, 10);
}
