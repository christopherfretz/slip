//! Trusted base's own expression evaluator (`docs/design/08-transform-api-v1.md`
//! §7.2 rule 1, WP-186 deliverable 3).
//!
//! Evaluates a pre-image AST expression under a map of root-site overrides
//! `ExprId -> EvalValue` with **run-time (non-manifest)** semantics:
//! - `std::is_constant_evaluated()` / `__builtin_is_constant_evaluated()` and
//!   `if consteval` / `if !consteval` are NEVER folded to the compile-time
//!   answer.
//! - Short-circuits ONLY for built-in `&&`, `||`, `?:` (NEVER overloaded
//!   `CXXOperatorCallExpr`).
//! - Calls Kiln's plain non-manifest fold (`Oven::try_fold`) ONLY on subtrees
//!   that hold NO root override AND are provably mode-independent (no call, or
//!   only calls whose visible bodies transitively hold no
//!   `is_constant_evaluated` and no `if consteval`, memoised per function).
//! - Structurally folds `!`, built-in `&&`, `||`, `?:`, `==`, `!=`, integer
//!   and enumeration comparisons, unary `+`/`-`/`~`, parens, safe casts,
//!   literals, enumerators, and constant variables; elsewhere returns
//!   `NotEvaluable` (never guesses).
//! - Records configuration-dependence marks (`ConfigDep`) whenever evaluation
//!   reads a constant whose initialiser holds a macro expansion or whose
//!   definition was chosen by a non-guard `#if`/`#ifdef`/`#ifndef`/`#elif`/
//!   `#else`.

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, VarEvalState};
use slip_kiln::kiln::ast::expr::{BinaryOp, CastKind, ExprKind, UnaryOp};
use slip_kiln::kiln::ast::stmt::{IfKind, StmtKind};
use slip_kiln::kiln::ast::{DeclId, ExprId, StmtId};
use slip_kiln::kiln::pp::ExpFlags;
use slip_kiln::kiln::source::Loc;
use slip_verify::claims::{ConfigDep, ConfigDepKind};

use super::repr::{
    EvalValue, const_value_to_eval, int_type_layout, mask_bits, qualified_decl_name, sign_extend,
};
use super::roots::resolve_call_callee;
use super::{Checker, ModeSafety};

/// Why [`eval_expr`] could not produce a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvalErr {
    /// Expression depends on constant-evaluation mode (`is_constant_evaluated`
    /// or `if consteval`, or calls a function whose body is not visible /
    /// virtual / indirect).
    ModeDependent(String),
    /// Expression is not evaluable under the trusted base's evaluator.
    NotEvaluable(String),
}

impl EvalErr {
    pub fn message(self) -> String {
        match self {
            EvalErr::ModeDependent(s) | EvalErr::NotEvaluable(s) => s,
        }
    }
}

const MAX_DEPTH: usize = 512;

/// Evaluate `expr` under `overrides`, recording consulted root sites in
/// `used_roots` and configuration-dependent constants read in `config_deps`.
pub(crate) fn eval_expr(
    checker: &mut Checker<'_>,
    expr: ExprId,
    overrides: &HashMap<ExprId, EvalValue>,
    used_roots: &mut HashSet<ExprId>,
    config_deps: &mut Vec<ConfigDep>,
) -> Result<EvalValue, EvalErr> {
    eval_expr_inner(checker, expr, overrides, used_roots, config_deps, 0)
}

#[allow(clippy::too_many_lines)]
fn eval_expr_inner(
    checker: &mut Checker<'_>,
    expr: ExprId,
    overrides: &HashMap<ExprId, EvalValue>,
    used_roots: &mut HashSet<ExprId>,
    config_deps: &mut Vec<ConfigDep>,
    depth: usize,
) -> Result<EvalValue, EvalErr> {
    if depth >= MAX_DEPTH {
        return Err(EvalErr::NotEvaluable("expression evaluation depth limit".to_owned()));
    }

    // 1. Direct override at a trusted-base root site.
    if let Some(v) = overrides.get(&expr) {
        used_roots.insert(expr);
        return Ok(v.clone());
    }

    // 2. If the subtree holds NO override, check mode-independence first.
    //    If mode-independent, delegate to Kiln's plain non-manifest fold
    //    (`Oven::try_fold`), and record any configuration-dependent constants
    //    referenced in this subtree.
    let has_override =
        !overrides.is_empty() && subtree_has_override(checker.unit.ast, expr, overrides);
    if !has_override {
        match expr_mode_independent(checker, expr) {
            Ok(()) => {
                // Collect configuration-dependence marks for constants read in
                // this mode-independent subtree.
                if let Some(val) = checker.kiln_try_fold_eval(expr) {
                    collect_config_deps_in_expr(checker, expr, config_deps);
                    return Ok(val);
                }
                // Fall through to structural evaluator for forms Kiln's scalar
                // fold doesn't return as scalar (e.g. string literals for root
                // argument matching).
            }
            Err(reason) => {
                // Mode may matter: NEVER call Kiln's plain fold on this node!
                // Still allow structural short-circuiting on built-in `&&`,
                // `||`, `?:`, and transparent wrappers so e.g. `false &&
                // is_constant_evaluated()` evaluates to `false` without
                // touching the RHS; anything else returns `ModeDependent`.
                let kind = checker.unit.ast.exprs.get(expr).kind();
                let can_short_circuit = matches!(
                    kind,
                    ExprKind::ParenExpr
                        | ExprKind::ConstantExpr
                        | ExprKind::ExprWithCleanups
                        | ExprKind::MaterializeTemporaryExpr
                        | ExprKind::ImplicitCastExpr
                        | ExprKind::BinaryOperator
                        | ExprKind::ConditionalOperator
                        | ExprKind::UnaryOperator
                );
                if !can_short_circuit {
                    return Err(EvalErr::ModeDependent(reason));
                }
            }
        }
    }

    // 3. Structural evaluator (handles overrides and built-in short-circuiting).
    let ast = checker.unit.ast;
    let node = ast.exprs.get(expr);
    let kind = node.kind();
    let ty = node.ty();

    match kind {
        ExprKind::ParenExpr
        | ExprKind::ConstantExpr
        | ExprKind::ExprWithCleanups
        | ExprKind::MaterializeTemporaryExpr => {
            let inner = ast
                .exprs
                .first_child(expr, &ast.lists)
                .ok_or_else(|| EvalErr::NotEvaluable(format!("missing child in {kind:?}")))?;
            eval_expr_inner(checker, inner, overrides, used_roots, config_deps, depth + 1)
        }

        ExprKind::CXXBoolLiteralExpr => Ok(EvalValue::Bool(ast.exprs.bool_value(expr))),

        ExprKind::IntegerLiteral => {
            if let Some(cid) = ast.exprs.literal_const(expr)
                && let Some(v) = const_value_to_eval(ast, &checker.consts, cid)
            {
                return Ok(v);
            }
            let raw = ast
                .exprs
                .int_value(expr)
                .ok_or_else(|| EvalErr::NotEvaluable("wide integer literal".to_owned()))?;
            let (signed, width) = int_type_layout(ast, ty)
                .ok_or_else(|| EvalErr::NotEvaluable("unknown integer literal type".to_owned()))?;
            Ok(EvalValue::Int { signed, width, bits: mask_bits(u128::from(raw), width) })
        }

        ExprKind::CharacterLiteral => {
            let raw = ast.exprs.char_value(expr);
            let (signed, width) = int_type_layout(ast, ty)
                .ok_or_else(|| EvalErr::NotEvaluable("unknown char literal type".to_owned()))?;
            Ok(EvalValue::Int { signed, width, bits: mask_bits(u128::from(raw), width) })
        }

        ExprKind::FloatingLiteral => {
            let cid = ast.exprs.literal_const(expr).ok_or_else(|| {
                EvalErr::NotEvaluable("floating literal without value".to_owned())
            })?;
            const_value_to_eval(ast, &checker.consts, cid)
                .ok_or_else(|| EvalErr::NotEvaluable("unsupported floating literal".to_owned()))
        }

        ExprKind::CXXNullPtrLiteralExpr => Ok(EvalValue::NullPtr),

        ExprKind::StringLiteral => {
            let lit = ast.exprs.string_lit(expr);
            let (_enc, bytes) = ast.strings.get(lit);
            Ok(EvalValue::Bytes(bytes.to_vec()))
        }

        ExprKind::DeclRefExpr => {
            let d = ast.exprs.decl(expr);
            let def = ast.definition(d).unwrap_or_else(|| ast.first(d));
            let decl_node = ast.decls.get(def);
            match decl_node.kind() {
                DeclKind::EnumConstant => {
                    let cid = ast.decls.enumerator(def).and_then(|e| e.value).ok_or_else(|| {
                        EvalErr::NotEvaluable("unevaluated enumerator".to_owned())
                    })?;
                    let v = const_value_to_eval(ast, &checker.consts, cid).ok_or_else(|| {
                        EvalErr::NotEvaluable("unsupported enumerator value".to_owned())
                    })?;
                    collect_config_deps_for_decl(checker, def, config_deps);
                    Ok(v)
                }
                DeclKind::Var => {
                    if ast
                        .types
                        .effective_quals(ty)
                        .contains(slip_kiln::kiln::ast::types::Quals::VOLATILE)
                    {
                        return Err(EvalErr::NotEvaluable("volatile variable read".to_owned()));
                    }
                    let var = ast
                        .decls
                        .var(def)
                        .ok_or_else(|| EvalErr::NotEvaluable("missing VarData".to_owned()))?;
                    match var.eval.state() {
                        VarEvalState::Value(cid) => {
                            let v = const_value_to_eval(ast, &checker.consts, cid).ok_or_else(
                                || EvalErr::NotEvaluable("non-scalar constant variable".to_owned()),
                            )?;
                            collect_config_deps_for_decl(checker, def, config_deps);
                            Ok(v)
                        }
                        _ => Err(EvalErr::NotEvaluable(format!(
                            "variable `{}` has no constant value",
                            qualified_decl_name(ast, def)
                        ))),
                    }
                }
                _ => Err(EvalErr::NotEvaluable("non-constant declaration reference".to_owned())),
            }
        }

        ExprKind::ImplicitCastExpr
        | ExprKind::CStyleCastExpr
        | ExprKind::CXXStaticCastExpr
        | ExprKind::CXXFunctionalCastExpr => {
            let ck = ast.exprs.cast_kind(expr);
            let sub = ast
                .exprs
                .first_child(expr, &ast.lists)
                .ok_or_else(|| EvalErr::NotEvaluable("missing cast operand".to_owned()))?;
            match ck {
                CastKind::NoOp | CastKind::LValueToRValue => {
                    if ast
                        .types
                        .effective_quals(ast.exprs.get(sub).ty())
                        .contains(slip_kiln::kiln::ast::types::Quals::VOLATILE)
                    {
                        return Err(EvalErr::NotEvaluable("volatile lvalue read".to_owned()));
                    }
                    eval_expr_inner(checker, sub, overrides, used_roots, config_deps, depth + 1)
                }
                CastKind::ArrayToPointerDecay => {
                    // Preserve `Bytes` from string literals for root-argument matching.
                    let v = eval_expr_inner(
                        checker,
                        sub,
                        overrides,
                        used_roots,
                        config_deps,
                        depth + 1,
                    )?;
                    match v {
                        EvalValue::Bytes(_) => Ok(v),
                        _ => Err(EvalErr::NotEvaluable("array-to-pointer decay".to_owned())),
                    }
                }
                CastKind::IntegralToBoolean | CastKind::FloatingToBoolean => {
                    let v = eval_expr_inner(
                        checker,
                        sub,
                        overrides,
                        used_roots,
                        config_deps,
                        depth + 1,
                    )?;
                    let b = v.as_bool().ok_or_else(|| {
                        EvalErr::NotEvaluable("cannot convert to bool".to_owned())
                    })?;
                    Ok(EvalValue::Bool(b))
                }
                CastKind::IntegralCast | CastKind::BooleanToSignedIntegral => {
                    let v = eval_expr_inner(
                        checker,
                        sub,
                        overrides,
                        used_roots,
                        config_deps,
                        depth + 1,
                    )?;
                    let (signed, width) = int_type_layout(ast, ty).ok_or_else(|| {
                        EvalErr::NotEvaluable("unknown integral cast target".to_owned())
                    })?;
                    let raw = match v {
                        EvalValue::Bool(b) => {
                            if ck == CastKind::BooleanToSignedIntegral && b {
                                mask_bits(u128::MAX, width)
                            } else {
                                u128::from(b)
                            }
                        }
                        EvalValue::Int { signed: s_src, width: w_src, bits } => {
                            let m = mask_bits(bits, w_src);
                            if s_src {
                                mask_bits(sign_extend(m, w_src) as u128, width)
                            } else {
                                mask_bits(m, width)
                            }
                        }
                        _ => {
                            return Err(EvalErr::NotEvaluable(
                                "non-integral operand in integral cast".to_owned(),
                            ));
                        }
                    };
                    Ok(EvalValue::Int { signed, width, bits: raw })
                }
                _ => Err(EvalErr::NotEvaluable(format!("unsupported cast `{ck:?}`"))),
            }
        }

        ExprKind::UnaryOperator => {
            let op = ast.exprs.unary_op(expr);
            let sub = ast
                .exprs
                .first_child(expr, &ast.lists)
                .ok_or_else(|| EvalErr::NotEvaluable("missing unary operand".to_owned()))?;
            let v = eval_expr_inner(checker, sub, overrides, used_roots, config_deps, depth + 1)?;
            match op {
                UnaryOp::LNot => {
                    let b = v.as_bool().ok_or_else(|| {
                        EvalErr::NotEvaluable("non-bool operand to `!`".to_owned())
                    })?;
                    Ok(EvalValue::Bool(!b))
                }
                UnaryOp::Plus => Ok(v),
                UnaryOp::Minus => match v {
                    EvalValue::Int { signed: true, width, bits } => {
                        let sv = sign_extend(mask_bits(bits, width), width);
                        let min_v = if width >= 128 { i128::MIN } else { -(1i128 << (width - 1)) };
                        if sv == min_v {
                            return Err(EvalErr::NotEvaluable(
                                "signed negation overflow".to_owned(),
                            ));
                        }
                        Ok(EvalValue::Int {
                            signed: true,
                            width,
                            bits: mask_bits((-sv) as u128, width),
                        })
                    }
                    EvalValue::Int { signed: false, width, bits } => Ok(EvalValue::Int {
                        signed: false,
                        width,
                        bits: mask_bits(bits.wrapping_neg(), width),
                    }),
                    EvalValue::Float { format, bits } => {
                        let sign_bit = 1u128 << (format.value_bits() - 1);
                        Ok(EvalValue::Float {
                            format,
                            bits: (bits ^ sign_bit) & format.value_mask(),
                        })
                    }
                    _ => Err(EvalErr::NotEvaluable("unsupported unary minus operand".to_owned())),
                },
                UnaryOp::Not => match v {
                    EvalValue::Int { signed, width, bits } => {
                        Ok(EvalValue::Int { signed, width, bits: mask_bits(!bits, width) })
                    }
                    _ => Err(EvalErr::NotEvaluable("unsupported bitwise not operand".to_owned())),
                },
                _ => {
                    Err(EvalErr::NotEvaluable(format!("unsupported unary op `{}`", op.spelling())))
                }
            }
        }

        // Built-in binary operators ONLY (NEVER CXXOperatorCallExpr!).
        ExprKind::BinaryOperator => {
            let op = ast.exprs.binary_op(expr);
            let mut kids = Vec::new();
            ast.exprs.children_into(expr, &ast.lists, &mut kids);
            let [lhs, rhs] = kids.as_slice() else {
                return Err(EvalErr::NotEvaluable("malformed binary operator".to_owned()));
            };
            let (lhs, rhs) = (*lhs, *rhs);

            match op {
                BinaryOp::LAnd => {
                    let lv = eval_expr_inner(
                        checker,
                        lhs,
                        overrides,
                        used_roots,
                        config_deps,
                        depth + 1,
                    )?;
                    let lb = lv
                        .as_bool()
                        .ok_or_else(|| EvalErr::NotEvaluable("non-bool LHS of `&&`".to_owned()))?;
                    if !lb {
                        return Ok(EvalValue::Bool(false));
                    }
                    let rv = eval_expr_inner(
                        checker,
                        rhs,
                        overrides,
                        used_roots,
                        config_deps,
                        depth + 1,
                    )?;
                    let rb = rv
                        .as_bool()
                        .ok_or_else(|| EvalErr::NotEvaluable("non-bool RHS of `&&`".to_owned()))?;
                    Ok(EvalValue::Bool(rb))
                }
                BinaryOp::LOr => {
                    let lv = eval_expr_inner(
                        checker,
                        lhs,
                        overrides,
                        used_roots,
                        config_deps,
                        depth + 1,
                    )?;
                    let lb = lv
                        .as_bool()
                        .ok_or_else(|| EvalErr::NotEvaluable("non-bool LHS of `||`".to_owned()))?;
                    if lb {
                        return Ok(EvalValue::Bool(true));
                    }
                    let rv = eval_expr_inner(
                        checker,
                        rhs,
                        overrides,
                        used_roots,
                        config_deps,
                        depth + 1,
                    )?;
                    let rb = rv
                        .as_bool()
                        .ok_or_else(|| EvalErr::NotEvaluable("non-bool RHS of `||`".to_owned()))?;
                    Ok(EvalValue::Bool(rb))
                }
                BinaryOp::EQ
                | BinaryOp::NE
                | BinaryOp::LT
                | BinaryOp::GT
                | BinaryOp::LE
                | BinaryOp::GE => {
                    let lv = eval_expr_inner(
                        checker,
                        lhs,
                        overrides,
                        used_roots,
                        config_deps,
                        depth + 1,
                    )?;
                    let rv = eval_expr_inner(
                        checker,
                        rhs,
                        overrides,
                        used_roots,
                        config_deps,
                        depth + 1,
                    )?;
                    eval_comparison(op, &lv, &rv)
                }
                _ => Err(EvalErr::NotEvaluable(format!(
                    "binary operator `{}` under override not structurally folded",
                    op.spelling()
                ))),
            }
        }

        // Built-in conditional operator `c ? a : b`: short-circuits!
        ExprKind::ConditionalOperator => {
            let cond = ast
                .exprs
                .first_child(expr, &ast.lists)
                .ok_or_else(|| EvalErr::NotEvaluable("missing condition in `?:`".to_owned()))?;
            let [then_e, else_e] = ast.exprs.cond_arms(expr);
            let cv = eval_expr_inner(checker, cond, overrides, used_roots, config_deps, depth + 1)?;
            let cb = cv
                .as_bool()
                .ok_or_else(|| EvalErr::NotEvaluable("non-bool condition in `?:`".to_owned()))?;
            let arm = if cb { then_e } else { else_e };
            eval_expr_inner(checker, arm, overrides, used_roots, config_deps, depth + 1)
        }

        // Everything else (overloaded ops, un-overridden calls, etc.): never guess!
        other => Err(EvalErr::NotEvaluable(format!("expression kind `{other:?}` not evaluable"))),
    }
}

fn eval_comparison(op: BinaryOp, lv: &EvalValue, rv: &EvalValue) -> Result<EvalValue, EvalErr> {
    use std::cmp::Ordering;
    let ord = match (lv, rv) {
        (EvalValue::Bool(a), EvalValue::Bool(b)) => Some(a.cmp(b)),
        (EvalValue::NullPtr, EvalValue::NullPtr) if matches!(op, BinaryOp::EQ | BinaryOp::NE) => {
            Some(Ordering::Equal)
        }
        (EvalValue::Int { signed: true, .. }, EvalValue::Int { signed: true, .. }) => {
            let (a, b) = (lv.as_i128(), rv.as_i128());
            a.zip(b).map(|(x, y)| x.cmp(&y))
        }
        (EvalValue::Int { signed: false, .. }, EvalValue::Int { signed: false, .. }) => {
            let (a, b) = (lv.as_u128(), rv.as_u128());
            a.zip(b).map(|(x, y)| x.cmp(&y))
        }
        (EvalValue::Int { .. }, EvalValue::Int { .. }) => {
            // Mixed signedness (e.g. from an override); compare exact mathematical values.
            match (lv.as_i128(), rv.as_i128()) {
                (Some(a), Some(b)) => Some(a.cmp(&b)),
                _ => match (lv.as_u128(), rv.as_u128()) {
                    (Some(a), Some(b)) => Some(a.cmp(&b)),
                    _ => None,
                },
            }
        }
        _ => None,
    };
    let Some(ord) = ord else {
        return Err(EvalErr::NotEvaluable(format!(
            "cannot compare values structurally with `{}`",
            op.spelling()
        )));
    };
    let res = match op {
        BinaryOp::EQ => ord == Ordering::Equal,
        BinaryOp::NE => ord != Ordering::Equal,
        BinaryOp::LT => ord == Ordering::Less,
        BinaryOp::GT => ord == Ordering::Greater,
        BinaryOp::LE => ord != Ordering::Greater,
        BinaryOp::GE => ord != Ordering::Less,
        _ => unreachable!(),
    };
    Ok(EvalValue::Bool(res))
}

/// True if `expr` or any descendant expression is in `overrides`.
fn subtree_has_override(ast: &Ast, expr: ExprId, overrides: &HashMap<ExprId, EvalValue>) -> bool {
    let mut stack = vec![expr];
    let mut kids = Vec::new();
    let mut seen = HashSet::new();
    while let Some(e) = stack.pop() {
        if overrides.contains_key(&e) {
            return true;
        }
        if !seen.insert(e) {
            continue;
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }
    false
}

// ---------------------------------------------------------------------------
// Mode-independence check (no `is_constant_evaluated`, no `if consteval`,
// transitively across visible function bodies, memoised per function).

pub(crate) fn expr_mode_independent(checker: &mut Checker<'_>, expr: ExprId) -> Result<(), String> {
    let mut visiting = HashSet::new();
    expr_mode_independent_inner(checker, expr, &mut visiting)
}

fn expr_mode_independent_inner(
    checker: &mut Checker<'_>,
    root: ExprId,
    visiting: &mut HashSet<DeclId>,
) -> Result<(), String> {
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();

    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        let ast = checker.unit.ast;
        let kind = ast.exprs.get(e).kind();

        match kind {
            ExprKind::CallExpr | ExprKind::CXXMemberCallExpr | ExprKind::CXXOperatorCallExpr => {
                let Some(callee) = resolve_call_callee(ast, e) else {
                    return Err(
                        "indirect or unresolved call cannot be proved mode-independent".to_owned()
                    );
                };
                check_callee_mode_safe(checker, callee, visiting)?;
            }
            ExprKind::CXXConstructExpr | ExprKind::CXXTemporaryObjectExpr => {
                let ctor = ast.exprs.constructor(e);
                check_callee_mode_safe(checker, ctor, visiting)?;
            }
            ExprKind::CXXRewrittenBinaryOperator => {
                let sem = ast.exprs.rewritten_semantic(e);
                stack.push(sem);
                continue;
            }
            ExprKind::UserDefinedLiteral => {
                let Some(callee) = resolve_call_callee(ast, e) else {
                    return Err("user-defined literal callee unresolved".to_owned());
                };
                check_callee_mode_safe(checker, callee, visiting)?;
            }
            ExprKind::ImplicitCastExpr
            | ExprKind::CStyleCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXFunctionalCastExpr => {
                if matches!(
                    ast.exprs.cast_kind(e),
                    CastKind::UserDefinedConversion | CastKind::ConstructorConversion
                ) {
                    // Inner child holds the actual call / construct expr; also
                    // checked when we visit children.
                }
            }
            ExprKind::StmtExpr => {
                let stmt = StmtId::new(ast.exprs.get(e).a());
                stmt_mode_independent_inner(checker, stmt, visiting)?;
            }
            ExprKind::LambdaExpr => {
                // Creating a lambda does not run its body; calling it goes
                // through CXXOperatorCallExpr above.
                continue;
            }
            _ => {}
        }

        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }
    Ok(())
}

fn check_callee_mode_safe(
    checker: &mut Checker<'_>,
    callee: DeclId,
    visiting: &mut HashSet<DeclId>,
) -> Result<(), String> {
    let ast = checker.unit.ast;
    let first = ast.first(callee);
    let qname = qualified_decl_name(ast, first);

    // Direct check for `__builtin_is_constant_evaluated` / `std::is_constant_evaluated`.
    if is_constant_evaluated_name(&qname) {
        return Err(format!("call to `{qname}` depends on constant-evaluation mode"));
    }

    // Memoised answer?
    if let Some(&cached) = checker.mode_memo.get(&first) {
        return match cached {
            ModeSafety::Safe => Ok(()),
            ModeSafety::Dependent => {
                Err(format!("call to `{qname}` may depend on constant-evaluation mode"))
            }
        };
    }

    // Virtual calls cannot be resolved statically without guessing -> conservative.
    let def = ast.definition(first).unwrap_or(first);
    let Some(fdata) = ast.decls.function(def) else {
        checker.mode_memo.insert(first, ModeSafety::Dependent);
        return Err(format!("callee `{qname}` has no function data"));
    };
    if fdata.spec.is_virtual() && !fdata.spec.is_final() {
        checker.mode_memo.insert(first, ModeSafety::Dependent);
        return Err(format!("virtual call to `{qname}` cannot be proved mode-independent"));
    }

    // Trivial defaulted special members have no `if consteval` / `is_constant_evaluated`.
    if fdata.body.is_none() {
        if fdata.spec.is_trivial() {
            checker.mode_memo.insert(first, ModeSafety::Safe);
            return Ok(());
        }
        // Check if it's a pure compiler builtin (other than is_constant_evaluated).
        // Conservative: any function without a visible body is treated as mode-dependent
        // (WP-186 STOP rule: "Deciding 'the mode cannot matter' would need a guess
        // about a body (not visible, virtual, through a pointer): that is 'not evaluable'").
        checker.mode_memo.insert(first, ModeSafety::Dependent);
        return Err(format!("body of `{qname}` is not visible"));
    }

    // Guard against recursion: if already visiting this function in the current
    // DFS stack, don't loop forever.
    if !visiting.insert(first) {
        return Ok(());
    }
    let body = fdata.body.unwrap();
    let res = stmt_mode_independent_inner(checker, body, visiting);
    visiting.remove(&first);

    // Only cache when we're at the root of an SCC or when `Dependent` (a
    // `Dependent` result is always exact; for `Safe`, if `visiting` is empty
    // it's globally exact!).
    match &res {
        Ok(()) if visiting.is_empty() => {
            checker.mode_memo.insert(first, ModeSafety::Safe);
        }
        Err(_) => {
            checker.mode_memo.insert(first, ModeSafety::Dependent);
        }
        Ok(()) => {}
    }
    res
}

#[allow(clippy::too_many_lines)]
fn stmt_mode_independent_inner(
    checker: &mut Checker<'_>,
    root: StmtId,
    visiting: &mut HashSet<DeclId>,
) -> Result<(), String> {
    let mut stack = vec![root];
    while let Some(s) = stack.pop() {
        let ast = checker.unit.ast;
        let node = ast.stmts.get(s);
        match node.kind() {
            StmtKind::CompoundStmt => {
                let stmts: Vec<StmtId> =
                    ast.lists.iter::<StmtId>(ast.stmts.compound_body(s)).collect();
                stack.extend(stmts);
            }
            StmtKind::IfStmt => {
                let kind = ast.stmts.if_kind(s);
                if matches!(kind, IfKind::Consteval | IfKind::NotConsteval) {
                    return Err("function body contains `if consteval`".to_owned());
                }
                let d = *ast.stmts.if_data(s);
                if let Some(init) = d.init {
                    stack.push(init);
                }
                if let Some(cv) = d.cond_var
                    && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                {
                    expr_mode_independent_inner(checker, init, visiting)?;
                }
                if let Some(c) = d.cond {
                    expr_mode_independent_inner(checker, c, visiting)?;
                }
                if let Some(t) = d.then {
                    stack.push(t);
                }
                if let Some(el) = d.els {
                    stack.push(el);
                }
            }
            StmtKind::WhileStmt | StmtKind::DoStmt | StmtKind::ForStmt => {
                let d = *ast.stmts.loop_data(s);
                if let Some(init) = d.init {
                    stack.push(init);
                }
                if let Some(cv) = d.cond_var
                    && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                {
                    expr_mode_independent_inner(checker, init, visiting)?;
                }
                if let Some(c) = d.cond {
                    expr_mode_independent_inner(checker, c, visiting)?;
                }
                if let Some(inc) = d.inc {
                    expr_mode_independent_inner(checker, inc, visiting)?;
                }
                if let Some(b) = d.body {
                    stack.push(b);
                }
            }
            StmtKind::SwitchStmt => {
                let d = *ast.stmts.switch_data(s);
                if let Some(init) = d.init {
                    stack.push(init);
                }
                if let Some(cv) = d.cond_var
                    && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                {
                    expr_mode_independent_inner(checker, init, visiting)?;
                }
                expr_mode_independent_inner(checker, d.cond, visiting)?;
                stack.push(d.body);
            }
            StmtKind::CaseStmt => {
                let d = *ast.stmts.case_data(s);
                expr_mode_independent_inner(checker, d.lhs, visiting)?;
                if let Some(r) = d.rhs {
                    expr_mode_independent_inner(checker, r, visiting)?;
                }
                stack.push(d.sub);
            }
            StmtKind::DefaultStmt => {
                stack.push(ast.stmts.default_sub(s));
            }
            StmtKind::LabelStmt | StmtKind::AttributedStmt => {
                stack.push(ast.stmts.sub_stmt(s));
            }
            StmtKind::ExprStmt => {
                let e = ast.stmts.expr_stmt_expr(s);
                expr_mode_independent_inner(checker, e, visiting)?;
            }
            StmtKind::ReturnStmt => {
                if let Some(e) = ast.stmts.return_value(s) {
                    expr_mode_independent_inner(checker, e, visiting)?;
                }
            }
            StmtKind::DeclStmt => {
                let decls: Vec<DeclId> =
                    ast.lists.iter::<DeclId>(ast.stmts.decl_stmt_decls(s)).collect();
                for d in decls {
                    if ast.decls.get(d).kind() == DeclKind::Var
                        && let Some(init) = ast.decls.var(d).and_then(|v| v.init)
                    {
                        expr_mode_independent_inner(checker, init, visiting)?;
                    }
                }
            }
            StmtKind::CXXTryStmt => {
                stack.push(ast.stmts.try_block(s));
                let handlers: Vec<StmtId> =
                    ast.lists.iter::<StmtId>(ast.stmts.try_handlers(s)).collect();
                stack.extend(handlers);
            }
            StmtKind::CXXCatchStmt => {
                stack.push(ast.stmts.catch_block(s));
            }
            StmtKind::CXXForRangeStmt => {
                let d = *ast.stmts.range_for_data(s);
                if let Some(init) = d.init {
                    stack.push(init);
                }
                if let Some(c) = d.cond {
                    expr_mode_independent_inner(checker, c, visiting)?;
                }
                if let Some(inc) = d.inc {
                    expr_mode_independent_inner(checker, inc, visiting)?;
                }
                stack.push(d.body);
            }
            StmtKind::NullStmt
            | StmtKind::BreakStmt
            | StmtKind::ContinueStmt
            | StmtKind::GotoStmt => {}
            other => {
                return Err(format!(
                    "statement `{other:?}` in callee body not proved mode-independent"
                ));
            }
        }
    }
    Ok(())
}

fn is_constant_evaluated_name(qname: &str) -> bool {
    qname == "__builtin_is_constant_evaluated"
        || qname == "std::is_constant_evaluated"
        || qname.ends_with("::__builtin_is_constant_evaluated")
}

// ---------------------------------------------------------------------------
// Configuration-dependence tracking (`08` §9.3 rule 7, WP-186 deliverable 5).

/// Scan an evaluated expression for references to constant variables or
/// enumerators and record any configuration-dependence marks.
fn collect_config_deps_in_expr(checker: &Checker<'_>, root: ExprId, out: &mut Vec<ConfigDep>) {
    let ast = checker.unit.ast;
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();

    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        if ast.exprs.get(e).kind() == ExprKind::DeclRefExpr {
            let d = ast.exprs.decl(e);
            let def = ast.definition(d).unwrap_or_else(|| ast.first(d));
            if matches!(ast.decls.get(def).kind(), DeclKind::Var | DeclKind::EnumConstant) {
                collect_config_deps_for_decl(checker, def, out);
            }
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }
}

/// Record configuration-dependence marks for constant declaration `decl`:
/// 1. Its initialiser holds a macro expansion (`ConfigDepKind::MacroInInitializer`).
/// 2. A non-guard `#if` / `#ifdef` / `#ifndef` / `#elif` / `#else` chose its
///    definition (`ConfigDepKind::ConditionalDirective`).
pub(crate) fn collect_config_deps_for_decl(
    checker: &Checker<'_>,
    decl: DeclId,
    out: &mut Vec<ConfigDep>,
) {
    let Some(pp) = checker.unit.pp_record else {
        return;
    };
    let ast = checker.unit.ast;
    let sm = checker.unit.sm;
    let const_name = qualified_decl_name(ast, decl);

    // 1. Check initialiser for macro expansions.
    let init_expr = match ast.decls.get(decl).kind() {
        DeclKind::Var => ast.decls.var(decl).and_then(|v| v.init),
        DeclKind::EnumConstant => ast.decls.enumerator(decl).and_then(|e| e.init),
        _ => None,
    };
    if let Some(init) = init_expr {
        let macros = macros_in_expr(checker, init);
        for macro_name in macros {
            out.push(ConfigDep {
                constant: const_name.clone(),
                macro_name,
                kind: ConfigDepKind::MacroInInitializer,
            });
        }
    }

    // 2. Check enclosing preprocessor conditionals (`#if`/`#ifdef`/`#ifndef`/
    //    `#elif`/`#else`) around the declaration's location (skipping include
    //    guards).
    let decl_loc = ast.decls.get(decl).loc();
    let mut cur = pp.cond_at(sm, decl_loc);
    while let Some(c) = cur {
        let opener = pp.cond(c).opener().unwrap_or(c);
        if !pp.cond(opener).is_guard() {
            // Walk the conditional chain from `opener` through `c` so `#else`
            // and `#elif` inherit the macro names read by `#if`/`#ifdef`/
            // `#ifndef` and preceding `#elif` directives!
            let mut row = Some(opener);
            while let Some(r) = row {
                for read in pp.reads(r) {
                    let macro_name = ast.symbols().as_str(read.name).to_owned();
                    if !macro_name.is_empty() {
                        out.push(ConfigDep {
                            constant: const_name.clone(),
                            macro_name,
                            kind: ConfigDepKind::ConditionalDirective,
                        });
                    }
                }
                if r == c {
                    break;
                }
                row = pp.cond(r).next();
            }
        }
        cur = pp.enclosing(c);
    }
}

/// Collect names of all macros expanded inside expression `expr` (both via
/// macro `Loc`s in `expr`'s subtree and via `PpRecord::exps` overlapping
/// `expr`'s written range).
fn macros_in_expr(checker: &Checker<'_>, expr: ExprId) -> Vec<String> {
    let Some(pp) = checker.unit.pp_record else {
        return Vec::new();
    };
    let ast = checker.unit.ast;
    let sm = checker.unit.sm;
    let mut names = Vec::new();

    // Check by written byte range against `PpRecord::exps()`.
    if let Some((first, last)) = checker.extents.get(expr)
        && let Some(range) =
            slip_kiln::ranges::file_range_of_tokens(&checker.unit.tokens, first, last)
    {
        for (i, exp) in pp.exps().iter().enumerate() {
            let exp_ix = slip_kiln::kiln::pp::ExpIx::from_index(i);
            if pp.flags(exp_ix).contains(ExpFlags::IN_DIRECTIVE) {
                continue;
            }
            if exp_overlaps_file_range(checker, exp.name, exp.end, range.file, range.lo, range.hi) {
                let name = ast.symbols().as_str(pp.def(exp.def).def.name()).to_owned();
                if !name.is_empty() {
                    names.push(name);
                }
            }
        }
    }

    // Also inspect AST node `Loc`s inside `expr` for macro origins (catches
    // expressions whose entire extent came from one macro token).
    let mut stack = vec![expr];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();
    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        let loc = ast.exprs.get(e).loc();
        if loc.is_macro() {
            match pp.origin(sm, loc) {
                slip_kiln::kiln::pp::Origin::Body { exp, .. }
                | slip_kiln::kiln::pp::Origin::Arg { exp, .. }
                | slip_kiln::kiln::pp::Origin::Made { exp: Some(exp), .. } => {
                    let def_ix = pp.exp(exp).def;
                    let name = ast.symbols().as_str(pp.def(def_ix).def.name()).to_owned();
                    if !name.is_empty() {
                        names.push(name);
                    }
                }
                _ => {}
            }
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }

    names.sort();
    names.dedup();
    names
}

pub(crate) fn exp_overlaps_file_range(
    checker: &Checker<'_>,
    name_loc: Loc,
    end_loc: Loc,
    file: slip_kiln::kiln::source::FileId,
    lo: u32,
    hi: u32,
) -> bool {
    let sm = checker.unit.sm;
    let start = sm.expansion_loc(name_loc);
    let end = sm.expansion_loc(end_loc);
    let Some((ef, elo)) = sm.offset_of(start) else {
        return false;
    };
    if ef != file {
        return false;
    }
    let ehi = checker
        .unit
        .tokens
        .token_end(end)
        .and_then(|t| sm.offset_of(t))
        .filter(|&(f, _)| f == file)
        .map_or(elo.saturating_add(1), |(_, o)| o);
    elo < hi && ehi > lo
}
