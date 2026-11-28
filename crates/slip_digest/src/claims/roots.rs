//! Root-site discovery (`docs/design/08-transform-api-v1.md` §9.3 rule 4,
//! WP-186 deliverable 2).
//!
//! A root assumption in `Declared.assumptions` names an expression shape: a
//! call of a named function with given constant arguments. The checker finds
//! every matching site in the unit itself and lists every call inside each
//! root site's argument expressions (and receiver object expression), because
//! those calls are dropped together with the root site.

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::{DeclId, ExprId};
use slip_model::declared::Declared;
use slip_verify::claims::{DroppedCall, RootSiteReport};

use super::Checker;
use super::eval::eval_expr;
use super::repr::{matches_assumed_value, qualified_decl_name};

/// Find every root site matching `declared.assumptions()` in `checker`'s unit,
/// sorted ascending by `place`.
pub fn find_root_sites(checker: &mut Checker<'_>, declared: &Declared) -> Vec<RootSiteReport> {
    let assumptions = declared.assumptions();
    if assumptions.is_empty() {
        return Vec::new();
    }

    let n = checker.unit.ast.exprs.len();
    let mut out = Vec::new();
    let empty_overrides = HashMap::new();

    for i in 1..=n {
        let e = ExprId::new(i as u32);
        let ast = checker.unit.ast;
        let kind = ast.exprs.get(e).kind();
        if !matches!(kind, ExprKind::CallExpr | ExprKind::CXXMemberCallExpr) {
            continue;
        }
        let Some(callee_decl) = resolve_call_callee(ast, e) else {
            continue;
        };
        let callee_name = qualified_decl_name(ast, ast.first(callee_decl));
        // Find all declared assumptions whose callee matches.
        let matching_indices: Vec<usize> = assumptions
            .iter()
            .enumerate()
            .filter(|(_, a)| a.shape.callee == callee_name)
            .map(|(idx, _)| idx)
            .collect();
        if matching_indices.is_empty() {
            continue;
        }

        let args: Vec<ExprId> = ast.lists.iter::<ExprId>(ast.exprs.call_args(e)).collect();
        let Some(place) = checker.expr_place(e) else {
            continue;
        };

        // Evaluate each argument under NO overrides (root arguments must be
        // constant expressions on their own).
        let mut evaluated_args = Vec::with_capacity(args.len());
        let mut all_const = true;
        for &arg in &args {
            let mut used = HashSet::new();
            let mut deps = Vec::new();
            if let Ok(v) = eval_expr(checker, arg, &empty_overrides, &mut used, &mut deps) {
                evaluated_args.push(v);
            } else {
                all_const = false;
                break;
            }
        }
        if !all_const {
            continue;
        }

        for idx in matching_indices {
            let a = &assumptions[idx];
            if a.shape.args.len() != evaluated_args.len() {
                continue;
            }
            if evaluated_args
                .iter()
                .zip(&a.shape.args)
                .all(|(ev, av)| matches_assumed_value(ev, av))
            {
                let dropped_calls = collect_dropped_calls_in_root(checker, e, &args);
                out.push(RootSiteReport {
                    place: place.clone(),
                    shape: a.shape.clone(),
                    value: a.value.clone(),
                    dropped_calls,
                });
                break;
            }
        }
    }

    out.sort();
    out.dedup();
    out
}

/// Resolve the direct callee `DeclId` of a `CallExpr` or `CXXMemberCallExpr`,
/// peeling `ImplicitCastExpr` (`FunctionToPointerDecay` / `NoOp`) and
/// `ParenExpr`. Returns `None` for indirect calls (function pointers, etc.).
pub(crate) fn resolve_call_callee(ast: &Ast, call: ExprId) -> Option<DeclId> {
    let mut c = match ast.exprs.get(call).kind() {
        ExprKind::CXXMemberCallExpr => ast.exprs.member_call_callee(call),
        ExprKind::CallExpr | ExprKind::CXXOperatorCallExpr => ast.exprs.callee(call),
        _ => return None,
    };
    for _ in 0..32 {
        match ast.exprs.get(c).kind() {
            ExprKind::DeclRefExpr | ExprKind::MemberExpr => return Some(ast.exprs.decl(c)),
            ExprKind::ParenExpr | ExprKind::ImplicitCastExpr => {
                c = ast.exprs.first_child(c, &ast.lists)?;
            }
            _ => return None,
        }
    }
    None
}

/// Collect every call expression inside the arguments (and receiver object, if
/// `CXXMemberCallExpr`) of root call `call`. These calls will be dropped with
/// the root site and MUST be listed in [`RootSiteReport::dropped_calls`].
fn collect_dropped_calls_in_root(
    checker: &Checker<'_>,
    call: ExprId,
    args: &[ExprId],
) -> Vec<DroppedCall> {
    let ast = checker.unit.ast;
    let mut stack = Vec::new();
    if ast.exprs.get(call).kind() == ExprKind::CXXMemberCallExpr {
        stack.push(ast.exprs.member_call_object(call));
    }
    stack.extend_from_slice(args);

    let mut visited = HashSet::new();
    let mut kids = Vec::new();
    let mut out = Vec::new();

    while let Some(e) = stack.pop() {
        if !visited.insert(e) {
            continue;
        }
        let kind = ast.exprs.get(e).kind();
        let is_call = matches!(
            kind,
            ExprKind::CallExpr
                | ExprKind::CXXMemberCallExpr
                | ExprKind::CXXOperatorCallExpr
                | ExprKind::CXXRewrittenBinaryOperator
                | ExprKind::UserDefinedLiteral
                | ExprKind::CXXTemporaryObjectExpr
                | ExprKind::CXXConstructExpr
        );
        if is_call && let Some(place) = checker.expr_place(e) {
            let callee = match kind {
                ExprKind::CallExpr
                | ExprKind::CXXMemberCallExpr
                | ExprKind::CXXOperatorCallExpr => {
                    resolve_call_callee(ast, e).map(|d| qualified_decl_name(ast, ast.first(d)))
                }
                ExprKind::CXXConstructExpr | ExprKind::CXXTemporaryObjectExpr => {
                    let ctor = ast.exprs.constructor(e);
                    Some(qualified_decl_name(ast, ast.first(ctor)))
                }
                _ => None,
            };
            // Skip trivial implicit copy/move constructors with no written call
            // unless they actually have a user-provided constructor or explicit
            // syntax; for `CallExpr` / `CXXMemberCallExpr` / `CXXOperatorCallExpr`
            // / `UserDefinedLiteral`, always list!
            let list_it = match kind {
                ExprKind::CXXConstructExpr => {
                    let ctor = ast.exprs.constructor(e);
                    let is_trivial = ast
                        .decls
                        .function(ast.definition(ctor).unwrap_or(ctor))
                        .is_some_and(|f| f.spec.is_trivial());
                    !is_trivial
                }
                _ => true,
            };
            if list_it {
                out.push(DroppedCall { place, callee });
            }
        }
        kids.clear();
        ast.exprs.children_into(e, &ast.lists, &mut kids);
        stack.extend_from_slice(&kids);
    }

    out.sort();
    out.dedup();
    out
}
