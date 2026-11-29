//! Per-claim-kind verification checks (`docs/design/08-transform-api-v1.md`
//! §7.3, §9.3 rules 1–4 and 7; WP-186 deliverables 5 and 6).
//!
//! Checks `neutral`, `decided`, `constant`, and `same_value` against the
//! pre-image AST (and post-image AST for `same_value`) and `Declared`.

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, VarEvalState};
use slip_kiln::kiln::ast::expr::{BinaryOp, ExprKind, UnaryOp};
use slip_kiln::kiln::ast::stmt::{IfKind, StmtKind};
use slip_kiln::kiln::ast::types::Quals;
use slip_kiln::kiln::ast::{DeclId, ExprId, StmtId};
use slip_kiln::kiln::pp::ExpFlags;
use slip_model::claims::{AssumedValue, BytePlace, ClaimKind, LogicalOp, TypedClaim};
use slip_model::declared::Declared;
use slip_verify::claims::{
    ClaimOutcome, ConfigDep, FindingReason, NotProvedReason, ProvedClaim, RootSiteReport,
    match_assumed_sites, validate_claim_assumptions,
};

use super::effects::{expr_contains_stmt_expr, find_side_effect, stmt_contains_stmt_expr};
use super::eval::{EvalErr, eval_expr, exp_overlaps_file_range};
use super::repr::{
    EvalValue, RootValueError, assumed_to_eval_checked, is_integral_or_enum_type,
    matches_assumed_value, qualified_decl_name, same_value_repr, scalar_non_pointer_type,
    type_display,
};
use super::roots::{RootLookup, canonical_function_counts};
use super::{Checker, ParentNode, peel_implicit_wrappers};

/// Check one [`TypedClaim`] against `declared` (and `post` for `same_value`).
#[allow(clippy::too_many_lines)]
pub fn check_claim(
    checker: &mut Checker<'_>,
    claim: &TypedClaim,
    declared: &Declared,
    mut post: Option<&mut Checker<'_>>,
) -> ClaimOutcome {
    // Step 1: Every assumption named by the claim MUST be declared in `Declared`
    // with the exact same value.
    if let Err(err) = validate_claim_assumptions(claim, declared) {
        let (reason, place) = *err;
        return ClaimOutcome::Finding { reason, place };
    }

    // Step 1b (W1): Fail closed (`NotProved`) on ANY claim place or assumed
    // root site inside a templated context (template pattern OR any
    // instantiation/specialisation).
    if let Some(why) = checker.place_template_refusal(&claim.place) {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::DisallowedShape {
                detail: format!("claim place is inside a template ({})", why.describe()),
            },
            place: claim.place.clone(),
        };
    }
    for site in &claim.assumed {
        if let Some(why) = checker.place_template_refusal(&site.place) {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::DisallowedShape {
                    detail: format!("assumed root site is inside a template ({})", why.describe()),
                },
                place: site.place.clone(),
            };
        }
    }
    if let ClaimKind::SameValue { landed } = &claim.kind
        && let Some(p) = post.as_deref_mut()
        && let Some(why) = p.place_template_refusal(landed)
    {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::DisallowedShape {
                detail: format!("landed place is inside a template ({})", why.describe()),
            },
            place: landed.clone(),
        };
    }

    // Step 2a (W3, FR2 W8): Report `Finding::AmbiguousRootCallee` whenever
    // qualified lookup of an assumed root's spelled name may find more than
    // one function (overloads, using-declarations, using-directives, inline
    // namespaces, function templates; `spec/verify.md` §11.3), or more than
    // one canonical `FunctionDecl` in the TU has that qualified name
    // (anonymous-namespace functions, template specialisations, instances
    // of member templates; FR1).
    if !claim.assumed.is_empty() {
        let fn_counts = canonical_function_counts(checker.unit.ast);
        for site in &claim.assumed {
            let by_name = fn_counts.get(&site.shape.callee).copied().unwrap_or(0);
            let by_lookup = match checker.root_lookup(&site.shape.callee) {
                RootLookup::Ambiguous { count } => count,
                RootLookup::Unique(_) | RootLookup::NotFound => 0,
            };
            let count = by_name.max(by_lookup);
            if count > 1 {
                return ClaimOutcome::Finding {
                    reason: FindingReason::AmbiguousRootCallee {
                        callee: site.shape.callee.clone(),
                        count,
                    },
                    place: site.place.clone(),
                };
            }
        }
    }

    // Step 2b: Find every root site in this unit ourselves (`08` §9.3 rule 4)
    // and verify every assumed site in the claim is one of the sites we found!
    let all_roots = checker.find_root_sites(declared);
    let matched_roots = match match_assumed_sites(&claim.assumed, &all_roots) {
        Ok(m) => m,
        Err(err) => {
            let (reason, place) = *err;
            return ClaimOutcome::Finding { reason, place };
        }
    };

    // Build `ExprId -> EvalValue` override map and `root_sites` set from the
    // trusted-base-verified root sites ONLY, keyed by the exact matched
    // `CallExpr` / `CXXMemberCallExpr` `ExprId` (W2) and validated against
    // the callee's return type (`08` §7.2 rule 6, W2/S2)!
    checker.ensure_index();
    let mut overrides: HashMap<ExprId, EvalValue> = HashMap::with_capacity(matched_roots.len());
    let mut root_exprs: HashSet<ExprId> = HashSet::with_capacity(matched_roots.len());
    let mut expr_to_report: HashMap<ExprId, RootSiteReport> =
        HashMap::with_capacity(matched_roots.len());
    for root in matched_roots {
        if root.expr_id == 0 {
            return ClaimOutcome::Finding {
                reason: FindingReason::AssumedSiteNotARoot { shape: root.shape.clone() },
                place: root.place.clone(),
            };
        }
        let expr_id = ExprId::new(root.expr_id);
        let call_ty = checker.unit.ast.exprs.get(expr_id).ty();
        let ev = match assumed_to_eval_checked(checker.unit.ast, &root.value, call_ty) {
            Ok(ev) => ev,
            Err(RootValueError::Unsupported(detail)) => {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::NotEvaluable { detail },
                    place: root.place.clone(),
                };
            }
            Err(RootValueError::Invalid(detail)) => {
                return ClaimOutcome::Finding {
                    reason: FindingReason::InvalidRootValue {
                        shape: root.shape.clone(),
                        callee_type: type_display(checker.unit.ast, call_ty),
                        detail,
                    },
                    place: root.place.clone(),
                };
            }
        };
        overrides.insert(expr_id, ev);
        root_exprs.insert(expr_id);
        expr_to_report.insert(expr_id, root.clone());
    }

    // Step 3: Locate the claimed expression node in the pre-image AST.
    let Some(expr) = checker.resolve_expr_at(&claim.place) else {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::NodeNotFound {
                detail: "claimed byte place matches no expression in pre-image AST".to_owned(),
            },
            place: claim.place.clone(),
        };
    };

    // Step 4: Dispatch per claim kind.
    match &claim.kind {
        ClaimKind::Neutral(claimed_op) => check_neutral(
            checker,
            expr,
            *claimed_op,
            &claim.place,
            &overrides,
            &root_exprs,
            &expr_to_report,
        ),
        ClaimKind::Decided(claimed_val) => check_decided(
            checker,
            expr,
            *claimed_val,
            &claim.place,
            &overrides,
            &root_exprs,
            &expr_to_report,
        ),
        ClaimKind::Constant(expected) => check_constant(
            checker,
            expr,
            expected,
            &claim.place,
            &overrides,
            &root_exprs,
            &expr_to_report,
        ),
        ClaimKind::SameValue { landed } => {
            let Some(written_pre) = checker.resolve_written_expr_at(&claim.place) else {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::NodeNotFound {
                        detail: "claimed byte place matches no expression in pre-image AST"
                            .to_owned(),
                    },
                    place: claim.place.clone(),
                };
            };
            check_same_value(
                checker,
                written_pre,
                &claim.place,
                landed,
                post,
                &overrides,
                &root_exprs,
                &expr_to_report,
            )
        }
    }
}

// ---------------------------------------------------------------------------
// `neutral(x)`: built-in `&&` or `||` parent FROM THE TREE (never from plan).

#[allow(clippy::too_many_lines)]
fn check_neutral(
    checker: &mut Checker<'_>,
    expr: ExprId,
    claimed_op: LogicalOp,
    claim_place: &BytePlace,
    overrides: &HashMap<ExprId, EvalValue>,
    root_exprs: &HashSet<ExprId>,
    expr_to_report: &HashMap<ExprId, RootSiteReport>,
) -> ClaimOutcome {
    // Walk up through transparent implicit casts / parens if needed to reach
    // the immediate enclosing operator node, ensuring we NEVER climb out of
    // the operand's own extent.
    let Some((op_parent, operand_child)) = find_logical_parent(checker, expr) else {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::DisallowedShape {
                detail: "parent of neutral operand is not a built-in `&&` or `||`".to_owned(),
            },
            place: claim_place.clone(),
        };
    };

    let ast = checker.unit.ast;
    // MUST be a built-in `BinaryOperator` with `LAnd` or `LOr` (from the tree!).
    // Overloaded `operator&&` / `operator||` are `CXXOperatorCallExpr` and are
    // rejected above / here!
    if ast.exprs.get(op_parent).kind() != ExprKind::BinaryOperator {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::DisallowedShape {
                detail: "parent is an overloaded operator, not built-in `&&` or `||`".to_owned(),
            },
            place: claim_place.clone(),
        };
    }
    let tree_op = match ast.exprs.binary_op(op_parent) {
        BinaryOp::LAnd => LogicalOp::And,
        BinaryOp::LOr => LogicalOp::Or,
        _ => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::DisallowedShape {
                    detail: "parent binary operator is not `&&` or `||`".to_owned(),
                },
                place: claim_place.clone(),
            };
        }
    };

    // If the plan named a different operator than the tree has, report a Finding!
    if tree_op != claimed_op {
        return ClaimOutcome::Finding {
            reason: FindingReason::OperatorMismatch {
                claimed: claimed_op.name(),
                actual: tree_op.name(),
            },
            place: claim_place.clone(),
        };
    }

    // Identify the other (kept) operand from the tree.
    let mut kids = Vec::new();
    ast.exprs.children_into(op_parent, &ast.lists, &mut kids);
    let [lhs, rhs] = kids.as_slice() else {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::DisallowedShape {
                detail: "malformed logical binary operator".to_owned(),
            },
            place: claim_place.clone(),
        };
    };
    let (lhs, rhs) = (*lhs, *rhs);
    let kept_expr = if operand_child == lhs {
        rhs
    } else if operand_child == rhs {
        lhs
    } else {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::DisallowedShape {
                detail: "claimed node is neither operand of parent logical operator".to_owned(),
            },
            place: claim_place.clone(),
        };
    };

    // Evaluate `expr` under overrides and compare against the tree operator's
    // neutral value (`true` for `&&`, `false` for `||`).
    let expected = tree_op.neutral_value();
    let mut used_roots = HashSet::new();
    let mut config_deps = Vec::new();
    let eval_res = eval_expr(checker, operand_child, overrides, &mut used_roots, &mut config_deps);
    match eval_res {
        Ok(val) => match val.as_bool() {
            Some(actual) if actual == expected => {}
            Some(actual) => {
                return ClaimOutcome::Finding {
                    reason: FindingReason::ValueMismatch {
                        expected: format!("bool({expected})"),
                        actual: format!("bool({actual})"),
                    },
                    place: claim_place.clone(),
                };
            }
            None => {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::NotEvaluable {
                        detail: "neutral operand did not evaluate to bool".to_owned(),
                    },
                    place: claim_place.clone(),
                };
            }
        },
        Err(EvalErr::InternalError(detail)) => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::InternalError { detail },
                place: claim_place.clone(),
            };
        }
        Err(EvalErr::ModeDependent(detail)) => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::NotEvaluable { detail },
                place: claim_place.clone(),
            };
        }
        Err(EvalErr::NotEvaluable(detail)) => {
            if let Some(eff) = find_side_effect(checker, operand_child, root_exprs, overrides) {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::SideEffect { detail: eff },
                    place: claim_place.clone(),
                };
            }
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::NotEvaluable { detail },
                place: claim_place.clone(),
            };
        }
    }

    // Side-effect check on the dropped operand.
    if let Some(eff) = find_side_effect(checker, operand_child, root_exprs, overrides) {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::SideEffect { detail: eff },
            place: claim_place.clone(),
        };
    }

    // W5: fail closed if either dropped or kept operand holds any StmtExpr.
    if expr_contains_stmt_expr(checker.unit.ast, operand_child)
        || expr_contains_stmt_expr(checker.unit.ast, kept_expr)
    {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::DisallowedShape {
                detail: "logical operand contains a GNU statement expression".to_owned(),
            },
            place: claim_place.clone(),
        };
    }

    // Macro check on dropped extent (the dropped operand + operator token).
    let kept_place = checker.expr_place(kept_expr);
    let mut dropped_ranges = vec![claim_place.clone()];
    if let (Some(parent_place), Some(kp)) = (checker.expr_place(op_parent), &kept_place)
        && parent_place.file == kp.file
    {
        if operand_child == lhs && parent_place.lo < kp.lo {
            dropped_ranges.push(BytePlace::new(parent_place.file.clone(), parent_place.lo, kp.lo));
        } else if operand_child == rhs && kp.hi < parent_place.hi {
            dropped_ranges.push(BytePlace::new(parent_place.file.clone(), kp.hi, parent_place.hi));
        }
    }
    if let Some(macro_name) = find_macro_in_dropped(checker, &dropped_ranges, &[operand_child], &[])
    {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::MacroInDroppedExtent { macro_name },
            place: claim_place.clone(),
        };
    }

    ClaimOutcome::Proved(build_proved(kept_place, &used_roots, expr_to_report, config_deps))
}

fn find_logical_parent(checker: &Checker<'_>, mut e: ExprId) -> Option<(ExprId, ExprId)> {
    let ast = checker.unit.ast;
    for _ in 0..16 {
        let parent = *checker.expr_parent.get(&e)?;
        match parent {
            ParentNode::Expr(p) => {
                let pk = ast.exprs.get(p).kind();
                if matches!(pk, ExprKind::BinaryOperator | ExprKind::CXXOperatorCallExpr) {
                    return Some((p, e));
                }
                if matches!(
                    pk,
                    ExprKind::ImplicitCastExpr
                        | ExprKind::ParenExpr
                        | ExprKind::ExprWithCleanups
                        | ExprKind::MaterializeTemporaryExpr
                ) {
                    e = p;
                    continue;
                }
                return None;
            }
            ParentNode::Stmt(_) => return None,
        }
    }
    None
}

// ---------------------------------------------------------------------------
// `decided(c)`: `if`, `?:`, `while`, `for`, `do`/`while` (`08` §9.3 rule 1).

enum DecidedParent {
    If(StmtId),
    CondOp(ExprId),
    While(StmtId),
    For(StmtId),
    DoWhile(StmtId),
}

#[allow(clippy::too_many_lines)]
fn check_decided(
    checker: &mut Checker<'_>,
    expr: ExprId,
    claimed_val: bool,
    claim_place: &BytePlace,
    overrides: &HashMap<ExprId, EvalValue>,
    root_exprs: &HashSet<ExprId>,
    expr_to_report: &HashMap<ExprId, RootSiteReport>,
) -> ClaimOutcome {
    let Some((parent, cond_expr)) = find_decided_parent(checker, expr) else {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::DisallowedShape {
                detail: "claimed node is not the condition of an `if`, `?:`, `while`, `for`, or `do`/`while`"
                    .to_owned(),
            },
            place: claim_place.clone(),
        };
    };

    let ast = checker.unit.ast;
    // Validate allowed construct shape & claimed boolean direction.
    #[allow(clippy::type_complexity)]
    let (kept_place, taken_stmt, untaken_stmt, taken_expr, untaken_expr, dropped_ranges): (
        Option<BytePlace>,
        Option<StmtId>,
        Option<StmtId>,
        Option<ExprId>,
        Option<ExprId>,
        Vec<BytePlace>,
    ) = match parent {
        DecidedParent::If(s) => {
            let kind = ast.stmts.if_kind(s);
            if kind != IfKind::Ordinary {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::DisallowedShape {
                        detail: format!("`if` kind `{kind:?}` is not an ordinary `if`"),
                    },
                    place: claim_place.clone(),
                };
            }
            let d = *ast.stmts.if_data(s);
            if d.init.is_some() {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::DisallowedShape {
                        detail: "`if` has an init-statement".to_owned(),
                    },
                    place: claim_place.clone(),
                };
            }
            if d.cond_var.is_some() {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::DisallowedShape {
                        detail: "`if` has a declaration in its condition".to_owned(),
                    },
                    place: claim_place.clone(),
                };
            }
            let (taken, untaken) = if claimed_val { (d.then, d.els) } else { (d.els, d.then) };
            let kept = taken.and_then(|st| checker.stmt_place(st));
            let mut drops = vec![claim_place.clone()];
            if let Some(st) = untaken
                && let Some(p) = checker.stmt_place(st)
            {
                drops.push(p);
            }
            if let Some(whole) = checker.stmt_place(s) {
                match &kept {
                    Some(kp) if kp.file == whole.file => {
                        if whole.lo < kp.lo {
                            drops.push(BytePlace::new(whole.file.clone(), whole.lo, kp.lo));
                        }
                        if kp.hi < whole.hi {
                            drops.push(BytePlace::new(whole.file.clone(), kp.hi, whole.hi));
                        }
                    }
                    None => drops.push(whole),
                    _ => {}
                }
            }
            (kept, taken, untaken, None, None, drops)
        }
        DecidedParent::CondOp(op_e) => {
            let [then_e, else_e] = ast.exprs.cond_arms(op_e);
            let (taken, untaken) = if claimed_val { (then_e, else_e) } else { (else_e, then_e) };
            let kept = checker.expr_place(taken);
            let mut drops = vec![claim_place.clone()];
            if let Some(up) = checker.expr_place(untaken) {
                drops.push(up);
            }
            if let (Some(whole), Some(kp)) = (checker.expr_place(op_e), &kept)
                && whole.file == kp.file
            {
                if whole.lo < kp.lo {
                    drops.push(BytePlace::new(whole.file.clone(), whole.lo, kp.lo));
                }
                if kp.hi < whole.hi {
                    drops.push(BytePlace::new(whole.file.clone(), kp.hi, whole.hi));
                }
            }
            (kept, None, None, Some(taken), Some(untaken), drops)
        }
        DecidedParent::While(s) => {
            let d = *ast.stmts.loop_data(s);
            if d.cond_var.is_some() {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::DisallowedShape {
                        detail: "`while` has a declaration in its condition".to_owned(),
                    },
                    place: claim_place.clone(),
                };
            }
            // `while` is allowed for `false` ONLY! (`while (true)` is an
            // infinite loop, NEVER justified as a decided drop.)
            if claimed_val {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::DisallowedShape {
                        detail: "`while` condition decided `true` is not allowed".to_owned(),
                    },
                    place: claim_place.clone(),
                };
            }
            let mut drops = vec![claim_place.clone()];
            if let Some(whole) = checker.stmt_place(s) {
                drops.push(whole);
            }
            (None, None, d.body, None, None, drops)
        }
        DecidedParent::For(s) => {
            let d = *ast.stmts.loop_data(s);
            if d.init.is_some() {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::DisallowedShape {
                        detail: "`for` has an init-statement".to_owned(),
                    },
                    place: claim_place.clone(),
                };
            }
            if d.cond_var.is_some() {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::DisallowedShape {
                        detail: "`for` has a declaration in its condition".to_owned(),
                    },
                    place: claim_place.clone(),
                };
            }
            // `for` is allowed for `false` ONLY!
            if claimed_val {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::DisallowedShape {
                        detail: "`for` condition decided `true` is not allowed".to_owned(),
                    },
                    place: claim_place.clone(),
                };
            }
            let mut drops = vec![claim_place.clone()];
            if let Some(whole) = checker.stmt_place(s) {
                drops.push(whole);
            }
            (None, None, d.body, None, d.inc, drops)
        }
        DecidedParent::DoWhile(s) => {
            let d = *ast.stmts.loop_data(s);
            // `do`/`while` is allowed for `false` ONLY!
            if claimed_val {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::DisallowedShape {
                        detail: "`do`/`while` condition decided `true` is not allowed".to_owned(),
                    },
                    place: claim_place.clone(),
                };
            }
            // Body must hold no `break` or `continue` bound to this `do`/`while`
            // (and no GNU `StmtExpr`, W5).
            if let Some(body) = d.body
                && let Some(kw) = body_has_bound_break_or_continue(ast, body)
            {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::DisallowedShape {
                        detail: format!("`do`/`while` body contains `{kw}` bound to the loop"),
                    },
                    place: claim_place.clone(),
                };
            }
            let kept = d.body.and_then(|b| checker.stmt_place(b));
            let mut drops = vec![claim_place.clone()];
            if let (Some(whole), Some(kp)) = (checker.stmt_place(s), &kept)
                && whole.file == kp.file
            {
                if whole.lo < kp.lo {
                    drops.push(BytePlace::new(whole.file.clone(), whole.lo, kp.lo));
                }
                if kp.hi < whole.hi {
                    drops.push(BytePlace::new(whole.file.clone(), kp.hi, whole.hi));
                }
            }
            (kept, d.body, None, None, None, drops)
        }
    };

    // Evaluate condition `cond_expr` under overrides.
    let mut used_roots = HashSet::new();
    let mut config_deps = Vec::new();
    let eval_res = eval_expr(checker, cond_expr, overrides, &mut used_roots, &mut config_deps);
    match eval_res {
        Ok(val) => match val.as_bool() {
            Some(actual) if actual == claimed_val => {}
            Some(actual) => {
                return ClaimOutcome::Finding {
                    reason: FindingReason::ValueMismatch {
                        expected: format!("bool({claimed_val})"),
                        actual: format!("bool({actual})"),
                    },
                    place: claim_place.clone(),
                };
            }
            None => {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::NotEvaluable {
                        detail: "condition did not evaluate to bool".to_owned(),
                    },
                    place: claim_place.clone(),
                };
            }
        },
        Err(EvalErr::InternalError(detail)) => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::InternalError { detail },
                place: claim_place.clone(),
            };
        }
        Err(EvalErr::ModeDependent(detail)) => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::NotEvaluable { detail },
                place: claim_place.clone(),
            };
        }
        Err(EvalErr::NotEvaluable(detail)) => {
            if let Some(eff) = find_side_effect(checker, cond_expr, root_exprs, overrides) {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::SideEffect { detail: eff },
                    place: claim_place.clone(),
                };
            }
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::NotEvaluable { detail },
                place: claim_place.clone(),
            };
        }
    }

    // Condition must have no side effect.
    if let Some(eff) = find_side_effect(checker, cond_expr, root_exprs, overrides) {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::SideEffect { detail: eff },
            place: claim_place.clone(),
        };
    }

    // W5: Fail closed if ANY dropped OR kept body/arm/condition contains a GNU
    // statement expression (`StmtExpr`).
    let ast = checker.unit.ast;
    if expr_contains_stmt_expr(ast, cond_expr)
        || untaken_stmt.is_some_and(|st| stmt_contains_stmt_expr(ast, st))
        || taken_stmt.is_some_and(|st| stmt_contains_stmt_expr(ast, st))
        || untaken_expr.is_some_and(|e| expr_contains_stmt_expr(ast, e))
        || taken_expr.is_some_and(|e| expr_contains_stmt_expr(ast, e))
    {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::DisallowedShape {
                detail: "dropped or kept body contains a GNU statement expression".to_owned(),
            },
            place: claim_place.clone(),
        };
    }
    if let Some(st) = untaken_stmt {
        if let Some(label) = find_reachable_label_in_stmt(ast, st) {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::LabelInUntakenBranch { label },
                place: claim_place.clone(),
            };
        }
        if let Some(coro) = find_coroutine_in_stmt(ast, st) {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::CoroutineInDroppedPart { kind: coro },
                place: claim_place.clone(),
            };
        }
    }
    if let Some(ue) = untaken_expr
        && let Some(coro) = find_coroutine_in_expr(ast, ue)
    {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::CoroutineInDroppedPart { kind: coro },
            place: claim_place.clone(),
        };
    }
    if let Some(coro) = find_coroutine_in_expr(ast, cond_expr) {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::CoroutineInDroppedPart { kind: coro },
            place: claim_place.clone(),
        };
    }

    // Macro invocation check across all dropped extents (`08` §9.3 rule 7).
    let mut dropped_exprs = vec![cond_expr];
    if let Some(ue) = untaken_expr {
        dropped_exprs.push(ue);
    }
    let dropped_stmts: Vec<StmtId> = untaken_stmt.into_iter().collect();
    if let Some(macro_name) =
        find_macro_in_dropped(checker, &dropped_ranges, &dropped_exprs, &dropped_stmts)
    {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::MacroInDroppedExtent { macro_name },
            place: claim_place.clone(),
        };
    }

    ClaimOutcome::Proved(build_proved(kept_place, &used_roots, expr_to_report, config_deps))
}

fn find_decided_parent(checker: &Checker<'_>, mut e: ExprId) -> Option<(DecidedParent, ExprId)> {
    let ast = checker.unit.ast;
    for _ in 0..16 {
        let parent = *checker.expr_parent.get(&e)?;
        match parent {
            ParentNode::Stmt(s) => {
                return match ast.stmts.get(s).kind() {
                    StmtKind::IfStmt if ast.stmts.if_data(s).cond == Some(e) => {
                        Some((DecidedParent::If(s), e))
                    }
                    StmtKind::WhileStmt if ast.stmts.loop_data(s).cond == Some(e) => {
                        Some((DecidedParent::While(s), e))
                    }
                    StmtKind::ForStmt if ast.stmts.loop_data(s).cond == Some(e) => {
                        Some((DecidedParent::For(s), e))
                    }
                    StmtKind::DoStmt if ast.stmts.loop_data(s).cond == Some(e) => {
                        Some((DecidedParent::DoWhile(s), e))
                    }
                    _ => None,
                };
            }
            ParentNode::Expr(p) => {
                let pk = ast.exprs.get(p).kind();
                if pk == ExprKind::ConditionalOperator
                    && ast.exprs.first_child(p, &ast.lists) == Some(e)
                {
                    return Some((DecidedParent::CondOp(p), e));
                }
                if matches!(
                    pk,
                    ExprKind::ImplicitCastExpr
                        | ExprKind::ParenExpr
                        | ExprKind::ExprWithCleanups
                        | ExprKind::MaterializeTemporaryExpr
                ) {
                    e = p;
                    continue;
                }
                return None;
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// `constant(e)`: evaluates to `expected`, no side effect, no macro in drop.

fn check_constant(
    checker: &mut Checker<'_>,
    expr: ExprId,
    expected: &AssumedValue,
    claim_place: &BytePlace,
    overrides: &HashMap<ExprId, EvalValue>,
    root_exprs: &HashSet<ExprId>,
    expr_to_report: &HashMap<ExprId, RootSiteReport>,
) -> ClaimOutcome {
    let mut used_roots = HashSet::new();
    let mut config_deps = Vec::new();
    let eval_res = eval_expr(checker, expr, overrides, &mut used_roots, &mut config_deps);
    match eval_res {
        Ok(actual) => {
            if !matches_assumed_value(&actual, expected) {
                return ClaimOutcome::Finding {
                    reason: FindingReason::ValueMismatch {
                        expected: format!("{expected:?}"),
                        actual: actual.format_human(),
                    },
                    place: claim_place.clone(),
                };
            }
        }
        Err(EvalErr::InternalError(detail)) => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::InternalError { detail },
                place: claim_place.clone(),
            };
        }
        Err(EvalErr::ModeDependent(detail)) => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::NotEvaluable { detail },
                place: claim_place.clone(),
            };
        }
        Err(EvalErr::NotEvaluable(detail)) => {
            if let Some(eff) = find_side_effect(checker, expr, root_exprs, overrides) {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::SideEffect { detail: eff },
                    place: claim_place.clone(),
                };
            }
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::NotEvaluable { detail },
                place: claim_place.clone(),
            };
        }
    }

    if let Some(eff) = find_side_effect(checker, expr, root_exprs, overrides) {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::SideEffect { detail: eff },
            place: claim_place.clone(),
        };
    }

    if let Some(macro_name) =
        find_macro_in_dropped(checker, std::slice::from_ref(claim_place), &[expr], &[])
    {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::MacroInDroppedExtent { macro_name },
            place: claim_place.clone(),
        };
    }

    ClaimOutcome::Proved(build_proved(None, &used_roots, expr_to_report, config_deps))
}

// ---------------------------------------------------------------------------
// `same_value(e, landed)` (`08` §7.3 rules 4 & 5, WP-186 deliverable 5).

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn check_same_value(
    pre: &mut Checker<'_>,
    pre_expr: ExprId,
    claim_place: &BytePlace,
    landed_place: &BytePlace,
    post: Option<&mut Checker<'_>>,
    overrides: &HashMap<ExprId, EvalValue>,
    root_exprs: &HashSet<ExprId>,
    expr_to_report: &HashMap<ExprId, RootSiteReport>,
) -> ClaimOutcome {
    let Some(post) = post else {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::NodeNotFound {
                detail: "post-image unit required to check same_value".to_owned(),
            },
            place: claim_place.clone(),
        };
    };

    let Some(post_expr) = post.resolve_written_expr_at(landed_place) else {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::NodeNotFound {
                detail: "landed byte place matches no expression in post-image AST".to_owned(),
            },
            place: landed_place.clone(),
        };
    };

    // 1. Both expressions must have a cv-unqualified scalar non-pointer type
    //    after lvalue-to-rvalue conversion (arithmetic, enum, bool, nullptr_t).
    //    Array types (e.g. `"abc"` / `kName`), pointers, member pointers, and
    //    class types are rejected as DisallowedShape!
    let pre_raw_expr = peel_implicit_wrappers(pre.unit.ast, pre_expr);
    let post_raw_expr = peel_implicit_wrappers(post.unit.ast, post_expr);
    let pre_ty_raw = pre.unit.ast.exprs.get(pre_raw_expr).ty();
    let post_ty_raw = post.unit.ast.exprs.get(post_raw_expr).ty();

    let pre_ty = match scalar_non_pointer_type(pre.unit.ast, pre_ty_raw) {
        Ok(k) => k,
        Err(detail) => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::DisallowedShape { detail },
                place: claim_place.clone(),
            };
        }
    };
    let post_ty = match scalar_non_pointer_type(post.unit.ast, post_ty_raw) {
        Ok(k) => k,
        Err(detail) => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::DisallowedShape { detail },
                place: landed_place.clone(),
            };
        }
    };

    if pre_ty != post_ty {
        return ClaimOutcome::Finding {
            reason: FindingReason::TypeMismatch {
                pre_type: pre_ty.display(),
                landed_type: post_ty.display(),
            },
            place: claim_place.clone(),
        };
    }

    // 2. The landed expression MUST be usable in constant expressions
    //    (`constexpr` variable, enumerator, or `const` non-volatile integral
    //    or enumeration variable with a constant initialiser).
    if let Err(reason) = check_usable_in_constant_expressions(post, post_raw_expr) {
        return ClaimOutcome::NotProved { reason, place: landed_place.clone() };
    }

    // 3. Evaluate BOTH pre-image and post-image expressions and check no side
    //    effects on either.
    let mut used_roots = HashSet::new();
    let mut config_deps = Vec::new();
    let pre_val = match eval_expr(pre, pre_expr, overrides, &mut used_roots, &mut config_deps) {
        Ok(v) => v,
        Err(EvalErr::InternalError(detail)) => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::InternalError { detail },
                place: claim_place.clone(),
            };
        }
        Err(e) => {
            return ClaimOutcome::NotProved {
                reason: NotProvedReason::NotEvaluable { detail: e.message() },
                place: claim_place.clone(),
            };
        }
    };
    let empty_overrides = HashMap::new();
    let empty_roots = HashSet::new();
    let mut post_used = HashSet::new();
    let mut post_deps = Vec::new();
    let post_val =
        match eval_expr(post, post_expr, &empty_overrides, &mut post_used, &mut post_deps) {
            Ok(v) => v,
            Err(EvalErr::InternalError(detail)) => {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::InternalError { detail },
                    place: landed_place.clone(),
                };
            }
            Err(e) => {
                return ClaimOutcome::NotProved {
                    reason: NotProvedReason::NotEvaluable { detail: e.message() },
                    place: landed_place.clone(),
                };
            }
        };
    config_deps.extend(post_deps);

    if let Some(eff) = find_side_effect(pre, pre_expr, root_exprs, overrides) {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::SideEffect { detail: eff },
            place: claim_place.clone(),
        };
    }
    if let Some(eff) = find_side_effect(post, post_expr, &empty_roots, &empty_overrides) {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::SideEffect { detail: eff },
            place: landed_place.clone(),
        };
    }

    // 4. Compare by VALUE REPRESENTATION (padding bits ignored; `-0.0 != +0.0`;
    //    NaNs by payload; `nullptr_t` equal).
    if !same_value_repr(&pre_val, &post_val) {
        return ClaimOutcome::Finding {
            reason: FindingReason::ValueMismatch {
                expected: pre_val.format_human(),
                actual: post_val.format_human(),
            },
            place: claim_place.clone(),
        };
    }

    // 5. Macro check on the replaced (dropped) pre-image extent.
    if let Some(macro_name) =
        find_macro_in_dropped(pre, std::slice::from_ref(claim_place), &[pre_expr], &[])
    {
        return ClaimOutcome::NotProved {
            reason: NotProvedReason::MacroInDroppedExtent { macro_name },
            place: claim_place.clone(),
        };
    }

    ClaimOutcome::Proved(build_proved(None, &used_roots, expr_to_report, config_deps))
}

/// Check `08` §7.3 rule 5 / WP-186 deliverable 5: `landed` is usable in
/// constant expressions (a `constexpr` variable, an enumerator, or a `const`
/// non-volatile integral or enumeration variable with a constant initialiser).
fn check_usable_in_constant_expressions(
    post: &mut Checker<'_>,
    expr: ExprId,
) -> Result<(), NotProvedReason> {
    let disallowed = |detail: String| NotProvedReason::DisallowedShape { detail };
    let ast = post.unit.ast;
    let node = ast.exprs.get(expr);
    let target_decl: DeclId = match node.kind() {
        ExprKind::DeclRefExpr | ExprKind::MemberExpr => ast.exprs.decl(expr),
        other => {
            return Err(disallowed(format!(
                "landed expression `{other:?}` is not a named constant usable in constant expressions"
            )));
        }
    };
    let def = ast.definition(target_decl).unwrap_or_else(|| ast.first(target_decl));
    let decl_node = ast.decls.get(def);
    match decl_node.kind() {
        DeclKind::EnumConstant => Ok(()),
        DeclKind::Var => {
            let var_ty = decl_node
                .ty()
                .ok_or_else(|| disallowed("landed variable has no type".to_owned()))?;
            let quals = ast.types.effective_quals(var_ty);
            if quals.contains(Quals::VOLATILE) {
                return Err(disallowed("landed variable is volatile".to_owned()));
            }
            let var = ast
                .decls
                .var(def)
                .ok_or_else(|| disallowed("landed variable has no VarData".to_owned()))?;
            let is_constexpr = var.spec.is_constexpr();
            let is_const_integral_or_enum =
                quals.contains(Quals::CONST) && is_integral_or_enum_type(ast, var_ty);
            if !is_constexpr && !is_const_integral_or_enum {
                return Err(disallowed(format!(
                    "landed variable `{}` is neither `constexpr` nor a `const` integral/enumeration variable",
                    qualified_decl_name(ast, def)
                )));
            }
            // Must have a constant initialiser (NOT dynamic initialisation like
            // `const int kAnswer = compute();`).
            let init = var.init.ok_or_else(|| {
                disallowed(format!(
                    "landed variable `{}` has no initialiser",
                    qualified_decl_name(ast, def)
                ))
            })?;
            match var.eval.state() {
                VarEvalState::Value(_) => Ok(()),
                VarEvalState::NotConstant => Err(disallowed(format!(
                    "landed variable `{}` is dynamically initialised (not usable in constant expressions)",
                    qualified_decl_name(ast, def)
                ))),
                VarEvalState::NotEvaluated | VarEvalState::Evaluating => {
                    // Verify via Kiln's constant fold on the initialiser (M1 catch_unwind!).
                    match post.kiln_try_fold_raw(init) {
                        Ok(Some(_)) => Ok(()),
                        Ok(None) => Err(disallowed(format!(
                            "landed variable `{}` does not have a constant initialiser",
                            qualified_decl_name(post.unit.ast, def)
                        ))),
                        Err(detail) => Err(NotProvedReason::InternalError { detail }),
                    }
                }
            }
        }
        other => Err(disallowed(format!(
            "landed declaration kind `{other:?}` is not usable in constant expressions"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Untaken branch scans: reachable labels, `break`/`continue`, coroutines, macros.

/// True if a `do`/`while` body contains a `break` or `continue` bound to THIS
/// `do`/`while` loop, OR any GNU statement expression (`StmtExpr`, W5):
/// - `break` binds to the innermost enclosing loop OR `switch` (so do NOT
///   descend into nested loops or nested `switch` for `break`).
/// - `continue` binds to the innermost enclosing loop ONLY (so DO descend into
///   nested `switch`, do NOT descend into nested loops).
/// - Neither crosses lambda/local-class function boundaries.
/// - Any `StmtExpr` anywhere in `body` fails closed immediately (W5).
fn body_has_bound_break_or_continue(ast: &Ast, body: StmtId) -> Option<&'static str> {
    if stmt_contains_stmt_expr(ast, body) {
        return Some("statement expression");
    }
    // `(stmt, inside_switch)`: when `inside_switch`, `break` belongs to the
    // switch, not the enclosing `do`/`while`, while `continue` still binds to
    // the enclosing `do`/`while`.
    let mut stack = vec![(body, false)];
    while let Some((s, in_switch)) = stack.pop() {
        match ast.stmts.get(s).kind() {
            StmtKind::BreakStmt if !in_switch => return Some("break"),
            StmtKind::ContinueStmt => return Some("continue"),
            StmtKind::SwitchStmt => {
                let d = ast.stmts.switch_data(s);
                stack.push((d.body, true));
            }
            StmtKind::CompoundStmt => {
                for child in ast.lists.iter::<StmtId>(ast.stmts.compound_body(s)) {
                    stack.push((child, in_switch));
                }
            }
            StmtKind::IfStmt => {
                let d = ast.stmts.if_data(s);
                if let Some(t) = d.then {
                    stack.push((t, in_switch));
                }
                if let Some(el) = d.els {
                    stack.push((el, in_switch));
                }
            }
            StmtKind::CaseStmt => {
                stack.push((ast.stmts.case_data(s).sub, in_switch));
            }
            StmtKind::DefaultStmt => {
                stack.push((ast.stmts.default_sub(s), in_switch));
            }
            StmtKind::LabelStmt | StmtKind::AttributedStmt => {
                stack.push((ast.stmts.sub_stmt(s), in_switch));
            }
            StmtKind::CXXTryStmt => {
                stack.push((ast.stmts.try_block(s), in_switch));
                for h in ast.lists.iter::<StmtId>(ast.stmts.try_handlers(s)) {
                    stack.push((h, in_switch));
                }
            }
            StmtKind::CXXCatchStmt => {
                stack.push((ast.stmts.catch_block(s), in_switch));
            }
            _ => {}
        }
    }
    None
}

/// Find any label inside `stmt` that is reachable from outside `stmt`, OR any
/// GNU statement expression (`StmtExpr`, W5):
/// - Any `StmtKind::LabelStmt` anywhere in `stmt` (except inside nested
///   lambdas/local class methods, which are separate functions).
/// - Any `StmtKind::CaseStmt` or `StmtKind::DefaultStmt` NOT inside a nested
///   `StmtKind::SwitchStmt` (so it belongs to an enclosing `switch`!).
/// - Any `ExprKind::StmtExpr` anywhere in `stmt` fails closed immediately (W5).
fn find_reachable_label_in_stmt(ast: &Ast, root: StmtId) -> Option<String> {
    if stmt_contains_stmt_expr(ast, root) {
        return Some("<stmt-expr>".to_owned());
    }
    // `(stmt, inside_nested_switch)`
    let mut stack = vec![(root, false)];
    while let Some((s, in_nested_switch)) = stack.pop() {
        match ast.stmts.get(s).kind() {
            StmtKind::LabelStmt => {
                let ld = ast.stmts.label_decl(s);
                return Some(qualified_decl_name(ast, ld));
            }
            StmtKind::CaseStmt => {
                if !in_nested_switch {
                    return Some("case".to_owned());
                }
                stack.push((ast.stmts.case_data(s).sub, true));
            }
            StmtKind::DefaultStmt => {
                if !in_nested_switch {
                    return Some("default".to_owned());
                }
                stack.push((ast.stmts.default_sub(s), true));
            }
            StmtKind::SwitchStmt => {
                // Inside a nested switch, `case`/`default` belong to that
                // nested switch (NOT reachable from outside `root`), while
                // named `LabelStmt`s are STILL function-scoped!
                let d = ast.stmts.switch_data(s);
                if let Some(init) = d.init {
                    stack.push((init, in_nested_switch));
                }
                stack.push((d.body, true));
            }
            StmtKind::CompoundStmt => {
                for child in ast.lists.iter::<StmtId>(ast.stmts.compound_body(s)) {
                    stack.push((child, in_nested_switch));
                }
            }
            StmtKind::IfStmt => {
                let d = ast.stmts.if_data(s);
                if let Some(init) = d.init {
                    stack.push((init, in_nested_switch));
                }
                if let Some(t) = d.then {
                    stack.push((t, in_nested_switch));
                }
                if let Some(el) = d.els {
                    stack.push((el, in_nested_switch));
                }
            }
            StmtKind::WhileStmt | StmtKind::DoStmt | StmtKind::ForStmt => {
                let d = ast.stmts.loop_data(s);
                if let Some(init) = d.init {
                    stack.push((init, in_nested_switch));
                }
                if let Some(b) = d.body {
                    stack.push((b, in_nested_switch));
                }
            }
            StmtKind::CXXForRangeStmt => {
                let d = ast.stmts.range_for_data(s);
                if let Some(init) = d.init {
                    stack.push((init, in_nested_switch));
                }
                stack.push((d.body, in_nested_switch));
            }
            StmtKind::AttributedStmt => {
                stack.push((ast.stmts.sub_stmt(s), in_nested_switch));
            }
            StmtKind::CXXTryStmt => {
                stack.push((ast.stmts.try_block(s), in_nested_switch));
                for h in ast.lists.iter::<StmtId>(ast.stmts.try_handlers(s)) {
                    stack.push((h, in_nested_switch));
                }
            }
            StmtKind::CXXCatchStmt => {
                stack.push((ast.stmts.catch_block(s), in_nested_switch));
            }
            StmtKind::ExprStmt => {
                // GNU statement expressions can contain labels!
                if let Some(lbl) =
                    find_reachable_label_in_expr(ast, ast.stmts.expr_stmt_expr(s), in_nested_switch)
                {
                    return Some(lbl);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_reachable_label_in_expr(ast: &Ast, root: ExprId, in_nested_switch: bool) -> Option<String> {
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();
    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        match ast.exprs.get(e).kind() {
            ExprKind::LambdaExpr => continue,
            ExprKind::StmtExpr => {
                let st = StmtId::new(ast.exprs.get(e).a());
                if !in_nested_switch && let Some(lbl) = find_reachable_label_in_stmt(ast, st) {
                    return Some(lbl);
                }
            }
            _ => {}
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }
    None
}

/// Find any `co_await`, `co_yield`, or `co_return` in statement `root`
/// (not descending into nested lambdas or local class methods).
#[allow(clippy::too_many_lines)]
fn find_coroutine_in_stmt(ast: &Ast, root: StmtId) -> Option<&'static str> {
    let mut stack = vec![root];
    while let Some(s) = stack.pop() {
        match ast.stmts.get(s).kind() {
            StmtKind::CoreturnStmt => return Some("co_return"),
            StmtKind::CompoundStmt => {
                stack.extend(ast.lists.iter::<StmtId>(ast.stmts.compound_body(s)));
            }
            StmtKind::IfStmt => {
                let d = ast.stmts.if_data(s);
                if let Some(init) = d.init {
                    stack.push(init);
                }
                if let Some(c) = d.cond
                    && let Some(k) = find_coroutine_in_expr(ast, c)
                {
                    return Some(k);
                }
                if let Some(t) = d.then {
                    stack.push(t);
                }
                if let Some(el) = d.els {
                    stack.push(el);
                }
            }
            StmtKind::WhileStmt | StmtKind::DoStmt | StmtKind::ForStmt => {
                let d = ast.stmts.loop_data(s);
                if let Some(init) = d.init {
                    stack.push(init);
                }
                if let Some(c) = d.cond
                    && let Some(k) = find_coroutine_in_expr(ast, c)
                {
                    return Some(k);
                }
                if let Some(inc) = d.inc
                    && let Some(k) = find_coroutine_in_expr(ast, inc)
                {
                    return Some(k);
                }
                if let Some(b) = d.body {
                    stack.push(b);
                }
            }
            StmtKind::SwitchStmt => {
                let d = ast.stmts.switch_data(s);
                if let Some(init) = d.init {
                    stack.push(init);
                }
                if let Some(k) = find_coroutine_in_expr(ast, d.cond) {
                    return Some(k);
                }
                stack.push(d.body);
            }
            StmtKind::CaseStmt => {
                stack.push(ast.stmts.case_data(s).sub);
            }
            StmtKind::DefaultStmt => {
                stack.push(ast.stmts.default_sub(s));
            }
            StmtKind::LabelStmt | StmtKind::AttributedStmt => {
                stack.push(ast.stmts.sub_stmt(s));
            }
            StmtKind::ExprStmt => {
                if let Some(k) = find_coroutine_in_expr(ast, ast.stmts.expr_stmt_expr(s)) {
                    return Some(k);
                }
            }
            StmtKind::ReturnStmt => {
                if let Some(e) = ast.stmts.return_value(s)
                    && let Some(k) = find_coroutine_in_expr(ast, e)
                {
                    return Some(k);
                }
            }
            StmtKind::DeclStmt => {
                for d in ast.lists.iter::<DeclId>(ast.stmts.decl_stmt_decls(s)) {
                    if ast.decls.get(d).kind() == DeclKind::Var
                        && let Some(init) = ast.decls.var(d).and_then(|v| v.init)
                        && let Some(k) = find_coroutine_in_expr(ast, init)
                    {
                        return Some(k);
                    }
                }
            }
            StmtKind::CXXTryStmt => {
                stack.push(ast.stmts.try_block(s));
                stack.extend(ast.lists.iter::<StmtId>(ast.stmts.try_handlers(s)));
            }
            StmtKind::CXXCatchStmt => {
                stack.push(ast.stmts.catch_block(s));
            }
            StmtKind::CXXForRangeStmt => {
                let d = ast.stmts.range_for_data(s);
                if let Some(init) = d.init {
                    stack.push(init);
                }
                if let Some(c) = d.cond
                    && let Some(k) = find_coroutine_in_expr(ast, c)
                {
                    return Some(k);
                }
                if let Some(inc) = d.inc
                    && let Some(k) = find_coroutine_in_expr(ast, inc)
                {
                    return Some(k);
                }
                stack.push(d.body);
            }
            _ => {}
        }
    }
    None
}

fn find_coroutine_in_expr(ast: &Ast, root: ExprId) -> Option<&'static str> {
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();
    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        match ast.exprs.get(e).kind() {
            ExprKind::LambdaExpr => continue,
            ExprKind::CoawaitExpr | ExprKind::DependentCoawaitExpr => return Some("co_await"),
            ExprKind::UnaryOperator if ast.exprs.unary_op(e) == UnaryOp::Coawait => {
                return Some("co_await");
            }
            ExprKind::CoyieldExpr => return Some("co_yield"),
            ExprKind::StmtExpr => {
                let st = StmtId::new(ast.exprs.get(e).a());
                if let Some(k) = find_coroutine_in_stmt(ast, st) {
                    return Some(k);
                }
            }
            _ => {}
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }
    None
}

/// Check `08` §9.3 rule 7: does any dropped byte range or dropped AST subtree
/// hold a macro invocation? Returns the macro name if so.
fn find_macro_in_dropped(
    checker: &Checker<'_>,
    dropped_ranges: &[BytePlace],
    dropped_exprs: &[ExprId],
    dropped_stmts: &[StmtId],
) -> Option<String> {
    let ast = checker.unit.ast;
    let sm = checker.unit.sm;

    // 1. Exact check via `PpRecord::exps()` against every dropped byte range.
    if let Some(pp) = checker.unit.pp_record {
        for (i, exp) in pp.exps().iter().enumerate() {
            let exp_ix = slip_kiln::kiln::pp::ExpIx::from_index(i);
            if pp.flags(exp_ix).contains(ExpFlags::IN_DIRECTIVE) {
                continue;
            }
            let start = sm.expansion_loc(exp.name);
            let Some((ef, _)) = sm.offset_of(start) else {
                continue;
            };
            let exp_path = (checker.unit.file_path)(ef);
            for drop_place in dropped_ranges {
                if drop_place.file != exp_path {
                    continue;
                }
                let lo = u32::try_from(drop_place.lo).unwrap_or(u32::MAX);
                let hi = u32::try_from(drop_place.hi).unwrap_or(u32::MAX);
                if exp_overlaps_file_range(checker, exp.name, exp.end, ef, lo, hi) {
                    return Some(ast.symbols().as_str(pp.def(exp.def).def.name()).to_owned());
                }
            }
        }
    }

    // 2. Fallback AST macro-Loc check (catches macro tokens even when PpRecord
    //    is absent).
    let mut estack: Vec<ExprId> = dropped_exprs.to_vec();
    let mut sstack: Vec<StmtId> = dropped_stmts.to_vec();
    while let Some(s) = sstack.pop() {
        let loc = ast.stmts.get(s).loc();
        if loc.is_macro() {
            return Some(macro_name_from_loc(checker, loc));
        }
        match ast.stmts.get(s).kind() {
            StmtKind::CompoundStmt => {
                sstack.extend(ast.lists.iter::<StmtId>(ast.stmts.compound_body(s)));
            }
            StmtKind::IfStmt => {
                let d = ast.stmts.if_data(s);
                if let Some(c) = d.cond {
                    estack.push(c);
                }
                if let Some(t) = d.then {
                    sstack.push(t);
                }
                if let Some(el) = d.els {
                    sstack.push(el);
                }
            }
            StmtKind::WhileStmt | StmtKind::DoStmt | StmtKind::ForStmt => {
                let d = ast.stmts.loop_data(s);
                if let Some(c) = d.cond {
                    estack.push(c);
                }
                if let Some(b) = d.body {
                    sstack.push(b);
                }
            }
            StmtKind::ExprStmt => estack.push(ast.stmts.expr_stmt_expr(s)),
            StmtKind::ReturnStmt => {
                if let Some(e) = ast.stmts.return_value(s) {
                    estack.push(e);
                }
            }
            _ => {}
        }
    }
    let mut seen = HashSet::new();
    let mut kids = Vec::new();
    while let Some(e) = estack.pop() {
        if !seen.insert(e) {
            continue;
        }
        let loc = ast.exprs.get(e).loc();
        if loc.is_macro() {
            return Some(macro_name_from_loc(checker, loc));
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        estack.extend_from_slice(&kids);
    }

    None
}

fn macro_name_from_loc(checker: &Checker<'_>, loc: slip_kiln::kiln::source::Loc) -> String {
    if let Some(pp) = checker.unit.pp_record {
        match pp.origin(checker.unit.sm, loc) {
            slip_kiln::kiln::pp::Origin::Body { exp, .. }
            | slip_kiln::kiln::pp::Origin::Arg { exp, .. }
            | slip_kiln::kiln::pp::Origin::Made { exp: Some(exp), .. } => {
                let def = pp.exp(exp).def;
                return checker.unit.ast.symbols().as_str(pp.def(def).def.name()).to_owned();
            }
            _ => {}
        }
    }
    "<macro>".to_owned()
}

fn build_proved(
    kept: Option<BytePlace>,
    used_roots: &HashSet<ExprId>,
    expr_to_report: &HashMap<ExprId, RootSiteReport>,
    mut config_deps: Vec<ConfigDep>,
) -> ProvedClaim {
    let mut used: Vec<RootSiteReport> =
        used_roots.iter().filter_map(|e| expr_to_report.get(e).cloned()).collect();
    used.sort();
    used.dedup();
    config_deps.sort();
    config_deps.dedup();
    ProvedClaim { kept, used_roots: used, config_deps }
}
