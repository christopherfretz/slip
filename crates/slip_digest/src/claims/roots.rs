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
use slip_kiln::kiln::ast::decl::{DeclKind, DefinitionBits, FnStorage};
use slip_kiln::kiln::ast::expr::{CastKind, ExprFlags, ExprKind};
use slip_kiln::kiln::ast::types::TypeView;
use slip_kiln::kiln::ast::{DeclId, ExprId, RawId};
use slip_model::declared::Declared;
use slip_verify::claims::{DroppedCall, RootSiteReport};

use super::Checker;
use super::eval::eval_expr;
use super::repr::{matches_assumed_value, qualified_decl_name};

/// Count distinct canonical `FunctionDecl`s in `ast` per spelled qualified name
/// (counting overloads, anonymous-namespace functions, template patterns /
/// specialisations, and instances of member templates, while deduplicating
/// redeclarations that share one canonical `ast.first(d)`; WP-186 FR1 W3).
pub(crate) fn canonical_function_counts(ast: &Ast) -> HashMap<String, usize> {
    let mut seen_canon: HashSet<DeclId> = HashSet::new();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for i in 1..=ast.decls.len() {
        let d = DeclId::new(i as u32);
        let kind = ast.decls.get(d).kind();
        if !matches!(
            kind,
            DeclKind::Function
                | DeclKind::CXXMethod
                | DeclKind::CXXConstructor
                | DeclKind::CXXDestructor
                | DeclKind::CXXConversion
        ) {
            continue;
        }
        let first = ast.first(d);
        if !seen_canon.insert(first) {
            continue;
        }
        let name = qualified_decl_name(ast, first);
        if !name.is_empty() {
            *counts.entry(name).or_insert(0) += 1;
        }
    }
    counts
}

/// True if `call` is a virtually dispatched member call (a non-final virtual
/// method on a non-final class, called unqualified through a pointer,
/// reference, or subobject whose exact dynamic type is not statically known;
/// WP-186 FR1 W3). A virtually dispatched call is NEVER a root site!
pub(crate) fn is_virtual_dispatch(ast: &Ast, call: ExprId, callee_decl: DeclId) -> bool {
    if ast.exprs.get(call).kind() != ExprKind::CXXMemberCallExpr {
        return false;
    }
    let first = ast.first(callee_decl);
    let def = ast.definition(first).unwrap_or(first);
    let f_first = ast.decls.function(first);
    let f_def = ast.decls.function(def);
    let is_static = f_first.is_some_and(|f| f.spec.storage() == FnStorage::Static)
        || f_def.is_some_and(|f| f.spec.storage() == FnStorage::Static);
    if is_static {
        return false;
    }
    let is_virtual =
        f_first.is_some_and(|f| f.spec.is_virtual()) || f_def.is_some_and(|f| f.spec.is_virtual());
    if !is_virtual {
        return false;
    }
    let is_final =
        f_first.is_some_and(|f| f.spec.is_final()) || f_def.is_some_and(|f| f.spec.is_final());
    if is_final {
        return false;
    }
    let class_final = ast.decls.get(first).ctx().is_some_and(|c| {
        let cdef = ast.definition(c).unwrap_or_else(|| ast.first(c));
        ast.decls.record(cdef).is_some_and(|r| r.defn.contains(DefinitionBits::FINAL))
    });
    if class_final {
        return false;
    }
    let callee_expr = ast.exprs.member_call_callee(call);
    if ast.exprs.get(callee_expr).kind() != ExprKind::MemberExpr {
        // Pointer-to-member or non-MemberExpr call: conservatively dynamic.
        return true;
    }
    let qualified = ast.exprs.decl_ref_extra(callee_expr).is_some_and(|x| x.qualifier.is_some());
    if qualified {
        return false;
    }
    let arrow = ast.exprs.get(callee_expr).has(ExprFlags::ARROW);
    let obj = ast.exprs.member_call_object(call);
    !has_exact_dynamic_type(ast, obj, arrow)
}

fn is_in_anonymous_namespace(ast: &Ast, d: DeclId) -> bool {
    let mut cur = ast.decls.get(d).ctx();
    for _ in 0..128 {
        let Some(id) = cur else {
            break;
        };
        let node = ast.decls.get(id);
        if node.kind() == DeclKind::TranslationUnit {
            break;
        }
        if node.kind() == DeclKind::Namespace && ast.is_anonymous_namespace(id) {
            return true;
        }
        cur = node.ctx();
    }
    false
}

fn has_exact_dynamic_type(ast: &Ast, mut obj: ExprId, arrow: bool) -> bool {
    if arrow {
        return false;
    }
    for _ in 0..32 {
        let k = ast.exprs.get(obj).kind();
        if k == ExprKind::ParenExpr || (k.is_cast() && ast.exprs.cast_kind(obj) == CastKind::NoOp) {
            let Some(inner) = ast.exprs.first_child(obj, &ast.lists) else {
                break;
            };
            obj = inner;
        } else {
            break;
        }
    }
    let n = ast.exprs.get(obj);
    match n.kind() {
        ExprKind::DeclRefExpr => {
            let d = ast.exprs.decl(obj);
            if !matches!(ast.decls.get(d).kind(), DeclKind::Var | DeclKind::ParmVar) {
                return false;
            }
            let Some(dty) = ast.decls.get(d).ty() else {
                return false;
            };
            !matches!(
                ast.types.canonical_view(dty),
                TypeView::LValueRef(_) | TypeView::RValueRef(_)
            )
        }
        ExprKind::MaterializeTemporaryExpr => true,
        _ => !n.value_category().is_glvalue(),
    }
}

/// Find every root site matching `declared.assumptions()` in `checker`'s unit,
/// sorted ascending by `place`.
///
/// Skips:
/// - calls inside templated contexts (patterns or instantiations, W1);
/// - calls to ambiguous qualified names (> 1 canonical `FunctionDecl` in TU, W3);
/// - virtually dispatched member calls (W3).
pub fn find_root_sites(checker: &mut Checker<'_>, declared: &Declared) -> Vec<RootSiteReport> {
    let assumptions = declared.assumptions();
    if assumptions.is_empty() {
        return Vec::new();
    }

    checker.ensure_index();
    let fn_counts = canonical_function_counts(checker.unit.ast);
    let n = checker.unit.ast.exprs.len();
    let mut out = Vec::new();
    let empty_overrides = HashMap::new();

    for i in 1..=n {
        let e = ExprId::new(i as u32);
        if checker.is_expr_in_template(e) {
            continue;
        }
        let ast = checker.unit.ast;
        let kind = ast.exprs.get(e).kind();
        if !matches!(kind, ExprKind::CallExpr | ExprKind::CXXMemberCallExpr) {
            continue;
        }
        let Some(callee_decl) = resolve_call_callee(ast, e) else {
            continue;
        };
        if is_virtual_dispatch(ast, e, callee_decl) {
            continue;
        }
        let first_callee = ast.first(callee_decl);
        let callee_name = qualified_decl_name(ast, first_callee);
        // Ambiguous callee (> 1 canonical FunctionDecl with this spelled name):
        // never accepted as a root site (check_claim reports AmbiguousRootCallee).
        if fn_counts.get(&callee_name).copied().unwrap_or(0) > 1 {
            continue;
        }
        // A function inside an unnamed (anonymous) namespace has internal
        // linkage and cannot be uniquely named by a qualified root name.
        if is_in_anonymous_namespace(ast, first_callee) {
            continue;
        }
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
                    expr_id: e.raw(),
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
