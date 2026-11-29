//! End-to-end verification tests for WP-186 (API-D4a — typed claims and root
//! assumptions: the trusted base's checker).
//!
//! Covers all 33 named verification tests of `docs/wp/WP-186.md` plus
//! regression checks for all 9 required mutations.

use std::collections::HashMap;
use std::fmt::Write as _;

use slip_digest::claims::{Checker, ClaimUnit, DiffValue, EvalValue, same_value_repr};
use slip_kiln::snippet::{Extra, Snippet, parse_pair_with_pp_record, parse_with_pp_record};
use slip_model::claims::{
    AssumedSite, AssumedValue, BytePlace, ClaimKind, FloatFormatTag, LogicalOp, RootAssumption,
    RootShape, TypedClaim,
};
use slip_model::declared::Declared;
use slip_verify::claims::{
    ClaimOutcome, ConfigDepKind, FindingReason, NotProvedReason, RootSiteReport,
};

/// Find the unique `[lo, hi)` byte range of `needle` inside `src`.
fn place_of(src: &str, needle: &str) -> BytePlace {
    let lo = src.find(needle).unwrap_or_else(|| panic!("needle {needle:?} not found in:\n{src}"));
    assert_eq!(src.rfind(needle), Some(lo), "needle {needle:?} occurs more than once in:\n{src}");
    BytePlace::new(b"t.cpp", lo as u64, (lo + needle.len()) as u64)
}

/// Find the N-th (0-based) occurrence of `needle` inside `src`.
fn nth_place_of(src: &str, needle: &str, n: usize) -> BytePlace {
    let mut start = 0usize;
    for i in 0..=n {
        let rel = src[start..]
            .find(needle)
            .unwrap_or_else(|| panic!("occurrence {i} of {needle:?} not found in:\n{src}"));
        let pos = start + rel;
        if i == n {
            return BytePlace::new(b"t.cpp", pos as u64, (pos + needle.len()) as u64);
        }
        start = pos + needle.len();
    }
    unreachable!()
}

fn run_single<R: Send>(std: &str, src: &str, f: impl FnOnce(&mut Checker<'_>) -> R + Send) -> R {
    run_single_extra(std, src, &Extra::default(), f)
}

fn run_single_extra<R: Send>(
    std: &str,
    src: &str,
    extra: &Extra<'_>,
    f: impl FnOnce(&mut Checker<'_>) -> R + Send,
) -> R {
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std };
    parse_with_pp_record(&snippet, extra, move |parsed| {
        assert_eq!(
            parsed.errors, 0,
            "fixture failed to parse:\n{src}\ndiagnostics:\n{}",
            parsed.diagnostics
        );
        let mut checker = Checker::new(ClaimUnit::from_parsed(parsed));
        f(&mut checker)
    })
    .unwrap()
}

fn run_files<R: Send>(
    std: &str,
    files: &[(&str, &str)],
    main: &str,
    extra: &Extra<'_>,
    f: impl FnOnce(&mut Checker<'_>) -> R + Send,
) -> R {
    let snippet = Snippet { files, main, include: &[""], std };
    parse_with_pp_record(&snippet, extra, move |parsed| {
        assert_eq!(
            parsed.errors, 0,
            "multi-file fixture failed to parse:\ndiagnostics:\n{}",
            parsed.diagnostics
        );
        let mut checker = Checker::new(ClaimUnit::from_parsed(parsed));
        f(&mut checker)
    })
    .unwrap()
}

fn run_pair<R: Send>(
    std: &str,
    pre_src: &str,
    post_src: &str,
    f: impl FnOnce(&mut Checker<'_>, &mut Checker<'_>) -> R + Send,
) -> R {
    let pre_snip = Snippet { files: &[("t.cpp", pre_src)], main: "t.cpp", include: &[], std };
    let post_snip = Snippet { files: &[("t.cpp", post_src)], main: "t.cpp", include: &[], std };
    parse_pair_with_pp_record(
        &pre_snip,
        &post_snip,
        &Extra::default(),
        move |pre_parsed, post_parsed| {
            assert_eq!(
                pre_parsed.errors, 0,
                "pre fixture failed to parse:\n{pre_src}\ndiagnostics:\n{}",
                pre_parsed.diagnostics
            );
            assert_eq!(
                post_parsed.errors, 0,
                "post fixture failed to parse:\n{post_src}\ndiagnostics:\n{}",
                post_parsed.diagnostics
            );
            let mut pre = Checker::new(ClaimUnit::from_parsed(pre_parsed));
            let mut post = Checker::new(ClaimUnit::from_parsed(post_parsed));
            f(&mut pre, &mut post)
        },
    )
    .unwrap()
}

fn declared_with(assumptions: Vec<RootAssumption>) -> Declared {
    let mut sorted = assumptions;
    sorted.sort_by(|a, b| a.shape.cmp(&b.shape));
    Declared::none().with_assumptions(sorted).unwrap()
}

// ---------------------------------------------------------------------------
// 1–3. Root sites (`08` §9.3 rule 4)

#[test]
fn root_site_listed() {
    let src = r"
struct Switch { static bool isOn(int id); };
int f() {
    if (Switch::isOn(7)) return 1;
    return Switch::isOn(7) ? 2 : 3;
}
";
    let decl = declared_with(vec![RootAssumption::new(
        RootShape::new("Switch::isOn", vec![AssumedValue::Signed(7)]),
        AssumedValue::Bool(true),
        "flag 7 retired on",
    )]);
    let p0 = nth_place_of(src, "Switch::isOn(7)", 0);
    let p1 = nth_place_of(src, "Switch::isOn(7)", 1);
    let roots: Vec<RootSiteReport> = run_single("c++20", src, move |c| c.find_root_sites(&decl));
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0].place, p0);
    assert_eq!(roots[1].place, p1);
    assert_eq!(roots[0].value, AssumedValue::Bool(true));
    assert!(roots[0].dropped_calls.is_empty());
}

#[test]
fn root_site_absent_fails() {
    let src = r"
bool other(int id);
struct Switch { static bool isOn(int id); };
int f() {
    if (other(7)) return 1;
    return 0;
}
";
    let shape = RootShape::new("Switch::isOn", vec![AssumedValue::Signed(7)]);
    let decl = declared_with(vec![RootAssumption::new(
        shape.clone(),
        AssumedValue::Bool(true),
        "flag 7 retired on",
    )]);
    let bogus = place_of(src, "other(7)");
    let claim = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: bogus.clone(),
        assumed: vec![AssumedSite {
            place: bogus.clone(),
            shape: shape.clone(),
            value: AssumedValue::Bool(true),
        }],
    };
    let outcome = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert_eq!(
        outcome,
        ClaimOutcome::Finding {
            reason: FindingReason::AssumedSiteNotARoot { shape },
            place: bogus,
        }
    );
}

#[test]
fn root_lists_calls_inside() {
    let src = r"
constexpr int tag_id() { return 7; }
struct Switch { static bool isOn(int id); };
int f() {
    if (Switch::isOn(tag_id())) return 1;
    return 0;
}
";
    let decl = declared_with(vec![RootAssumption::new(
        RootShape::new("Switch::isOn", vec![AssumedValue::Signed(7)]),
        AssumedValue::Bool(true),
        "flag 7 retired on",
    )]);
    let inner_call_place = nth_place_of(src, "tag_id()", 1);
    let roots = run_single("c++20", src, move |c| c.find_root_sites(&decl));
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].dropped_calls.len(), 1);
    assert_eq!(roots[0].dropped_calls[0].place, inner_call_place);
    assert_eq!(roots[0].dropped_calls[0].callee.as_deref(), Some("tag_id"));
}

// ---------------------------------------------------------------------------
// 4–5. `neutral(x)`

#[test]
fn claim_neutral_holds() {
    let src = r"
bool flag();
bool f(bool y) {
    bool a = flag() && y;
    bool b = !flag() || y;
    return a && b;
}
";
    let shape = RootShape::new("flag", vec![]);
    let decl = declared_with(vec![RootAssumption::new(
        shape.clone(),
        AssumedValue::Bool(true),
        "flag retired on",
    )]);

    // `flag()` is neutral (`true`) for built-in `&&`; kept operand is `y`.
    // (Occurrence 0 is the declaration `bool flag();`.)
    let flag_place = nth_place_of(src, "flag()", 1);
    let kept_y = nth_place_of(src, "y", 1);
    let claim_and = TypedClaim {
        kind: ClaimKind::Neutral(LogicalOp::And),
        place: flag_place.clone(),
        assumed: vec![AssumedSite {
            place: flag_place.clone(),
            shape: shape.clone(),
            value: AssumedValue::Bool(true),
        }],
    };

    // `!flag()` is neutral (`false`) for built-in `||`; kept operand is `y`.
    let not_flag_place = place_of(src, "!flag()");
    let flag_place_2 = nth_place_of(src, "flag()", 2);
    let kept_y2 = nth_place_of(src, "y", 2);
    let claim_or = TypedClaim {
        kind: ClaimKind::Neutral(LogicalOp::Or),
        place: not_flag_place.clone(),
        assumed: vec![AssumedSite {
            place: flag_place_2.clone(),
            shape: shape.clone(),
            value: AssumedValue::Bool(true),
        }],
    };

    // Wrong operator named by plan (`Or` instead of tree's `And`) must be a Finding!
    let claim_wrong_op = TypedClaim {
        kind: ClaimKind::Neutral(LogicalOp::Or),
        place: flag_place.clone(),
        assumed: vec![AssumedSite { place: flag_place, shape, value: AssumedValue::Bool(true) }],
    };

    run_single("c++20", src, move |c| {
        match c.check_claim(&claim_and, &decl, None) {
            ClaimOutcome::Proved(p) => {
                assert_eq!(p.kept, Some(kept_y));
                assert_eq!(p.used_roots.len(), 1);
            }
            other => panic!("expected Proved for `&&`, got {other:?}"),
        }
        match c.check_claim(&claim_or, &decl, None) {
            ClaimOutcome::Proved(p) => {
                assert_eq!(p.kept, Some(kept_y2));
                assert_eq!(p.used_roots.len(), 1);
            }
            other => panic!("expected Proved for `||`, got {other:?}"),
        }
        assert!(matches!(
            c.check_claim(&claim_wrong_op, &decl, None),
            ClaimOutcome::Finding { reason: FindingReason::OperatorMismatch { .. }, .. }
        ));
    });
}

#[test]
fn claim_neutral_user_operator_fails() {
    let src = r"
struct BoxBool {
    bool v;
};
bool operator&&(bool lhs, BoxBool rhs);
bool flag();
bool f(BoxBool y) {
    return flag() && y;
}
";
    let shape = RootShape::new("flag", vec![]);
    let decl = declared_with(vec![RootAssumption::new(
        shape.clone(),
        AssumedValue::Bool(true),
        "flag retired on",
    )]);
    let flag_place = nth_place_of(src, "flag()", 1);
    let claim = TypedClaim {
        kind: ClaimKind::Neutral(LogicalOp::And),
        place: flag_place.clone(),
        assumed: vec![AssumedSite {
            place: flag_place.clone(),
            shape,
            value: AssumedValue::Bool(true),
        }],
    };
    let full_and_place = place_of(src, "flag() && y");
    run_single("c++20", src, move |c| {
        // 1. Overloaded `operator&&` MUST NOT be accepted for `neutral`!
        let out = c.check_claim(&claim, &decl, None);
        assert!(
            matches!(
                out,
                ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
            ),
            "expected NotProved(DisallowedShape) for overloaded operator&&, got {out:?}"
        );
        // 2. Overloaded `operator&&` MUST NOT short-circuit when evaluated
        //    under an override making LHS false (kills Mutation 9)!
        let flag_id = c.find_root_sites(&decl).into_iter().next().expect("flag() root site");
        assert_eq!(flag_id.place, flag_place);
        let mut overrides = HashMap::new();
        // Find the AST ExprId of `flag()` and `flag() && y` via public hooks.
        let ast = c.unit.ast;
        let mut flag_expr = None;
        let mut and_expr = None;
        for i in 1..=ast.exprs.len() {
            let e = slip_kiln::kiln::ast::ExprId::new(i as u32);
            if let Some(p) = c.expr_place(e) {
                if p == flag_place {
                    flag_expr = Some(e);
                }
                if p == full_and_place {
                    and_expr = Some(e);
                }
            }
        }
        overrides.insert(flag_expr.unwrap(), AssumedValue::Bool(false));
        let eval_res = c.eval_for_differential(and_expr.unwrap(), &overrides);
        assert!(
            eval_res.is_err(),
            "overloaded operator&& must NOT short-circuit, got {eval_res:?}"
        );
    });
}

// ---------------------------------------------------------------------------
// 6–15. `decided(c)`

#[test]
fn claim_decided_holds() {
    let src = r"
bool flag();
int f(int x) {
    if (flag()) { return x + 1; } else { return x + 2; }
}
int g(int x) {
    return flag() ? (x + 10) : (x + 20);
}
";
    let shape = RootShape::new("flag", vec![]);
    let decl = declared_with(vec![RootAssumption::new(
        shape.clone(),
        AssumedValue::Bool(true),
        "flag on",
    )]);
    let p_if = nth_place_of(src, "flag()", 1);
    let kept_if = place_of(src, "{ return x + 1; }");
    let claim_if = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_if.clone(),
        assumed: vec![AssumedSite {
            place: p_if,
            shape: shape.clone(),
            value: AssumedValue::Bool(true),
        }],
    };
    let p_cond = nth_place_of(src, "flag()", 2);
    let kept_cond = place_of(src, "(x + 10)");
    let claim_cond = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_cond.clone(),
        assumed: vec![AssumedSite { place: p_cond, shape, value: AssumedValue::Bool(true) }],
    };
    run_single("c++20", src, move |c| {
        match c.check_claim(&claim_if, &decl, None) {
            ClaimOutcome::Proved(p) => assert_eq!(p.kept, Some(kept_if)),
            other => panic!("expected Proved for `if`, got {other:?}"),
        }
        match c.check_claim(&claim_cond, &decl, None) {
            ClaimOutcome::Proved(p) => assert_eq!(p.kept, Some(kept_cond)),
            other => panic!("expected Proved for `?:`, got {other:?}"),
        }
    });
}

#[test]
fn claim_decided_init_statement_not_justified() {
    let src = r"
int setup();
int f() {
    if (int k = setup(); true) { return k; } else { return 0; }
}
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: place_of(src, "true"),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(
        matches!(
            out,
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ),
        "expected DisallowedShape for if-with-init, got {out:?}"
    );
}

#[test]
fn claim_decided_label_in_untaken_branch_not_justified() {
    // 1. Named label in untaken branch.
    let src_named = r"
int f(bool jump) {
    if (jump) goto target;
    if (true) { return 1; } else { target: return 2; }
}
";
    let decl = Declared::none();
    let claim_named = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: place_of(src_named, "true"),
        assumed: vec![],
    };
    let out1 = run_single("c++20", src_named, move |c| c.check_claim(&claim_named, &decl, None));
    assert!(
        matches!(
            out1,
            ClaimOutcome::NotProved { reason: NotProvedReason::LabelInUntakenBranch { .. }, .. }
        ),
        "expected LabelInUntakenBranch for named label, got {out1:?}"
    );

    // 2. `case` label of enclosing `switch` in untaken branch (kills Mutation 8!).
    let src_case = r"
int f(int x) {
    switch (x) {
        if (false) {
        case 1:
            return 10;
        }
        default:
            return 0;
    }
}
";
    let decl2 = Declared::none();
    let claim_case = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src_case, "false"),
        assumed: vec![],
    };
    let out2 = run_single("c++20", src_case, move |c| c.check_claim(&claim_case, &decl2, None));
    assert!(
        matches!(
            out2,
            ClaimOutcome::NotProved { reason: NotProvedReason::LabelInUntakenBranch { .. }, .. }
        ),
        "expected LabelInUntakenBranch for enclosing switch `case`, got {out2:?}"
    );

    // 3. `case` inside a NESTED `switch` inside the untaken branch is NOT
    //    reachable from outside -> Proved!
    let src_nested_switch = r"
int f(int x) {
    if (false) {
        switch (x) {
        case 1: return 10;
        default: return 20;
        }
    }
    return 0;
}
";
    let decl3 = Declared::none();
    let claim_nested = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src_nested_switch, "false"),
        assumed: vec![],
    };
    let out3 =
        run_single("c++20", src_nested_switch, move |c| c.check_claim(&claim_nested, &decl3, None));
    assert!(
        matches!(out3, ClaimOutcome::Proved(_)),
        "nested switch inside untaken branch should be Proved, got {out3:?}"
    );
}

#[test]
fn claim_decided_while_true_not_justified() {
    let src = r"
void spin();
void f() {
    while (true) { spin(); }
}
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: place_of(src, "true"),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(
        matches!(
            out,
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ),
        "expected DisallowedShape for while(true), got {out:?}"
    );
}

#[test]
fn claim_decided_while_false_holds() {
    let src = r"
void dead();
void f() {
    while (false) { dead(); }
}
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src, "false"),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(matches!(out, ClaimOutcome::Proved(ref p) if p.kept.is_none()), "{out:?}");
}

#[test]
fn claim_decided_for_with_init_not_justified() {
    let src = r"
int side();
void f() {
    for (int i = side(); false; ++i) {}
}
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src, "false"),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(
        matches!(
            out,
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ),
        "expected DisallowedShape for `for` with init-stmt, got {out:?}"
    );
}

#[test]
fn claim_decided_do_while_false_holds() {
    let src = r"
void work();
void f() {
    do { work(); } while (false);
}
";
    let decl = Declared::none();
    let kept = place_of(src, "{ work(); }");
    let claim = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src, "false"),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(matches!(out, ClaimOutcome::Proved(ref p) if p.kept == Some(kept)), "{out:?}");
}

#[test]
fn claim_decided_do_while_true_not_justified() {
    let src = r"
void work();
void f() {
    do { work(); } while (true);
}
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: place_of(src, "true"),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(
        matches!(
            out,
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ),
        "expected DisallowedShape for do-while(true), got {out:?}"
    );
}

#[test]
fn claim_decided_do_while_break_in_body_not_justified() {
    let src_break = r"
void work();
void f(bool c) {
    do { if (c) break; work(); } while (false);
}
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src_break, "false"),
        assumed: vec![],
    };
    let out = run_single("c++20", src_break, move |c| c.check_claim(&claim, &decl, None));
    assert!(
        matches!(
            out,
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ),
        "expected DisallowedShape for do-while with break, got {out:?}"
    );

    // `continue` inside a switch inside do-while still binds to do-while!
    let src_cont = r"
void f(int x) {
    do { switch (x) { case 1: continue; default: break; } } while (false);
}
";
    let decl2 = Declared::none();
    let claim2 = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src_cont, "false"),
        assumed: vec![],
    };
    let out2 = run_single("c++20", src_cont, move |c| c.check_claim(&claim2, &decl2, None));
    assert!(
        matches!(
            out2,
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ),
        "expected DisallowedShape for do-while with continue inside switch, got {out2:?}"
    );
}

#[test]
fn claim_decided_co_await_in_dropped_part_not_justified() {
    let src = r"
namespace std {
template <typename R, typename... Args> struct coroutine_traits {
    using promise_type = typename R::promise_type;
};
template <typename P = void> struct coroutine_handle {
    static coroutine_handle from_address(void*) noexcept;
    void* address() const noexcept;
    operator coroutine_handle<void>() const noexcept;
};
struct suspend_never {
    bool await_ready() const noexcept { return true; }
    void await_suspend(coroutine_handle<>) const noexcept {}
    void await_resume() const noexcept {}
};
}
struct Task {
    struct promise_type {
        Task get_return_object() { return {}; }
        std::suspend_never initial_suspend() noexcept { return {}; }
        std::suspend_never final_suspend() noexcept { return {}; }
        void return_void() {}
        void unhandled_exception() {}
    };
};
Task f() {
    if (false) { co_await std::suspend_never{}; }
    co_return;
}
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src, "false"),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(
        matches!(
            out,
            ClaimOutcome::NotProved {
                reason: NotProvedReason::CoroutineInDroppedPart { kind: "co_await" },
                ..
            }
        ),
        "expected CoroutineInDroppedPart for co_await, got {out:?}"
    );
}

// ---------------------------------------------------------------------------
// 16–17. `constant(e)` and value mismatch (`Finding`)

#[test]
fn claim_constant_holds() {
    let src = r"
int level();
int f() {
    bool b = (level() == 3);
    int k = 10 + 32;
    return b ? k : 0;
}
";
    let shape = RootShape::new("level", vec![]);
    let decl = declared_with(vec![RootAssumption::new(
        shape.clone(),
        AssumedValue::Signed(3),
        "level pinned to 3",
    )]);
    let claim_cmp = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src, "level() == 3"),
        assumed: vec![AssumedSite {
            place: nth_place_of(src, "level()", 1),
            shape,
            value: AssumedValue::Signed(3),
        }],
    };
    let claim_add = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Signed(42)),
        place: place_of(src, "10 + 32"),
        assumed: vec![],
    };
    run_single("c++20", src, move |c| {
        assert!(matches!(c.check_claim(&claim_cmp, &decl, None), ClaimOutcome::Proved(_)));
        assert!(matches!(c.check_claim(&claim_add, &decl, None), ClaimOutcome::Proved(_)));
    });
}

#[test]
fn claim_other_value_is_a_finding() {
    let src = r"
int f() {
    int k = 10 + 32;
    return k;
}
";
    let decl = Declared::none();
    let place = place_of(src, "10 + 32");
    let claim = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Signed(99)),
        place: place.clone(),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(
        matches!(
            out,
            ClaimOutcome::Finding { reason: FindingReason::ValueMismatch { .. }, ref place }
            if *place == place_of(src, "10 + 32")
        ),
        "expected Finding(ValueMismatch), got {out:?}"
    );
}

// ---------------------------------------------------------------------------
// 18–26. `same_value(e, landed)` (`08` §7.3 rules 4 & 5)

#[test]
fn claim_same_value_holds() {
    let pre = r"
int f() { return 42; }
";
    let post = r"
constexpr int kAnswer = 42;
int f() { return kAnswer; }
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kAnswer", 1) },
        place: place_of(pre, "42"),
        assumed: vec![],
    };
    let out = run_pair("c++20", pre, post, move |pre_c, post_c| {
        pre_c.check_claim(&claim, &decl, Some(post_c))
    });
    assert!(matches!(out, ClaimOutcome::Proved(_)), "{out:?}");
}

#[test]
fn claim_same_value_other_type_fails() {
    let pre = r"
long f() { return 42; }
";
    let post = r"
constexpr long kAnswer = 42L;
long f() { return kAnswer; }
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kAnswer", 1) },
        place: place_of(pre, "42"),
        assumed: vec![],
    };
    let out = run_pair("c++20", pre, post, move |pre_c, post_c| {
        pre_c.check_claim(&claim, &decl, Some(post_c))
    });
    assert!(
        matches!(out, ClaimOutcome::Finding { reason: FindingReason::TypeMismatch { .. }, .. }),
        "expected Finding(TypeMismatch) for int vs long, got {out:?}"
    );
}

#[test]
fn claim_same_value_negative_zero_fails() {
    let pre = r"
double f() { return -0.0; }
";
    let post = r"
constexpr double kZero = 0.0;
double f() { return kZero; }
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kZero", 1) },
        place: place_of(pre, "-0.0"),
        assumed: vec![],
    };
    let out = run_pair("c++20", pre, post, move |pre_c, post_c| {
        pre_c.check_claim(&claim, &decl, Some(post_c))
    });
    assert!(
        matches!(out, ClaimOutcome::Finding { reason: FindingReason::ValueMismatch { .. }, .. }),
        "expected Finding(ValueMismatch) for -0.0 vs +0.0, got {out:?}"
    );
}

#[test]
fn claim_same_value_array_fails() {
    let pre = r#"
const char* f() { return "abc"; }
"#;
    let post = r#"
constexpr char kName[] = "abc";
const char* f() { return kName; }
"#;
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kName", 1) },
        place: place_of(pre, "\"abc\""),
        assumed: vec![],
    };
    let out = run_pair("c++20", pre, post, move |pre_c, post_c| {
        pre_c.check_claim(&claim, &decl, Some(post_c))
    });
    assert!(
        matches!(
            out,
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ),
        "expected NotProved(DisallowedShape) for array/string literal, got {out:?}"
    );
}

#[test]
fn claim_same_value_dynamic_initialisation_fails() {
    let pre = r"
int f() { return 42; }
";
    let post = r"
int compute();
const int kAnswer = compute();
int f() { return kAnswer; }
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kAnswer", 1) },
        place: place_of(pre, "42"),
        assumed: vec![],
    };
    let out = run_pair("c++20", pre, post, move |pre_c, post_c| {
        pre_c.check_claim(&claim, &decl, Some(post_c))
    });
    assert!(
        matches!(
            out,
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ),
        "expected NotProved(DisallowedShape) for dynamically initialised const int, got {out:?}"
    );
}

#[test]
fn claim_same_value_pointer_fails() {
    let pre = r"
int g = 0;
int* f() { return &g; }
";
    let post = r"
int g = 0;
constexpr int* kPtr = &g;
int* f() { return kPtr; }
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kPtr", 1) },
        place: place_of(pre, "&g"),
        assumed: vec![],
    };
    let out = run_pair("c++20", pre, post, move |pre_c, post_c| {
        pre_c.check_claim(&claim, &decl, Some(post_c))
    });
    assert!(
        matches!(
            out,
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ),
        "expected NotProved(DisallowedShape) for pointer type, got {out:?}"
    );
}

#[test]
fn claim_same_value_const_integral_constant_initialiser_holds() {
    let pre = r"
int f() { return 42; }
";
    let post = r"
const int kAnswer = 40 + 2;
int f() { return kAnswer; }
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kAnswer", 1) },
        place: place_of(pre, "42"),
        assumed: vec![],
    };
    let out = run_pair("c++20", pre, post, move |pre_c, post_c| {
        pre_c.check_claim(&claim, &decl, Some(post_c))
    });
    assert!(matches!(out, ClaimOutcome::Proved(_)), "{out:?}");
}

#[test]
fn claim_same_value_long_double_padding_ignored() {
    // 1. Direct unit check: 80-bit x87 extended floats with identical low 80
    //    bits and different upper 48 padding bits are equal; differing sign
    //    bit (bit 79: -0.0L vs +0.0L) are NOT equal.
    let val_a = EvalValue::Float {
        format: FloatFormatTag::X87Extended,
        bits: 0x3fff_c000_0000_0000_0000u128,
    };
    let val_b = EvalValue::Float {
        format: FloatFormatTag::X87Extended,
        bits: (0xDEAD_BEEF_CAFEu128 << 80) | 0x3fff_c000_0000_0000_0000u128,
    };
    let val_neg = EvalValue::Float {
        format: FloatFormatTag::X87Extended,
        bits: (1u128 << 79) | 0x3fff_c000_0000_0000_0000u128,
    };
    assert!(same_value_repr(&val_a, &val_b));
    assert!(!same_value_repr(&val_a, &val_neg));

    // 2. End-to-end C++ `long double` check on x86-64 (80-bit X87Extended).
    let pre = r"
long double f() { return 1.5L; }
";
    let post = r"
constexpr long double kVal = 1.5L;
long double f() { return kVal; }
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kVal", 1) },
        place: place_of(pre, "1.5L"),
        assumed: vec![],
    };
    let out = run_pair("c++20", pre, post, move |pre_c, post_c| {
        pre_c.check_claim(&claim, &decl, Some(post_c))
    });
    assert!(matches!(out, ClaimOutcome::Proved(_)), "{out:?}");
}

#[test]
fn claim_same_value_nullptr_holds() {
    let pre = r"
using nullptr_t = decltype(nullptr);
nullptr_t f() { return nullptr; }
";
    let post = r"
using nullptr_t = decltype(nullptr);
constexpr nullptr_t kNull = nullptr;
nullptr_t f() { return kNull; }
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kNull", 1) },
        // FR2: index 3 is `return nullptr`. Index 1 (the operand of
        // `decltype`, an unevaluated type context) was Proved before FR2 by
        // accident; W7 now refuses it, as it is not reached from a body.
        place: nth_place_of(pre, "nullptr", 3),
        assumed: vec![],
    };
    let out = run_pair("c++20", pre, post, move |pre_c, post_c| {
        pre_c.check_claim(&claim, &decl, Some(post_c))
    });
    assert!(matches!(out, ClaimOutcome::Proved(_)), "{out:?}");
}

// ---------------------------------------------------------------------------
// 27–28. `is_constant_evaluated()` and `if consteval` NOT folded to compile-time

#[test]
fn claim_is_constant_evaluated_not_folded() {
    // Review 1 B2: folding `is_constant_evaluated() || slow()` or
    // `if (is_constant_evaluated())` to `true` removes the ONLY branch that runs!
    let src = r"
namespace std {
constexpr bool is_constant_evaluated() noexcept {
    return __builtin_is_constant_evaluated();
}
}
int fast();
int slow();
int f() {
    if (std::is_constant_evaluated()) { return fast(); } else { return slow(); }
}
";
    let decl = Declared::none();
    let cond_place = place_of(src, "std::is_constant_evaluated()");
    let claim_true =
        TypedClaim { kind: ClaimKind::Decided(true), place: cond_place.clone(), assumed: vec![] };
    let claim_false =
        TypedClaim { kind: ClaimKind::Decided(false), place: cond_place.clone(), assumed: vec![] };
    run_single("c++20", src, move |c| {
        // Must NEVER be proved true (nor folded to true causing false to be a Finding!).
        let out_t = c.check_claim(&claim_true, &decl, None);
        assert!(
            matches!(
                out_t,
                ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
            ),
            "is_constant_evaluated() claimed true must be NotProved(NotEvaluable), got {out_t:?}"
        );
        let out_f = c.check_claim(&claim_false, &decl, None);
        assert!(
            matches!(
                out_f,
                ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
            ),
            "is_constant_evaluated() claimed false must NOT be a Finding (not folded to true), got {out_f:?}"
        );
        // Differential hook must also NOT fold it to true!
        let mut cond_id = None;
        for i in 1..=c.unit.ast.exprs.len() {
            let e = slip_kiln::kiln::ast::ExprId::new(i as u32);
            if c.expr_place(e).as_ref() == Some(&cond_place) {
                cond_id = Some(e);
            }
        }
        let diff = c.eval_for_differential(cond_id.unwrap(), &HashMap::new());
        assert_ne!(diff, Ok(DiffValue::Bool(true)));
    });
}

#[test]
fn claim_if_consteval_not_folded() {
    let src = r"
constexpr int pick() {
    if consteval { return 1; } else { return 2; }
}
int f() {
    int x = pick();
    return x;
}
";
    let decl = Declared::none();
    let call_place = nth_place_of(src, "pick()", 1);
    let claim_1 = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Signed(1)),
        place: call_place.clone(),
        assumed: vec![],
    };
    let claim_2 = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Signed(2)),
        place: call_place.clone(),
        assumed: vec![],
    };
    run_single("c++23", src, move |c| {
        let out_1 = c.check_claim(&claim_1, &decl, None);
        assert!(
            matches!(
                out_1,
                ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
            ),
            "if consteval call claimed 1 must be NotProved(NotEvaluable), got {out_1:?}"
        );
        let out_2 = c.check_claim(&claim_2, &decl, None);
        assert!(
            matches!(
                out_2,
                ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
            ),
            "if consteval call claimed 2 must NOT be a Finding (not folded to 1), got {out_2:?}"
        );
        let mut call_id = None;
        for i in 1..=c.unit.ast.exprs.len() {
            let e = slip_kiln::kiln::ast::ExprId::new(i as u32);
            if c.expr_place(e).as_ref() == Some(&call_place) {
                call_id = Some(e);
            }
        }
        let diff = c.eval_for_differential(call_id.unwrap(), &HashMap::new());
        assert!(diff.is_err(), "if consteval call must not fold, got {diff:?}");
    });
}

// ---------------------------------------------------------------------------
// 29–33. Side effects, undeclared assumptions, macros, config-deps, not-evaluable

#[test]
fn claim_side_effect_not_justified() {
    // `always_true()` is a mode-independent constexpr call that evaluates to
    // `true`, so ONLY the side-effect check stops `neutral(always_true())`
    // from being proved! (Kills Mutation 3!)
    let src = r"
constexpr bool always_true() { return true; }
bool f(bool y) {
    return always_true() && y;
}
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::Neutral(LogicalOp::And),
        place: nth_place_of(src, "always_true()", 1),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(
        matches!(out, ClaimOutcome::NotProved { reason: NotProvedReason::SideEffect { .. }, .. }),
        "expected NotProved(SideEffect) for call in dropped operand, got {out:?}"
    );

    // Volatile read is also a side effect!
    let src_vol = r"
bool f(volatile bool& v, bool y) {
    return (v || true) && y;
}
";
    let decl2 = Declared::none();
    let claim_vol = TypedClaim {
        kind: ClaimKind::Neutral(LogicalOp::And),
        place: place_of(src_vol, "(v || true)"),
        assumed: vec![],
    };
    let out2 = run_single("c++20", src_vol, move |c| c.check_claim(&claim_vol, &decl2, None));
    assert!(
        matches!(out2, ClaimOutcome::NotProved { reason: NotProvedReason::SideEffect { .. }, .. }),
        "expected NotProved(SideEffect) for volatile read, got {out2:?}"
    );
}

#[test]
fn claim_undeclared_assumption_fails() {
    let src = r"
bool flag();
int f() {
    if (flag()) return 1;
    return 0;
}
";
    let decl = Declared::none(); // Does NOT declare `flag()`!
    let shape = RootShape::new("flag", vec![]);
    let place = nth_place_of(src, "flag()", 1);
    let claim = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: place.clone(),
        assumed: vec![AssumedSite {
            place: place.clone(),
            shape: shape.clone(),
            value: AssumedValue::Bool(true),
        }],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert_eq!(
        out,
        ClaimOutcome::Finding { reason: FindingReason::UndeclaredAssumption { shape }, place }
    );
}

#[test]
fn claim_drop_holds_macro_not_justified() {
    let src = r"
#define ALWAYS_FALSE 0
void drop_me();
void f() {
    if (ALWAYS_FALSE) { drop_me(); }
}
";
    let decl = Declared::none();
    let claim = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: nth_place_of(src, "ALWAYS_FALSE", 1),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(
        matches!(
            out,
            ClaimOutcome::NotProved {
                reason: NotProvedReason::MacroInDroppedExtent { ref macro_name },
                ..
            } if macro_name == "ALWAYS_FALSE"
        ),
        "expected NotProved(MacroInDroppedExtent(\"ALWAYS_FALSE\")), got {out:?}"
    );
}

#[test]
fn claim_configuration_dependent_listed() {
    // 1. Constant whose initialiser holds a macro expansion (`USE_FAST`).
    let src_init = r"
#define USE_FAST 1
constexpr bool kFast = USE_FAST;
int fast();
int slow();
int f() {
    if (kFast) { return fast(); } else { return slow(); }
}
";
    let decl = Declared::none();
    let claim1 = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: nth_place_of(src_init, "kFast", 1),
        assumed: vec![],
    };
    run_single("c++20", src_init, move |c| match c.check_claim(&claim1, &decl, None) {
        ClaimOutcome::Proved(p) => {
            assert!(
                p.config_deps.iter().any(|d| d.constant == "kFast"
                    && d.macro_name == "USE_FAST"
                    && d.kind == ConfigDepKind::MacroInInitializer),
                "expected MacroInInitializer config dep for USE_FAST, got {:?}",
                p.config_deps
            );
        }
        other => panic!("expected Proved with config_deps, got {other:?}"),
    });

    // 2. Constant whose definition was chosen by `#ifdef CFG_ENABLE` (`#else` branch).
    let src_ifdef = r"
#ifdef CFG_ENABLE
constexpr bool kMode = true;
#else
constexpr bool kMode = false;
#endif
int a();
int b();
int f() {
    if (kMode) { return a(); } else { return b(); }
}
";
    let decl2 = Declared::none();
    let claim2 = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: nth_place_of(src_ifdef, "kMode", 2),
        assumed: vec![],
    };
    run_single("c++20", src_ifdef, move |c| match c.check_claim(&claim2, &decl2, None) {
        ClaimOutcome::Proved(p) => {
            assert!(
                p.config_deps.iter().any(|d| d.constant == "kMode"
                    && d.macro_name == "CFG_ENABLE"
                    && d.kind == ConfigDepKind::ConditionalDirective),
                "expected ConditionalDirective config dep for CFG_ENABLE, got {:?}",
                p.config_deps
            );
        }
        other => panic!("expected Proved with ConditionalDirective config_deps, got {other:?}"),
    });
}

#[test]
fn claim_not_evaluable_is_not_proved() {
    let src = r"
int f(int x) {
    int y = x + 1;
    return y;
}
";
    let decl = Declared::none();
    let place = place_of(src, "x + 1");
    let claim = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Signed(5)),
        place: place.clone(),
        assumed: vec![],
    };
    let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
    assert!(
        matches!(out, ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }),
        "not evaluable must NEVER be Finding or Proved, got {out:?}"
    );
}

// ===========================================================================
// WP-186 Fix Round 1 tests: W1–W5, M1, S1–S5, N2, N7 + adversarial variants
// ===========================================================================

fn place_in(file: &[u8], src: &str, needle: &str, n: usize) -> BytePlace {
    let mut start = 0usize;
    for i in 0..=n {
        let rel = src[start..]
            .find(needle)
            .unwrap_or_else(|| panic!("occurrence {i} of {needle:?} not found in:\n{src}"));
        let pos = start + rel;
        if i == n {
            return BytePlace::new(file, pos as u64, (pos + needle.len()) as u64);
        }
        start = pos + needle.len();
    }
    unreachable!()
}

fn root_decl(callee: &str, args: Vec<AssumedValue>, v: AssumedValue) -> RootAssumption {
    RootAssumption::new(RootShape::new(callee, args), v, "fr1 test")
}

fn root_site(
    place: BytePlace,
    callee: &str,
    args: Vec<AssumedValue>,
    value: AssumedValue,
) -> AssumedSite {
    AssumedSite { place, shape: RootShape::new(callee, args), value }
}

// ---------------------------------------------------------------------------
// W1: Template places and root sites inside templates MUST fail closed (`NotProved`)

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_w1_p18a_p18b_p18c_templates_not_proved() {
    // p18a: template pattern + multiple instantiations sharing one BytePlace.
    let src_a = "struct A { static constexpr bool value = true; };\n\
                 struct Bq { static constexpr bool value = false; };\n\
                 template <class T> bool f(bool y) { return T::value && y; }\n\
                 template <class T> int h() { if (T::value) return 1; return 2; }\n\
                 bool g(bool y) { return f<A>(y) && f<Bq>(y) && h<A>() && h<Bq>(); }\n";
    let decl_none = Declared::none();
    let claims_a = vec![
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: nth_place_of(src_a, "T::value", 0),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: nth_place_of(src_a, "T::value", 1),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(false),
            place: nth_place_of(src_a, "T::value", 1),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Constant(AssumedValue::Bool(true)),
            place: nth_place_of(src_a, "T::value", 0),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Constant(AssumedValue::Bool(false)),
            place: nth_place_of(src_a, "T::value", 0),
            assumed: vec![],
        },
    ];
    run_single("c++20", src_a, move |c| {
        for cl in &claims_a {
            let out = c.check_claim(cl, &decl_none, None);
            assert!(
                matches!(out, ClaimOutcome::NotProved { .. }),
                "p18a {:?} must be NotProved, got {out:?}",
                cl.kind
            );
        }
    });

    // p18b: reversed instantiation order (`f<Bq>` before `f<A>`).
    let src_b = "struct A { static constexpr bool value = true; };\n\
                 struct Bq { static constexpr bool value = false; };\n\
                 template <class T> bool f(bool y) { return T::value && y; }\n\
                 bool g(bool y) { return f<Bq>(y) && f<A>(y); }\n";
    let decl_none = Declared::none();
    let claims_b = vec![
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: nth_place_of(src_b, "T::value", 0),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Constant(AssumedValue::Bool(true)),
            place: nth_place_of(src_b, "T::value", 0),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Constant(AssumedValue::Bool(false)),
            place: nth_place_of(src_b, "T::value", 0),
            assumed: vec![],
        },
    ];
    run_single("c++20", src_b, move |c| {
        for cl in &claims_b {
            let out = c.check_claim(cl, &decl_none, None);
            assert!(
                matches!(out, ClaimOutcome::NotProved { .. }),
                "p18b {:?} must be NotProved, got {out:?}",
                cl.kind
            );
        }
    });

    // p18c: root site inside a template with argument depending on `T`.
    let src_c = "bool isOn(int);\n\
                 struct A { static constexpr int id = 7; };\n\
                 struct Bq { static constexpr int id = 8; };\n\
                 template <class T> int h() { if (isOn(T::id)) return 1; return 2; }\n\
                 int g() { return h<A>() + h<Bq>(); }\n";
    let decl_c = declared_with(vec![root_decl(
        "isOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p_c = nth_place_of(src_c, "isOn(T::id)", 0);
    let claim_c = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_c.clone(),
        assumed: vec![root_site(
            p_c,
            "isOn",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        )],
    };
    run_single("c++20", src_c, move |c| {
        assert!(
            c.find_root_sites(&decl_c).is_empty(),
            "p18c must NOT list a root site inside a template"
        );
        let out = c.check_claim(&claim_c, &decl_c, None);
        assert!(
            matches!(out, ClaimOutcome::NotProved { .. }),
            "p18c must be NotProved, got {out:?}"
        );
    });
}

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_w1_adversarial_template_variants() {
    let decl = Declared::none();

    // V-W1-1: uninstantiated template pattern with non-dependent `if (true)`.
    let src_uninst = "template <class T> int f() { if (true) return 1; return 2; }\n";
    let cl_uninst = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: place_of(src_uninst, "true"),
        assumed: vec![],
    };
    let d1 = decl.clone();
    run_single("c++20", src_uninst, move |c| {
        assert!(matches!(c.check_claim(&cl_uninst, &d1, None), ClaimOutcome::NotProved { .. }));
    });

    // V-W1-2: explicit full specialisation of function template.
    let src_explicit = "template <class T> int h() { return 0; }\n\
                        template <> int h<int>() { if (true) return 1; return 2; }\n";
    let cl_explicit = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: place_of(src_explicit, "true"),
        assumed: vec![],
    };
    let d2 = decl.clone();
    run_single("c++20", src_explicit, move |c| {
        assert!(matches!(c.check_claim(&cl_explicit, &d2, None), ClaimOutcome::NotProved { .. }));
    });

    // V-W1-3: class template partial specialisation member.
    let src_partial = "template <class T> struct Box { static int f() { return 0; } };\n\
                       template <class T> struct Box<T*> { static int f() { if (true) return 1; return 2; } };\n\
                       int u() { return Box<int*>::f(); }\n";
    let cl_partial = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: place_of(src_partial, "true"),
        assumed: vec![],
    };
    let d3 = decl.clone();
    run_single("c++20", src_partial, move |c| {
        assert!(matches!(c.check_claim(&cl_partial, &d3, None), ClaimOutcome::NotProved { .. }));
    });

    // V-W1-4: member template inside a non-template class + nested template.
    let src_member = "struct A { static constexpr bool v = true; };\n\
                      struct Bq { static constexpr bool v = false; };\n\
                      struct Host { template <class T> int m() { if (T::v) return 1; return 2; } };\n\
                      int u(Host& h) { return h.m<A>() + h.m<Bq>(); }\n";
    let cl_member = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src_member, "T::v"),
        assumed: vec![],
    };
    let d4 = decl.clone();
    run_single("c++20", src_member, move |c| {
        assert!(matches!(c.check_claim(&cl_member, &d4, None), ClaimOutcome::NotProved { .. }));
    });

    // V-W1-5: generic lambda inside a non-template function.
    let src_glam = "int u() {\n\
                        auto lam = [](auto x) { if (sizeof(x) == 4) return 1; return 2; };\n\
                        return lam(1) + lam((char)1);\n\
                    }\n";
    let cl_glam = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src_glam, "sizeof(x) == 4"),
        assumed: vec![],
    };
    let d5 = decl.clone();
    run_single("c++20", src_glam, move |c| {
        assert!(matches!(c.check_claim(&cl_glam, &d5, None), ClaimOutcome::NotProved { .. }));
    });

    // V-W1-6: template in `#include`d header instantiated in main TU.
    let hdr = "template <class T> int h_inc() { if (T::v) return 1; return 2; }\n";
    let main_src = "#include \"tmpl.h\"\n\
                    struct A { static constexpr bool v = true; };\n\
                    struct Bq { static constexpr bool v = false; };\n\
                    int u() { return h_inc<A>() + h_inc<Bq>(); }\n";
    let cl_hdr = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_in(b"tmpl.h", hdr, "T::v", 0),
        assumed: vec![],
    };
    let d6 = decl.clone();
    run_files(
        "c++20",
        &[("tmpl.h", hdr), ("t.cpp", main_src)],
        "t.cpp",
        &Extra::default(),
        move |c| {
            assert!(matches!(c.check_claim(&cl_hdr, &d6, None), ClaimOutcome::NotProved { .. }));
        },
    );

    // V-W1-7: macro expansion inside template.
    let src_macro = "#define COND T::v\n\
                     struct A { static constexpr bool v = true; };\n\
                     struct Bq { static constexpr bool v = false; };\n\
                     template <class T> int hm() { if (COND) return 1; return 2; }\n\
                     int u() { return hm<A>() + hm<Bq>(); }\n";
    let cl_macro = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: nth_place_of(src_macro, "COND", 1),
        assumed: vec![],
    };
    let d7 = decl.clone();
    run_single("c++20", src_macro, move |c| {
        assert!(matches!(c.check_claim(&cl_macro, &d7, None), ClaimOutcome::NotProved { .. }));
    });

    // V-W1-8: `same_value` inside a template.
    let pre = "template <class T> int sv() { return 5; }\nint u() { return sv<int>(); }\n";
    let post = "constexpr int k5 = 5;\ntemplate <class T> int sv() { return k5; }\nint u() { return sv<int>(); }\n";
    let cl_sv = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "k5", 1) },
        place: place_of(pre, "5"),
        assumed: vec![],
    };
    let d8 = decl;
    run_pair("c++20", pre, post, move |pre_c, post_c| {
        assert!(matches!(
            pre_c.check_claim(&cl_sv, &d8, Some(post_c)),
            ClaimOutcome::NotProved { .. }
        ));
    });
}

// ---------------------------------------------------------------------------
// W2 + S2: Root value typed by matched CallExpr return type + range/kind checks

#[test]
fn fr1_w2_p01_root_value_typed_by_call_not_outer_cast() {
    let src = "int level(int);\n\
               int f() {\n\
                 if (level(1)) return 1;\n\
                 return 0;\n\
               }\n\
               int g() {\n\
                 if ((level(1))) return 1;\n\
                 return 0;\n\
               }\n\
               int h() {\n\
                 if (((level(1)))) return 1;\n\
                 return 0;\n\
               }\n";
    let decl = declared_with(vec![root_decl(
        "level",
        vec![AssumedValue::Signed(1)],
        AssumedValue::Signed(2),
    )]);
    let p0 = nth_place_of(src, "level(1)", 0);
    let p1 = nth_place_of(src, "level(1)", 1);
    // Note: occurrence 0 of "(level(1))" is `f()`'s `if (...)` parens;
    // occurrence 1 is `g()`'s inner `ParenExpr` `(level(1))`!
    let p1p = nth_place_of(src, "(level(1))", 1);
    let p2 = nth_place_of(src, "level(1)", 2);
    // Occurrence 0 of "((level(1)))" includes `g()`'s `if (...)` parens;
    // occurrence 1 is `h()`'s outer `ParenExpr` `((level(1)))`!
    let p2pp = nth_place_of(src, "((level(1)))", 1);

    let s0 = root_site(p0.clone(), "level", vec![AssumedValue::Signed(1)], AssumedValue::Signed(2));
    let s1 = root_site(p1.clone(), "level", vec![AssumedValue::Signed(1)], AssumedValue::Signed(2));
    let s2 = root_site(p2.clone(), "level", vec![AssumedValue::Signed(1)], AssumedValue::Signed(2));

    let c_f_false = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: p0.clone(),
        assumed: vec![s0.clone()],
    };
    let c_f_true = TypedClaim { kind: ClaimKind::Decided(true), place: p0, assumed: vec![s0] };
    let c_g_paren_true = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p1p.clone(),
        assumed: vec![s1.clone()],
    };
    let c_g_paren_false =
        TypedClaim { kind: ClaimKind::Decided(false), place: p1p, assumed: vec![s1.clone()] };
    let c_g_inner_true =
        TypedClaim { kind: ClaimKind::Decided(true), place: p1, assumed: vec![s1] };
    let c_h_dbl_true = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p2pp.clone(),
        assumed: vec![s2.clone()],
    };
    let c_h_dbl_false =
        TypedClaim { kind: ClaimKind::Decided(false), place: p2pp, assumed: vec![s2] };

    run_single("c++20", src, move |c| {
        let roots = c.find_root_sites(&decl);
        assert_eq!(roots.len(), 3);
        assert!(roots.iter().all(|r| r.expr_id != 0), "RootSiteReport must carry CallExpr ExprId");

        // `level(1) == 2` converts to `bool(true)`, so `decided(false)` MUST be a Finding!
        assert!(
            matches!(
                c.check_claim(&c_f_false, &decl, None),
                ClaimOutcome::Finding { reason: FindingReason::ValueMismatch { .. }, .. }
            ),
            "p01 decided(false) must be Finding(ValueMismatch)"
        );
        assert!(matches!(c.check_claim(&c_f_true, &decl, None), ClaimOutcome::Proved(_)));
        assert!(matches!(c.check_claim(&c_g_paren_true, &decl, None), ClaimOutcome::Proved(_)));
        assert!(matches!(
            c.check_claim(&c_g_paren_false, &decl, None),
            ClaimOutcome::Finding { reason: FindingReason::ValueMismatch { .. }, .. }
        ));
        assert!(matches!(c.check_claim(&c_g_inner_true, &decl, None), ClaimOutcome::Proved(_)));
        assert!(matches!(c.check_claim(&c_h_dbl_true, &decl, None), ClaimOutcome::Proved(_)));
        assert!(matches!(
            c.check_claim(&c_h_dbl_false, &decl, None),
            ClaimOutcome::Finding { reason: FindingReason::ValueMismatch { .. }, .. }
        ));
    });
}

#[test]
fn fr1_w2_s2_root_value_range_and_kind_validation() {
    let src = "int ret_int();\n\
               unsigned char ret_uchar();\n\
               signed char ret_schar();\n\
               unsigned int ret_uint();\n\
               bool ret_bool();\n\
               double ret_double();\n\
               int f() {\n\
                 if (ret_int()) return 1;\n\
                 if (ret_uchar()) return 2;\n\
                 if (ret_schar()) return 3;\n\
                 if (ret_uint()) return 4;\n\
                 if (ret_bool()) return 5;\n\
                 if (ret_double()) return 6;\n\
                 return 0;\n\
               }\n";

    let bad_cases: Vec<(&str, AssumedValue)> = vec![
        // Wrong kind: float for int callee
        (
            "ret_int",
            AssumedValue::Float {
                format: FloatFormatTag::Double,
                bits: u128::from(1.0f64.to_bits()),
            },
        ),
        // Wrong kind: bool for int callee
        ("ret_int", AssumedValue::Bool(true)),
        // Out of range: 300 for unsigned char [0..255]
        ("ret_uchar", AssumedValue::Signed(300)),
        // Out of range: -1 for unsigned char
        ("ret_uchar", AssumedValue::Signed(-1)),
        // Out of range: 128 for signed char [-128..127]
        ("ret_schar", AssumedValue::Signed(128)),
        // Out of range: -1 for unsigned int
        ("ret_uint", AssumedValue::Signed(-1)),
        // Wrong kind: Signed(2) for bool callee
        ("ret_bool", AssumedValue::Signed(2)),
        // Wrong float format: single-precision float for double callee
        (
            "ret_double",
            AssumedValue::Float {
                format: FloatFormatTag::Float,
                bits: u128::from(1.0f32.to_bits()),
            },
        ),
    ];

    for (callee, val) in bad_cases {
        let needle = format!("{callee}()");
        let place = nth_place_of(src, &needle, 1);
        let decl = declared_with(vec![root_decl(callee, vec![], val.clone())]);
        let claim = TypedClaim {
            kind: ClaimKind::Decided(true),
            place: place.clone(),
            assumed: vec![root_site(place, callee, vec![], val.clone())],
        };
        let out = run_single("c++20", src, move |c| c.check_claim(&claim, &decl, None));
        assert!(
            matches!(
                out,
                ClaimOutcome::Finding { reason: FindingReason::InvalidRootValue { .. }, .. }
            ),
            "expected Finding(InvalidRootValue) for {callee}={val:?}, got {out:?}"
        );
    }

    // Valid in-range unsigned char value `200` (even -> bit 0 is 0, must NOT be truncated to bool 0!).
    let p_uc = nth_place_of(src, "ret_uchar()", 1);
    let decl_ok = declared_with(vec![root_decl("ret_uchar", vec![], AssumedValue::Signed(200))]);
    let cl_ok = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_uc.clone(),
        assumed: vec![root_site(p_uc, "ret_uchar", vec![], AssumedValue::Signed(200))],
    };
    let out_ok = run_single("c++20", src, move |c| c.check_claim(&cl_ok, &decl_ok, None));
    assert!(matches!(out_ok, ClaimOutcome::Proved(_)), "got {out_ok:?}");
}

#[test]
fn fr1_w2_adversarial_variants() {
    // V-W2-1 & V-W2-2 & V-W2-3 & V-W2-4: `#include`d declaration, nested casts,
    // both operand orders in `neutral`, and negative signed char `-2` -> bool true.
    let hdr = "int level(int);\nsigned char neg_byte();\n";
    let main_src = "#include \"api.h\"\n\
                    int f(bool y) {\n\
                      if (static_cast<bool>((level(1)))) return 1;\n\
                      bool a = level(1) && y;\n\
                      bool b = y && level(1);\n\
                      if (neg_byte()) return 2;\n\
                      if (neg_byte() == -2) return 3;\n\
                      return (a && b) ? 4 : 5;\n\
                    }\n";
    let decl = declared_with(vec![
        root_decl("level", vec![AssumedValue::Signed(1)], AssumedValue::Signed(2)),
        root_decl("neg_byte", vec![], AssumedValue::Signed(-2)),
    ]);
    let p_cast = place_in(b"t.cpp", main_src, "static_cast<bool>((level(1)))", 0);
    let p_l0 = place_in(b"t.cpp", main_src, "level(1)", 0);
    let p_l1 = place_in(b"t.cpp", main_src, "level(1)", 1);
    let p_l2 = place_in(b"t.cpp", main_src, "level(1)", 2);
    let p_nb0 = place_in(b"t.cpp", main_src, "neg_byte()", 0);
    let p_nb1 = place_in(b"t.cpp", main_src, "neg_byte()", 1);
    let p_nbeq = place_in(b"t.cpp", main_src, "neg_byte() == -2", 0);

    let c1 = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_cast,
        assumed: vec![root_site(
            p_l0,
            "level",
            vec![AssumedValue::Signed(1)],
            AssumedValue::Signed(2),
        )],
    };
    let c2 = TypedClaim {
        kind: ClaimKind::Neutral(LogicalOp::And),
        place: p_l1.clone(),
        assumed: vec![root_site(
            p_l1,
            "level",
            vec![AssumedValue::Signed(1)],
            AssumedValue::Signed(2),
        )],
    };
    let c3 = TypedClaim {
        kind: ClaimKind::Neutral(LogicalOp::And),
        place: p_l2.clone(),
        assumed: vec![root_site(
            p_l2,
            "level",
            vec![AssumedValue::Signed(1)],
            AssumedValue::Signed(2),
        )],
    };
    let c4 = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_nb0.clone(),
        assumed: vec![root_site(p_nb0, "neg_byte", vec![], AssumedValue::Signed(-2))],
    };
    let c5 = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_nbeq,
        assumed: vec![root_site(p_nb1, "neg_byte", vec![], AssumedValue::Signed(-2))],
    };
    run_files(
        "c++20",
        &[("api.h", hdr), ("t.cpp", main_src)],
        "t.cpp",
        &Extra::default(),
        move |c| {
            for (idx, cl) in [c1, c2, c3, c4, c5].iter().enumerate() {
                assert!(
                    matches!(c.check_claim(cl, &decl, None), ClaimOutcome::Proved(_)),
                    "V-W2 case {idx} expected Proved"
                );
            }
        },
    );

    // V-W2-5: root call inside macro expansion -> refused as MacroInDroppedExtent.
    let src_mac =
        "#define LVL level(1)\nint level(int);\nint f() { if (LVL) return 1; return 0; }\n";
    let decl_m = declared_with(vec![root_decl(
        "level",
        vec![AssumedValue::Signed(1)],
        AssumedValue::Signed(2),
    )]);
    let p_m = nth_place_of(src_mac, "LVL", 1);
    let cl_m = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_m.clone(),
        assumed: vec![root_site(
            p_m,
            "level",
            vec![AssumedValue::Signed(1)],
            AssumedValue::Signed(2),
        )],
    };
    run_single("c++20", src_mac, move |c| {
        let out = c.check_claim(&cl_m, &decl_m, None);
        assert!(
            !matches!(out, ClaimOutcome::Proved(_)),
            "macro-expanded root must never be Proved, got {out:?}"
        );
    });
}

// ---------------------------------------------------------------------------
// W3 + S4: Ambiguous root callees, virtual dispatch, and negative root tests (kills R1–R3)

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_w3_p02_p18d_ambiguous_callees_and_virtual_dispatch() {
    // Exact p02 probe from review-probes/wp186/probes/zz_probe.rs
    let src_p02 = "bool isOn(int);\n\
                   bool isOn(long);\n\
                   namespace { bool isOn(short); }\n\
                   template <class T> bool tOn(int);\n\
                   struct A; struct Bb;\n\
                   template <class T> struct Sw { static bool on(int); };\n\
                   namespace ns { bool nsOn(int); }\n\
                   namespace other { using ns::nsOn; }\n\
                   struct Base { virtual bool von(int); };\n\
                   bool f(Base& b) {\n\
                     return isOn(7) && isOn(7L) && isOn((short)7) && tOn<A>(7) && tOn<Bb>(7) \
                            && Sw<int>::on(7) && Sw<long>::on(7) && other::nsOn(7) && b.von(7);\n\
                   }\n";
    let decl_p02 = declared_with(vec![
        root_decl("isOn", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
        root_decl("tOn", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
        root_decl("Sw::on", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
        root_decl("ns::nsOn", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
        root_decl("other::nsOn", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
        root_decl("Base::von", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
    ]);
    let p_using = place_of(src_p02, "other::nsOn(7)");
    let p_virt_on = place_of(src_p02, "b.von(7)");
    let p_tmpl_on = place_of(src_p02, "tOn<A>(7)");
    let p_sw = place_of(src_p02, "Sw<int>::on(7)");
    run_single("c++20", src_p02, move |c| {
        let roots = c.find_root_sites(&decl_p02);
        // ONLY `other::nsOn(7)` (resolving to unique `ns::nsOn`) is a valid root site!
        assert_eq!(roots.len(), 1, "expected ONLY other::nsOn(7), got {roots:?}");
        assert_eq!(roots[0].place, p_using);
        assert_eq!(roots[0].shape.callee, "ns::nsOn");

        // Virtual call `b.von(7)` MUST be rejected as AssumedSiteNotARoot!
        let cl_virt_on = TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: p_virt_on.clone(),
            assumed: vec![root_site(
                p_virt_on,
                "Base::von",
                vec![AssumedValue::Signed(7)],
                AssumedValue::Bool(true),
            )],
        };
        assert!(matches!(
            c.check_claim(&cl_virt_on, &decl_p02, None),
            ClaimOutcome::Finding { reason: FindingReason::AssumedSiteNotARoot { .. }, .. }
        ));

        // Template specialisations `tOn` and member template `Sw::on` -> AmbiguousRootCallee!
        let cl_tmpl_on = TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: p_tmpl_on.clone(),
            assumed: vec![root_site(
                p_tmpl_on,
                "tOn",
                vec![AssumedValue::Signed(7)],
                AssumedValue::Bool(true),
            )],
        };
        assert!(matches!(
            c.check_claim(&cl_tmpl_on, &decl_p02, None),
            ClaimOutcome::Finding { reason: FindingReason::AmbiguousRootCallee { .. }, .. }
        ));

        let cl_sw = TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: p_sw.clone(),
            assumed: vec![root_site(
                p_sw,
                "Sw::on",
                vec![AssumedValue::Signed(7)],
                AssumedValue::Bool(true),
            )],
        };
        assert!(matches!(
            c.check_claim(&cl_sw, &decl_p02, None),
            ClaimOutcome::Finding { reason: FindingReason::AmbiguousRootCallee { .. }, .. }
        ));
    });

    // Exact p18d probe: `bool isOn(int); bool isOn(long);` with `if (isOn(7L))` -> AmbiguousRootCallee!
    let src_p18d = "bool isOn(int);\n\
                    bool isOn(long);\n\
                    int g() { if (isOn(7L)) return 1; return 2; }\n";
    let decl_p18d = declared_with(vec![root_decl(
        "isOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p_18d = place_of(src_p18d, "isOn(7L)");
    let cl_18d = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_18d.clone(),
        assumed: vec![root_site(
            p_18d,
            "isOn",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        )],
    };
    let out_18d = run_single("c++20", src_p18d, move |c| c.check_claim(&cl_18d, &decl_p18d, None));
    assert!(
        matches!(
            out_18d,
            ClaimOutcome::Finding {
                reason: FindingReason::AmbiguousRootCallee { ref callee, count: 2 },
                ..
            } if callee == "isOn"
        ),
        "p18d must be Finding(AmbiguousRootCallee), got {out_18d:?}"
    );
}

#[test]
fn fr1_w3_s4_negative_root_matching_kills_r1_r2_r3() {
    // Kills R1 (wrong arity) & R2 (wrong argument value).
    let src_r1_r2 = "bool flag_one(int id);\n\
                     bool flag_two(int a, int b);\n\
                     int f() {\n\
                       if (flag_one(8)) return 1;\n\
                       if (flag_two(7, 9)) return 2;\n\
                       return 0;\n\
                     }\n";
    let decl_r1_r2 = declared_with(vec![
        root_decl("flag_one", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
        root_decl("flag_two", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
    ]);
    let p_wrong_val = place_of(src_r1_r2, "flag_one(8)");
    let p_wrong_arity = place_of(src_r1_r2, "flag_two(7, 9)");
    run_single("c++20", src_r1_r2, move |c| {
        assert!(
            c.find_root_sites(&decl_r1_r2).is_empty(),
            "wrong arg value and wrong arity must produce 0 root sites"
        );
        // R2: wrong argument value (8 != 7)
        let cl_r2 = TypedClaim {
            kind: ClaimKind::Decided(true),
            place: p_wrong_val.clone(),
            assumed: vec![root_site(
                p_wrong_val,
                "flag_one",
                vec![AssumedValue::Signed(7)],
                AssumedValue::Bool(true),
            )],
        };
        assert!(matches!(
            c.check_claim(&cl_r2, &decl_r1_r2, None),
            ClaimOutcome::Finding { reason: FindingReason::AssumedSiteNotARoot { .. }, .. }
        ));
        // R1: wrong arity (2 args vs 1 arg)
        let cl_r1 = TypedClaim {
            kind: ClaimKind::Decided(true),
            place: p_wrong_arity.clone(),
            assumed: vec![root_site(
                p_wrong_arity,
                "flag_two",
                vec![AssumedValue::Signed(7)],
                AssumedValue::Bool(true),
            )],
        };
        assert!(matches!(
            c.check_claim(&cl_r1, &decl_r1_r2, None),
            ClaimOutcome::Finding { reason: FindingReason::AssumedSiteNotARoot { .. }, .. }
        ));
    });

    // Kills R3 (same unqualified name in a different namespace).
    let src_r3 = "namespace ns_a { bool isOn(int id); }\n\
                  namespace ns_b { bool isOn(int id); }\n\
                  int f() {\n\
                    if (ns_b::isOn(7)) return 1;\n\
                    return 0;\n\
                  }\n";
    let decl_r3 = declared_with(vec![root_decl(
        "ns_a::isOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p_r3 = place_of(src_r3, "ns_b::isOn(7)");
    run_single("c++20", src_r3, move |c| {
        assert!(
            c.find_root_sites(&decl_r3).is_empty(),
            "ns_b::isOn must NOT match root shape ns_a::isOn"
        );
        let cl_r3 = TypedClaim {
            kind: ClaimKind::Decided(true),
            place: p_r3.clone(),
            assumed: vec![root_site(
                p_r3,
                "ns_a::isOn",
                vec![AssumedValue::Signed(7)],
                AssumedValue::Bool(true),
            )],
        };
        assert!(matches!(
            c.check_claim(&cl_r3, &decl_r3, None),
            ClaimOutcome::Finding { reason: FindingReason::AssumedSiteNotARoot { .. }, .. }
        ));
    });
}

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_w3_adversarial_variants() {
    // V-W3-1: overload split across `#include`d header and main TU (both orders).
    let hdr = "bool isOn(int);\n";
    let main_src =
        "#include \"over.h\"\nbool isOn(long);\nint f() { if (isOn(7)) return 1; return 0; }\n";
    let decl = declared_with(vec![root_decl(
        "isOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p = place_in(b"t.cpp", main_src, "isOn(7)", 0);
    let cl = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p.clone(),
        assumed: vec![root_site(
            p,
            "isOn",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        )],
    };
    let d1 = decl.clone();
    run_files(
        "c++20",
        &[("over.h", hdr), ("t.cpp", main_src)],
        "t.cpp",
        &Extra::default(),
        move |c| {
            assert!(matches!(
                c.check_claim(&cl, &d1, None),
                ClaimOutcome::Finding { reason: FindingReason::AmbiguousRootCallee { .. }, .. }
            ));
        },
    );

    // V-W3-2: anonymous namespace alone is NOT a root site; with global -> AmbiguousRootCallee.
    let src_anon_only =
        "namespace { bool secret(int); }\nint f() { if (secret(7)) return 1; return 0; }\n";
    let decl_anon = declared_with(vec![root_decl(
        "secret",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p_a = place_of(src_anon_only, "secret(7)");
    let cl_a = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_a.clone(),
        assumed: vec![root_site(
            p_a,
            "secret",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        )],
    };
    run_single("c++20", src_anon_only, move |c| {
        assert!(c.find_root_sites(&decl_anon).is_empty());
        assert!(matches!(
            c.check_claim(&cl_a, &decl_anon, None),
            ClaimOutcome::Finding { reason: FindingReason::AssumedSiteNotARoot { .. }, .. }
        ));
    });

    let src_anon_and_glob_rev = "bool isOn(int);\nnamespace { bool isOn(short); }\nint f() { if (isOn(7)) return 1; return 0; }\n";
    let p_agr = place_of(src_anon_and_glob_rev, "isOn(7)");
    let cl_agr = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_agr.clone(),
        assumed: vec![root_site(
            p_agr,
            "isOn",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        )],
    };
    let d2_rev = decl.clone();
    run_single("c++20", src_anon_and_glob_rev, move |c| {
        assert!(matches!(
            c.check_claim(&cl_agr, &d2_rev, None),
            ClaimOutcome::Finding { reason: FindingReason::AmbiguousRootCallee { .. }, .. }
        ));
    });

    let src_anon_and_glob = "namespace { bool isOn(short); }\nbool isOn(int);\nint f() { if (isOn(7)) return 1; return 0; }\n";
    let p_ag = place_of(src_anon_and_glob, "isOn(7)");
    let cl_ag = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_ag.clone(),
        assumed: vec![root_site(
            p_ag,
            "isOn",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        )],
    };
    let d2 = decl;
    run_single("c++20", src_anon_and_glob, move |c| {
        assert!(matches!(
            c.check_claim(&cl_ag, &d2, None),
            ClaimOutcome::Finding { reason: FindingReason::AmbiguousRootCallee { .. }, .. }
        ));
    });

    // V-W3-3 (changed in FR2, W8): qualified lookup of `ns::flag` finds both
    // `ns::v1::flag(int)` (inline namespace) and `ns::flag(long)`, so the root
    // name means more than one function: AmbiguousRootCallee. The inline
    // member named exactly (`ns::v1::flag`) is unique and its site is Proved
    // below.
    let src_inl = "namespace ns { inline namespace v1 { bool flag(int); } bool flag(long); }\n\
                   int f() { if (ns::flag(7L)) return 1; return 0; }\n";
    let decl_inl = declared_with(vec![root_decl(
        "ns::flag",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p_inl = place_of(src_inl, "ns::flag(7L)");
    let cl_inl = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_inl.clone(),
        assumed: vec![root_site(
            p_inl,
            "ns::flag",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        )],
    };
    run_single("c++20", src_inl, move |c| {
        let out = c.check_claim(&cl_inl, &decl_inl, None);
        assert!(
            matches!(
                out,
                ClaimOutcome::Finding { reason: FindingReason::AmbiguousRootCallee { .. }, .. }
            ),
            "{out:?}"
        );
    });
    let src_inl2 = "namespace ns { inline namespace v1 { bool flag(int); } bool flag(long); }\n\
                    int f() { if (ns::flag(7)) return 1; return 0; }\n";
    let decl_inl2 = declared_with(vec![root_decl(
        "ns::v1::flag",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p_inl2 = place_of(src_inl2, "ns::flag(7)");
    let cl_inl2 = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_inl2.clone(),
        assumed: vec![root_site(
            p_inl2,
            "ns::v1::flag",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        )],
    };
    run_single("c++20", src_inl2, move |c| {
        let out = c.check_claim(&cl_inl2, &decl_inl2, None);
        assert!(matches!(out, ClaimOutcome::Proved(_)), "{out:?}");
    });

    // V-W3-4: virtual dispatch vs non-virtual dispatch (pointer/ref refused;
    // qualified `b.Base::von(7)`, `final` class, `final` method, concrete value allowed).
    let src_virt = "struct Base { virtual bool von(int); };\n\
                    struct FinalCls final : Base { bool von(int) override; };\n\
                    struct FinalMeth : Base { bool von(int) final; };\n\
                    bool test_virt(Base& br, Base* bp, FinalCls& fc, FinalMeth& fm, Base val) {\n\
                      return br.von(7) && bp->von(7) && br.Base::von(7) \
                             && fc.von(7) && fm.von(7) && val.von(7);\n\
                    }\n";
    let decl_virt = declared_with(vec![
        root_decl("Base::von", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
        root_decl("FinalCls::von", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
        root_decl("FinalMeth::von", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
    ]);
    let p_base_ref = place_of(src_virt, "br.von(7)");
    let p_base_ptr = place_of(src_virt, "bp->von(7)");
    let p_qual = place_of(src_virt, "br.Base::von(7)");
    let p_final_cls = place_of(src_virt, "fc.von(7)");
    let p_final_meth = place_of(src_virt, "fm.von(7)");
    let p_val = place_of(src_virt, "val.von(7)");
    run_single("c++20", src_virt, move |c| {
        let roots = c.find_root_sites(&decl_virt);
        let places: Vec<BytePlace> = roots.iter().map(|r| r.place.clone()).collect();
        assert!(!places.contains(&p_base_ref), "Base& virtual call must NOT be a root");
        assert!(!places.contains(&p_base_ptr), "Base* virtual call must NOT be a root");
        assert!(places.contains(&p_qual), "qualified Base::von call IS static");
        assert!(places.contains(&p_final_cls), "final class call IS static");
        assert!(places.contains(&p_final_meth), "final method call IS static");
        assert!(places.contains(&p_val), "value receiver call IS static");
    });

    // V-W3-5: redeclaration of ONE canonical function is NOT ambiguous.
    let src_redecl = "bool ok(int);\nbool ok(int);\nint f() { if (ok(7)) return 1; return 0; }\n";
    let decl_redecl = declared_with(vec![root_decl(
        "ok",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p_ok = place_of(src_redecl, "ok(7)");
    let cl_ok = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_ok.clone(),
        assumed: vec![root_site(
            p_ok,
            "ok",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        )],
    };
    run_single("c++20", src_redecl, move |c| {
        assert!(matches!(c.check_claim(&cl_ok, &decl_redecl, None), ClaimOutcome::Proved(_)));
    });

    // V-W3-6: single instantiation of function template still ambiguous (pattern + spec = 2).
    let src_single_tmpl =
        "template <class T> bool tOn(int);\nint f() { if (tOn<int>(7)) return 1; return 0; }\n";
    let decl_st = declared_with(vec![root_decl(
        "tOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p_st = place_of(src_single_tmpl, "tOn<int>(7)");
    let cl_st = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: p_st.clone(),
        assumed: vec![root_site(
            p_st,
            "tOn",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        )],
    };
    run_single("c++20", src_single_tmpl, move |c| {
        assert!(matches!(
            c.check_claim(&cl_st, &decl_st, None),
            ClaimOutcome::Finding { reason: FindingReason::AmbiguousRootCallee { .. }, .. }
        ));
    });
}

// ---------------------------------------------------------------------------
// W4 (N6): FENV_ACCESS ON, -frounding-math, strict FP, FLT_EVAL_METHOD != 0

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_w4_p08_fenv_rounding_strict_fp_and_flt_eval_method() {
    let decl = Declared::none();

    // Exact p08 probe: `#pragma STDC FENV_ACCESS ON`
    let src_p08 = "#pragma STDC FENV_ACCESS ON\n\
                   bool f() { return 1.0 / 3.0 == 0.3333333333333333; }\n";
    let cl_p08 = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src_p08, "1.0 / 3.0 == 0.3333333333333333"),
        assumed: vec![],
    };
    let d = decl.clone();
    run_single("c++20", src_p08, move |c| {
        assert!(
            matches!(
                c.check_claim(&cl_p08, &d, None),
                ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
            ),
            "p08 FENV_ACCESS ON must be NotProved(NotEvaluable)"
        );
    });

    // Directed `#pragma STDC FENV_ROUND FE_UPWARD`
    let src_fround = "bool f() {\n\
                      #pragma STDC FENV_ROUND FE_UPWARD\n\
                        return 1.0 / 3.0 == 0.3333333333333333;\n\
                      }\n";
    let cl_fround = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(false)),
        place: place_of(src_fround, "1.0 / 3.0 == 0.3333333333333333"),
        assumed: vec![],
    };
    let d = decl.clone();
    run_single("c++20", src_fround, move |c| {
        assert!(matches!(
            c.check_claim(&cl_fround, &d, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
        ));
    });

    // Command-line FP flags: -frounding-math, -ftrapping-math,
    // -ffp-exception-behavior=strict, -ffp-exception-behavior=maytrap,
    // -ffp-eval-method=double, -ffp-eval-method=extended.
    let src_plain = "bool f() { return 1.0 / 3.0 == 0.3333333333333333; }\n\
                     bool g() { return 1 + 2 == 3; }\n";
    for flag in [
        "-frounding-math",
        "-ftrapping-math",
        "-ffp-exception-behavior=strict",
        "-ffp-exception-behavior=maytrap",
        "-ffp-eval-method=double",
        "-ffp-eval-method=extended",
    ] {
        let extra = Extra { args: &[flag], target: None };
        let cl_fp = TypedClaim {
            kind: ClaimKind::Constant(AssumedValue::Bool(true)),
            place: place_of(src_plain, "1.0 / 3.0 == 0.3333333333333333"),
            assumed: vec![],
        };
        let cl_int = TypedClaim {
            kind: ClaimKind::Constant(AssumedValue::Bool(true)),
            place: place_of(src_plain, "1 + 2 == 3"),
            assumed: vec![],
        };
        let d = decl.clone();
        run_single_extra("c++20", src_plain, &extra, move |c| {
            let out = c.check_claim(&cl_fp, &d, None);
            assert!(
                matches!(
                    out,
                    ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
                ),
                "FP op under {flag} must be NotProved(NotEvaluable), got {out:?}"
            );
            // Integer operations unaffected by FP flags!
            assert!(
                matches!(c.check_claim(&cl_int, &d, None), ClaimOutcome::Proved(_)),
                "integer op under {flag} should still be Proved"
            );
        });
    }

    // Target FLT_EVAL_METHOD != 0 (via ClaimUnit::with_flt_eval_method).
    for eval_method in [1, 2] {
        let snippet =
            Snippet { files: &[("t.cpp", src_plain)], main: "t.cpp", include: &[], std: "c++20" };
        let cl_fp = TypedClaim {
            kind: ClaimKind::Constant(AssumedValue::Bool(true)),
            place: place_of(src_plain, "1.0 / 3.0 == 0.3333333333333333"),
            assumed: vec![],
        };
        let d = decl.clone();
        parse_with_pp_record(&snippet, &Extra::default(), move |parsed| {
            assert_eq!(parsed.errors, 0);
            let mut c =
                Checker::new(ClaimUnit::from_parsed(parsed).with_flt_eval_method(eval_method));
            let out = c.check_claim(&cl_fp, &d, None);
            assert!(
                matches!(
                    out,
                    ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
                ),
                "FLT_EVAL_METHOD={eval_method} must refuse FP op, got {out:?}"
            );
        })
        .unwrap();
    }

    // Control: default FP environment still folds `0.1 + 0.2 == 0.3` -> `false`.
    let src_ctrl = "bool f() { return 0.1 + 0.2 == 0.3; }\n";
    let cl_ctrl = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(false)),
        place: place_of(src_ctrl, "0.1 + 0.2 == 0.3"),
        assumed: vec![],
    };
    run_single("c++20", src_ctrl, move |c| {
        assert!(matches!(c.check_claim(&cl_ctrl, &decl, None), ClaimOutcome::Proved(_)));
    });
}

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_w4_adversarial_fp_variants() {
    let decl = Declared::none();

    // V-W4-1: `#pragma STDC FENV_ACCESS ON` inside an `#include`d header.
    let hdr = "#pragma STDC FENV_ACCESS ON\n";
    let main_src = "#include \"fp.h\"\nbool f() { return 1.0 / 3.0 == 0.3333333333333333; }\n";
    let cl = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_in(b"t.cpp", main_src, "1.0 / 3.0 == 0.3333333333333333", 0),
        assumed: vec![],
    };
    let d1 = decl.clone();
    run_files(
        "c++20",
        &[("fp.h", hdr), ("t.cpp", main_src)],
        "t.cpp",
        &Extra::default(),
        move |c| {
            assert!(matches!(
                c.check_claim(&cl, &d1, None),
                ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
            ));
        },
    );

    // V-W4-2: nested block `#pragma STDC FENV_ACCESS ON`.
    let src_nested = "bool f() {\n  {\n#pragma STDC FENV_ACCESS ON\n    return 1.0 / 3.0 == 0.3333333333333333;\n  }\n}\n";
    let cl_nested = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src_nested, "1.0 / 3.0 == 0.3333333333333333"),
        assumed: vec![],
    };
    let d2 = decl.clone();
    run_single("c++20", src_nested, move |c| {
        assert!(matches!(
            c.check_claim(&cl_nested, &d2, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
        ));
    });

    // V-W4-3: `_Pragma("STDC FENV_ACCESS ON")` via macro.
    let src_p_mac = "#define ENABLE_FENV _Pragma(\"STDC FENV_ACCESS ON\")\n\
                     ENABLE_FENV\n\
                     bool f() { return 1.0 / 3.0 == 0.3333333333333333; }\n";
    let cl_p_mac = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src_p_mac, "1.0 / 3.0 == 0.3333333333333333"),
        assumed: vec![],
    };
    let d3 = decl.clone();
    run_single("c++20", src_p_mac, move |c| {
        assert!(matches!(
            c.check_claim(&cl_p_mac, &d3, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
        ));
    });

    // V-W4-4: namespace-scope global variable initialiser under file-scope FENV_ACCESS ON (no CompoundStmt!).
    let src_glob = "#pragma STDC FENV_ACCESS ON\n\
                    bool g = (1.0 / 3.0 == 0.3333333333333333);\n";
    let cl_glob = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src_glob, "1.0 / 3.0 == 0.3333333333333333"),
        assumed: vec![],
    };
    let d4 = decl.clone();
    run_single("c++20", src_glob, move |c| {
        assert!(matches!(
            c.check_claim(&cl_glob, &d4, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
        ));
    });

    // V-W4-5: `#pragma clang fp exceptions(strict)` and `#pragma clang fp eval_method(double)` inside block.
    let src_clang_fp = "bool f1() {\n#pragma clang fp exceptions(strict)\n  return 1.0 / 3.0 == 0.3333333333333333;\n}\n\
                        bool f2() {\n#pragma clang fp eval_method(double)\n  return 1.0f / 3.0f == 0.33333334f;\n}\n";
    let cl_cf1 = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src_clang_fp, "1.0 / 3.0 == 0.3333333333333333"),
        assumed: vec![],
    };
    let cl_cf2 = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src_clang_fp, "1.0f / 3.0f == 0.33333334f"),
        assumed: vec![],
    };
    let d5 = decl.clone();
    run_single("c++20", src_clang_fp, move |c| {
        assert!(matches!(
            c.check_claim(&cl_cf1, &d5, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
        ));
        assert!(matches!(
            c.check_claim(&cl_cf2, &d5, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
        ));
    });

    // V-W4-6: `constexpr` callee whose own body enables `#pragma STDC FENV_ACCESS ON`,
    // called from a caller outside the pragma.
    let src_callee_fp = "constexpr double third() {\n#pragma STDC FENV_ACCESS ON\n  return 1.0 / 3.0;\n}\n\
                         bool f() { return third() == 0.3333333333333333; }\n";
    let p_callee_fp = place_of(src_callee_fp, "third() == 0.3333333333333333");
    run_single("c++20", src_callee_fp, move |c| {
        let ast = c.unit.ast;
        let mut target = None;
        for i in 1..=ast.exprs.len() {
            let e = slip_kiln::kiln::ast::ExprId::new(i as u32);
            if c.expr_place(e).as_ref() == Some(&p_callee_fp) {
                target = Some(e);
            }
        }
        let e = target.expect("expr for third() == ...");
        assert!(
            c.eval_for_differential(e, &HashMap::new()).is_err(),
            "callee with FENV_ACCESS ON must refuse FP evaluation"
        );
    });
    let _ = decl;
}

// ---------------------------------------------------------------------------
// W5: GNU StmtExpr refused in BOTH scans (effects + control flow) and BOTH kept & dropped bodies

#[test]
fn fr1_w5_p06_stmt_expr_refused_in_both_scans_and_positions() {
    let decl = Declared::none();

    // Exact p06 probe: `break` inside GNU `StmtExpr` in `do ... while (false)`.
    let src_p06 = "int g(int x) {\n\
                     int r = 0;\n\
                     do { ({ if (x) break; 0; }); r = 1; } while (false);\n\
                     return r;\n\
                   }\n";
    let cl_p06 = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_of(src_p06, "false"),
        assumed: vec![],
    };
    let d1 = decl.clone();
    run_single("c++20", src_p06, move |c| {
        let out = c.check_claim(&cl_p06, &d1, None);
        assert!(
            matches!(out, ClaimOutcome::NotProved { .. }),
            "p06 StmtExpr in do/while body must be NotProved, got {out:?}"
        );
    });

    // Both kept AND dropped bodies for `if`, `?:`, `neutral`, `while`, `for`,
    // plus short-circuited effects scan (`false && ({ 1; })`).
    let src_both = "int f(int x, bool y) {\n\
                      int r = 0;\n\
                      if (true) { ({ r = 1; 0; }); } else { r = 2; }\n\
                      if (true) { r = 3; } else { ({ r = 4; 0; }); }\n\
                      r += true ? ({ 1; }) : 2;\n\
                      r += true ? 1 : ({ 2; });\n\
                      bool a = true && (({ 1; }) == 1);\n\
                      bool b = (false && ({ 1; })) || y;\n\
                      while (false) { ({ r = 5; 0; }); }\n\
                      for (; false; ) { ({ r = 6; 0; }); }\n\
                      return r + (a ? 1 : 0) + (b ? 1 : 0);\n\
                    }\n";
    let claims = [
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: nth_place_of(src_both, "true", 0),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: nth_place_of(src_both, "true", 1),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: nth_place_of(src_both, "true", 2),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: nth_place_of(src_both, "true", 3),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: nth_place_of(src_both, "true", 4),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::Or),
            place: place_of(src_both, "(false && ({ 1; }))"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(false),
            place: nth_place_of(src_both, "false", 1),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(false),
            place: nth_place_of(src_both, "false", 2),
            assumed: vec![],
        },
    ];
    let d2 = decl;
    run_single("c++20", src_both, move |c| {
        for (i, cl) in claims.iter().enumerate() {
            let out = c.check_claim(cl, &d2, None);
            assert!(
                matches!(out, ClaimOutcome::NotProved { .. }),
                "W5 case {i} ({:?}) must be NotProved, got {out:?}",
                cl.kind
            );
        }
    });
}

#[test]
fn fr1_w5_adversarial_stmt_expr_variants() {
    let decl = Declared::none();

    // V-W5-1..3: StmtExpr inside DeclStmt init, if-condition, return, nested switch, and nested StmtExpr!
    let src_nest = "int f(int x) {\n\
                      int r = 0;\n\
                      do { int y = ({ if (x) break; 0; }); r += y; } while (false);\n\
                      do { if (({ if (x) break; 1; })) r = 1; } while (false);\n\
                      do { ({ ({ if (x) break; 0; }); 0; }); } while (false);\n\
                      do { switch (x) { case 1: ({ continue; 0; }); break; } } while (false);\n\
                      do { return ({ if (x) break; 1; }); } while (false);\n\
                      return r;\n\
                    }\n";
    let d1 = decl.clone();
    run_single("c++20", src_nest, move |c| {
        for i in 0..5 {
            let cl = TypedClaim {
                kind: ClaimKind::Decided(false),
                place: nth_place_of(src_nest, "false", i),
                assumed: vec![],
            };
            let out = c.check_claim(&cl, &d1, None);
            assert!(
                matches!(out, ClaimOutcome::NotProved { .. }),
                "V-W5 nested case {i} must be NotProved, got {out:?}"
            );
        }
    });

    // V-W5-4: StmtExpr inside `#include`d header AND via macro expansion.
    let hdr = "#define TRICK(x) ({ if (x) break; 0; })\n\
               inline int h(int x) { int r = 0; do { TRICK(x); r = 1; } while (false); return r; }\n";
    let main_src = "#include \"se.h\"\nint u(int x) { return h(x); }\n";
    let cl_h = TypedClaim {
        kind: ClaimKind::Decided(false),
        place: place_in(b"se.h", hdr, "false", 0),
        assumed: vec![],
    };
    run_files(
        "c++20",
        &[("se.h", hdr), ("t.cpp", main_src)],
        "t.cpp",
        &Extra::default(),
        move |c| {
            assert!(matches!(c.check_claim(&cl_h, &decl, None), ClaimOutcome::NotProved { .. }));
        },
    );
}

// ---------------------------------------------------------------------------
// M1: `catch_unwind` around every `Oven::try_fold` on K1/K2 sources + variants

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_m1_k1_k2_catch_unwind_no_panic_and_diagnostic() {
    let decl = Declared::none();

    // K1 from findings.md: `try_fold` on class prvalue `T()` panics at compile.rs:4608.
    let src_k1 = "struct T { int x; };\nT t = T();\n";
    let p_k1 = place_of(src_k1, "T()");
    let cl_k1 = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Signed(0)),
        place: p_k1,
        assumed: vec![],
    };
    let d1 = decl.clone();
    run_single("c++20", src_k1, move |c| {
        // With preconditions active: clean NotProved, zero Oven panics.
        let out_safe = c.check_claim(&cl_k1, &d1, None);
        assert!(matches!(out_safe, ClaimOutcome::NotProved { .. }));
        assert!(
            c.diagnostics().is_empty(),
            "preconditions should guard K1 before try_fold: {:?}",
            c.diagnostics()
        );

        // Bypassing preconditions exercises `catch_unwind` directly on the real Kiln panic!
        c.set_skip_fold_preconditions_for_test(true);
        let out_caught = c.check_claim(&cl_k1, &d1, None);
        assert!(
            matches!(
                out_caught,
                ClaimOutcome::NotProved { reason: NotProvedReason::InternalError { .. }, .. }
            ),
            "K1 catch_unwind must return NotProved(InternalError), got {out_caught:?}"
        );
        assert!(
            !c.diagnostics().is_empty() && c.diagnostics()[0].contains("panicked"),
            "K1 catch_unwind must record internal-error diagnostic, got {:?}",
            c.diagnostics()
        );
    });

    // K2 from findings.md: `try_fold` on member access `t.x` without cached layout panics at compile.rs:6601.
    let src_k2 = "struct T { int x; T(); };\nint g(T& t) { return t.x; }\n";
    let p_k2 = place_of(src_k2, "t.x");
    let cl_k2 = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Signed(0)),
        place: p_k2,
        assumed: vec![],
    };
    let d2 = decl.clone();
    run_single("c++20", src_k2, move |c| {
        let out_safe = c.check_claim(&cl_k2, &d2, None);
        assert!(matches!(out_safe, ClaimOutcome::NotProved { .. }));
        assert!(
            c.diagnostics().is_empty(),
            "preconditions should guard K2 before try_fold: {:?}",
            c.diagnostics()
        );

        c.set_skip_fold_preconditions_for_test(true);
        let out_caught = c.check_claim(&cl_k2, &d2, None);
        assert!(
            matches!(
                out_caught,
                ClaimOutcome::NotProved { reason: NotProvedReason::InternalError { .. }, .. }
            ),
            "K2 catch_unwind must return NotProved(InternalError), got {out_caught:?}"
        );
        assert!(
            !c.diagnostics().is_empty() && c.diagnostics()[0].contains("panicked"),
            "K2 catch_unwind must record internal-error diagnostic, got {:?}",
            c.diagnostics()
        );
    });

    // Combined K1+K2 source + adversarial probes (p03, p04, p14, p16, p17).
    let combined = "struct S { int a; int b; };\n\
                    struct T { int x; constexpr T() : x(1) {} };\n\
                    int g() { S s{1, 2}; T t; T u = T(); return s.a + t.x + u.x + S(3, 4).a; }\n";
    let p_comb = place_of(combined, "s.a + t.x + u.x + S(3, 4).a");
    let cl_comb = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Signed(6)),
        place: p_comb,
        assumed: vec![],
    };
    let d3 = decl.clone();
    run_single("c++20", combined, move |c| {
        let out = c.check_claim(&cl_comb, &d3, None);
        assert!(matches!(out, ClaimOutcome::NotProved { .. }));
        assert!(c.diagnostics().is_empty());
    });

    // V-M1-1: `#include`d struct definition with K2 member access + p03/p04/p14/p16 shapes.
    let hdr = "struct S { int a; int b; };\nstruct T { int x; constexpr T() : x(1) {} };\n";
    let main_src = "#include \"recs.h\"\n\
                    constexpr int sum() { S s{1, 2}; return s.a + s.b; }\n\
                    int g(S& sr) { return sr.a + (S(), 1) + sum(); }\n";
    let cl_sum = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Signed(3)),
        place: nth_place_of(main_src, "sum()", 1),
        assumed: vec![],
    };
    let cl_sr = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Signed(0)),
        place: place_in(b"t.cpp", main_src, "sr.a", 0),
        assumed: vec![],
    };
    run_files(
        "c++20",
        &[("recs.h", hdr), ("t.cpp", main_src)],
        "t.cpp",
        &Extra::default(),
        move |c| {
            // `sum()` has side effect (call), so NotProved, and NO panic!
            assert!(matches!(c.check_claim(&cl_sum, &decl, None), ClaimOutcome::NotProved { .. }));
            assert!(matches!(c.check_claim(&cl_sr, &decl, None), ClaimOutcome::NotProved { .. }));
            assert!(c.diagnostics().is_empty());
        },
    );
}

// ---------------------------------------------------------------------------
// S1: Mode-independence scans mem-inits, NSDMIs, default args, dtors, inherited & delegated ctors (p19)

#[test]
fn fr1_s1_p19_implicit_mode_dependent_paths() {
    let src = "namespace std { constexpr bool is_constant_evaluated() noexcept { return __builtin_is_constant_evaluated(); } }\n\
               struct M { int v; constexpr M() : v(std::is_constant_evaluated() ? 1 : 2) {} };\n\
               struct N { int v = std::is_constant_evaluated() ? 1 : 2; };\n\
               constexpr int pick(int x = std::is_constant_evaluated() ? 1 : 2) { return x; }\n\
               struct Dd { int* p; constexpr ~Dd() { if (std::is_constant_evaluated()) *p = 1; } };\n\
               constexpr int viaDtor() { int r = 0; { Dd d{&r}; } return r; }\n\
               struct Del {\n\
                 int v;\n\
                 constexpr Del(int x) : v(x) {}\n\
                 constexpr Del() : Del(std::is_constant_evaluated() ? 1 : 2) {}\n\
               };\n\
               struct BaseCtor {\n\
                 int v;\n\
                 constexpr BaseCtor(int x) : v(std::is_constant_evaluated() ? x : 0) {}\n\
               };\n\
               struct InhCtor : BaseCtor { using BaseCtor::BaseCtor; };\n\
               struct WrapDtor { Dd d; };\n\
               constexpr int viaWrapDtor() { int r = 0; { WrapDtor w{{&r}}; } return r; }\n\
               int f1() { return M().v; }\n\
               int f2() { return N().v; }\n\
               int f3() { return pick(); }\n\
               int f4() { return viaDtor(); }\n\
               int f5() { return Del().v; }\n\
               int f6() { return InhCtor(5).v; }\n\
               int f7() { return viaWrapDtor(); }\n";

    let needles = [
        ("M().v", 0usize),
        ("N().v", 0),
        ("pick()", 0),
        ("viaDtor()", 1),
        ("Del().v", 0),
        ("InhCtor(5).v", 0),
        ("viaWrapDtor()", 1),
    ];
    let places: Vec<(&str, BytePlace)> =
        needles.iter().map(|&(n, occ)| (n, nth_place_of(src, n, occ))).collect();
    run_single("c++20", src, move |c| {
        let ast = c.unit.ast;
        for (needle, place) in places {
            let mut target = None;
            for i in 1..=ast.exprs.len() {
                let e = slip_kiln::kiln::ast::ExprId::new(i as u32);
                if c.expr_place(e).as_ref() == Some(&place) {
                    target = Some(e);
                }
            }
            let e = target.unwrap_or_else(|| panic!("expr not found for {needle}"));
            assert!(
                !c.is_mode_independent(e),
                "p19/S1: `{needle}` MUST be reported mode-dependent"
            );
            assert!(
                c.eval_for_differential(e, &HashMap::new()).is_err(),
                "p19/S1: `{needle}` MUST NOT fold under eval_for_differential"
            );
        }
    });
}

// ---------------------------------------------------------------------------
// S3: Signed/unsigned comparisons (`p10` end-to-end; unit test in eval.rs pins raw mixed-signedness)

#[test]
fn fr1_s3_p10_enum_and_unsigned_comparison() {
    let src = "enum U : signed char { X = -1, Y = 2 };\n\
               enum class E : unsigned char { A = 200, Bq = 1 };\n\
               bool flag();\n\
               int lv();\n\
               bool f1() { return (flag() ? X : Y) == -1; }\n\
               bool f2() { return (flag() ? E::A : E::Bq) == E::A; }\n\
               bool f4() { return lv() < 0u; }\n";
    let decl = declared_with(vec![
        root_decl("flag", vec![], AssumedValue::Bool(true)),
        root_decl("lv", vec![], AssumedValue::Signed(-1)),
    ]);
    let cl1 = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src, "(flag() ? X : Y) == -1"),
        assumed: vec![root_site(
            nth_place_of(src, "flag()", 1),
            "flag",
            vec![],
            AssumedValue::Bool(true),
        )],
    };
    let cl2 = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src, "(flag() ? E::A : E::Bq) == E::A"),
        assumed: vec![root_site(
            nth_place_of(src, "flag()", 2),
            "flag",
            vec![],
            AssumedValue::Bool(true),
        )],
    };
    // C++ usual arithmetic conversions convert `lv()` (-1) to `unsigned int` (UINT_MAX),
    // so `lv() < 0u` is `false` (NOT `true`!).
    let cl4 = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(false)),
        place: place_of(src, "lv() < 0u"),
        assumed: vec![root_site(
            nth_place_of(src, "lv()", 1),
            "lv",
            vec![],
            AssumedValue::Signed(-1),
        )],
    };
    run_single("c++20", src, move |c| {
        assert!(matches!(c.check_claim(&cl1, &decl, None), ClaimOutcome::Proved(_)));
        assert!(matches!(c.check_claim(&cl2, &decl, None), ClaimOutcome::Proved(_)));
        assert!(matches!(c.check_claim(&cl4, &decl, None), ClaimOutcome::Proved(_)));
    });
}

// ---------------------------------------------------------------------------
// S5: Side-effect kinds in BOTH positions (kills E1, E3, E4, E5)

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_s5_side_effects_both_positions_kill_e1_e3_e4_e5() {
    let decl = Declared::none();

    // E1: non-trivial temporary destructor (constexpr ~D() so Kiln WOULD fold it
    // if E1 disabled the temporary-destructor check!) in BOTH left/right neutral
    // AND decided positions.
    let src_e1 = "struct D { int v; constexpr ~D() {} };\n\
                  bool f(bool y) {\n\
                    bool a = (D{1}.v == 1) && y;\n\
                    bool b = y && (D{1}.v == 1);\n\
                    if (D{1}.v == 1) return a;\n\
                    return b;\n\
                  }\n";
    let e1_claims = [
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: nth_place_of(src_e1, "(D{1}.v == 1)", 0),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: nth_place_of(src_e1, "(D{1}.v == 1)", 1),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: nth_place_of(src_e1, "D{1}.v == 1", 2),
            assumed: vec![],
        },
    ];
    let d1 = decl.clone();
    run_single("c++20", src_e1, move |c| {
        for (i, cl) in e1_claims.iter().enumerate() {
            let out = c.check_claim(cl, &d1, None);
            assert!(
                matches!(
                    out,
                    ClaimOutcome::NotProved { reason: NotProvedReason::SideEffect { .. }, .. }
                ),
                "E1 case {i} must be NotProved(SideEffect), got {out:?}"
            );
        }
    });

    // E3: increment / decrement (`++` / `--`) in BOTH neutral positions AND decided.
    let src_e3 = "bool f(int x, bool y) {\n\
                    bool a = (++x) && y;\n\
                    bool b = y && (x--);\n\
                    if (--x) return a;\n\
                    if (x++) return b;\n\
                    return false;\n\
                  }\n";
    let e3_claims = [
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: place_of(src_e3, "(++x)"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: place_of(src_e3, "(x--)"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: place_of(src_e3, "--x"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: place_of(src_e3, "x++"),
            assumed: vec![],
        },
    ];
    let d3 = decl.clone();
    run_single("c++20", src_e3, move |c| {
        for (i, cl) in e3_claims.iter().enumerate() {
            let out = c.check_claim(cl, &d3, None);
            assert!(
                matches!(
                    out,
                    ClaimOutcome::NotProved { reason: NotProvedReason::SideEffect { .. }, .. }
                ),
                "E3 case {i} must be NotProved(SideEffect), got {out:?}"
            );
        }
    });

    // E4: assignment (`=` and `+=`) in BOTH neutral positions AND decided.
    let src_e4 = "bool f(int x, bool y) {\n\
                    bool a = (x = 1) && y;\n\
                    bool b = y && (x = 2);\n\
                    if (x = 3) return a;\n\
                    if (x += 4) return b;\n\
                    return false;\n\
                  }\n";
    let e4_claims = [
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: place_of(src_e4, "(x = 1)"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: place_of(src_e4, "(x = 2)"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: place_of(src_e4, "x = 3"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: place_of(src_e4, "x += 4"),
            assumed: vec![],
        },
    ];
    let d4 = decl.clone();
    run_single("c++20", src_e4, move |c| {
        for (i, cl) in e4_claims.iter().enumerate() {
            let out = c.check_claim(cl, &d4, None);
            assert!(
                matches!(
                    out,
                    ClaimOutcome::NotProved { reason: NotProvedReason::SideEffect { .. }, .. }
                ),
                "E4 case {i} must be NotProved(SideEffect), got {out:?}"
            );
        }
    });

    // E5: short-circuit RHS MUST be checked when LHS does NOT short-circuit
    // (`true && (D{1}.v == 1)`, `false || (D{1}.v == 1)`, `true && (++x)`, `false || (++x)`),
    // in BOTH neutral (left & right) AND decided positions!
    // Also verify positive short-circuit control (`false && (++x)` / `true || (++x)` -> Proved).
    let src_e5 = "struct D { int v; constexpr ~D() {} };\n\
                  bool f(int x, bool y) {\n\
                    bool a = (true && (D{1}.v == 1)) && y;\n\
                    bool b = y && (true && (D{1}.v == 1));\n\
                    bool c = (false || !(D{1}.v == 1)) || y;\n\
                    if (true && (D{1}.v == 1)) return a;\n\
                    if (false || (D{1}.v == 1)) return b;\n\
                    if (true && (++x)) return c;\n\
                    if (false || (++x)) return true;\n\
                    if (false && (++x)) return false;\n\
                    if (true || (++x)) return true;\n\
                    return false;\n\
                  }\n";
    let e5_side_effect_claims = [
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: nth_place_of(src_e5, "(true && (D{1}.v == 1))", 0),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::And),
            place: nth_place_of(src_e5, "(true && (D{1}.v == 1))", 1),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Neutral(LogicalOp::Or),
            place: place_of(src_e5, "(false || !(D{1}.v == 1))"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: nth_place_of(src_e5, "true && (D{1}.v == 1)", 2),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: place_of(src_e5, "false || (D{1}.v == 1)"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: place_of(src_e5, "true && (++x)"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: place_of(src_e5, "false || (++x)"),
            assumed: vec![],
        },
    ];
    let e5_ok_short_circuit = [
        TypedClaim {
            kind: ClaimKind::Decided(false),
            place: place_of(src_e5, "false && (++x)"),
            assumed: vec![],
        },
        TypedClaim {
            kind: ClaimKind::Decided(true),
            place: place_of(src_e5, "true || (++x)"),
            assumed: vec![],
        },
    ];
    run_single("c++20", src_e5, move |c| {
        for (i, cl) in e5_side_effect_claims.iter().enumerate() {
            let out = c.check_claim(cl, &decl, None);
            assert!(
                matches!(
                    out,
                    ClaimOutcome::NotProved { reason: NotProvedReason::SideEffect { .. }, .. }
                ),
                "E5 non-short-circuit case {i} must be NotProved(SideEffect), got {out:?}"
            );
        }
        for (i, cl) in e5_ok_short_circuit.iter().enumerate() {
            let out = c.check_claim(cl, &decl, None);
            assert!(
                matches!(out, ClaimOutcome::Proved(_)),
                "E5 short-circuit control case {i} must be Proved, got {out:?}"
            );
        }
    });
}

// ---------------------------------------------------------------------------
// N2: Pin refusal of `-fkiln-static-init-facts` (both snippet and observer parse paths)

#[test]
fn fr1_n2_static_init_facts_refused() {
    let src = "int compute();\nconst int k = compute();\nint f() { return k; }\n";
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std: "c++20" };
    let extra = Extra { args: &["-fkiln-static-init-facts"], target: None };
    let err = parse_with_pp_record(&snippet, &extra, |_| ())
        .expect_err("-fkiln-static-init-facts MUST be refused by slip_kiln::snippet");
    assert!(err.contains("static_init_facts"), "expected static_init_facts refusal, got {err}");

    // Production observer parse path (`slip_kiln::parse_observer_with`) also refuses it.
    let dir = std::env::temp_dir().join(format!("slip-wp186-n2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.cpp"), src).unwrap();
    let real_dir = std::fs::canonicalize(&dir).unwrap();
    let obs = slip_model::Observer {
        id: slip_model::Digest([7; 32]),
        command: slip_model::Command {
            directory: real_dir.to_str().unwrap().as_bytes().to_vec(),
            argv: vec![
                b"clang++".to_vec(),
                b"-std=c++20".to_vec(),
                b"-fkiln-static-init-facts".to_vec(),
                b"t.cpp".to_vec(),
            ],
            env: Vec::new(),
        },
        language: slip_model::Language::Cxx,
        main: slip_model::FileRef {
            path: Vec::new(),
            size: 0,
            content: slip_model::Digest([0; 32]),
        },
        cost_hint: 1,
        origins: vec![slip_model::Origin { configuration: 0, entry: 0 }],
    };
    let (shard, unit_res) = slip_kiln::parse_observer_with(
        &obs,
        slip_model::Phase::Map,
        0,
        slip_kiln::ParseOptions::default(),
        |_| (),
    )
    .expect("parse_observer_with");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(unit_res.is_none());
    assert_eq!(shard.outcome.status, slip_model::Status::Rejected);
    assert!(
        shard.outcome.message.contains("-fkiln-static-init-facts"),
        "expected -fkiln-static-init-facts rejection, got {}",
        shard.outcome.message
    );
}

// ---------------------------------------------------------------------------
// N7: Regression pins (string-literal comparison, if constexpr, switch, NaN payload, non-const reads)

#[test]
fn fr1_n7_regression_pins() {
    let decl = Declared::none();
    let src = "int g = 5;\n\
               constinit int ci = 5;\n\
               bool f1() { return \"abc\" == \"abc\"; }\n\
               int f2() { if constexpr (true) return 1; return 2; }\n\
               int f3() { switch (1) { case 1: return 1; } return 0; }\n\
               bool f4() { return g == 5; }\n\
               bool f5() { return ci == 5; }\n";
    let cl_str = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src, "\"abc\" == \"abc\""),
        assumed: vec![],
    };
    let cl_ifcx = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: place_of(src, "true"),
        assumed: vec![],
    };
    let cl_sw = TypedClaim {
        kind: ClaimKind::Decided(true),
        place: nth_place_of(src, "1", 1),
        assumed: vec![],
    };
    let cl_g = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src, "g == 5"),
        assumed: vec![],
    };
    let cl_ci = TypedClaim {
        kind: ClaimKind::Constant(AssumedValue::Bool(true)),
        place: place_of(src, "ci == 5"),
        assumed: vec![],
    };
    let d1 = decl.clone();
    run_single("c++20", src, move |c| {
        assert!(matches!(
            c.check_claim(&cl_str, &d1, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
        ));
        assert!(matches!(
            c.check_claim(&cl_ifcx, &d1, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ));
        assert!(matches!(
            c.check_claim(&cl_sw, &d1, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
        ));
        assert!(matches!(
            c.check_claim(&cl_g, &d1, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
        ));
        assert!(matches!(
            c.check_claim(&cl_ci, &d1, None),
            ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
        ));
    });

    // NaN payload difference in `same_value` is a Finding.
    let pre = "constexpr double kA = __builtin_nan(\"1\");\ndouble f() { return kA; }\n";
    let post = "constexpr double kA = __builtin_nan(\"1\");\nconstexpr double kB = __builtin_nan(\"2\");\ndouble f() { return kB; }\n";
    let cl_nan = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kB", 1) },
        place: nth_place_of(pre, "kA", 1),
        assumed: vec![],
    };
    run_pair("c++20", pre, post, move |pre_c, post_c| {
        assert!(matches!(
            pre_c.check_claim(&cl_nan, &decl, Some(post_c)),
            ClaimOutcome::Finding { reason: FindingReason::ValueMismatch { .. }, .. }
        ));
    });
}

// ===========================================================================
// WP-186 Fix Round 2 tests: W6, W7, W8, SF1–SF5, N-a + required variants
// ===========================================================================

fn fr2_decided(place: BytePlace, v: bool, assumed: Vec<AssumedSite>) -> TypedClaim {
    TypedClaim { kind: ClaimKind::Decided(v), place, assumed }
}

fn fr2_constant(place: BytePlace, v: AssumedValue) -> TypedClaim {
    TypedClaim { kind: ClaimKind::Constant(v), place, assumed: vec![] }
}

fn fr2_neutral_and(place: BytePlace) -> TypedClaim {
    TypedClaim { kind: ClaimKind::Neutral(LogicalOp::And), place, assumed: vec![] }
}

fn fr2_is_proved(out: &ClaimOutcome) -> bool {
    matches!(out, ClaimOutcome::Proved(_))
}

fn fr2_detail(out: &ClaimOutcome) -> String {
    match out {
        ClaimOutcome::NotProved {
            reason:
                NotProvedReason::NotEvaluable { detail }
                | NotProvedReason::DisallowedShape { detail }
                | NotProvedReason::SideEffect { detail },
            ..
        } => detail.clone(),
        other => format!("{other:?}"),
    }
}

/// Runs each claim on `src` and returns the outcomes in order.
fn fr2_outcomes(src: &str, decl: &Declared, claims: Vec<TypedClaim>) -> Vec<ClaimOutcome> {
    let decl = decl.clone();
    run_single("c++20", src, move |c| {
        claims.iter().map(|cl| c.check_claim(cl, &decl, None)).collect()
    })
}

// ---------------------------------------------------------------------------
// W6: integers wider than 128 bits are NotEvaluable at every entry point

#[test]
fn fr2_w6_wide_bitint_ops_not_evaluable() {
    // Ground truth (clang 19, x86_64): each condition is true at 128 bits and
    // false at 129, 130 and 200 (`.build/impl-186-fr2/cpp/w6.cpp`).
    for n in [128u32, 129, 130, 200] {
        let ops = [
            ("cast", format!("(_BitInt({n}))(unsigned __int128)-1 < 0")),
            (
                "neg",
                format!(
                    "-(unsigned _BitInt({n}))1 == (unsigned _BitInt({n}))(unsigned __int128)-1"
                ),
            ),
            (
                "not",
                format!(
                    "~(unsigned _BitInt({n}))0 == (unsigned _BitInt({n}))(unsigned __int128)-1"
                ),
            ),
            (
                "cmp",
                format!(
                    "(unsigned _BitInt({n}))-1 == (unsigned _BitInt({n}))(unsigned __int128)-1"
                ),
            ),
            ("add", format!("(unsigned _BitInt({n}))(unsigned __int128)-1 + 1 == 0")),
        ];
        let mut src = String::new();
        for (i, (_, o)) in ops.iter().enumerate() {
            let _ = writeln!(src, "int f{i}() {{ if ({o}) return 1; return 2; }}");
        }
        let mut claims = Vec::new();
        for (_, o) in &ops {
            claims.push(fr2_decided(nth_place_of(&src, o, 0), true, vec![]));
            claims.push(fr2_decided(nth_place_of(&src, o, 0), false, vec![]));
        }
        let outs = fr2_outcomes(&src, &Declared::none(), claims);
        for (i, (name, _)) in ops.iter().enumerate() {
            let (t, f) = (&outs[2 * i], &outs[2 * i + 1]);
            if n == 128 && *name != "add" {
                // Control: the structural evaluator gets 128 bits right.
                assert!(fr2_is_proved(t), "width 128 {name}: {t:?}");
                assert!(!fr2_is_proved(f), "width 128 {name}: {f:?}");
            } else if n == 128 {
                // `+` on `_BitInt` is not structurally folded at any width.
                assert!(fr2_detail(t).contains("not structurally folded"), "128 add: {t:?}");
            } else {
                for o in [t, f] {
                    assert!(
                        matches!(
                            o,
                            ClaimOutcome::NotProved {
                                reason: NotProvedReason::NotEvaluable { .. },
                                ..
                            }
                        ) && fr2_detail(o).contains("wider than 128 bits"),
                        "width {n} {name}: {o:?}"
                    );
                }
            }
        }
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn fr2_w6_class1_variants() {
    let none = Declared::none();
    // C1-1 through a macro.
    let s = "#define BIG(x) ((unsigned _BitInt(200))(x))\n\
             int f() { if (BIG(-1) == BIG((unsigned __int128)-1)) return 1; return 2; }\n";
    let c = "BIG(-1) == BIG((unsigned __int128)-1)";
    for o in fr2_outcomes(
        s,
        &none,
        vec![fr2_decided(place_of(s, c), true, vec![]), fr2_decided(place_of(s, c), false, vec![])],
    ) {
        assert!(fr2_detail(&o).contains("wider than 128 bits"), "macro: {o:?}");
    }

    // C1-2 through a constexpr variable (Kiln's stored constant is wide).
    let s = "constexpr unsigned _BitInt(200) kb = (unsigned _BitInt(200))-1;\n\
             int f() { if (kb == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }\n\
             unsigned long long g() { return kb; }\n";
    let c = "kb == (unsigned _BitInt(200))(unsigned __int128)-1";
    let outs = fr2_outcomes(
        s,
        &none,
        vec![
            fr2_decided(place_of(s, c), true, vec![]),
            fr2_decided(place_of(s, c), false, vec![]),
            fr2_constant(nth_place_of(s, "kb", 2), AssumedValue::Unsigned(u64::MAX)),
            fr2_constant(
                nth_place_of(s, "(unsigned _BitInt(200))-1", 0),
                AssumedValue::Unsigned(u64::MAX),
            ),
        ],
    );
    for o in &outs {
        assert!(matches!(o, ClaimOutcome::NotProved { .. }), "constexpr var: {o:?}");
    }
    assert!(fr2_detail(&outs[0]).contains("wider than 128 bits"), "{:?}", outs[0]);

    // C1-3 as an enumerator initialiser: the initialiser itself is not
    // evaluated; the enumerators' (narrow) values Kiln computed are used.
    let s = "enum EV { V1 = ((unsigned _BitInt(200))1 << 150) != 0, \
             V2 = (int)(((unsigned _BitInt(200))1 << 150) >> 149), V3 = (int)((unsigned _BitInt(200))1 << 150) };\n\
             int f() { if (V1 == 1) return 1; if (V2 == 2) return 3; if (V3 == 0) return 4; return 2; }\n";
    let outs = fr2_outcomes(
        s,
        &none,
        vec![
            fr2_constant(
                place_of(s, "((unsigned _BitInt(200))1 << 150) != 0"),
                AssumedValue::Bool(true),
            ),
            fr2_decided(place_of(s, "V1 == 1"), true, vec![]),
            fr2_decided(place_of(s, "V2 == 2"), true, vec![]),
            fr2_decided(place_of(s, "V3 == 0"), true, vec![]),
        ],
    );
    assert!(matches!(outs[0], ClaimOutcome::NotProved { .. }), "{:?}", outs[0]);
    for o in &outs[1..] {
        assert!(fr2_is_proved(o), "enumerator values (clang agrees): {o:?}");
    }

    // C1-4 as a root's return type: the root value is not representable.
    let s = "unsigned _BitInt(200) big(int);\n\
             int f() { if (big(1) == (unsigned _BitInt(200))(unsigned __int128)-1) return 1; return 2; }\n\
             int g() { if (big(1)) return 1; return 2; }\n";
    let d = declared_with(vec![root_decl(
        "big",
        vec![AssumedValue::Signed(1)],
        AssumedValue::Unsigned(u64::MAX),
    )]);
    let site = |i| {
        root_site(
            nth_place_of(s, "big(1)", i),
            "big",
            vec![AssumedValue::Signed(1)],
            AssumedValue::Unsigned(u64::MAX),
        )
    };
    let outs = fr2_outcomes(
        s,
        &d,
        vec![
            fr2_decided(
                place_of(s, "big(1) == (unsigned _BitInt(200))(unsigned __int128)-1"),
                false,
                vec![site(0)],
            ),
            fr2_decided(nth_place_of(s, "big(1)", 1), true, vec![site(1)]),
        ],
    );
    for o in &outs {
        assert!(
            matches!(
                o,
                ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { .. }, .. }
            ) && fr2_detail(o).contains("wider than 128 bits"),
            "wide root return: {o:?}"
        );
    }

    // C1-5 as a root argument: 2^130 + 7 is not 7 (a 128-bit truncation
    // would see 7), and a wide argument is never matched.
    let s = "bool isOn(unsigned _BitInt(200));\n\
             int f() { if (isOn(((unsigned _BitInt(200))1 << 130) + 7)) return 1; return 2; }\n\
             int g() { if (isOn(7)) return 1; return 2; }\n";
    let d = declared_with(vec![root_decl(
        "isOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p0 = place_of(s, "isOn(((unsigned _BitInt(200))1 << 130) + 7)");
    let p1 = place_of(s, "isOn(7)");
    let site = |p: &BytePlace| {
        root_site(p.clone(), "isOn", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true))
    };
    let outs = fr2_outcomes(
        s,
        &d,
        vec![
            fr2_decided(p0.clone(), true, vec![site(&p0)]),
            fr2_decided(p1.clone(), true, vec![site(&p1)]),
        ],
    );
    for o in &outs {
        assert!(!fr2_is_proved(o), "wide root argument: {o:?}");
    }
    assert!(
        matches!(
            outs[0],
            ClaimOutcome::Finding { reason: FindingReason::AssumedSiteNotARoot { .. }, .. }
        ),
        "{:?}",
        outs[0]
    );

    // C1-6 `unsigned __int128` at its edges, plain and under an override.
    let conds = [
        "(unsigned __int128)-1 + 1 == 0",
        "(__int128)((unsigned __int128)1 << 127) < 0",
        "((unsigned __int128)1 << 127) >> 127 == 1",
        "(__int128)(((unsigned __int128)1 << 127) - 1) > 0",
        "(unsigned __int128)-1 > (unsigned __int128)0",
    ];
    let mut s = String::from("bool isOn(int);\n");
    for (i, c) in conds.iter().enumerate() {
        let _ = writeln!(s, "int a{i}() {{ if ({c}) return 1; return 2; }}");
        let _ = writeln!(s, "int b{i}() {{ if (isOn(7) && {c}) return 1; return 2; }}");
    }
    s.push_str("int n0() { if (isOn(7) && -(__int128)((unsigned __int128)1 << 127) < 0) return 1; return 2; }\n");
    let d = declared_with(vec![root_decl(
        "isOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let mut claims = Vec::new();
    for (i, c) in conds.iter().enumerate() {
        claims.push(fr2_decided(nth_place_of(&s, c, 0), true, vec![]));
        claims.push(fr2_decided(nth_place_of(&s, c, 0), false, vec![]));
        let p = place_of(&s, &format!("isOn(7) && {c}"));
        let st = root_site(
            nth_place_of(&s, "isOn(7)", i),
            "isOn",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        );
        claims.push(fr2_decided(p.clone(), true, vec![st.clone()]));
        claims.push(fr2_decided(p, false, vec![st]));
    }
    let pn = place_of(&s, "isOn(7) && -(__int128)((unsigned __int128)1 << 127) < 0");
    let stn = root_site(
        nth_place_of(&s, "isOn(7)", conds.len()),
        "isOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    );
    claims.push(fr2_decided(pn.clone(), true, vec![stn.clone()]));
    claims.push(fr2_decided(pn, false, vec![stn]));
    let outs = fr2_outcomes(&s, &d, claims);
    for (i, c) in conds.iter().enumerate() {
        assert!(fr2_is_proved(&outs[4 * i]), "{c}: {:?}", outs[4 * i]);
        assert!(!fr2_is_proved(&outs[4 * i + 1]), "{c}: {:?}", outs[4 * i + 1]);
        assert!(fr2_is_proved(&outs[4 * i + 2]), "override {c}: {:?}", outs[4 * i + 2]);
        assert!(!fr2_is_proved(&outs[4 * i + 3]), "override {c}: {:?}", outs[4 * i + 3]);
    }
    // -INT128_MIN overflows: not a constant (clang agrees).
    for o in &outs[4 * conds.len()..] {
        assert!(matches!(o, ClaimOutcome::NotProved { .. }), "negation overflow: {o:?}");
    }

    // C1-7 shifts by at least the width (and by a negative count) are UB:
    // never Proved either way; `1 << 31` is defined in C++20 (control).
    let shifts = [
        "(1u << 32) == 0",
        "(1 << 32) == 0",
        "((unsigned __int128)1 << 128) == 0",
        "(1 << -1) == 0",
        "(1u >> 32) == 0",
        "((unsigned _BitInt(100))1 << 100) == 0",
    ];
    let mut s = String::from("bool isOn(int);\n");
    for (i, c) in shifts.iter().enumerate() {
        let _ = writeln!(s, "int a{i}() {{ if ({c}) return 1; return 2; }}");
        let _ = writeln!(s, "int b{i}() {{ if (isOn(7) && {c}) return 1; return 2; }}");
    }
    s.push_str("int k() { if ((1 << 31) < 0) return 1; return 2; }\n");
    let mut claims = Vec::new();
    for (i, c) in shifts.iter().enumerate() {
        claims.push(fr2_decided(nth_place_of(&s, c, 0), true, vec![]));
        claims.push(fr2_decided(nth_place_of(&s, c, 0), false, vec![]));
        let p = place_of(&s, &format!("isOn(7) && {c}"));
        let st = root_site(
            nth_place_of(&s, "isOn(7)", i),
            "isOn",
            vec![AssumedValue::Signed(7)],
            AssumedValue::Bool(true),
        );
        claims.push(fr2_decided(p.clone(), true, vec![st.clone()]));
        claims.push(fr2_decided(p, false, vec![st]));
    }
    claims.push(fr2_decided(place_of(&s, "(1 << 31) < 0"), true, vec![]));
    let outs = fr2_outcomes(&s, &d, claims);
    for (i, o) in outs[..4 * shifts.len()].iter().enumerate() {
        assert!(matches!(o, ClaimOutcome::NotProved { .. }), "{}: {o:?}", shifts[i / 4]);
    }
    assert!(fr2_is_proved(&outs[4 * shifts.len()]), "{:?}", outs[4 * shifts.len()]);

    // C1-8 signed `_BitInt(1)` is ill-formed (clang 19 agrees: "signed
    // _BitInt must have a bit size of at least 2"): no AST to check.
    let s = "int a() { if ((signed _BitInt(1))-1 < 0) return 1; return 2; }\n";
    let snippet = Snippet { files: &[("t.cpp", s)], main: "t.cpp", include: &[], std: "c++20" };
    let errors = parse_with_pp_record(&snippet, &Extra::default(), |parsed| parsed.errors).unwrap();
    assert!(errors > 0, "signed _BitInt(1) must not parse cleanly");
}

// ---------------------------------------------------------------------------
// W7: a place is checkable only if every expression at it was reached from a
// non-template declaration's body or initialiser, and no expression ancestor
// is dependent.

/// `operator&&(X, bool)` returns 42, so `neutral(&&)` on `K` is false
/// whenever `T` is `A`: a Proved there would be wrong (clang ground truth in
/// `.build/impl-186-fr2/cpp/c2.cpp`).
const FR2_W7_PRE: &str = "struct X { int v; constexpr operator int() const { return v; } };\n\
     struct A { static constexpr X value{1}; };\n\
     struct Bq { static constexpr bool value = true; };\n\
     constexpr bool K = true;\n\
     template <int N> struct P { static constexpr int v = N; };\n\
     constexpr int operator&&(X, bool) { return 42; }\n";

/// The outcome of `neutral(&&)` on the first `K` after the preamble.
fn fr2_w7_neutral(rest: &str) -> ClaimOutcome {
    let s = format!("{FR2_W7_PRE}{rest}");
    let claim = fr2_neutral_and(nth_place_of(&s, "K", 1));
    fr2_outcomes(&s, &Declared::none(), vec![claim]).remove(0)
}

#[test]
fn fr2_w7_type_held_template_contexts_not_proved() {
    let cases = [
        (
            "alias template",
            "template <class T> using Sel = P<(T::value && K)>;\nint u() { return Sel<A>::v + Sel<Bq>::v; }\n",
        ),
        (
            "default template argument",
            "template <class T, int N = (T::value && K)> int dt() { return N; }\nint u() { return dt<A>() + dt<Bq>(); }\n",
        ),
        (
            "noexcept",
            "template <class T> int ne() noexcept(T::value && K) { return 1; }\nint u() { return ne<Bq>(); }\n",
        ),
        (
            "base specifier",
            "template <class T> struct D : P<(T::value && K)> {};\nint u() { return D<A>::v + D<Bq>::v; }\n",
        ),
        (
            "array bound in class template",
            "template <class T> struct M { char a[(T::value && K) ? 1 : 2]; };\nint u() { return sizeof(M<A>) + sizeof(M<Bq>); }\n",
        ),
        (
            "template argument in function-template body",
            "template <class T> int fb() { return P<(T::value && K)>::v; }\nint u() { return fb<A>() + fb<Bq>(); }\n",
        ),
        (
            "trailing return type",
            "template <class T> auto rt(T) -> P<(T::value && K)>;\nint u() { return decltype(rt(A()))::v; }\n",
        ),
    ];
    for (name, rest) in cases {
        let out = fr2_w7_neutral(rest);
        assert!(
            matches!(
                out,
                ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
            ),
            "{name}: {out:?}"
        );
        // The first layer that refuses is dependence: `K` itself is not
        // dependent, its `&&` parent is (kills O7: dependence checked on the
        // claim's ancestors, not only by the walk sets).
        assert!(fr2_detail(&out).contains("dependent expression"), "{name}: {out:?}");
    }
}

#[test]
fn fr2_w7_class2_variants() {
    let dependent = [
        (
            "requires-clause",
            "template <class T> requires (T::value && K) int rq() { return 1; }\nint u() { return rq<Bq>(); }\n",
        ),
        (
            "concept definition",
            "template <class T> concept C = T::value && K;\nint u() { return C<Bq>; }\n",
        ),
        (
            "deduction guide",
            "template <class T> struct G { constexpr G(T) {} };\ntemplate <class T> explicit(T::value && K) G(T) -> G<T>;\nG g(Bq{});\nint u() { return 0; }\n",
        ),
        (
            "decltype in function parameter list",
            "template <class T> int dl(decltype(T::value && K) x = {}) { return 1; }\nint u() { return dl<A>() + dl<Bq>(); }\n",
        ),
        (
            "decltype in template parameter list",
            "template <class T, decltype(T::value && K) N = 0> int dl() { return N; }\nint u() { return dl<A>() + dl<Bq>(); }\n",
        ),
        (
            "lambda default argument in template",
            "template <class T> int lm() { auto l = [](bool b = (T::value && K)) { return b; }; return l(); }\nint u() { return lm<A>() + lm<Bq>(); }\n",
        ),
        (
            "static_assert in class template",
            "template <class T> struct SA { static_assert(T::value && K); };\nSA<Bq> sa;\nint u() { return 0; }\n",
        ),
        (
            "member of nested class of class template",
            "template <class T> struct O { struct N { int f() { return T::value && K; } }; };\nint u() { return O<A>::N().f() + O<Bq>::N().f(); }\n",
        ),
        (
            "generic lambda in a non-template",
            "int u() { auto l = [](auto x) { return x && K; }; return l(A::value) + l(true); }\n",
        ),
    ];
    for (name, rest) in dependent {
        let out = fr2_w7_neutral(rest);
        assert!(
            matches!(
                out,
                ClaimOutcome::NotProved { reason: NotProvedReason::DisallowedShape { .. }, .. }
            ),
            "{name}: {out:?}"
        );
    }
    // A partial specialisation's (non-dependent) arguments: reached by no
    // declaration's walk.
    let out = fr2_w7_neutral(
        "template <class T, int N> struct Q { static constexpr int v = 0; };\n\
         template <class T> struct Q<T*, (A::value && K)> { static constexpr int v = 1; };\n\
         int u() { return Q<int*, 42>::v; }\n",
    );
    assert!(fr2_detail(&out).contains("not reached from the body"), "partial spec: {out:?}");

    // An explicit specialisation is not a template; the checker still
    // counts it as templated (conservative; `42` would be right).
    let s = format!(
        "{FR2_W7_PRE}template <class T> int es() {{ return 0; }}\n\
         template <> int es<A>() {{ return A::value && K; }}\nint u() {{ return es<A>(); }}\n"
    );
    let out = fr2_outcomes(
        &s,
        &Declared::none(),
        vec![fr2_constant(place_of(&s, "A::value && K"), AssumedValue::Signed(42))],
    )
    .remove(0);
    assert!(
        fr2_detail(&out).contains("reached from a templated declaration"),
        "explicit spec: {out:?}"
    );

    // Controls: the same operators in non-template bodies are checked.
    let s = format!(
        "{FR2_W7_PRE}int u() {{ return Bq::value && K; }}\nbool z() {{ return Bq::value && K; }}\n\
         int w() {{ return A::value && K; }}\n"
    );
    let outs = fr2_outcomes(
        &s,
        &Declared::none(),
        vec![
            fr2_neutral_and(nth_place_of(&s, "K", 1)),
            fr2_neutral_and(nth_place_of(&s, "K", 2)),
            fr2_neutral_and(nth_place_of(&s, "K", 3)),
        ],
    );
    assert!(fr2_is_proved(&outs[0]), "{:?}", outs[0]);
    assert!(fr2_is_proved(&outs[1]), "{:?}", outs[1]);
    assert!(!fr2_is_proved(&outs[2]), "overloaded && is not neutral: {:?}", outs[2]);

    // Coverage loss, pinned: a template argument inside a NON-template body
    // is held in a type, reached by no walk, and now NotProved.
    let s = format!("{FR2_W7_PRE}int u() {{ return P<(Bq::value && K)>::v; }}\n");
    let out = fr2_outcomes(&s, &Declared::none(), vec![fr2_neutral_and(nth_place_of(&s, "K", 1))])
        .remove(0);
    assert!(fr2_detail(&out).contains("not reached from the body"), "coverage loss pin: {out:?}");
}

// ---------------------------------------------------------------------------
// W8: a root's spelled name means what qualified lookup finds (§11.3)

fn fr2_root_claim(src: &str, site_text: &str, n: usize, root: &str) -> TypedClaim {
    let p = nth_place_of(src, site_text, n);
    fr2_decided(
        p.clone(),
        true,
        vec![root_site(p, root, vec![AssumedValue::Signed(7)], AssumedValue::Bool(true))],
    )
}

fn fr2_roots(names: &[&str]) -> Declared {
    declared_with(
        names
            .iter()
            .map(|n| root_decl(n, vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)))
            .collect(),
    )
}

fn fr2_is_ambiguous(out: &ClaimOutcome) -> bool {
    matches!(out, ClaimOutcome::Finding { reason: FindingReason::AmbiguousRootCallee { .. }, .. })
}

fn fr2_is_not_a_root(out: &ClaimOutcome) -> bool {
    matches!(out, ClaimOutcome::Finding { reason: FindingReason::AssumedSiteNotARoot { .. }, .. })
}

#[test]
fn fr2_w8_q03a_using_declaration_overload() {
    // `b::on` names `a::on(int)` (using-declaration) AND `b::on(long)`
    // (clang: `b::on(7) == 1`, `b::on(7L) == 2`).
    let s = "namespace a { bool on(int); }\nnamespace b { using a::on; bool on(long); }\n\
             int f() { if (b::on(7)) return 1; return 2; }\nint g() { if (b::on(7L)) return 1; return 2; }\n";
    let outs = fr2_outcomes(
        s,
        &fr2_roots(&["b::on"]),
        vec![fr2_root_claim(s, "b::on(7)", 0, "b::on"), fr2_root_claim(s, "b::on(7L)", 0, "b::on")],
    );
    for o in &outs {
        assert!(fr2_is_ambiguous(o), "q03a: {o:?}");
    }
    // The function named exactly: its call through `b::` is a site; the
    // `long` overload's call is not.
    let outs = fr2_outcomes(
        s,
        &fr2_roots(&["a::on"]),
        vec![fr2_root_claim(s, "b::on(7)", 0, "a::on"), fr2_root_claim(s, "b::on(7L)", 0, "a::on")],
    );
    assert!(fr2_is_proved(&outs[0]), "{:?}", outs[0]);
    assert!(fr2_is_not_a_root(&outs[1]), "{:?}", outs[1]);
}

#[test]
fn fr2_w8_class3_variants() {
    // C3-1 inline namespace member named through the outer namespace: alone
    // it is the unique function found (Proved under both spellings) ...
    let s = "namespace ns { inline namespace v1 { bool g(int); } }\nint f() { if (ns::g(7)) return 1; return 2; }\n";
    for root in ["ns::g", "ns::v1::g"] {
        let out =
            fr2_outcomes(s, &fr2_roots(&[root]), vec![fr2_root_claim(s, "ns::g(7)", 0, root)])
                .remove(0);
        assert!(fr2_is_proved(&out), "{root}: {out:?}");
    }
    // ... with an outer overload the outer name means two functions.
    let s = "namespace ns { inline namespace v1 { bool flag(int); } bool flag(long); }\n\
             int f() { if (ns::flag(7L)) return 1; return 0; }\nint g() { if (ns::flag(7)) return 1; return 0; }\n";
    let outs = fr2_outcomes(
        s,
        &fr2_roots(&["ns::flag"]),
        vec![
            fr2_root_claim(s, "ns::flag(7L)", 0, "ns::flag"),
            fr2_root_claim(s, "ns::flag(7)", 0, "ns::flag"),
        ],
    );
    assert!(outs.iter().all(fr2_is_ambiguous), "{outs:?}");

    // C3-2 using-directive: any explicit directive in the named scope set
    // fails closed (C++ finds `b::on(long)` alone for `b::on`, and
    // `a::on(int)` for `c::on`; the checker does not model the
    // found-directly-first rule of [namespace.qual]).
    let s = "namespace a { bool on(int); }\nnamespace b { using namespace a; bool on(long); }\n\
             namespace c { using namespace a; }\n\
             int f() { if (b::on(7)) return 1; return 2; }\nint g() { if (c::on(7)) return 1; return 2; }\n";
    let out =
        fr2_outcomes(s, &fr2_roots(&["b::on"]), vec![fr2_root_claim(s, "b::on(7)", 0, "b::on")])
            .remove(0);
    assert!(fr2_is_ambiguous(&out), "{out:?}");
    let out =
        fr2_outcomes(s, &fr2_roots(&["c::on"]), vec![fr2_root_claim(s, "c::on(7)", 0, "c::on")])
            .remove(0);
    assert!(fr2_is_ambiguous(&out), "{out:?}");
    let outs = fr2_outcomes(
        s,
        &fr2_roots(&["a::on"]),
        vec![fr2_root_claim(s, "c::on(7)", 0, "a::on"), fr2_root_claim(s, "b::on(7)", 0, "a::on")],
    );
    assert!(fr2_is_proved(&outs[0]), "c::on(7) calls a::on(int): {:?}", outs[0]);
    assert!(fr2_is_not_a_root(&outs[1]), "b::on(7) calls b::on(long): {:?}", outs[1]);

    // C3-3 `extern "C"` function redeclared through a using-declaration:
    // the using name fails closed; the function's own name finds it, and
    // both calls are its sites.
    let s = "extern \"C\" bool ec(int);\nnamespace n { using ::ec; }\n\
             int f() { if (n::ec(7)) return 1; return 2; }\nint g() { if (ec(7)) return 1; return 2; }\n";
    let out =
        fr2_outcomes(s, &fr2_roots(&["n::ec"]), vec![fr2_root_claim(s, "n::ec(7)", 0, "n::ec")])
            .remove(0);
    assert!(fr2_is_ambiguous(&out), "{out:?}");
    let outs = fr2_outcomes(
        s,
        &fr2_roots(&["ec"]),
        vec![fr2_root_claim(s, "n::ec(7)", 0, "ec"), fr2_root_claim(s, "ec(7)", 1, "ec")],
    );
    assert!(outs.iter().all(fr2_is_proved), "{outs:?}");

    // C3-3b one `extern "C"` function, two namespaces, contradictory
    // values: the sites are no root sites.
    let s = "namespace a { extern \"C\" bool con(int); }\nnamespace b { extern \"C\" bool con(int); }\n\
             int f() { if (a::con(7)) return 1; return 2; }\nint g() { if (b::con(7)) return 1; return 2; }\n";
    let d = declared_with(vec![
        root_decl("a::con", vec![AssumedValue::Signed(7)], AssumedValue::Bool(true)),
        root_decl("b::con", vec![AssumedValue::Signed(7)], AssumedValue::Bool(false)),
    ]);
    let pb = place_of(s, "b::con(7)");
    let outs = fr2_outcomes(
        s,
        &d,
        vec![
            fr2_root_claim(s, "a::con(7)", 0, "a::con"),
            fr2_decided(
                pb.clone(),
                false,
                vec![root_site(
                    pb,
                    "b::con",
                    vec![AssumedValue::Signed(7)],
                    AssumedValue::Bool(false),
                )],
            ),
        ],
    );
    assert!(outs.iter().all(fr2_is_not_a_root), "{outs:?}");

    // C3-4 a function and a same-named function template brought in by a
    // using-declaration: both names mean more than one function.
    let s = "namespace a { bool on(int); template <class T> bool on(T); }\nnamespace b { using a::on; }\n\
             int f() { if (b::on(7)) return 1; return 2; }\n";
    for root in ["b::on", "a::on"] {
        let out =
            fr2_outcomes(s, &fr2_roots(&[root]), vec![fr2_root_claim(s, "b::on(7)", 0, root)])
                .remove(0);
        assert!(fr2_is_ambiguous(&out), "{root}: {out:?}");
    }
    // ... but a template in the using scope with the function named exactly
    // (non-template preferred; clang: `e::on(7) == 1`) is a site.
    let s = "namespace a { bool on(int); }\nnamespace b { template <class T> bool on(T); using a::on; }\n\
             int f() { if (b::on(7)) return 1; return 2; }\n";
    let out =
        fr2_outcomes(s, &fr2_roots(&["a::on"]), vec![fr2_root_claim(s, "b::on(7)", 0, "a::on")])
            .remove(0);
    assert!(fr2_is_proved(&out), "{out:?}");
}

// ---------------------------------------------------------------------------
// SF1: root value outside an unscoped, unfixed enum's value range

#[test]
fn fr2_sf1_enum_value_range() {
    // q02a2. Ranges per [dcl.enum]/8 (clang 19 reports the same ranges).
    let s =
        "enum E { Lo, Hi };\nE mode(int);\nint f() { if (mode(1) == Hi) return 1; return 2; }\n";
    let run = |src: &str, cond: &str, v: AssumedValue| {
        let d = declared_with(vec![root_decl("mode", vec![AssumedValue::Signed(1)], v.clone())]);
        let st = root_site(place_of(src, "mode(1)"), "mode", vec![AssumedValue::Signed(1)], v);
        fr2_outcomes(src, &d, vec![fr2_decided(place_of(src, cond), false, vec![st])]).remove(0)
    };
    let invalid = |o: &ClaimOutcome| {
        matches!(o, ClaimOutcome::Finding { reason: FindingReason::InvalidRootValue { .. }, .. })
    };
    for v in [5, 2, -1] {
        let o = run(s, "mode(1) == Hi", AssumedValue::Signed(v));
        assert!(invalid(&o), "E [0, 1] value {v}: {o:?}");
    }
    assert!(fr2_is_proved(&run(s, "mode(1) == Hi", AssumedValue::Signed(0))));
    let s = "enum EN { NA = -2, NB = 1 };\nEN mode(int);\nint f() { if (mode(1) == NB) return 1; return 2; }\n";
    for v in [-3, 2, -5] {
        let o = run(s, "mode(1) == NB", AssumedValue::Signed(v));
        assert!(invalid(&o), "EN [-2, 1] value {v}: {o:?}");
    }
    assert!(fr2_is_proved(&run(s, "mode(1) == NB", AssumedValue::Signed(-2))));
    // Scoped (fixed `int`): every `int` value is a value of the type.
    let s = "enum class Es { A, B };\nEs mode(int);\nint f() { if (mode(1) == Es::B) return 1; return 2; }\n";
    assert!(fr2_is_proved(&run(s, "mode(1) == Es::B", AssumedValue::Signed(5))));

    // The structural evaluator: a cast to the enum of a value outside its
    // range is UB ([expr.static.cast]/10) and not evaluated.
    let s = "bool isOn(int);\nenum E0 { A0, B0 };\nint g() { if (isOn(7) && static_cast<E0>(5) == 5) return 1; return 2; }\n";
    let d = declared_with(vec![root_decl(
        "isOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    )]);
    let p = place_of(s, "isOn(7) && static_cast<E0>(5) == 5");
    let st = root_site(
        place_of(s, "isOn(7)"),
        "isOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    );
    let outs = fr2_outcomes(
        s,
        &d,
        vec![fr2_decided(p.clone(), true, vec![st.clone()]), fr2_decided(p, false, vec![st])],
    );
    assert!(outs.iter().all(|o| matches!(o, ClaimOutcome::NotProved { .. })), "{outs:?}");
}

// ---------------------------------------------------------------------------
// SF2: every internal-linkage callee is refused as a root

#[test]
fn fr2_sf2_internal_linkage_roots_refused() {
    let cases = [
        (
            "static function",
            "static bool son(int);\nint f() { if (son(7)) return 1; return 2; }\n",
            "son(7)",
            "son",
        ),
        (
            "static function in a namespace",
            "namespace q { static bool son(int); }\nint f() { if (q::son(7)) return 1; return 2; }\n",
            "q::son(7)",
            "q::son",
        ),
        (
            "member of a class in an unnamed namespace",
            "namespace { struct L { static bool sm(int); }; }\nint f() { if (L::sm(7)) return 1; return 2; }\n",
            "L::sm(7)",
            "L::sm",
        ),
        (
            "unnamed namespace (FR1 reference)",
            "namespace { bool secret(int); }\nint f() { if (secret(7)) return 1; return 0; }\n",
            "secret(7)",
            "secret",
        ),
    ];
    for (name, s, site, root) in cases {
        let out =
            fr2_outcomes(s, &fr2_roots(&[root]), vec![fr2_root_claim(s, site, 0, root)]).remove(0);
        assert!(fr2_is_not_a_root(&out), "{name}: {out:?}");
    }
    // Control: a static MEMBER function of a namespace-scope class has
    // external linkage.
    let s = "struct S { static bool sm(int); };\nint f() { if (S::sm(7)) return 1; return 2; }\n";
    let out =
        fr2_outcomes(s, &fr2_roots(&["S::sm"]), vec![fr2_root_claim(s, "S::sm(7)", 0, "S::sm")])
            .remove(0);
    assert!(fr2_is_proved(&out), "{out:?}");
}

// ---------------------------------------------------------------------------
// SF3: the ConstStore is restored with the Oven after a caught panic

#[test]
fn fr2_sf3_const_store_restored_after_caught_panic() {
    let decl = Declared::none();
    let src = "struct T { int x; };\nT t = T();\nint k() { return 6 * 7; }\nint m() { return 3 * 3 + 1; }\n";
    let k1 = fr2_constant(place_of(src, "T()"), AssumedValue::Signed(0));
    let ok1 = fr2_constant(place_of(src, "6 * 7"), AssumedValue::Signed(42));
    let ok2 = fr2_constant(place_of(src, "3 * 3 + 1"), AssumedValue::Signed(10));
    run_single("c++20", src, move |c| {
        let (resets0, len0) = c.const_store_state_for_test();
        assert_eq!(resets0, 0);
        assert!(fr2_is_proved(&c.check_claim(&ok1, &decl, None)));
        let (_, len_after_fold) = c.const_store_state_for_test();
        assert!(len_after_fold > len0, "the fold added a constant ({len0} -> {len_after_fold})");
        c.set_skip_fold_preconditions_for_test(true);
        let out = c.check_claim(&k1, &decl, None);
        assert!(
            matches!(
                out,
                ClaimOutcome::NotProved { reason: NotProvedReason::InternalError { .. }, .. }
            ),
            "{out:?}"
        );
        let (resets1, len1) = c.const_store_state_for_test();
        assert_eq!(resets1, 1, "one caught panic, one restore");
        assert_eq!(len1, len0, "the ConstStore is back to the unit's own constants");
        c.set_skip_fold_preconditions_for_test(false);
        // Folds still succeed afterwards, old and new.
        assert!(fr2_is_proved(&c.check_claim(&ok1, &decl, None)));
        assert!(fr2_is_proved(&c.check_claim(&ok2, &decl, None)));
    });
}

// ---------------------------------------------------------------------------
// SF5: tests that kill the FR1 reviewer's surviving mutants

#[test]
fn fr2_sf5_o5_landed_place_in_template_not_proved() {
    let pre = "int f() { return 42; }\n";
    let post = "constexpr int kAnswer = 42;\ntemplate <class T> int g() { return kAnswer; }\nint f() { return g<int>(); }\n";
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kAnswer", 1) },
        place: place_of(pre, "42"),
        assumed: vec![],
    };
    let decl = Declared::none();
    let out = run_pair("c++20", pre, post, move |a, b| a.check_claim(&claim, &decl, Some(b)));
    assert!(fr2_detail(&out).contains("landed place is inside a template"), "{out:?}");
    // Control: the same landing in a non-template body is Proved.
    let post = "constexpr int kAnswer = 42;\nint f() { return kAnswer; }\n";
    let claim = TypedClaim {
        kind: ClaimKind::SameValue { landed: nth_place_of(post, "kAnswer", 1) },
        place: place_of(pre, "42"),
        assumed: vec![],
    };
    let decl = Declared::none();
    let out = run_pair("c++20", pre, post, move |a, b| a.check_claim(&claim, &decl, Some(b)));
    assert!(fr2_is_proved(&out), "{out:?}");
}

#[test]
fn fr2_sf5_o6_assumed_site_in_template_not_proved() {
    // The claim place is in a non-template body; its assumed site is in a
    // function template's body.
    let s = "bool isOn(int);\ntemplate <class T> bool w() { return isOn(7); }\nint u() { if (w<int>()) return 1; return 2; }\n";
    let st = root_site(
        place_of(s, "isOn(7)"),
        "isOn",
        vec![AssumedValue::Signed(7)],
        AssumedValue::Bool(true),
    );
    let out = fr2_outcomes(
        s,
        &fr2_roots(&["isOn"]),
        vec![fr2_decided(place_of(s, "w<int>()"), true, vec![st])],
    )
    .remove(0);
    assert!(fr2_detail(&out).contains("assumed root site is inside a template"), "{out:?}");
}

#[test]
fn fr2_sf5_nw5_stmt_expr_refused_by_effects_scan_alone() {
    // `false && ...` short-circuits: the evaluator never reaches the
    // statement expression, so only the side-effect pre-scan refuses it.
    let s = "int g;\nint f() { if (false && ({ ++g; true; })) return 1; return 2; }\n";
    let c = "false && ({ ++g; true; })";
    let outs = fr2_outcomes(
        s,
        &Declared::none(),
        vec![
            fr2_constant(place_of(s, c), AssumedValue::Bool(false)),
            fr2_decided(place_of(s, c), false, vec![]),
        ],
    );
    for o in &outs {
        assert!(
            matches!(o, ClaimOutcome::NotProved { reason: NotProvedReason::SideEffect { .. }, .. })
                && fr2_detail(o).contains("GNU statement expression"),
            "{o:?}"
        );
    }
}

#[test]
fn fr2_sf5_o1_enumerator_value_typed_by_enum() {
    // An enumerator's stored constant has its initialiser's type; the
    // reference has the enumeration's type (its underlying type here):
    // `1LL` in an enum whose values are all non-negative and fit `unsigned
    // int` is `unsigned int` (32 bits), `-1` in an enum that needs `long`
    // is 64 bits, a fixed `short` is 16 bits. Kiln's fold agrees.
    let s = "enum E1 { A1 = 1LL };\nenum EN { NA = -1, NU = 0xFFFFFFFF };\nenum EF : short { FA = 3 };\n\
             long f() { return A1 + NA + FA; }\n";
    let body = s.find("long f()").unwrap();
    let at = |w: &str| {
        let lo = body + s[body..].find(w).unwrap();
        BytePlace::new(b"t.cpp", lo as u64, (lo + w.len()) as u64)
    };
    let places = [at("A1"), at("NA"), at("FA")];
    let got: Vec<Option<DiffValue>> = run_single("c++20", s, move |c| {
        let mut v = Vec::new();
        for p in &places {
            let e = (1..=100_000u32)
                .map(slip_kiln::kiln::ast::ExprId::new)
                .find(|&e| c.expr_place(e).as_ref() == Some(p))
                .expect("DeclRefExpr at place");
            v.push(c.eval_structural_for_differential(e, &HashMap::new()).ok());
        }
        v
    });
    assert_eq!(got[0], Some(DiffValue::Int { signed: false, width: 32, bits: 1 }));
    assert_eq!(
        got[1],
        Some(DiffValue::Int { signed: true, width: 64, bits: u128::from(u64::MAX) })
    );
    assert_eq!(got[2], Some(DiffValue::Int { signed: true, width: 16, bits: 3 }));
}

// ---------------------------------------------------------------------------
// N-a: the FP-pragma source fallback names the pragma it saw, and skips
// inactive preprocessor groups

#[test]
fn fr2_na_fp_pragma_fallback_names_active_pragma() {
    let c = "1.0 / 3.0 == 0.3333333333333333";
    let run = |pre: &str| {
        let s = format!("{pre}constexpr bool k = {c};\n");
        fr2_outcomes(
            &s,
            &Declared::none(),
            vec![fr2_constant(place_of(&s, c), AssumedValue::Bool(true))],
        )
        .remove(0)
    };
    // Inactive groups are not pragmas.
    for pre in [
        "#ifdef NOPE\n#pragma STDC FENV_ACCESS ON\n#endif\n",
        "#if 1\n#elif X\n#pragma STDC FENV_ACCESS ON\n#endif\n",
        "#ifdef NOPE\n#if 1\n#pragma STDC FENV_ROUND FE_UPWARD\n#endif\n#endif\n",
    ] {
        let out = run(pre);
        assert!(fr2_is_proved(&out), "{pre:?}: {out:?}");
    }
    // The active one is named; the inactive one is not.
    let out = run(
        "#if 0\n#pragma STDC FENV_ACCESS ON\n#else\n#pragma float_control(except, on)\n#endif\n",
    );
    let d = fr2_detail(&out);
    assert!(d.contains("`float_control`") && !d.contains("FENV_ACCESS"), "{out:?}");
    let out = run("#pragma STDC FENV_ACCESS ON\n");
    assert!(fr2_detail(&out).contains("`FENV_ACCESS`"), "{out:?}");
    // Backstop: the word in a comment still refuses (fail closed).
    let out = run("// FENV_ACCESS\n");
    assert!(matches!(out, ClaimOutcome::NotProved { .. }), "{out:?}");
}

// ---------------------------------------------------------------------------
// Reviewer mutant M2 (claims folded as manifestly constant-evaluated): a fold
// that is not manifest continues past conversions a constant expression
// rejects (clang's `EvaluateAsRValue` outside a constant context; Kiln's
// `Op::Cce`). Their run-time values are known on the target, so the claims
// are `Proved` with the non-manifest fold and not with a manifest one.

#[test]
fn fr2_m2_non_manifest_fold_continues_past_pointer_conversions() {
    // Ground truth (clang 19, x86_64): both conditions are true at run time
    // and neither is a constant expression (`.build/impl-186-fr2/cpp/m2.cpp`).
    let conds = ["(long)(void*)0 == 0", "reinterpret_cast<unsigned long>((int*)0) == 0"];
    let mut src = String::new();
    for (i, c) in conds.iter().enumerate() {
        let _ = writeln!(src, "int m{i}() {{ if ({c}) return 1; return 2; }}");
    }
    let mut claims = Vec::new();
    for c in &conds {
        claims.push(fr2_decided(place_of(&src, c), true, vec![]));
        claims.push(fr2_decided(place_of(&src, c), false, vec![]));
    }
    let outs = fr2_outcomes(&src, &Declared::none(), claims);
    for (i, c) in conds.iter().enumerate() {
        assert!(fr2_is_proved(&outs[2 * i]), "{c} true: {:?}", outs[2 * i]);
        assert!(!fr2_is_proved(&outs[2 * i + 1]), "{c} false: {:?}", outs[2 * i + 1]);
    }
}

// ===========================================================================
// WP-186 Fix Round 3 tests: WA1, WA2, SF-1, SF-2, N-b
// ===========================================================================

fn fr3_neutral(place: BytePlace, op: LogicalOp) -> TypedClaim {
    TypedClaim { kind: ClaimKind::Neutral(op), place, assumed: vec![] }
}

fn fr3_layout_refused(out: &ClaimOutcome) -> bool {
    matches!(
        out,
        ClaimOutcome::NotProved { reason: NotProvedReason::NotEvaluable { detail }, .. }
            if detail.contains("layout not available to the fold")
    )
}

fn fr3_kept_differs(out: &ClaimOutcome) -> bool {
    matches!(out, ClaimOutcome::NotProved { reason: NotProvedReason::KeptTypeDiffers { .. }, .. })
}

/// `constant` claims on `return <e>;` bodies: one per expression.
fn fr3_constants(prelude: &str, exprs: &[(&str, u64)]) -> Vec<ClaimOutcome> {
    let mut src = String::from(prelude);
    for (i, (e, _)) in exprs.iter().enumerate() {
        let _ = writeln!(src, "unsigned long q{i}() {{ return {e}; }}");
    }
    let claims = exprs
        .iter()
        .enumerate()
        .map(|(i, (e, v))| {
            let needle = format!("q{i}() {{ return {e};");
            let at = place_of(&src, &needle).lo as usize + needle.len() - e.len() - 1;
            let p = BytePlace::new(b"t.cpp", at as u64, (at + e.len()) as u64);
            fr2_constant(p, AssumedValue::Unsigned(*v))
        })
        .collect();
    fr2_outcomes(&src, &Declared::none(), claims)
}

const FR3_LAYOUT_PRELUDE: &str = "struct S1 { int a; int b; };\nstruct S2 { int a; int b; };\n\
    constexpr int s2c = sizeof(S2);\nstruct BF { int a : 3; int b : 30; };\nstruct E {};\n\
    struct VB : virtual S2 {};\ntypedef int V4 __attribute__((vector_size(16)));\n\
    template <class T> struct Id { using type = T; };\ntypedef S1 TS1;\ntypedef _BitInt(8) B8;\n\
    extern S1 o1;\nextern S2 o2;\n";

#[test]
fn fr3_wa1_layout_the_bridge_cannot_supply_not_evaluable() {
    // Every value is clang 19's on x86_64-unknown-linux-gnu (static_assert,
    // `.build/impl-186-fr3/cpp/wa1.cpp`); Kiln's read-only fold answers 0
    // for `sizeof` and 1 for `alignof` of each (K-new1).
    let refused: &[(&str, u64)] = &[
        ("sizeof(S1)", 8),
        ("alignof(S1)", 4),
        ("sizeof(TS1)", 8),
        ("sizeof(Id<S1>::type)", 8),
        ("sizeof(decltype(o1))", 8),
        ("sizeof o1", 8),
        ("sizeof(S1&)", 8),
        ("sizeof(S1[3])", 24),
        ("sizeof(BF)", 8),
        ("sizeof(E)", 1),
        ("sizeof(VB)", 16),
        ("alignof(VB)", 8),
        ("sizeof(_BitInt(8))", 1),
        ("sizeof(B8)", 1),
        ("sizeof(Id<_BitInt(8)>::type)", 1),
        ("sizeof(_BitInt(65))", 16),
        ("alignof(_BitInt(65))", 8),
        ("sizeof(_BitInt(129))", 24),
        ("sizeof(_BitInt(8)[3])", 3),
        ("sizeof(V4)", 16),
        ("alignof(V4)", 16),
    ];
    let outs = fr3_constants(FR3_LAYOUT_PRELUDE, refused);
    for ((e, v), o) in refused.iter().zip(&outs) {
        assert!(fr3_layout_refused(o), "{e} (clang {v}): {o:?}");
    }
    // Controls: layouts Sema computed, and types whose layout is the
    // target's, stay Proved with clang's values.
    let proved: &[(&str, u64)] = &[
        ("sizeof(S2)", 8),
        ("alignof(S2)", 4),
        ("sizeof(Id<S2>::type)", 8),
        ("sizeof(decltype(o2))", 8),
        ("sizeof(S2&)", 8),
        ("sizeof(S2[3])", 24),
        ("sizeof(int[4])", 16),
        ("sizeof(long double)", 16),
        ("alignof(long double)", 16),
        ("sizeof(__int128)", 16),
        ("alignof(__int128)", 16),
        ("sizeof(int&)", 4),
        ("sizeof(int S1::*)", 8),
        ("sizeof(void (S1::*)())", 16),
        ("sizeof(o2.a)", 4),
    ];
    let outs = fr3_constants(FR3_LAYOUT_PRELUDE, proved);
    for ((e, v), o) in proved.iter().zip(&outs) {
        assert!(fr2_is_proved(o), "{e} (clang {v}): {o:?}");
    }
}

#[test]
fn fr3_wa1_conditions_and_layout_reading_builtins() {
    // The reviewer's d06 (clang: every condition is true), plus the other
    // layout readers. Uncached `S` and `_BitInt` are refused; the cached
    // `U` and `int[4]` stay Proved.
    let s = "struct S { int a; int b; };\nint f() { if (sizeof(S) == 8) return 1; return 2; }\n\
             struct U { int a; int b; };\nconstexpr int us = sizeof(U);\nint h() { if (sizeof(U) == 8) return 1; return 2; }\n\
             struct W { long a; char c; };\nint k() { return alignof(W) == 8 ? 1 : 2; }\n\
             int m() { if (sizeof(int[4]) == 16) return 1; return 2; }\n\
             int n() { if (sizeof(_BitInt(8)) == 1) return 1; return 2; }\n\
             alignas(16) int av;\nint p() { if (alignof(av) == 16) return 1; return 2; }\n\
             enum __attribute__((aligned(8))) EA : char { ea };\nint r() { if (alignof(EA) == 8) return 1; return 2; }\n\
             typedef int I16 __attribute__((aligned(16)));\nint t() { if (alignof(I16) == 16) return 1; return 2; }\n\
             int u() { if (__builtin_bit_cast(unsigned char, (_BitInt(8))1) == 1) return 1; return 2; }\n\
             int v() { if (__builtin_bit_cast(unsigned, 1.0f) == 0x3f800000u) return 1; return 2; }\n\
             enum EC : short { ec };\nint w() { if (alignof(EC) == 2) return 1; return 2; }\n";
    let refused = [
        "sizeof(S) == 8",
        "alignof(W) == 8",
        "sizeof(_BitInt(8)) == 1",
        "alignof(av) == 16",
        "alignof(EA) == 8",
        "alignof(I16) == 16",
        "__builtin_bit_cast(unsigned char, (_BitInt(8))1) == 1",
    ];
    let proved = [
        "sizeof(U) == 8",
        "sizeof(int[4]) == 16",
        "__builtin_bit_cast(unsigned, 1.0f) == 0x3f800000u",
        "alignof(EC) == 2",
    ];
    let claims = refused.iter().chain(&proved).map(|c| fr2_decided(place_of(s, c), true, vec![]));
    let outs = fr2_outcomes(s, &Declared::none(), claims.collect());
    for (c, o) in refused.iter().zip(&outs) {
        assert!(fr3_layout_refused(o), "{c}: {o:?}");
    }
    for (c, o) in proved.iter().zip(&outs[refused.len()..]) {
        assert!(fr2_is_proved(o), "{c}: {o:?}");
    }
}

#[test]
fn fr3_wa2_d02_kept_type_differs_refused() {
    // The reviewer's d02. clang: `z()` gives 4294967295 (the kept `-1`
    // would give -1), `d()` 0.5 (would give 0), `y()` and `w()` 1 (would
    // give 5), `s()` 4 (would give 1).
    let s = "constexpr bool K = true;\nint x5 = 5;\nlong long z() { long long r = K ? -1 : 1u; return r; }\n\
             double d() { auto r = K ? 1 : 2.5; return r / 2; }\nint y() { int r = K && x5; return r; }\n\
             int w() { int r = !K || x5; return r; }\nunsigned long s() { return sizeof(K ? 'a' : 1); }\n";
    let outs = fr2_outcomes(
        s,
        &Declared::none(),
        vec![
            fr2_decided(nth_place_of(s, "K", 1), true, vec![]),
            fr2_decided(nth_place_of(s, "K", 2), true, vec![]),
            fr3_neutral(nth_place_of(s, "K", 3), LogicalOp::And),
            fr3_neutral(place_of(s, "!K"), LogicalOp::Or),
            fr2_decided(nth_place_of(s, "K", 5), true, vec![]),
        ],
    );
    for (i, o) in outs.iter().enumerate() {
        assert!(fr3_kept_differs(o), "d02 case {i}: {o:?}");
    }
}

#[test]
fn fr3_wa2_kept_operand_type_and_category() {
    let s = "constexpr bool K = true;\nconstexpr bool NK = false;\nbool xb = true;\nint x = 5, y = 6;\n\
             int* xp = &x;\nenum En { e0, e1 };\nEn xe = e1;\n\
             struct C { int v; };\nC c1{1}, c2{2};\nC mk();\n\
             int a1() { int r = K && xb; return r; }\nint a2() { if (NK || xb) return 1; return 2; }\n\
             bool a3() { return K && xb; }\nint a4() { int r = K ? x : y; return r; }\n\
             int a5() { int r = K ? x : 1; return r; }\nint a6() { int r = K ? 1 : 2; return r; }\n\
             unsigned long a7() { return sizeof(K ? x : y); }\nint a8() { C r = K ? c1 : c2; return r.v; }\n\
             unsigned long b1() { return sizeof(K && xb); }\nunsigned long b2() { return sizeof(K ? x : 1); }\n\
             int b3() { C r = K ? c1 : mk(); return r.v; }\nint b4() { if (K && xp) return 1; return 2; }\n\
             int b5() { if (NK || xe) return 1; return 2; }\n\
             struct M { M(); M(const M&); M(M&&); };\nM b6() { M a, b; return K ? a : b; }\n\
             struct Cv { operator int() const; };\nCv cv;\nint b7() { int r = K ? cv : 1; return r; }\n";
    let at = |fname: &str, needle: &str| {
        let lo = place_of(s, &format!("{fname}() ")).lo as usize;
        let rel = lo + s[lo..].find(needle).unwrap();
        BytePlace::new(b"t.cpp", rel as u64, (rel + needle.len()) as u64)
    };
    let claims = vec![
        // Controls, Proved: the kept operand has the parent's type, and its
        // category is the parent's or absorbed by the place.
        fr3_neutral(at("a1", "K"), LogicalOp::And),
        fr3_neutral(at("a2", "NK"), LogicalOp::Or),
        fr3_neutral(at("a3", "K"), LogicalOp::And),
        fr2_decided(at("a4", "K"), true, vec![]),
        fr2_decided(at("a5", "K"), true, vec![]),
        fr2_decided(at("a6", "K"), true, vec![]),
        fr2_decided(at("a7", "K"), true, vec![]),
        fr2_decided(at("a8", "K"), true, vec![]),
        // Refused: same type, a category the place does not absorb ...
        fr3_neutral(at("b1", "K"), LogicalOp::And),
        fr2_decided(at("b2", "K"), true, vec![]),
        fr2_decided(at("b3", "K"), true, vec![]),
        // ... another type ...
        fr3_neutral(at("b4", "K"), LogicalOp::And),
        fr3_neutral(at("b5", "NK"), LogicalOp::Or),
        // ... an implicitly movable `return` operand, a user conversion.
        fr2_decided(at("b6", "K"), true, vec![]),
        fr2_decided(at("b7", "K"), true, vec![]),
    ];
    let outs = fr2_outcomes(s, &Declared::none(), claims);
    for (i, o) in outs[..8].iter().enumerate() {
        assert!(fr2_is_proved(o), "control a{}: {o:?}", i + 1);
    }
    for (i, o) in outs[8..].iter().enumerate() {
        assert!(fr3_kept_differs(o), "b{}: {o:?}", i + 1);
    }
}

#[test]
fn fr3_sf1_inline_namespace_overload_is_ambiguous() {
    // `a::on` names both `a::v1::on(long)` (through the inline namespace)
    // and `a::on(int)`; clang calls `a::on(int)` for `a::on(7)`.
    let s = "namespace a { inline namespace v1 { bool on(long); } bool on(int); }\n\
             int f() { if (a::on(7)) return 1; return 2; }\n";
    let out =
        fr2_outcomes(s, &fr2_roots(&["a::on"]), vec![fr2_root_claim(s, "a::on(7)", 0, "a::on")])
            .remove(0);
    assert!(fr2_is_ambiguous(&out), "{out:?}");
    // The same with the second overload in an unnamed namespace of `a`
    // (an implicit using-directive, [namespace.unnamed]/1): `a::on` still
    // names two functions.
    let s = "namespace a { namespace { bool on(long); } bool on(int); }\n\
             int f() { if (a::on(7)) return 1; return 2; }\n";
    let out =
        fr2_outcomes(s, &fr2_roots(&["a::on"]), vec![fr2_root_claim(s, "a::on(7)", 0, "a::on")])
            .remove(0);
    assert!(fr2_is_ambiguous(&out), "unnamed: {out:?}");
    // A using-declaration in the unnamed namespace: only the scope set's
    // unnamed child finds it (Kiln's table for `a` does not hold it, and
    // its spelled name is `b::on`); clang calls `a::on(int)`.
    let s = "namespace b { bool on(long); }\nnamespace a { namespace { using b::on; } bool on(int); }\n\
             int f() { if (a::on(7)) return 1; return 2; }\n";
    let out =
        fr2_outcomes(s, &fr2_roots(&["a::on"]), vec![fr2_root_claim(s, "a::on(7)", 0, "a::on")])
            .remove(0);
    assert!(fr2_is_ambiguous(&out), "using in unnamed: {out:?}");
}

#[test]
fn fr3_sf2_orphan_duplicate_has_its_own_message() {
    // Kiln's parentless `LValueToRValue` duplicate on `kb` (K-new2), in
    // non-template code: the refusal must not say "inside a template".
    let s = "constexpr unsigned kb = 5;\nconstexpr unsigned kc = 6;\nint g() { return kb < kc; }\n";
    let out = fr2_outcomes(
        s,
        &Declared::none(),
        vec![fr2_constant(nth_place_of(s, "kb", 1), AssumedValue::Unsigned(5))],
    )
    .remove(0);
    let detail = fr2_detail(&out);
    assert!(detail.contains("parentless duplicate"), "{out:?}");
    assert!(!detail.contains("inside a template"), "{out:?}");
}

#[test]
fn fr3_nb_bool_root_value_for_enum_with_bool_underlying_type() {
    let s = "enum EB : bool { F, T };\nEB mode(int);\nint f() { if (mode(1) == T) return 1; return 2; }\n";
    for v in [AssumedValue::Bool(true), AssumedValue::Signed(1)] {
        let d = declared_with(vec![root_decl("mode", vec![AssumedValue::Signed(1)], v.clone())]);
        let st =
            root_site(place_of(s, "mode(1)"), "mode", vec![AssumedValue::Signed(1)], v.clone());
        let out =
            fr2_outcomes(s, &d, vec![fr2_decided(place_of(s, "mode(1) == T"), true, vec![st])])
                .remove(0);
        assert!(fr2_is_proved(&out), "{v:?}: {out:?}");
    }
}
