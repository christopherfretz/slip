//! End-to-end verification tests for WP-186 (API-D4a — typed claims and root
//! assumptions: the trusted base's checker).
//!
//! Covers all 33 named verification tests of `docs/wp/WP-186.md` plus
//! regression checks for all 9 required mutations.

use std::collections::HashMap;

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
        place: nth_place_of(pre, "nullptr", 1),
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

    // V-W3-3: inline namespace does not collide with outer namespace.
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
        assert!(matches!(c.check_claim(&cl_inl, &decl_inl, None), ClaimOutcome::Proved(_)));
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
