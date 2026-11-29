//! Conservative side-effect check (`docs/design/08-transform-api-v1.md` §7.2
//! rule 4, WP-186 deliverable 4).
//!
//! Walks Kiln's **full** AST (including implicit casts, temporaries,
//! destructors, and conversions). Any call (constructor, conversion function,
//! overloaded operator, user-defined literal), assignment, increment/decrement,
//! `new`, `delete`, `throw`, volatile read, lambda call, coroutine operator,
//! or unclassified expression is conservatively treated as an effect.
//!
//! A root site itself is NOT an effect (its value is assumed, and any calls
//! inside its argument expressions are listed separately by `roots.rs`).
//! Short-circuiting skips unevaluated operands ONLY for built-in `&&`, `||`,
//! and `?:` — NEVER for overloaded `CXXOperatorCallExpr`.

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, DefinitionBits};
use slip_kiln::kiln::ast::expr::{BinaryOp, CastKind, ExprKind, UnaryOp};
use slip_kiln::kiln::ast::stmt::StmtKind;
use slip_kiln::kiln::ast::types::{Quals, TypeView};
use slip_kiln::kiln::ast::{DeclId, ExprId, QualType, StmtId};

use super::Checker;
use super::repr::EvalValue;

/// Returns `Some(reason)` if evaluating `expr` under `overrides` may have a
/// side effect, or `None` if it is provably side-effect-free.
pub(crate) fn find_side_effect(
    checker: &mut Checker<'_>,
    expr: ExprId,
    root_sites: &HashSet<ExprId>,
    overrides: &HashMap<ExprId, EvalValue>,
) -> Option<String> {
    // W5: fail closed whenever an expression contains ANY GNU statement
    // expression (even inside a short-circuited operand).
    if expr_contains_stmt_expr(checker.unit.ast, expr) {
        return Some("GNU statement expression".to_owned());
    }
    find_side_effect_inner(checker, expr, root_sites, overrides, 0)
}

/// True if expression `root` contains ANY `ExprKind::StmtExpr` anywhere in its
/// AST subtree (including inside nested statements/declarations/lambdas;
/// WP-186 FR1 W5).
pub(crate) fn expr_contains_stmt_expr(ast: &Ast, root: ExprId) -> bool {
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    let mut kids = Vec::new();
    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        if ast.exprs.get(e).kind() == ExprKind::StmtExpr {
            return true;
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }
    false
}

/// True if statement `root` contains ANY `ExprKind::StmtExpr` anywhere inside
/// any nested statement, expression, declaration initialiser, condition, or
/// loop header (WP-186 FR1 W5).
#[allow(clippy::too_many_lines)]
pub(crate) fn stmt_contains_stmt_expr(ast: &Ast, root: StmtId) -> bool {
    let mut sstack = vec![root];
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
                if let Some(cv) = d.cond_var
                    && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                    && expr_contains_stmt_expr(ast, init)
                {
                    return true;
                }
                if let Some(c) = d.cond
                    && expr_contains_stmt_expr(ast, c)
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
                if let Some(cv) = d.cond_var
                    && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                    && expr_contains_stmt_expr(ast, init)
                {
                    return true;
                }
                if let Some(c) = d.cond
                    && expr_contains_stmt_expr(ast, c)
                {
                    return true;
                }
                if let Some(inc) = d.inc
                    && expr_contains_stmt_expr(ast, inc)
                {
                    return true;
                }
                if let Some(b) = d.body {
                    sstack.push(b);
                }
            }
            StmtKind::SwitchStmt => {
                let d = ast.stmts.switch_data(s);
                if let Some(init) = d.init {
                    sstack.push(init);
                }
                if let Some(cv) = d.cond_var
                    && let Some(init) = ast.decls.var(cv).and_then(|v| v.init)
                    && expr_contains_stmt_expr(ast, init)
                {
                    return true;
                }
                if expr_contains_stmt_expr(ast, d.cond) {
                    return true;
                }
                sstack.push(d.body);
            }
            StmtKind::CaseStmt => {
                let d = ast.stmts.case_data(s);
                if expr_contains_stmt_expr(ast, d.lhs) {
                    return true;
                }
                if let Some(r) = d.rhs
                    && expr_contains_stmt_expr(ast, r)
                {
                    return true;
                }
                sstack.push(d.sub);
            }
            StmtKind::DefaultStmt => sstack.push(ast.stmts.default_sub(s)),
            StmtKind::LabelStmt | StmtKind::AttributedStmt => sstack.push(ast.stmts.sub_stmt(s)),
            StmtKind::ExprStmt => {
                if expr_contains_stmt_expr(ast, ast.stmts.expr_stmt_expr(s)) {
                    return true;
                }
            }
            StmtKind::ReturnStmt => {
                if let Some(v) = ast.stmts.return_value(s)
                    && expr_contains_stmt_expr(ast, v)
                {
                    return true;
                }
            }
            StmtKind::CoreturnStmt => {
                if let Some(v) = ast.stmts.coreturn_operand(s)
                    && expr_contains_stmt_expr(ast, v)
                {
                    return true;
                }
            }
            StmtKind::DeclStmt => {
                for d in ast.lists.iter::<DeclId>(ast.stmts.decl_stmt_decls(s)) {
                    if ast.decls.get(d).kind() == DeclKind::Var
                        && let Some(init) = ast.decls.var(d).and_then(|v| v.init)
                        && expr_contains_stmt_expr(ast, init)
                    {
                        return true;
                    }
                }
            }
            StmtKind::CXXTryStmt => {
                sstack.push(ast.stmts.try_block(s));
                sstack.extend(ast.lists.iter::<StmtId>(ast.stmts.try_handlers(s)));
            }
            StmtKind::CXXCatchStmt => sstack.push(ast.stmts.catch_block(s)),
            StmtKind::CoroutineBodyStmt => sstack.push(ast.stmts.coroutine_body(s).body),
            StmtKind::CXXForRangeStmt => {
                let d = ast.stmts.range_for_data(s);
                if let Some(init) = d.init {
                    sstack.push(init);
                }
                for vd in [Some(d.range), d.begin, d.end, Some(d.loop_var)].into_iter().flatten() {
                    if let Some(init) = ast.decls.var(vd).and_then(|v| v.init)
                        && expr_contains_stmt_expr(ast, init)
                    {
                        return true;
                    }
                }
                if let Some(c) = d.cond
                    && expr_contains_stmt_expr(ast, c)
                {
                    return true;
                }
                if let Some(inc) = d.inc
                    && expr_contains_stmt_expr(ast, inc)
                {
                    return true;
                }
                sstack.push(d.body);
            }
            StmtKind::IndirectGotoStmt => {
                if expr_contains_stmt_expr(ast, ast.stmts.indirect_goto_target(s)) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

const MAX_DEPTH: usize = 1024;

#[allow(clippy::too_many_lines)]
fn find_side_effect_inner(
    checker: &mut Checker<'_>,
    expr: ExprId,
    root_sites: &HashSet<ExprId>,
    overrides: &HashMap<ExprId, EvalValue>,
    depth: usize,
) -> Option<String> {
    if depth >= MAX_DEPTH {
        return Some("expression depth limit exceeded in side-effect check".to_owned());
    }
    // A root site's value is assumed by the user; it is not an effect itself
    // (calls inside its arguments are listed separately in the root report).
    if root_sites.contains(&expr) {
        return None;
    }

    let ast = checker.unit.ast;
    let node = ast.exprs.get(expr);
    let kind = node.kind();
    let ty = node.ty();

    match kind {
        // Pure literals and unevaluated trait/noexcept queries: no side effect.
        ExprKind::IntegerLiteral
        | ExprKind::FloatingLiteral
        | ExprKind::CharacterLiteral
        | ExprKind::StringLiteral
        | ExprKind::CXXBoolLiteralExpr
        | ExprKind::CXXNullPtrLiteralExpr
        | ExprKind::GNUNullExpr
        | ExprKind::ImaginaryLiteral
        | ExprKind::PredefinedExpr
        | ExprKind::SourceLocExpr
        | ExprKind::SubstNonTypeTemplateParmExpr
        | ExprKind::CXXScalarValueInitExpr
        | ExprKind::ImplicitValueInitExpr
        | ExprKind::CXXThisExpr
        | ExprKind::AddrLabelExpr
        | ExprKind::CXXNoexceptExpr
        | ExprKind::TypeTraitExpr
        | ExprKind::ArrayTypeTraitExpr
        | ExprKind::ExpressionTraitExpr
        | ExprKind::OffsetOfExpr
        | ExprKind::SizeOfPackExpr
        | ExprKind::RequiresExpr
        | ExprKind::ConceptSpecializationExpr => None,

        // `sizeof`/`alignof`: unevaluated except VLA sizeof, conservatively checked.
        ExprKind::UnaryExprOrTypeTraitExpr => {
            if is_vla_sizeof(ast, expr) {
                Some("sizeof of variably-modified type may evaluate operand".to_owned())
            } else {
                None
            }
        }

        // Identifier reference: reading an object's value only happens at
        // LValueToRValue, which checks volatile below; as a glvalue or
        // enumerator, DeclRefExpr itself has no effect unless it is a prvalue
        // of volatile type.
        ExprKind::DeclRefExpr => {
            if !node.value_category().is_glvalue() && is_volatile_type(ast, ty) {
                Some("volatile read".to_owned())
            } else {
                None
            }
        }

        // Transparent wrappers: recurse into inner expression.
        ExprKind::ParenExpr
        | ExprKind::ConstantExpr
        | ExprKind::MaterializeTemporaryExpr
        | ExprKind::ExprWithCleanups => {
            let Some(inner) = ast.exprs.first_child(expr, &ast.lists) else {
                return Some(format!("missing child in {kind:?}"));
            };
            find_side_effect_inner(checker, inner, root_sites, overrides, depth + 1)
        }

        // Binding a temporary: if the temporary's destructor is non-trivial
        // (or unknown), destroying it is a call -> side effect!
        ExprKind::CXXBindTemporaryExpr => {
            if !has_trivial_destructor(ast, ty) {
                return Some("non-trivial temporary destructor".to_owned());
            }
            let Some(inner) = ast.exprs.first_child(expr, &ast.lists) else {
                return Some("missing child in CXXBindTemporaryExpr".to_owned());
            };
            find_side_effect_inner(checker, inner, root_sites, overrides, depth + 1)
        }

        // Casts: inspect CastKind carefully!
        ExprKind::ImplicitCastExpr
        | ExprKind::CStyleCastExpr
        | ExprKind::CXXFunctionalCastExpr
        | ExprKind::CXXStaticCastExpr
        | ExprKind::CXXConstCastExpr
        | ExprKind::CXXReinterpretCastExpr
        | ExprKind::CXXDynamicCastExpr
        | ExprKind::BuiltinBitCastExpr => {
            let ck = ast.exprs.cast_kind(expr);
            let Some(sub) = ast.exprs.first_child(expr, &ast.lists) else {
                return Some(format!("missing operand in {kind:?}"));
            };
            match ck {
                CastKind::UserDefinedConversion => {
                    return Some("call to user-defined conversion function".to_owned());
                }
                CastKind::ConstructorConversion => {
                    return Some("call to converting constructor".to_owned());
                }
                CastKind::Dynamic => {
                    return Some("dynamic_cast may throw or inspect RTTI".to_owned());
                }
                CastKind::AtomicToNonAtomic | CastKind::NonAtomicToAtomic => {
                    return Some("atomic access".to_owned());
                }
                CastKind::LValueToRValue | CastKind::LValueToRValueBitCast => {
                    let sub_ty = ast.exprs.get(sub).ty();
                    if is_volatile_type(ast, sub_ty) || is_volatile_type(ast, ty) {
                        return Some("volatile read".to_owned());
                    }
                }
                _ => {}
            }
            find_side_effect_inner(checker, sub, root_sites, overrides, depth + 1)
        }

        // Unary operators.
        ExprKind::UnaryOperator => {
            let op = ast.exprs.unary_op(expr);
            if op.is_inc_dec() {
                return Some(format!("increment/decrement operator `{}`", op.spelling()));
            }
            if op == UnaryOp::Coawait {
                return Some("coroutine operator `co_await`".to_owned());
            }
            let Some(sub) = ast.exprs.first_child(expr, &ast.lists) else {
                return Some("missing operand in UnaryOperator".to_owned());
            };
            find_side_effect_inner(checker, sub, root_sites, overrides, depth + 1)
        }

        // Built-in binary operators (NOT overloaded operators!).
        ExprKind::BinaryOperator => {
            let op = ast.exprs.binary_op(expr);
            if op.is_assignment() {
                return Some(format!("assignment operator `{}`", op.spelling()));
            }
            let mut kids = Vec::new();
            ast.exprs.children_into(expr, &ast.lists, &mut kids);
            let [lhs, rhs] = kids.as_slice() else {
                return Some("malformed BinaryOperator".to_owned());
            };
            if let Some(eff) =
                find_side_effect_inner(checker, *lhs, root_sites, overrides, depth + 1)
            {
                return Some(eff);
            }
            // Short-circuit ONLY for built-in `&&` and `||`!
            if matches!(op, BinaryOp::LAnd | BinaryOp::LOr) {
                let mut dummy_roots = HashSet::new();
                let mut dummy_deps = Vec::new();
                if let Ok(lv) = super::eval::eval_expr(
                    checker,
                    *lhs,
                    overrides,
                    &mut dummy_roots,
                    &mut dummy_deps,
                ) && let Some(lb) = lv.as_bool()
                {
                    let short_circuits =
                        (op == BinaryOp::LAnd && !lb) || (op == BinaryOp::LOr && lb);
                    if short_circuits {
                        return None;
                    }
                }
            }
            find_side_effect_inner(checker, *rhs, root_sites, overrides, depth + 1)
        }

        ExprKind::CompoundAssignOperator => Some("compound assignment operator".to_owned()),

        // Built-in conditional operator `c ? a : b`: short-circuits to the
        // taken arm when `c` evaluates under overrides!
        ExprKind::ConditionalOperator => {
            let Some(cond) = ast.exprs.first_child(expr, &ast.lists) else {
                return Some("missing condition in ConditionalOperator".to_owned());
            };
            let [then_e, else_e] = ast.exprs.cond_arms(expr);
            if let Some(eff) =
                find_side_effect_inner(checker, cond, root_sites, overrides, depth + 1)
            {
                return Some(eff);
            }
            let mut dummy_roots = HashSet::new();
            let mut dummy_deps = Vec::new();
            if let Ok(cv) =
                super::eval::eval_expr(checker, cond, overrides, &mut dummy_roots, &mut dummy_deps)
                && let Some(cb) = cv.as_bool()
            {
                let taken = if cb { then_e } else { else_e };
                return find_side_effect_inner(checker, taken, root_sites, overrides, depth + 1);
            }
            // Condition not evaluable: conservatively check BOTH arms.
            if let Some(eff) =
                find_side_effect_inner(checker, then_e, root_sites, overrides, depth + 1)
            {
                return Some(eff);
            }
            find_side_effect_inner(checker, else_e, root_sites, overrides, depth + 1)
        }

        // Member access and array subscript: check base/index expressions.
        ExprKind::MemberExpr | ExprKind::ArraySubscriptExpr | ExprKind::InitListExpr => {
            let mut kids = Vec::new();
            ast.exprs.children_into(expr, &ast.lists, &mut kids);
            for k in kids {
                if let Some(eff) =
                    find_side_effect_inner(checker, k, root_sites, overrides, depth + 1)
                {
                    return Some(eff);
                }
            }
            None
        }

        // ALL calls, overloaded operators, constructors, memory ops, throws,
        // coroutines, atomics, lambdas, statement expressions -> ALWAYS an effect!
        ExprKind::CallExpr => Some("function call".to_owned()),
        ExprKind::CXXMemberCallExpr => Some("member function call".to_owned()),
        ExprKind::CXXOperatorCallExpr => Some("overloaded operator call".to_owned()),
        ExprKind::CXXRewrittenBinaryOperator => {
            Some("rewritten overloaded operator call".to_owned())
        }
        ExprKind::UserDefinedLiteral => Some("user-defined literal call".to_owned()),
        ExprKind::CXXConstructExpr
        | ExprKind::CXXTemporaryObjectExpr
        | ExprKind::CXXInheritedCtorInitExpr => Some("constructor call".to_owned()),
        ExprKind::CXXNewExpr => Some("new expression".to_owned()),
        ExprKind::CXXDeleteExpr => Some("delete expression".to_owned()),
        ExprKind::CXXThrowExpr => Some("throw expression".to_owned()),
        ExprKind::CoawaitExpr | ExprKind::DependentCoawaitExpr => {
            Some("coroutine operator `co_await`".to_owned())
        }
        ExprKind::CoyieldExpr => Some("coroutine operator `co_yield`".to_owned()),
        ExprKind::LambdaExpr => Some("lambda expression".to_owned()),
        ExprKind::StmtExpr => Some("GNU statement expression".to_owned()),
        ExprKind::AtomicExpr => Some("atomic expression".to_owned()),
        ExprKind::VAArgExpr => Some("va_arg expression".to_owned()),

        // Conservative fallback for any other expression kind.
        other => Some(format!("expression kind `{other:?}` conservatively treated as effect")),
    }
}

fn is_volatile_type(ast: &Ast, ty: QualType) -> bool {
    ast.types.effective_quals(ty).contains(Quals::VOLATILE)
}

fn has_trivial_destructor(ast: &Ast, ty: QualType) -> bool {
    match ast.types.canonical_view(ty) {
        TypeView::Record(d) => {
            let def = ast.definition(d).unwrap_or_else(|| ast.first(d));
            ast.decls.record(def).is_some_and(|r| r.defn.contains(DefinitionBits::TRIVIAL_DTOR))
        }
        TypeView::ConstantArray(a) => has_trivial_destructor(ast, a.elem),
        _ => true,
    }
}

fn is_vla_sizeof(ast: &Ast, e: ExprId) -> bool {
    let n = ast.exprs.get(e);
    if n.has(slip_kiln::kiln::ast::expr::ExprFlags::ARG_IS_TYPE) {
        let Some(ty) = QualType::from_raw(n.a()) else { return true };
        ast.types.flags(ty.ty()).contains(slip_kiln::kiln::ast::types::TypeFlags::VARIABLY_MODIFIED)
    } else if let Some(sub) = ast.exprs.first_child(e, &ast.lists) {
        let ty = ast.exprs.get(sub).ty();
        ast.types.flags(ty.ty()).contains(slip_kiln::kiln::ast::types::TypeFlags::VARIABLY_MODIFIED)
    } else {
        true
    }
}
