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
    let snippet = Snippet { files: &[("t.cpp", src)], main: "t.cpp", include: &[], std };
    parse_with_pp_record(&snippet, &Extra::default(), move |parsed| {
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
    bool operator&&(BoxBool rhs) const;
};
BoxBool flag();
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
