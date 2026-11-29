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
use slip_kiln::kiln::ast::linkage::Linkage;
use slip_kiln::kiln::ast::lookup::LookupFlags;
use slip_kiln::kiln::ast::names::DeclName;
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

/// What C++ qualified lookup of a root's spelled callee name finds
/// (`spec/verify.md` §11.3, WP-186 FR2 W8), as far as Slip can tell exactly
/// from Kiln's lookup tables; everything else fails closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RootLookup {
    /// Exactly one function (its canonical `ast.first`).
    Unique(DeclId),
    /// More than one function, or a lookup Slip does not decide exactly (a
    /// using-declaration or using-directive that may bring in another
    /// function of the name, a function template). `count` is a lower
    /// bound of the declarations the name may denote (at least 2).
    Ambiguous { count: usize },
    /// No function: the name finds nothing, something that is not a
    /// function, or a scope Slip does not resolve (a namespace alias, a
    /// class template, a name only a using-directive would find).
    NotFound,
}

/// Qualified lookup of `spelled` (`a::b::f`, an optional leading `::`) from
/// the global namespace (WP-186 FR2 W8, ruling on `spec/verify.md` §11.3).
///
/// - Each scope component must name exactly one namespace or one
///   non-template class, found in the scope directly (members of inline
///   namespaces included, [namespace.def]/7) or in an unnamed namespace of
///   it.
/// - The last component is looked up in the named scope, its inline
///   namespace set and the unnamed namespaces reachable from them (an
///   unnamed namespace is an implicit using-directive; its members are
///   counted even where exact lookup would not reach them, which only
///   over-counts). Hidden friends (visible to ADL only) are not found.
/// - Fail closed: an explicit using-directive in the named scope set, any
///   using-shadow among the results, or any using-declaration of the name
///   declared in the named scope set makes the result `Ambiguous`; so does
///   a function template.
#[allow(clippy::too_many_lines)]
pub(crate) fn lookup_root_callee(ast: &Ast, spelled: &str) -> RootLookup {
    let spelled = spelled.strip_prefix("::").unwrap_or(spelled);
    let comps: Vec<&str> = spelled.split("::").collect();
    if comps.iter().any(|c| c.is_empty()) {
        return RootLookup::NotFound;
    }
    let mut names = Vec::with_capacity(comps.len());
    for c in &comps {
        let Some(sym) = ast.symbols().get(c) else {
            // Never interned: nothing in this unit is named so.
            return RootLookup::NotFound;
        };
        names.push(DeclName::ident(sym));
    }
    let (last, prefix) = names.split_last().expect("non-empty split");

    // 1. Resolve the scope components.
    let mut scope = ast.primary_context(ast.tu);
    for &comp in prefix {
        let set = scope_set(ast, scope);
        let mut found: Vec<DeclId> = Vec::new();
        for &x in &set.scopes {
            for (d, flags) in ast.lookup.lookup_local(x, comp).iter_with_flags() {
                if flags.contains(LookupFlags::ADL_ONLY) {
                    continue;
                }
                let k = ast.decls.get(d).kind();
                let ok = match k {
                    DeclKind::Namespace => true,
                    DeclKind::CXXRecord => {
                        ast.decls.record(d).is_some_and(|r| r.templ.is_none())
                            && !super::is_decl_in_template(ast, d)
                    }
                    _ => false,
                };
                if !ok {
                    return RootLookup::NotFound;
                }
                let p = ast.primary_context(d);
                if !found.contains(&p) {
                    found.push(p);
                }
            }
        }
        let [only] = found.as_slice() else {
            return RootLookup::NotFound;
        };
        scope = *only;
    }

    // 2. Look the function name up in the named scope set.
    let set = scope_set(ast, scope);
    let mut ambiguous = set.explicit_directives > 0;
    let mut extra = set.explicit_directives;
    let mut functions: Vec<DeclId> = Vec::new();
    let mut non_function = false;
    for &x in &set.scopes {
        for (d, flags) in ast.lookup.lookup_local(x, *last).iter_with_flags() {
            if flags.contains(LookupFlags::ADL_ONLY) {
                continue;
            }
            match ast.decls.get(d).kind() {
                DeclKind::Function
                | DeclKind::CXXMethod
                | DeclKind::CXXConstructor
                | DeclKind::CXXDestructor
                | DeclKind::CXXConversion => {
                    let f = ast.first(d);
                    if !functions.contains(&f) {
                        functions.push(f);
                    }
                }
                DeclKind::FunctionTemplate => {
                    ambiguous = true;
                    extra += 2;
                }
                DeclKind::UsingShadow
                | DeclKind::ConstructorUsingShadow
                | DeclKind::UsingPack
                | DeclKind::Using
                | DeclKind::UnresolvedUsingValue
                | DeclKind::UnresolvedUsingIfExists => {
                    ambiguous = true;
                    extra += 1;
                }
                // A class or enumeration name is hidden by a function of the
                // same name ([basic.scope.hiding]); a type alias too.
                DeclKind::CXXRecord
                | DeclKind::Enum
                | DeclKind::Typedef
                | DeclKind::TypeAlias
                | DeclKind::ClassTemplate
                | DeclKind::TypeAliasTemplate => {}
                _ => non_function = true,
            }
        }
    }

    // 3. Backstop, independent of the lookup tables: any using-declaration
    //    of the name, or explicit using-directive, declared in the set.
    for i in 1..=ast.decls.len() {
        let d = DeclId::new(i as u32);
        let node = ast.decls.get(d);
        let k = node.kind();
        let is_using_decl = matches!(
            k,
            DeclKind::Using
                | DeclKind::UsingPack
                | DeclKind::UsingShadow
                | DeclKind::ConstructorUsingShadow
                | DeclKind::UnresolvedUsingValue
                | DeclKind::UnresolvedUsingIfExists
        );
        if !is_using_decl && k != DeclKind::UsingDirective {
            continue;
        }
        let Some(ctx) = node.ctx() else {
            continue;
        };
        let p = ast.primary_context(ast.redecl_context(ctx));
        if !set.scopes.contains(&p) {
            continue;
        }
        if k == DeclKind::UsingDirective {
            let anonymous = ast.using_target(d).is_some_and(|n| ast.is_anonymous_namespace(n));
            if !anonymous {
                ambiguous = true;
                extra += 1;
            }
        } else if node.name().is_empty() || node.name() == *last {
            ambiguous = true;
            extra += 1;
        }
    }

    let count = functions.len() + extra;
    if ambiguous || functions.len() > 1 {
        return RootLookup::Ambiguous { count: count.max(2) };
    }
    if non_function {
        return RootLookup::NotFound;
    }
    match functions.as_slice() {
        [f] => RootLookup::Unique(*f),
        _ => RootLookup::NotFound,
    }
}

/// A named scope with its inline namespace set and the unnamed namespaces
/// nominated (implicitly) from them, all as primary contexts, plus the
/// number of explicit using-directives among them.
struct ScopeSet {
    scopes: Vec<DeclId>,
    explicit_directives: usize,
}

fn scope_set(ast: &Ast, scope: DeclId) -> ScopeSet {
    // Unnamed and inline namespaces by the primary context they are
    // declared in, whether or not the lookup tables recorded them.
    let mut anon_children: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
    for j in 1..=ast.decls.len() {
        let d = DeclId::new(j as u32);
        if ast.decls.get(d).kind() == DeclKind::Namespace
            && (ast.is_anonymous_namespace(d)
                || ast
                    .decls
                    .namespace(d)
                    .is_some_and(slip_kiln::kiln::ast::decl::NamespaceData::is_inline))
            && let Some(ctx) = ast.decls.get(d).ctx()
        {
            let parent = ast.primary_context(ast.redecl_context(ctx));
            anon_children.entry(parent).or_default().push(ast.primary_context(d));
        }
    }
    let mut scopes = vec![scope];
    let mut explicit_directives = 0usize;
    let mut i = 0;
    while i < scopes.len() && scopes.len() < 4096 {
        let x = scopes[i];
        i += 1;
        let mut next: Vec<DeclId> = Vec::new();
        next.extend(ast.lookup.inline_children(x).iter().map(|&c| ast.primary_context(c)));
        for &n in ast.lookup.using_directives(x) {
            if ast.is_anonymous_namespace(n) {
                next.push(ast.primary_context(n));
            } else {
                explicit_directives += 1;
            }
        }
        if let Some(v) = anon_children.get(&x) {
            next.extend_from_slice(v);
        }
        for n in next {
            if !scopes.contains(&n) {
                scopes.push(n);
            }
        }
    }
    ScopeSet { scopes, explicit_directives }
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

/// True if function `d` has external linkage ([basic.link]; Kiln's
/// `Ast::linkage`, checked on every redeclaration Slip can reach).
pub(crate) fn has_external_linkage(ast: &Ast, d: DeclId) -> bool {
    let first = ast.first(d);
    let def = ast.definition(first).unwrap_or(first);
    let is_static_non_member = |x: DeclId| {
        ast.decls.get(x).kind() == DeclKind::Function
            && ast.decls.function(x).is_some_and(|f| f.spec.storage() == FnStorage::Static)
    };
    ast.linkage(first) == Linkage::External
        && ast.linkage(d) == Linkage::External
        && ast.linkage(def) == Linkage::External
        && !is_static_non_member(first)
        && !is_static_non_member(d)
        && !is_static_non_member(def)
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
    // What qualified lookup of each root's spelled name finds (W8): a site
    // matches a root only if its callee IS the unique function found.
    let looked_up: Vec<RootLookup> =
        assumptions.iter().map(|a| checker.root_lookup(&a.shape.callee)).collect();
    if !looked_up.iter().any(|l| matches!(l, RootLookup::Unique(_))) {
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
        let first_callee = ast.first(callee_decl);
        // Find all declared assumptions whose spelled name finds this callee.
        let matching_indices: Vec<usize> = looked_up
            .iter()
            .enumerate()
            .filter(|(_, l)| **l == RootLookup::Unique(first_callee))
            .map(|(idx, _)| idx)
            .collect();
        if matching_indices.is_empty() {
            continue;
        }
        if is_virtual_dispatch(ast, e, callee_decl) {
            continue;
        }
        let callee_name = qualified_decl_name(ast, first_callee);
        // Ambiguous declaring name (> 1 canonical FunctionDecl with the
        // callee's own qualified name; FR1 W3, kept as a second fence).
        if fn_counts.get(&callee_name).copied().unwrap_or(0) > 1 {
            continue;
        }
        // Internal linkage or no linkage (a `static` function, anything in
        // an unnamed namespace, a member of a local class; FR2 SF2): the
        // name does not denote one function across translation units.
        if is_in_anonymous_namespace(ast, first_callee) || !has_external_linkage(ast, first_callee)
        {
            continue;
        }
        // Templated code (FR1 W1, FR2 W7).
        if checker.is_expr_in_template(e) {
            continue;
        }
        let ast = checker.unit.ast;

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

        let matched: Vec<usize> = matching_indices
            .into_iter()
            .filter(|&idx| {
                let a = &assumptions[idx];
                a.shape.args.len() == evaluated_args.len()
                    && evaluated_args
                        .iter()
                        .zip(&a.shape.args)
                        .all(|(ev, av)| matches_assumed_value(ev, av))
            })
            .collect();
        let Some(&idx) = matched.first() else {
            continue;
        };
        // Two spelled names for this one function (an `extern "C"` function
        // declared in two namespaces) with matching arguments but different
        // values: the declared assumptions contradict each other at this
        // site, which is then no root site (FR2 W8 variant).
        if matched.iter().any(|&j| assumptions[j].value != assumptions[idx].value) {
            continue;
        }
        let a = &assumptions[idx];
        let dropped_calls = collect_dropped_calls_in_root(checker, e, &args);
        out.push(RootSiteReport {
            place: place.clone(),
            expr_id: e.raw(),
            shape: a.shape.clone(),
            value: a.value.clone(),
            dropped_calls,
        });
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
