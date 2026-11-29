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
use slip_kiln::kiln::ast::decl::{DeclKind, Defaulted, DefinitionBits, VarEvalState};
use slip_kiln::kiln::ast::expr::{BinaryOp, CastKind, ExprKind, UnaryOp};
use slip_kiln::kiln::ast::fp::{FpEval, FpExcept, FpOptions, FpRound};
use slip_kiln::kiln::ast::stmt::{IfKind, StmtKind};
use slip_kiln::kiln::ast::types::TypeView;
use slip_kiln::kiln::ast::{DeclId, ExprId, QualType, StmtId};
use slip_kiln::kiln::pp::ExpFlags;
use slip_kiln::kiln::source::Loc;
use slip_verify::claims::{ConfigDep, ConfigDepKind};

use super::repr::{
    EvalValue, MAX_INT_WIDTH, const_value_to_eval, enum_value_range, int_type_layout,
    is_floating_type, is_wide_integer, mask_bits, qualified_decl_name, sign_extend,
};
use super::roots::resolve_call_callee;
use super::{Checker, ModeSafety, ParentNode};

/// Why [`eval_expr`] could not produce a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvalErr {
    /// Expression depends on constant-evaluation mode (`is_constant_evaluated`
    /// or `if consteval`, or calls a function whose body is not visible /
    /// virtual / indirect).
    ModeDependent(String),
    /// Expression is not evaluable under the trusted base's evaluator.
    NotEvaluable(String),
    /// Caught internal error (e.g. a Kiln `Oven::try_fold` panic).
    InternalError(String),
}

impl EvalErr {
    pub fn message(self) -> String {
        match self {
            EvalErr::ModeDependent(s) | EvalErr::NotEvaluable(s) | EvalErr::InternalError(s) => s,
        }
    }
}

const MAX_DEPTH: usize = 512;
const MAX_CALL_DEPTH: usize = 64;

/// Evaluate `expr` under `overrides`, recording consulted root sites in
/// `used_roots` and configuration-dependent constants read in `config_deps`.
pub(crate) fn eval_expr(
    checker: &mut Checker<'_>,
    expr: ExprId,
    overrides: &HashMap<ExprId, EvalValue>,
    used_roots: &mut HashSet<ExprId>,
    config_deps: &mut Vec<ConfigDep>,
) -> Result<EvalValue, EvalErr> {
    let override_ancestors = compute_override_ancestors(checker, overrides);
    eval_expr_inner(checker, expr, overrides, &override_ancestors, used_roots, config_deps, true, 0)
}

/// Evaluate `expr` using ONLY the trusted base's structural evaluator (Kiln's
/// `Oven::try_fold` delegation disabled), for `fold_differential` independent
/// value verification (WP-186 FR1 M2).
pub(crate) fn eval_expr_structural_only(
    checker: &mut Checker<'_>,
    expr: ExprId,
    overrides: &HashMap<ExprId, EvalValue>,
    used_roots: &mut HashSet<ExprId>,
    config_deps: &mut Vec<ConfigDep>,
) -> Result<EvalValue, EvalErr> {
    let override_ancestors = compute_override_ancestors(checker, overrides);
    eval_expr_inner(
        checker,
        expr,
        overrides,
        &override_ancestors,
        used_roots,
        config_deps,
        false,
        0,
    )
}

/// Precompute the set of expression nodes that are either an override or an
/// ancestor of an override (eliminates quadratic subtree rescans, N4).
fn compute_override_ancestors(
    checker: &mut Checker<'_>,
    overrides: &HashMap<ExprId, EvalValue>,
) -> HashSet<ExprId> {
    if overrides.is_empty() {
        return HashSet::new();
    }
    checker.ensure_index();
    let mut anc = HashSet::with_capacity(overrides.len() * 4);
    for &start in overrides.keys() {
        let mut cur = start;
        for _ in 0..MAX_DEPTH {
            if !anc.insert(cur) {
                break;
            }
            match checker.expr_parent.get(&cur).copied() {
                Some(ParentNode::Expr(p)) => cur = p,
                _ => break,
            }
        }
    }
    anc
}

/// Returns `Some(reason)` if floating-point operations must be refused under
/// `opts` / `flt_eval_method` (WP-186 FR1 W4 / N6):
/// - `#pragma STDC FENV_ACCESS ON`
/// - `-frounding-math`
/// - strict/trapping FP exception behaviour (`exceptions() != Ignore`)
/// - non-default rounding mode (`rounding() != Nearest`)
/// - `FLT_EVAL_METHOD != 0` (`eval != Source` or target `flt_eval_method != 0`).
pub(crate) fn fp_env_unsafe(opts: FpOptions, flt_eval_method: i32) -> Option<&'static str> {
    if flt_eval_method != 0 || opts.eval != FpEval::Source {
        return Some("floating-point operation refused when FLT_EVAL_METHOD != 0");
    }
    if opts.fenv_access {
        return Some("floating-point operation refused under FENV_ACCESS ON");
    }
    if opts.rounding_math {
        return Some("floating-point operation refused under -frounding-math");
    }
    if opts.exceptions() != FpExcept::Ignore {
        return Some("floating-point operation refused under non-ignore FP exception behavior");
    }
    if opts.rounding() != FpRound::Nearest {
        return Some("floating-point operation refused under non-default FP rounding mode");
    }
    None
}

/// True if expression `root` (or any visible callee body it invokes) performs
/// a floating-point operation (binary/unary op on float, float conversion cast,
/// directed-rounded literal, or call with floating-point types/operations).
fn expr_contains_fp_op(ast: &Ast, root: ExprId) -> bool {
    let mut seen_fns = HashSet::new();
    expr_contains_fp_op_inner(ast, root, &mut seen_fns, 0)
}

fn expr_contains_fp_op_inner(
    ast: &Ast,
    root: ExprId,
    seen_fns: &mut HashSet<DeclId>,
    depth: usize,
) -> bool {
    if depth >= MAX_CALL_DEPTH {
        return true;
    }
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();
    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        let node = ast.exprs.get(e);
        let kind = node.kind();
        let ty = node.ty();
        if ast.exprs.fp_round(e).is_some() {
            return true;
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);

        match kind {
            ExprKind::BinaryOperator | ExprKind::CompoundAssignOperator => {
                if is_floating_type(ast, ty)
                    || kids.iter().any(|&k| is_floating_type(ast, ast.exprs.get(k).ty()))
                {
                    return true;
                }
            }
            ExprKind::UnaryOperator => {
                let op = ast.exprs.unary_op(e);
                if op != UnaryOp::AddrOf
                    && (is_floating_type(ast, ty)
                        || kids.iter().any(|&k| is_floating_type(ast, ast.exprs.get(k).ty())))
                {
                    return true;
                }
            }
            ExprKind::ImplicitCastExpr
            | ExprKind::CStyleCastExpr
            | ExprKind::CXXStaticCastExpr
            | ExprKind::CXXFunctionalCastExpr => {
                let ck = ast.exprs.cast_kind(e);
                if matches!(
                    ck,
                    CastKind::FloatingCast
                        | CastKind::IntegralToFloating
                        | CastKind::FloatingToIntegral
                        | CastKind::FloatingToBoolean
                        | CastKind::FloatingComplexCast
                        | CastKind::FloatingRealToComplex
                        | CastKind::FloatingComplexToReal
                        | CastKind::FloatingComplexToBoolean
                        | CastKind::FloatingComplexToIntegralComplex
                        | CastKind::IntegralComplexToFloatingComplex
                ) {
                    return true;
                }
            }
            ExprKind::CallExpr | ExprKind::CXXMemberCallExpr | ExprKind::CXXOperatorCallExpr => {
                if is_floating_type(ast, ty)
                    || kids.iter().any(|&k| is_floating_type(ast, ast.exprs.get(k).ty()))
                {
                    return true;
                }
                if let Some(callee) = resolve_call_callee(ast, e)
                    && callee_body_has_fp_op(ast, callee, seen_fns, depth + 1)
                {
                    return true;
                }
            }
            ExprKind::CXXDefaultArgExpr => {
                if let Some(da) = ast.default_arg_expr(e) {
                    stack.push(da);
                }
            }
            ExprKind::CXXDefaultInitExpr => {
                if let Some(di) = ast.default_init_expr(e) {
                    stack.push(di);
                }
            }
            _ => {}
        }
        stack.extend_from_slice(&kids);
    }
    false
}

fn callee_body_has_fp_op(
    ast: &Ast,
    callee: DeclId,
    seen_fns: &mut HashSet<DeclId>,
    depth: usize,
) -> bool {
    if depth >= MAX_CALL_DEPTH {
        return true;
    }
    let first = ast.first(callee);
    if !seen_fns.insert(first) {
        return false;
    }
    let def = ast.definition(first).unwrap_or(first);
    for ci in ast.ctor_inits(def) {
        if expr_contains_fp_op_inner(ast, ci.init, seen_fns, depth + 1) {
            return true;
        }
    }
    let Some(body) = ast.decls.function(def).and_then(|f| f.body) else {
        return false;
    };
    let mut sstack = vec![body];
    while let Some(s) = sstack.pop() {
        match ast.stmts.get(s).kind() {
            StmtKind::CompoundStmt => {
                sstack.extend(ast.lists.iter::<StmtId>(ast.stmts.compound_body(s)));
            }
            StmtKind::IfStmt => {
                let d = ast.stmts.if_data(s);
                if let Some(init) = d.init {
                    sstack.push(init);
                }
                if let Some(c) = d.cond
                    && expr_contains_fp_op_inner(ast, c, seen_fns, depth + 1)
                {
                    return true;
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
                if let Some(init) = d.init {
                    sstack.push(init);
                }
                if let Some(c) = d.cond
                    && expr_contains_fp_op_inner(ast, c, seen_fns, depth + 1)
                {
                    return true;
                }
                if let Some(inc) = d.inc
                    && expr_contains_fp_op_inner(ast, inc, seen_fns, depth + 1)
                {
                    return true;
                }
                if let Some(b) = d.body {
                    sstack.push(b);
                }
            }
            StmtKind::ExprStmt => {
                if expr_contains_fp_op_inner(ast, ast.stmts.expr_stmt_expr(s), seen_fns, depth + 1)
                {
                    return true;
                }
            }
            StmtKind::ReturnStmt => {
                if let Some(v) = ast.stmts.return_value(s)
                    && expr_contains_fp_op_inner(ast, v, seen_fns, depth + 1)
                {
                    return true;
                }
            }
            StmtKind::DeclStmt => {
                for d in ast.lists.iter::<DeclId>(ast.stmts.decl_stmt_decls(s)) {
                    if ast.decls.get(d).kind() == DeclKind::Var
                        && let Some(init) = ast.decls.var(d).and_then(|v| v.init)
                        && expr_contains_fp_op_inner(ast, init, seen_fns, depth + 1)
                    {
                        return true;
                    }
                }
            }
            StmtKind::SwitchStmt => {
                let d = ast.stmts.switch_data(s);
                if expr_contains_fp_op_inner(ast, d.cond, seen_fns, depth + 1) {
                    return true;
                }
                sstack.push(d.body);
            }
            StmtKind::CaseStmt => sstack.push(ast.stmts.case_data(s).sub),
            StmtKind::DefaultStmt => sstack.push(ast.stmts.default_sub(s)),
            StmtKind::LabelStmt | StmtKind::AttributedStmt => sstack.push(ast.stmts.sub_stmt(s)),
            _ => {}
        }
    }
    false
}

/// Check whether `expr` (or any callee body it calls) runs an FP operation
/// under an unsafe FP environment (W4 / N6).
fn check_fp_env_for_expr(checker: &mut Checker<'_>, expr: ExprId) -> Result<(), EvalErr> {
    if !expr_contains_fp_op(checker.unit.ast, expr) {
        return Ok(());
    }
    if let Some(reason) = checker.fp_env_refusal(expr) {
        return Err(EvalErr::NotEvaluable(reason));
    }
    // Also check if any compound stmt inside a called function has an unsafe FP pragma.
    if checker.unit.ast.stmts.any_env_dependent_fp(checker.unit.fp) {
        // Conservatively check whether any callee body called by `expr` has an
        // unsafe `CompoundStmt` / `init_fp`.
        let mut seen = HashSet::new();
        if subtree_calls_unsafe_fp_callee(checker, expr, &mut seen) {
            return Err(EvalErr::NotEvaluable(
                "callee performs floating-point operation under unsafe FP environment".to_owned(),
            ));
        }
    }
    Ok(())
}

fn subtree_calls_unsafe_fp_callee(
    checker: &Checker<'_>,
    root: ExprId,
    seen_fns: &mut HashSet<DeclId>,
) -> bool {
    let ast = checker.unit.ast;
    let base = checker.unit.fp;
    let flt_eval = checker.unit.flt_eval_method;
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();
    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        let kind = ast.exprs.get(e).kind();
        if matches!(
            kind,
            ExprKind::CallExpr | ExprKind::CXXMemberCallExpr | ExprKind::CXXOperatorCallExpr
        ) && let Some(callee) = resolve_call_callee(ast, e)
        {
            let first = ast.first(callee);
            if seen_fns.insert(first) {
                let def = ast.definition(first).unwrap_or(first);
                if fp_env_unsafe(ast.init_fp(def).apply(base), flt_eval).is_some() {
                    return true;
                }
                if let Some(body) = ast.decls.function(def).and_then(|f| f.body)
                    && stmt_has_unsafe_fp_scope(ast, body, base, flt_eval)
                {
                    return true;
                }
            }
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }
    false
}

fn stmt_has_unsafe_fp_scope(ast: &Ast, root: StmtId, base: FpOptions, flt_eval: i32) -> bool {
    let mut sstack = vec![root];
    while let Some(s) = sstack.pop() {
        match ast.stmts.get(s).kind() {
            StmtKind::CompoundStmt => {
                if fp_env_unsafe(ast.stmts.compound_fp(s).apply(base), flt_eval).is_some() {
                    return true;
                }
                sstack.extend(ast.lists.iter::<StmtId>(ast.stmts.compound_body(s)));
            }
            StmtKind::IfStmt => {
                let d = ast.stmts.if_data(s);
                if let Some(t) = d.then {
                    sstack.push(t);
                }
                if let Some(el) = d.els {
                    sstack.push(el);
                }
            }
            StmtKind::WhileStmt | StmtKind::DoStmt | StmtKind::ForStmt => {
                if let Some(b) = ast.stmts.loop_data(s).body {
                    sstack.push(b);
                }
            }
            StmtKind::SwitchStmt => sstack.push(ast.stmts.switch_data(s).body),
            StmtKind::CaseStmt => sstack.push(ast.stmts.case_data(s).sub),
            StmtKind::DefaultStmt => sstack.push(ast.stmts.default_sub(s)),
            StmtKind::LabelStmt | StmtKind::AttributedStmt => sstack.push(ast.stmts.sub_stmt(s)),
            StmtKind::CXXTryStmt => {
                sstack.push(ast.stmts.try_block(s));
                sstack.extend(ast.lists.iter::<StmtId>(ast.stmts.try_handlers(s)));
            }
            StmtKind::CXXCatchStmt => sstack.push(ast.stmts.catch_block(s)),
            _ => {}
        }
    }
    false
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn eval_expr_inner(
    checker: &mut Checker<'_>,
    expr: ExprId,
    overrides: &HashMap<ExprId, EvalValue>,
    override_ancestors: &HashSet<ExprId>,
    used_roots: &mut HashSet<ExprId>,
    config_deps: &mut Vec<ConfigDep>,
    allow_kiln_fold: bool,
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

    // 1b. W6: an integer wider than 128 bits is never represented (no
    //     literal, cast, comparison operand, unary or arithmetic result of
    //     such a type is evaluated).
    if is_wide_integer(checker.unit.ast, checker.unit.ast.exprs.get(expr).ty()) {
        return Err(EvalErr::NotEvaluable(format!(
            "integer type wider than {MAX_INT_WIDTH} bits is not evaluated"
        )));
    }

    // 2. If the subtree holds NO override and Kiln fold delegation is enabled,
    //    check FP environment safety (W4) and mode-independence (S1) first.
    //    If both hold, delegate to Kiln's plain non-manifest fold
    //    (`Oven::try_fold`, wrapped in `catch_unwind` per M1).
    let has_override = override_ancestors.contains(&expr);
    if allow_kiln_fold && !has_override {
        match expr_mode_independent(checker, expr) {
            Ok(()) => {
                check_fp_env_for_expr(checker, expr)?;
                match checker.kiln_try_fold_eval(expr) {
                    Ok(Some(val)) => {
                        collect_config_deps_in_expr(checker, expr, config_deps);
                        return Ok(val);
                    }
                    Ok(None) => {
                        // Fall through to structural evaluator for forms Kiln's
                        // scalar fold doesn't return as scalar (e.g. string
                        // literals for root argument matching).
                    }
                    Err(diag) => return Err(EvalErr::InternalError(diag)),
                }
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

    // 3. Structural evaluator (handles overrides, built-in short-circuiting,
    //    and structural-only differential verification).
    let ast = checker.unit.ast;
    let node = ast.exprs.get(expr);
    let kind = node.kind();
    let ty = node.ty();

    // FR3 WA1: a layout-reading expression the fold was withheld from is
    // never folded structurally; name the cause.
    if let Some(why) = super::layout::layout_refusal(ast, expr) {
        return Err(EvalErr::NotEvaluable(why));
    }

    match kind {
        ExprKind::ParenExpr
        | ExprKind::ConstantExpr
        | ExprKind::ExprWithCleanups
        | ExprKind::MaterializeTemporaryExpr => {
            let inner = ast
                .exprs
                .first_child(expr, &ast.lists)
                .ok_or_else(|| EvalErr::NotEvaluable(format!("missing child in {kind:?}")))?;
            eval_expr_inner(
                checker,
                inner,
                overrides,
                override_ancestors,
                used_roots,
                config_deps,
                allow_kiln_fold,
                depth + 1,
            )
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
            if ast.exprs.fp_round(expr).is_some()
                && let Some(reason) = checker.fp_env_refusal(expr)
            {
                return Err(EvalErr::NotEvaluable(reason));
            }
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
                    let mut v =
                        const_value_to_eval(ast, &checker.consts, cid).ok_or_else(|| {
                            EvalErr::NotEvaluable("unsupported enumerator value".to_owned())
                        })?;
                    if let (
                        EvalValue::Int { signed: src_s, width: src_w, bits },
                        Some((dst_s, dst_w)),
                    ) = (&v, int_type_layout(ast, ty))
                    {
                        let m = mask_bits(*bits, *src_w);
                        let coerced = if *src_s {
                            mask_bits(sign_extend(m, *src_w) as u128, dst_w)
                        } else {
                            mask_bits(m, dst_w)
                        };
                        v = EvalValue::Int { signed: dst_s, width: dst_w, bits: coerced };
                    }
                    collect_config_deps_for_decl(checker, def, config_deps);
                    Ok(v)
                }
                DeclKind::Var => {
                    // N2: Reading `VarEvalState::Value` relies on
                    // `-fkiln-static-init-facts` being off. Refuse if ever on!
                    if ast.static_init_facts {
                        return Err(EvalErr::NotEvaluable(
                            "static-init-facts mode is not supported by claims checker".to_owned(),
                        ));
                    }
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
                    eval_expr_inner(
                        checker,
                        sub,
                        overrides,
                        override_ancestors,
                        used_roots,
                        config_deps,
                        allow_kiln_fold,
                        depth + 1,
                    )
                }
                CastKind::ArrayToPointerDecay => {
                    // Preserve `Bytes` from string literals for root-argument matching.
                    let v = eval_expr_inner(
                        checker,
                        sub,
                        overrides,
                        override_ancestors,
                        used_roots,
                        config_deps,
                        allow_kiln_fold,
                        depth + 1,
                    )?;
                    match v {
                        EvalValue::Bytes(_) => Ok(v),
                        _ => Err(EvalErr::NotEvaluable("array-to-pointer decay".to_owned())),
                    }
                }
                CastKind::IntegralToBoolean | CastKind::FloatingToBoolean => {
                    if ck == CastKind::FloatingToBoolean
                        && let Some(reason) = checker.fp_env_refusal(expr)
                    {
                        return Err(EvalErr::NotEvaluable(reason));
                    }
                    let v = eval_expr_inner(
                        checker,
                        sub,
                        overrides,
                        override_ancestors,
                        used_roots,
                        config_deps,
                        allow_kiln_fold,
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
                        override_ancestors,
                        used_roots,
                        config_deps,
                        allow_kiln_fold,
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
                    let out = EvalValue::Int { signed, width, bits: raw };
                    // A conversion to an unscoped enumeration without a fixed
                    // underlying type of a value outside its value range is
                    // undefined ([expr.static.cast]/10): not evaluable.
                    if let TypeView::Enum(d) = ast.types.canonical_view(ty) {
                        match enum_value_range(ast, d) {
                            Ok(None) => {}
                            Ok(Some((lo, hi))) => {
                                let x = out.as_i128().ok_or_else(|| {
                                    EvalErr::NotEvaluable("enumeration value".to_owned())
                                })?;
                                if x < lo || x > hi {
                                    return Err(EvalErr::NotEvaluable(format!(
                                        "value {x} outside the enumeration's value range [{lo}, {hi}]"
                                    )));
                                }
                            }
                            Err(e) => return Err(EvalErr::NotEvaluable(e.message().to_owned())),
                        }
                    }
                    Ok(out)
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
            let v = eval_expr_inner(
                checker,
                sub,
                overrides,
                override_ancestors,
                used_roots,
                config_deps,
                allow_kiln_fold,
                depth + 1,
            )?;
            match op {
                UnaryOp::LNot => {
                    let b = v.as_bool().ok_or_else(|| {
                        EvalErr::NotEvaluable("non-bool operand to `!`".to_owned())
                    })?;
                    Ok(EvalValue::Bool(!b))
                }
                UnaryOp::Plus => {
                    if matches!(v, EvalValue::Float { .. })
                        && let Some(reason) = checker.fp_env_refusal(expr)
                    {
                        return Err(EvalErr::NotEvaluable(reason));
                    }
                    Ok(v)
                }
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
                        if let Some(reason) = checker.fp_env_refusal(expr) {
                            return Err(EvalErr::NotEvaluable(reason));
                        }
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
                        override_ancestors,
                        used_roots,
                        config_deps,
                        allow_kiln_fold,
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
                        override_ancestors,
                        used_roots,
                        config_deps,
                        allow_kiln_fold,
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
                        override_ancestors,
                        used_roots,
                        config_deps,
                        allow_kiln_fold,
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
                        override_ancestors,
                        used_roots,
                        config_deps,
                        allow_kiln_fold,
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
                        override_ancestors,
                        used_roots,
                        config_deps,
                        allow_kiln_fold,
                        depth + 1,
                    )?;
                    let rv = eval_expr_inner(
                        checker,
                        rhs,
                        overrides,
                        override_ancestors,
                        used_roots,
                        config_deps,
                        allow_kiln_fold,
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
            let cv = eval_expr_inner(
                checker,
                cond,
                overrides,
                override_ancestors,
                used_roots,
                config_deps,
                allow_kiln_fold,
                depth + 1,
            )?;
            let cb = cv
                .as_bool()
                .ok_or_else(|| EvalErr::NotEvaluable("non-bool condition in `?:`".to_owned()))?;
            let arm = if cb { then_e } else { else_e };
            eval_expr_inner(
                checker,
                arm,
                overrides,
                override_ancestors,
                used_roots,
                config_deps,
                allow_kiln_fold,
                depth + 1,
            )
        }

        // Everything else (overloaded ops, un-overridden calls, etc.): never guess!
        other => Err(EvalErr::NotEvaluable(format!("expression kind `{other:?}` not evaluable"))),
    }
}

pub(crate) fn eval_comparison(
    op: BinaryOp,
    lv: &EvalValue,
    rv: &EvalValue,
) -> Result<EvalValue, EvalErr> {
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
        // S3: Mixed signedness MUST return `NotEvaluable` (never silently
        // compare mathematically, which disagrees with C++ usual arithmetic
        // conversions like `-1 < 1u`).
        (EvalValue::Int { signed: true, .. }, EvalValue::Int { signed: false, .. })
        | (EvalValue::Int { signed: false, .. }, EvalValue::Int { signed: true, .. }) => {
            return Err(EvalErr::NotEvaluable(format!(
                "mixed-signedness comparison `{}` is not structurally evaluated",
                op.spelling()
            )));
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

// ---------------------------------------------------------------------------
// Mode-independence check (no `is_constant_evaluated`, no `if consteval`,
// transitively across visible function bodies, memoised per function).

pub(crate) fn expr_mode_independent(checker: &mut Checker<'_>, expr: ExprId) -> Result<(), String> {
    let mut visiting = HashSet::new();
    expr_mode_independent_inner(checker, expr, &mut visiting, 0)
}

#[allow(clippy::too_many_lines)]
fn expr_mode_independent_inner(
    checker: &mut Checker<'_>,
    root: ExprId,
    visiting: &mut HashSet<DeclId>,
    call_depth: usize,
) -> Result<(), String> {
    if call_depth >= MAX_CALL_DEPTH {
        return Err("call chain depth limit in mode-independence scan".to_owned());
    }
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();

    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        let ast = checker.unit.ast;
        let node = ast.exprs.get(e);
        let kind = node.kind();
        let ty = node.ty();

        // FR3 WA1: everything Kiln's fold may execute (this subtree and,
        // through the calls below, the visible bodies, initialisers and
        // default arguments it reaches) reads layout only of admitted types.
        if let Some(why) = super::layout::layout_refusal(ast, e) {
            return Err(why);
        }

        match kind {
            ExprKind::CallExpr | ExprKind::CXXMemberCallExpr | ExprKind::CXXOperatorCallExpr => {
                let Some(callee) = resolve_call_callee(ast, e) else {
                    return Err(
                        "indirect or unresolved call cannot be proved mode-independent".to_owned()
                    );
                };
                check_callee_mode_safe(checker, callee, visiting, call_depth + 1)?;
                // Return value and parameter temporaries may run destructors.
                check_type_dtor_mode_safe(checker, ty, visiting, call_depth + 1)?;
            }
            ExprKind::CXXConstructExpr
            | ExprKind::CXXTemporaryObjectExpr
            | ExprKind::CXXInheritedCtorInitExpr => {
                let ctor = ast.exprs.constructor(e);
                check_callee_mode_safe(checker, ctor, visiting, call_depth + 1)?;
                check_type_dtor_mode_safe(checker, ty, visiting, call_depth + 1)?;
            }
            ExprKind::CXXDefaultArgExpr => {
                let Some(arg_expr) = ast.default_arg_expr(e) else {
                    return Err("default argument expression is not visible".to_owned());
                };
                stack.push(arg_expr);
                check_type_dtor_mode_safe(checker, ty, visiting, call_depth + 1)?;
            }
            ExprKind::CXXDefaultInitExpr => {
                let Some(init_expr) = ast.default_init_expr(e) else {
                    return Err("default member initializer expression is not visible".to_owned());
                };
                stack.push(init_expr);
                check_type_dtor_mode_safe(checker, ty, visiting, call_depth + 1)?;
            }
            ExprKind::CXXBindTemporaryExpr | ExprKind::MaterializeTemporaryExpr => {
                check_type_dtor_mode_safe(checker, ty, visiting, call_depth + 1)?;
            }
            ExprKind::InitListExpr => {
                // Aggregate initialisation may run NSDMIs and bind temporaries
                // with destructors.
                check_type_dtor_mode_safe(checker, ty, visiting, call_depth + 1)?;
                check_record_nsdmis_mode_safe(checker, ty, visiting, call_depth + 1)?;
            }
            ExprKind::CXXDeleteExpr => {
                if let Some(op) = ast.exprs.first_child(e, &ast.lists)
                    && let TypeView::Pointer(pointee) =
                        ast.types.canonical_view(ast.exprs.get(op).ty())
                {
                    check_type_dtor_mode_safe(checker, pointee, visiting, call_depth + 1)?;
                }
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
                check_callee_mode_safe(checker, callee, visiting, call_depth + 1)?;
            }
            ExprKind::StmtExpr => {
                // W5: fail closed on GNU statement expressions.
                return Err("GNU statement expression cannot be proved mode-independent".to_owned());
            }
            // Note: `ExprKind::LambdaExpr` falls through to `_` so creating a
            // lambda does not scan its body (calls go through
            // `CXXOperatorCallExpr`), while capture initialisers are still
            // visited via `children_into` below.
            _ => {}
        }

        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }
    Ok(())
}

/// Check that destroying an object of type `ty` (including arrays of records)
/// does not run any destructor (or member/base destructor) that depends on
/// `is_constant_evaluated` / `if consteval` (WP-186 FR1 S1).
fn check_type_dtor_mode_safe(
    checker: &mut Checker<'_>,
    mut ty: QualType,
    visiting: &mut HashSet<DeclId>,
    call_depth: usize,
) -> Result<(), String> {
    if call_depth >= MAX_CALL_DEPTH {
        return Err("destructor chain depth limit in mode-independence scan".to_owned());
    }
    let ast = checker.unit.ast;
    loop {
        match ast.types.canonical_view(ty) {
            TypeView::ConstantArray(a) => ty = a.elem,
            TypeView::Record(rec) => {
                let rdef = ast.definition(rec).unwrap_or_else(|| ast.first(rec));
                if ast
                    .decls
                    .record(rdef)
                    .is_some_and(|r| r.defn.contains(DefinitionBits::TRIVIAL_DTOR))
                {
                    return Ok(());
                }
                if let Some(dtor) = ast.destructor(rdef) {
                    check_callee_mode_safe(checker, dtor, visiting, call_depth + 1)?;
                }
                check_record_subobject_dtors_mode_safe(checker, rdef, visiting, call_depth + 1)?;
                return Ok(());
            }
            _ => return Ok(()),
        }
    }
}

fn check_record_subobject_dtors_mode_safe(
    checker: &mut Checker<'_>,
    rdef: DeclId,
    visiting: &mut HashSet<DeclId>,
    call_depth: usize,
) -> Result<(), String> {
    let ast = checker.unit.ast;
    let field_tys: Vec<QualType> = ast
        .decls
        .members(rdef)
        .filter(|&m| ast.decls.get(m).kind() == DeclKind::Field)
        .filter_map(|m| ast.decls.get(m).ty())
        .collect();
    let base_tys: Vec<QualType> = ast.decls.bases(rdef, &ast.lists).map(|b| b.ty).collect();
    for fty in field_tys {
        check_type_dtor_mode_safe(checker, fty, visiting, call_depth + 1)?;
    }
    for bty in base_tys {
        check_type_dtor_mode_safe(checker, bty, visiting, call_depth + 1)?;
    }
    Ok(())
}

fn check_record_nsdmis_mode_safe(
    checker: &mut Checker<'_>,
    mut ty: QualType,
    visiting: &mut HashSet<DeclId>,
    call_depth: usize,
) -> Result<(), String> {
    if call_depth >= MAX_CALL_DEPTH {
        return Err("NSDMI chain depth limit in mode-independence scan".to_owned());
    }
    let ast = checker.unit.ast;
    while let TypeView::ConstantArray(a) = ast.types.canonical_view(ty) {
        ty = a.elem;
    }
    let TypeView::Record(rec) = ast.types.canonical_view(ty) else {
        return Ok(());
    };
    let rdef = ast.definition(rec).unwrap_or_else(|| ast.first(rec));
    let inits: Vec<ExprId> = ast
        .decls
        .members(rdef)
        .filter(|&m| ast.decls.get(m).kind() == DeclKind::Field)
        .filter_map(|m| ast.decls.field(m).and_then(|f| f.init))
        .collect();
    for init in inits {
        expr_mode_independent_inner(checker, init, visiting, call_depth + 1)?;
    }
    let base_tys: Vec<QualType> = ast.decls.bases(rdef, &ast.lists).map(|b| b.ty).collect();
    for bty in base_tys {
        check_record_nsdmis_mode_safe(checker, bty, visiting, call_depth + 1)?;
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn check_callee_mode_safe(
    checker: &mut Checker<'_>,
    callee: DeclId,
    visiting: &mut HashSet<DeclId>,
    call_depth: usize,
) -> Result<(), String> {
    if call_depth >= MAX_CALL_DEPTH {
        return Err("call chain depth limit in mode-independence scan".to_owned());
    }
    let ast = checker.unit.ast;
    let first = ast.first(callee);
    let qname = qualified_decl_name(ast, first);

    // Direct check for `__builtin_is_constant_evaluated` / `std::is_constant_evaluated`.
    if is_constant_evaluated_name(&qname) {
        return Err(format!("call to `{qname}` depends on constant-evaluation mode"));
    }

    // Memoised answer?
    if let Some(cached) = checker.mode_memo.get(&first).cloned() {
        return match cached {
            ModeSafety::Safe => Ok(()),
            ModeSafety::Dependent(why) => Err(format!("call to `{qname}`: {why}")),
        };
    }

    // Virtual calls cannot be resolved statically without guessing -> conservative.
    let def = ast.definition(first).unwrap_or(first);
    let dk = ast.decls.get(def).kind();
    let Some(fdata) = ast.decls.function(def) else {
        let why = format!("callee `{qname}` has no function data");
        checker.mode_memo.insert(first, ModeSafety::Dependent(why.clone()));
        return Err(why);
    };
    if fdata.spec.is_virtual() && !fdata.spec.is_final() {
        let why = format!("virtual call to `{qname}` cannot be proved mode-independent");
        checker.mode_memo.insert(first, ModeSafety::Dependent(why.clone()));
        return Err(why);
    }

    // Guard against recursion: if already visiting this function in the current
    // DFS stack, don't loop forever.
    if !visiting.insert(first) {
        return Ok(());
    }

    let res = (|| -> Result<(), String> {
        let ast = checker.unit.ast;

        // S1: Inherited constructor -> scan the inherited base constructor!
        if let Some(inherited) =
            ast.decls.inherited_ctor(def).or_else(|| ast.decls.inherited_ctor(first))
        {
            check_callee_mode_safe(checker, inherited, visiting, call_depth + 1)?;
        }

        // S1: Constructor mem-initialisers (explicit, implicit base/member,
        // NSDMI `CXXDefaultInitExpr`, and delegating constructor calls!).
        let ctor_inits: Vec<ExprId> = ast.ctor_inits(def).map(|ci| ci.init).collect();
        for init in ctor_inits {
            expr_mode_independent_inner(checker, init, visiting, call_depth + 1)?;
        }

        // S1: For constructors, also scan any field NSDMIs on the owning record
        // (covers implicitly-defaulted constructors whose mem-initialisers were
        // not eagerly materialised).
        if dk == DeclKind::CXXConstructor
            && let Some(rec) = ast.decls.get(def).ctx()
        {
            let rdef = ast.definition(rec).unwrap_or_else(|| ast.first(rec));
            let nsdmis: Vec<ExprId> = ast
                .decls
                .members(rdef)
                .filter(|&m| ast.decls.get(m).kind() == DeclKind::Field)
                .filter_map(|m| ast.decls.field(m).and_then(|f| f.init))
                .collect();
            for init in nsdmis {
                expr_mode_independent_inner(checker, init, visiting, call_depth + 1)?;
            }
        }

        // S1: For destructors, implicitly destroys every non-static member and
        // base subobject AFTER running its body!
        if dk == DeclKind::CXXDestructor
            && let Some(rec) = ast.decls.get(def).ctx()
        {
            let rdef = ast.definition(rec).unwrap_or_else(|| ast.first(rec));
            check_record_subobject_dtors_mode_safe(checker, rdef, visiting, call_depth + 1)?;
        }

        // Scan parameter destructors (parameters are destroyed when the callee returns).
        let param_tys: Vec<QualType> = checker
            .unit
            .ast
            .lists
            .iter::<DeclId>(fdata.params)
            .filter_map(|p| checker.unit.ast.decls.get(p).ty())
            .collect();
        for pty in param_tys {
            check_type_dtor_mode_safe(checker, pty, visiting, call_depth + 1)?;
        }

        if let Some(body) = fdata.body {
            stmt_mode_independent_inner(checker, body, visiting, call_depth + 1)?;
            Ok(())
        } else if fdata.spec.is_trivial()
            || (fdata.spec.defaulted() != Defaulted::No
                && matches!(dk, DeclKind::CXXConstructor | DeclKind::CXXDestructor))
            || checker.unit.ast.decls.inherited_ctor(def).is_some()
            || checker.unit.ast.decls.inherited_ctor(first).is_some()
        {
            Ok(())
        } else {
            // Conservative: any non-trivial non-defaulted function without a
            // visible body is treated as mode-dependent (WP-186 STOP rule).
            Err(format!("body of `{qname}` is not visible"))
        }
    })();

    visiting.remove(&first);

    match &res {
        Ok(()) if visiting.is_empty() => {
            checker.mode_memo.insert(first, ModeSafety::Safe);
        }
        Err(why) => {
            checker.mode_memo.insert(first, ModeSafety::Dependent(why.clone()));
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
    call_depth: usize,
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
                if let Some(cv) = d.cond_var {
                    if let Some(init) = ast.decls.var(cv).and_then(|v| v.init) {
                        expr_mode_independent_inner(checker, init, visiting, call_depth)?;
                    }
                    if let Some(vty) = checker.unit.ast.decls.get(cv).ty() {
                        check_type_dtor_mode_safe(checker, vty, visiting, call_depth)?;
                    }
                }
                if let Some(c) = d.cond {
                    expr_mode_independent_inner(checker, c, visiting, call_depth)?;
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
                if let Some(cv) = d.cond_var {
                    if let Some(init) = ast.decls.var(cv).and_then(|v| v.init) {
                        expr_mode_independent_inner(checker, init, visiting, call_depth)?;
                    }
                    if let Some(vty) = checker.unit.ast.decls.get(cv).ty() {
                        check_type_dtor_mode_safe(checker, vty, visiting, call_depth)?;
                    }
                }
                if let Some(c) = d.cond {
                    expr_mode_independent_inner(checker, c, visiting, call_depth)?;
                }
                if let Some(inc) = d.inc {
                    expr_mode_independent_inner(checker, inc, visiting, call_depth)?;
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
                if let Some(cv) = d.cond_var {
                    if let Some(init) = ast.decls.var(cv).and_then(|v| v.init) {
                        expr_mode_independent_inner(checker, init, visiting, call_depth)?;
                    }
                    if let Some(vty) = checker.unit.ast.decls.get(cv).ty() {
                        check_type_dtor_mode_safe(checker, vty, visiting, call_depth)?;
                    }
                }
                expr_mode_independent_inner(checker, d.cond, visiting, call_depth)?;
                stack.push(d.body);
            }
            StmtKind::CaseStmt => {
                let d = *ast.stmts.case_data(s);
                expr_mode_independent_inner(checker, d.lhs, visiting, call_depth)?;
                if let Some(r) = d.rhs {
                    expr_mode_independent_inner(checker, r, visiting, call_depth)?;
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
                expr_mode_independent_inner(checker, e, visiting, call_depth)?;
            }
            StmtKind::ReturnStmt => {
                if let Some(e) = ast.stmts.return_value(s) {
                    expr_mode_independent_inner(checker, e, visiting, call_depth)?;
                }
            }
            StmtKind::DeclStmt => {
                let decls: Vec<DeclId> =
                    ast.lists.iter::<DeclId>(ast.stmts.decl_stmt_decls(s)).collect();
                for d in decls {
                    if checker.unit.ast.decls.get(d).kind() == DeclKind::Var {
                        if let Some(init) = checker.unit.ast.decls.var(d).and_then(|v| v.init) {
                            expr_mode_independent_inner(checker, init, visiting, call_depth)?;
                        }
                        // S1: Local variables run their destructors on scope exit!
                        if let Some(vty) = checker.unit.ast.decls.get(d).ty() {
                            check_type_dtor_mode_safe(checker, vty, visiting, call_depth)?;
                        }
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
                for vd in [Some(d.range), d.begin, d.end, Some(d.loop_var)].into_iter().flatten() {
                    if let Some(init) = checker.unit.ast.decls.var(vd).and_then(|v| v.init) {
                        expr_mode_independent_inner(checker, init, visiting, call_depth)?;
                    }
                    if let Some(vty) = checker.unit.ast.decls.get(vd).ty() {
                        check_type_dtor_mode_safe(checker, vty, visiting, call_depth)?;
                    }
                }
                if let Some(c) = d.cond {
                    expr_mode_independent_inner(checker, c, visiting, call_depth)?;
                }
                if let Some(inc) = d.inc {
                    expr_mode_independent_inner(checker, inc, visiting, call_depth)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// S3: mixed-signedness structural comparisons MUST return `NotEvaluable`
    /// (never compare by mathematical value, which disagrees with C++ `-1 < 1u`).
    #[test]
    fn mixed_signedness_comparison_is_not_evaluable() {
        let neg_one = EvalValue::Int { signed: true, width: 32, bits: u128::from((-1i32) as u32) };
        let pos_one_u = EvalValue::Int { signed: false, width: 32, bits: 1 };
        for op in
            [BinaryOp::EQ, BinaryOp::NE, BinaryOp::LT, BinaryOp::GT, BinaryOp::LE, BinaryOp::GE]
        {
            assert!(
                matches!(eval_comparison(op, &neg_one, &pos_one_u), Err(EvalErr::NotEvaluable(_))),
                "signed vs unsigned `{}` must be NotEvaluable",
                op.spelling()
            );
            assert!(
                matches!(eval_comparison(op, &pos_one_u, &neg_one), Err(EvalErr::NotEvaluable(_))),
                "unsigned vs signed `{}` must be NotEvaluable",
                op.spelling()
            );
        }
        // Same-signedness comparisons still succeed.
        let pos_one_s = EvalValue::Int { signed: true, width: 32, bits: 1 };
        assert_eq!(eval_comparison(BinaryOp::LT, &neg_one, &pos_one_s), Ok(EvalValue::Bool(true)));
        let max_u = EvalValue::Int { signed: false, width: 32, bits: u128::from(u32::MAX) };
        assert_eq!(eval_comparison(BinaryOp::LT, &max_u, &pos_one_u), Ok(EvalValue::Bool(false)));
    }
}
