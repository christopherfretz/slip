//! Signatures (`FACT_KIND_SIGNATURES`, kind 16) and ADL / operator uses
//! (`FACT_KIND_ADL_USES`, kind 17) raw fact writers (`09` §3.3, §4 S4, §6.2 R6a/R6b,
//! §11.1 operator bridges; WP-192).
//!
//! Pure functions of one translation unit, the migration rule, and the file
//! ownership classes: never reads a stay set, policy, or basis.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::assoc::associated_entities_with_bringers;
use slip_kiln::kiln::ast::decl::{DeclKind, FriendKind, TemplLinkKind};
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::ids::{DeclId, ExprId, QualType, TypeId};
use slip_kiln::kiln::ast::names::{DeclNameView, OverloadedOperator};
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::ast::types::{TypeFlags, TypeNames};
use slip_kiln::kiln::ast::written_refs::AdlSet;
use slip_kiln::kiln::source::{Loc, SourceManager};
use slip_kiln::whole_sets::{Whole, WholeSets as _};
use slip_kiln::written::{
    AssocSet, AssocSetResult, AssocUnknown, DetailedRef, Lookup, OperatorCallee, OperatorExpr,
    Role, associated_set_of_types, collect_operand_types, is_uninstantiated_specialization,
    operator_expr_operands, operator_exprs,
};
use slip_model::Digest;
use slip_model::migrate::{
    AdlUseEntry, AdlUseHow, AdlUsesFact, MigrateRule, SignatureEntry, SignaturesFact,
};
use slip_model::transform::FileClass;

use super::holder::{Holder, HolderCache, unit_holding};
use super::{FileCache, NsCache, is_synthetic_or_invalid, unit_key};

/// Collects `SignaturesFact` (kind 16) per owned file and `AdlUsesFact` (kind 17)
/// per file (owned, rebuilt, or read-only for per-specialisation rows).
pub(super) fn collect(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> (BTreeMap<Vec<u8>, SignaturesFact>, BTreeMap<Vec<u8>, AdlUsesFact>) {
    let mut params = HolderCache::default();
    let sigs = collect_signatures(unit, rule, keys, &mut params, ns_cache, file_cache);
    let adl = collect_adl_uses(unit, all_refs, rule, keys, &mut params, ns_cache, file_cache);
    (sigs, adl)
}

fn collect_signatures(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, SignaturesFact> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut by_file: BTreeMap<Vec<u8>, BTreeMap<Digest, SignatureEntry>> = BTreeMap::new();

    for d in ast.decls.ids() {
        if is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let node = ast.decls.get(d);
        let kind = node.kind();
        // Skip template patterns; we inspect the `FunctionTemplate` itself.
        if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
            continue;
        }
        // MF1: skip non-explicit template instantiations (`ImplicitInstantiation`,
        // `ExplicitInstantiation*`, `Undeclared`) and instantiated members of class
        // template specializations so each template gets one row from its own pattern,
        // never merged with its instantiations.
        if ast.spec_info(d).is_some_and(|(_, si)| si.kind != SpecKind::ExplicitSpecialization)
            || ast
                .member_spec_info(d)
                .is_some_and(|(_, msi)| msi.kind != SpecKind::ExplicitSpecialization)
        {
            continue;
        }
        let fn_decl = match kind {
            DeclKind::Function => d,
            DeclKind::FunctionTemplate => {
                let Some(pat) = ast.template_info(d).and_then(|i| i.pattern) else { continue };
                if ast.decls.get(pat).kind() != DeclKind::Function {
                    continue;
                }
                pat
            }
            _ => continue,
        };
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        // Only non-member functions (including hidden friends whose semantic parent is a namespace).
        let is_hidden_friend = is_hidden_friend_decl(ast, d, fn_decl);
        if is_hidden_friend
            && ast.decls.lexical_ctx(d).is_some_and(|c| {
                ast.spec_info(c).is_some_and(|(_, si)| si.kind != SpecKind::ExplicitSpecialization)
            })
        {
            continue;
        }
        if !is_hidden_friend && !is_namespace_member(ast, d) {
            continue;
        }
        let Some((file, class)) = file_cache.expansion_file(sm, node.loc()) else { continue };
        if class == FileClass::ReadOnly {
            continue;
        }

        let Some(key) = holding_key(ast, sm, keys, params, file_cache, d, is_hidden_friend) else {
            continue;
        };

        let mut name = String::new();
        ast.write_decl_name(fn_decl, false, &mut name);
        if name.is_empty() {
            continue;
        }
        let decl_name = ast.decls.get(fn_decl).name();
        let is_operator = decl_name.as_operator().is_some()
            || matches!(ast.names.view(decl_name), DeclNameView::LiteralOperator(_));

        let ns_path =
            ns_cache.canonical_path(ast, d).unwrap_or_else(|| ns_cache.path_with_anon(ast, d));
        let ns_path = if ns_path.is_empty() { rule.from.clone() } else { ns_path };

        let param_types: Vec<QualType> = ast
            .decls
            .function(fn_decl)
            .map(|f| {
                ast.lists.iter::<DeclId>(f.params).filter_map(|p| ast.decls.get(p).ty()).collect()
            })
            .unwrap_or_default();

        let (assoc_unknown, assoc_entities, assoc_namespaces) =
            assoc_from_param_types(ast, sm, &param_types, keys, params, ns_cache, file_cache);

        let entry = by_file.entry(file).or_default().entry(key).or_insert_with(|| SignatureEntry {
            key,
            name,
            is_operator,
            is_hidden_friend,
            namespace_path: ns_path,
            assoc_unknown,
            assoc_entities: Vec::new(),
            assoc_namespaces: Vec::new(),
        });
        entry.assoc_unknown |= assoc_unknown;
        entry.is_hidden_friend &= is_hidden_friend;
        merge_sorted_digests(&mut entry.assoc_entities, &assoc_entities);
        merge_sorted_paths(&mut entry.assoc_namespaces, &assoc_namespaces);
    }

    by_file
        .into_iter()
        .filter_map(|(file, map)| {
            if map.is_empty() {
                None
            } else {
                Some((file, SignaturesFact { entries: map.into_values().collect() }))
            }
        })
        .collect()
}

fn holding_key(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    file_cache: &mut FileCache<'_>,
    d: DeclId,
    is_hidden_friend: bool,
) -> Option<Digest> {
    if is_hidden_friend {
        let e = keys.entity(d);
        return unit_key(ast, sm, keys, file_cache, e);
    }
    match unit_holding(ast, keys, params, d) {
        Holder::Unit(u) => unit_key(ast, sm, keys, file_cache, u),
        Holder::Text | Holder::Outside => None,
    }
}

/// Cached operand-tuple associated set for WA1: keyed by canonical operand `TypeId` tuple.
struct CachedOpAssoc {
    result: AssocSetResult,
    entities: Vec<Digest>,
    namespaces: Vec<Vec<Vec<u8>>>,
    touches_from: bool,
}

#[allow(clippy::too_many_arguments, reason = "shared per-TU extraction caches")]
fn collect_adl_uses(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, AdlUsesFact> {
    let mut by_file: BTreeMap<Vec<u8>, BTreeSet<AdlUseEntry>> = BTreeMap::new();
    let mut walked_ops_lazy: Option<Vec<OperatorExpr>> = None;

    collect_adl_refs_and_ops(
        unit,
        all_refs,
        rule,
        keys,
        params,
        ns_cache,
        file_cache,
        &mut walked_ops_lazy,
        &mut by_file,
    );
    collect_adl_specs(
        unit,
        rule,
        keys,
        params,
        ns_cache,
        file_cache,
        &mut walked_ops_lazy,
        &mut by_file,
    );

    by_file
        .into_iter()
        .filter_map(|(file, set)| {
            if set.is_empty() {
                None
            } else {
                Some((file, AdlUsesFact { uses: set.into_iter().collect() }))
            }
        })
        .collect()
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "single pass over written refs with targeted operand-type walk for relevant operators"
)]
fn collect_adl_refs_and_ops(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    walked_ops_lazy: &mut Option<Vec<OperatorExpr>>,
    by_file: &mut BTreeMap<Vec<u8>, BTreeSet<AdlUseEntry>>,
) {
    let ast = unit.ast();
    let sm = unit.sm();

    // First filter: collect ONLY non-member operator rows whose callee, shadow, or Kiln
    // ADL set touches `--from` (or that lack a Kiln ADL set in a non-read-only file).
    let mut op_candidates: Vec<&DetailedRef> = Vec::new();
    let mut candidate_locs: HashSet<Loc> = HashSet::new();

    for r in all_refs {
        if is_allocation_function(ast, r.referent) {
            continue;
        }
        if r.role == Role::Operator {
            if r.how == Lookup::Member {
                continue;
            }
            let callee_under_from = ns_cache.under_from(ast, r.referent);
            let shadow_under_from =
                r.using_shadow.is_some_and(|sh| ns_cache.under_from(ast, sh.shadow));
            let kiln_adl_touches =
                r.adl.as_ref().is_some_and(|set| row_set_touches_from(ast, set, ns_cache));
            let missing_adl_non_ro = r.adl.is_none()
                && file_cache
                    .expansion_class(sm, r.name.lo)
                    .is_some_and(|(_, c)| c != FileClass::ReadOnly);
            if callee_under_from || shadow_under_from || kiln_adl_touches || missing_adl_non_ro {
                candidate_locs.insert(r.name.lo);
                op_candidates.push(r);
            }
            continue;
        }
        let is_udl = r.role == Role::UdSuffix;
        if r.how != Lookup::Adl && !(is_udl && r.how != Lookup::Member) {
            continue;
        }
        let callee_under_from = ns_cache.under_from(ast, r.referent);
        let assoc_under_from =
            r.adl.as_ref().is_some_and(|set| row_set_touches_from(ast, set, ns_cache));
        if !callee_under_from && !assoc_under_from {
            continue;
        }
        let Some((file, _)) = file_cache.expansion_file(sm, r.name.lo) else { continue };
        let (assoc_unknown, assoc_entities, assoc_namespaces) = match &r.adl {
            Some(AssocSetResult::Known(set)) => {
                let (entities, namespaces, _) =
                    encode_assoc_set(ast, sm, set, rule, keys, params, ns_cache, file_cache);
                (false, entities, namespaces)
            }
            Some(AssocSetResult::Unknown(_)) => (true, Vec::new(), Vec::new()),
            None => (false, Vec::new(), Vec::new()),
        };
        let Some(callee_ent) = unit_holding_decl(ast, keys, params, r.referent) else { continue };
        let Some(callee_key) = unit_key(ast, sm, keys, file_cache, callee_ent) else { continue };
        let mut callee_name = slip_digest::display_name(ast, callee_ent);
        if callee_name.is_empty() {
            callee_name = format!("{callee_key}");
        }
        let op_spelling = if is_udl {
            let mut s = String::new();
            ast.write_decl_name(r.referent, false, &mut s);
            if s.is_empty() { "operator\"\"".to_owned() } else { s }
        } else {
            String::new()
        };
        let how = map_lookup(r.how);
        by_file.entry(file).or_default().insert(AdlUseEntry {
            callee: callee_key,
            callee_name,
            is_operator: is_udl,
            how,
            op_spelling,
            assoc_unknown,
            assoc_entities,
            assoc_namespaces,
        });
    }

    if op_candidates.is_empty() {
        return;
    }

    // WA1: index operand expressions for candidate operator locs in one linear pass over
    // `ast.exprs` (only decoding expressions whose `loc` is in `candidate_locs`).
    let mut expr_operands_by_loc: OpExprOperandsMap = HashMap::new();
    for raw_idx in 1..=ast.exprs.len() {
        let Some(eid) = ExprId::try_new(u32::try_from(raw_idx).unwrap_or(0)) else { continue };
        let node = ast.exprs.get(eid);
        if !matches!(
            node.kind(),
            ExprKind::CXXOperatorCallExpr
                | ExprKind::CXXRewrittenBinaryOperator
                | ExprKind::CoawaitExpr
        ) {
            continue;
        }
        let loc = node.loc();
        if !candidate_locs.contains(&loc) {
            continue;
        }
        if let Some(pair) = operator_expr_operands(ast, eid) {
            expr_operands_by_loc.entry(loc).or_default().push(pair);
        }
    }

    // WA1: memoise associated sets by canonical operand `TypeId` tuple.
    let mut op_assoc_cache: HashMap<Vec<TypeId>, CachedOpAssoc> = HashMap::new();

    for r in op_candidates {
        record_operator_use(
            unit,
            r,
            rule,
            keys,
            params,
            ns_cache,
            file_cache,
            &expr_operands_by_loc,
            walked_ops_lazy,
            &mut op_assoc_cache,
            by_file,
        );
    }
}

type OpExprOperandsMap = HashMap<Loc, Vec<(Option<DeclId>, Vec<ExprId>)>>;

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "operator associated set computed per expression from operand types and memoised by type tuple"
)]
fn record_operator_use(
    unit: &Unit<'_>,
    r: &DetailedRef,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    expr_operands_by_loc: &OpExprOperandsMap,
    walked_ops_lazy: &mut Option<Vec<OperatorExpr>>,
    op_assoc_cache: &mut HashMap<Vec<TypeId>, CachedOpAssoc>,
    by_file: &mut BTreeMap<Vec<u8>, BTreeSet<AdlUseEntry>>,
) {
    let ast = unit.ast();
    let sm = unit.sm();
    let decl = r.referent;
    let callee_under_from = ns_cache.under_from(ast, decl);
    let shadow_under_from = r.using_shadow.is_some_and(|sh| ns_cache.under_from(ast, sh.shadow));

    // Match the operator expression's unconverted written operands.
    let matched_operands: Option<&[ExprId]> = expr_operands_by_loc.get(&r.name.lo).and_then(|v| {
        v.iter()
            .find(|(callee_hint, _)| *callee_hint == Some(decl))
            .or_else(|| v.first())
            .map(|(_, ops)| ops.as_slice())
    });

    let (assoc_unknown, assoc_entities, assoc_namespaces, assoc_touches) = if let Some(operands) =
        matched_operands
    {
        eval_operands_assoc(
            ast,
            sm,
            operands,
            r.adl.as_ref(),
            rule,
            keys,
            params,
            ns_cache,
            file_cache,
            op_assoc_cache,
        )
    } else {
        // Fallback for forms whose AST node loc differs from `r.name.lo` (e.g. comma operator):
        // compute lazily via `slip_kiln::written::operator_exprs`.
        let ops = walked_ops_lazy.get_or_insert_with(|| operator_exprs(unit));
        let matched = ops.iter().find(|op| {
            op.spec.is_none()
                && op.op_range.lo == r.name.lo
                && matches!(op.callee, OperatorCallee::Function { decl: d, .. } if d == decl)
        });
        match matched {
            Some(op) => match &op.assoc {
                AssocSetResult::Known(set) => {
                    let (ents, nss, touches) =
                        encode_assoc_set(ast, sm, set, rule, keys, params, ns_cache, file_cache);
                    (false, ents, nss, touches)
                }
                AssocSetResult::Unknown(_) => (true, Vec::new(), Vec::new(), false),
            },
            None => (true, Vec::new(), Vec::new(), false),
        }
    };

    // A set that is not whole can lack what is under `--from`.
    let not_whole =
        matches!(r.adl, Some(AssocSetResult::Unknown(AssocUnknown::KilnSetIncomplete(_))));
    if !callee_under_from && !shadow_under_from && !assoc_touches && !not_whole {
        return;
    }
    let Some((file, _)) = file_cache.expansion_file(sm, r.name.lo) else { return };
    let Some(callee_ent) = unit_holding_decl(ast, keys, params, decl) else { return };
    let Some(callee_key) = unit_key(ast, sm, keys, file_cache, callee_ent) else { return };
    let mut callee_name = slip_digest::display_name(ast, callee_ent);
    if callee_name.is_empty() {
        callee_name = format!("{callee_key}");
    }
    let mut op_spelling = String::new();
    ast.write_decl_name(decl, false, &mut op_spelling);
    if op_spelling.is_empty() {
        "operator".clone_into(&mut op_spelling);
    }
    by_file.entry(file).or_default().insert(AdlUseEntry {
        callee: callee_key,
        callee_name,
        is_operator: true,
        how: map_lookup(r.how),
        op_spelling,
        assoc_unknown,
        assoc_entities,
        assoc_namespaces,
    });
}

/// Evaluates an operator expression's associated set from its canonical operand types,
/// memoised by the tuple of canonical operand `TypeId`s, and cross-checks against Kiln's
/// KM1 `r.adl` set (WA1).
#[allow(clippy::too_many_arguments, reason = "shared per-TU extraction caches")]
fn eval_operands_assoc(
    ast: &Ast,
    sm: &SourceManager,
    operands: &[ExprId],
    kiln_adl: Option<&AssocSetResult>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    op_assoc_cache: &mut HashMap<Vec<TypeId>, CachedOpAssoc>,
) -> (bool, Vec<Digest>, Vec<Vec<Vec<u8>>>, bool) {
    let Ok(op_types) = collect_operand_types(ast, operands) else {
        return (true, Vec::new(), Vec::new(), false);
    };
    if op_types.is_empty() {
        return (true, Vec::new(), Vec::new(), false);
    }
    let mut key_tuple: Vec<TypeId> = Vec::with_capacity(op_types.len());
    for &t in &op_types {
        let canon = ast.types.canonical(t);
        let flags = ast.types.qflags(canon);
        if flags.intersects(
            TypeFlags::DEPENDENT
                | TypeFlags::CONTAINS_ERROR
                | TypeFlags::UNDEDUCED
                | TypeFlags::UNEXPANDED_PACK,
        ) {
            return (true, Vec::new(), Vec::new(), false);
        }
        key_tuple.push(canon.ty());
    }

    let cached = op_assoc_cache.entry(key_tuple).or_insert_with(|| {
        let result = associated_set_of_types(ast, &op_types);
        match &result {
            AssocSetResult::Known(set) => {
                let (entities, namespaces, touches_from) =
                    encode_assoc_set(ast, sm, set, rule, keys, params, ns_cache, file_cache);
                CachedOpAssoc { result, entities, namespaces, touches_from }
            }
            AssocSetResult::Unknown(_) => CachedOpAssoc {
                result,
                entities: Vec::new(),
                namespaces: Vec::new(),
                touches_from: false,
            },
        }
    });

    match (&cached.result, kiln_adl) {
        (AssocSetResult::Known(walk_set), Some(AssocSetResult::Known(kset)))
            if kset.same_elements(walk_set) =>
        {
            (false, cached.entities.clone(), cached.namespaces.clone(), cached.touches_from)
        }
        // Fail closed on walk `Unknown`, missing Kiln set (`NoKilnSet`), one Kiln
        // marks as not whole, or
        // Kiln/walk disagreement (e.g. Kiln WP-3730), matching `operator_exprs`.
        _ => (true, Vec::new(), Vec::new(), false),
    }
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "per-specialisation ADL and operator extraction with shared per-TU caches"
)]
fn collect_adl_specs(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    walked_ops_lazy: &mut Option<Vec<OperatorExpr>>,
    by_file: &mut BTreeMap<Vec<u8>, BTreeSet<AdlUseEntry>>,
) {
    let ast = unit.ast();
    let sm = unit.sm();
    // Per-specialisation rows (including read-only templates instantiated with owned types).
    for (_, inst) in ast.written_refs.specs() {
        let Some(raw_callee) = inst.entity else { continue };
        let e = ast.written_refs.get(inst.entry);
        if e.entity.is_some() || is_allocation_function(ast, raw_callee) {
            continue;
        }
        let is_op_role = e.role == Role::Operator;
        if is_op_role {
            if inst.how == Lookup::Member {
                continue;
            }
        } else if inst.how != Lookup::Adl {
            continue;
        }
        let callee_under_from = ns_cache.under_from(ast, raw_callee);
        let recorded = ast.written_refs.whole_spec_adl_set(inst);
        let assoc_under_from =
            recorded.is_some_and(|set| recorded_set_reaches_from(ast, set, ns_cache));
        let kset_opt = recorded.map(|set| set.map(AssocSet::from_kiln));
        let missing_op_adl = is_op_role
            && kset_opt.is_none()
            && file_cache
                .expansion_class(sm, e.range.lo)
                .is_some_and(|(_, c)| c != FileClass::ReadOnly);
        if !callee_under_from && !assoc_under_from && !missing_op_adl {
            continue;
        }
        let Some((file, _)) = file_cache.expansion_file(sm, e.range.lo) else { continue };
        let Some(callee_ent) = unit_holding_decl(ast, keys, params, raw_callee) else { continue };
        let Some(callee_key) = unit_key(ast, sm, keys, file_cache, callee_ent) else {
            continue;
        };

        let (kset, set_incomplete) = match kset_opt {
            Some(Ok(set)) => (Some(set), false),
            Some(Err(_)) => (None, true),
            None => (None, false),
        };
        let (assoc_unknown, assoc_entities, assoc_namespaces) = if set_incomplete {
            (true, Vec::new(), Vec::new())
        } else if is_op_role {
            // WB1 (fix round 2): this specialisation's own operator expression, matched on
            // `op.spec == Some(inst.spec)` (a row keyed by the operator's range and callee
            // alone collapsed two instantiations of one template into one row), and
            // cross-checked against Kiln's set for this row. One token can be several
            // expressions of one specialisation (a pack expansion: one Kiln row each), so
            // the row takes the matched expression whose set is Kiln's; none agreeing is
            // never a silent pick.
            let ops = walked_ops_lazy.get_or_insert_with(|| operator_exprs(unit));
            let matched = ops.iter().filter(|op| {
                op.spec == Some(inst.spec)
                    && op.op_range.lo == e.range.lo
                    && matches!(op.callee, OperatorCallee::Function { decl, .. } if decl == raw_callee)
            });
            match spec_operator_set(matched.map(|op| &op.assoc), kset.as_ref()) {
                SpecOperatorSet::Agreed(set) => {
                    let (ents, nss, _) =
                        encode_assoc_set(ast, sm, set, rule, keys, params, ns_cache, file_cache);
                    (false, ents, nss)
                }
                SpecOperatorSet::Unknown(why) => {
                    // Expected: `operator_exprs` failing an expression closed (a pack
                    // expansion's second expression), and Kiln's row for an operator the
                    // walk has no expression for (N-c1: an operator in a `decltype` of an
                    // alias template's specialisation, libstdc++'s `__optional_eq_t`).
                    // Not expected: Known sets that all differ from Kiln's.
                    debug_assert!(
                        why != SpecOperatorUnknown::Disagree,
                        "WB1: operator row of specialisation {:?} ({}) at {}:{:?}, callee {}: \
                         no matched expression has Kiln's set",
                        inst.spec,
                        slip_digest::display_name(ast, inst.spec),
                        String::from_utf8_lossy(&file),
                        super::survey_names::loc_line_col(sm, e.range.lo),
                        slip_digest::display_name(ast, raw_callee)
                    );
                    (true, Vec::new(), Vec::new())
                }
            }
        } else {
            spec_row_assoc(ast, sm, kset.as_ref(), rule, keys, params, ns_cache, file_cache)
        };

        let mut callee_name = slip_digest::display_name(ast, callee_ent);
        if callee_name.is_empty() {
            callee_name = format!("{callee_key}");
        }
        let raw_name = ast.decls.get(raw_callee).name();
        let is_operator = is_op_role
            || raw_name.as_operator().is_some()
            || matches!(ast.names.view(raw_name), DeclNameView::LiteralOperator(_));
        let op_spelling = if is_operator {
            let mut s = String::new();
            ast.write_decl_name(raw_callee, false, &mut s);
            if s.is_empty() { "operator".to_owned() } else { s }
        } else {
            String::new()
        };
        by_file.entry(file).or_default().insert(AdlUseEntry {
            callee: callee_key,
            callee_name,
            is_operator,
            how: map_lookup(inst.how),
            op_spelling,
            assoc_unknown,
            assoc_entities,
            assoc_namespaces,
        });
    }
}

/// Why a per-specialisation operator row is `assoc_unknown` ([`spec_operator_set`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpecOperatorUnknown {
    /// `operator_exprs` failed a matched expression closed (the second expression of a
    /// pack expansion: one walked expression per specialisation and token).
    WalkUnknown,
    /// Expressions matched, every one Known, and none has Kiln's set (WB1; asserts in a
    /// debug build).
    Disagree,
    /// Kiln has an operator row and the walk no expression for it (N-c1, WP-192 fix
    /// round 3). Kiln's set is not taken in place of the walk's: an operator's set is
    /// the walked operands' (R6b), and a row the walk cannot see is not one it has
    /// checked. Real code reaches it: an operator in a `decltype` of an alias template's
    /// specialisation (libstdc++'s `std::__optional_eq_t<llvm::MemoryBufferRef, …>`), which
    /// `operator_exprs` does not walk; so it does not assert.
    NoExpression,
}

/// A per-specialisation operator row's associated set ([`spec_operator_set`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpecOperatorSet<'a> {
    /// The set of a matched expression that equals Kiln's set for the row (or, when Kiln
    /// recorded none, the first Known one).
    Agreed(&'a AssocSet),
    /// The row is `assoc_unknown`.
    Unknown(SpecOperatorUnknown),
}

/// Decides a per-specialisation operator row's set from the sets of the walked
/// expressions that match it (this specialisation, this token, this callee) and Kiln's
/// set for the row (WB1, fix round 2; N-c1, fix round 3). Only an agreeing expression
/// gives a set; everything else fails closed.
fn spec_operator_set<'a>(
    matched: impl IntoIterator<Item = &'a AssocSetResult>,
    kset: Option<&'a AssocSet>,
) -> SpecOperatorSet<'a> {
    let mut any_matched = false;
    let mut any_unknown = false;
    for assoc in matched {
        any_matched = true;
        match assoc {
            AssocSetResult::Known(set) => {
                if kset.is_none_or(|k| k.same_elements(set)) {
                    return SpecOperatorSet::Agreed(set);
                }
            }
            AssocSetResult::Unknown(_) => any_unknown = true,
        }
    }
    SpecOperatorSet::Unknown(if any_unknown {
        SpecOperatorUnknown::WalkUnknown
    } else if any_matched {
        SpecOperatorUnknown::Disagree
    } else {
        SpecOperatorUnknown::NoExpression
    })
}

/// A per-specialisation row's associated set from Kiln's set: `assoc_unknown` when Kiln
/// recorded none (N-B2: a named ADL call or an operator with no set fails closed, never
/// `(false, [], [])`).
#[allow(clippy::too_many_arguments, reason = "shared per-TU extraction caches")]
fn spec_row_assoc(
    ast: &Ast,
    sm: &SourceManager,
    kset: Option<&AssocSet>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> AssocFields {
    assoc_fields_or_unknown(kset, |set| {
        let (ents, nss, _) =
            encode_assoc_set(ast, sm, set, rule, keys, params, ns_cache, file_cache);
        (ents, nss)
    })
}

/// `(assoc_unknown, assoc_entities, assoc_namespaces)` of an `adl_uses` row.
type AssocFields = (bool, Vec<Digest>, Vec<Vec<Vec<u8>>>);

/// The row's fields from a set when there is one, else `assoc_unknown` with empty lists
/// (N-B2).
fn assoc_fields_or_unknown<S>(
    set: Option<S>,
    encode: impl FnOnce(S) -> (Vec<Digest>, Vec<Vec<Vec<u8>>>),
) -> AssocFields {
    match set {
        Some(set) => {
            let (ents, nss) = encode(set);
            (false, ents, nss)
        }
        None => (true, Vec::new(), Vec::new()),
    }
}

/// True for `operator new`, `operator delete`, `operator new[]` and `operator delete[]`
/// in every form (placement, sized, aligned, a class's own). Their lookup is never
/// argument-dependent: a new-expression or delete-expression looks in the class's scope
/// and then the global scope ([expr.new], [expr.delete]), and an allocation or
/// deallocation function can be declared nowhere else ([basic.stc.dynamic.allocation],
/// [basic.stc.dynamic.deallocation]), so kind 17
/// records none of them (N-c6, WP-192 fix round 3). Read from Kiln's declaration name.
fn is_allocation_function(ast: &Ast, d: DeclId) -> bool {
    matches!(
        ast.decls.get(d).name().as_operator(),
        Some(
            OverloadedOperator::New
                | OverloadedOperator::Delete
                | OverloadedOperator::ArrayNew
                | OverloadedOperator::ArrayDelete
        )
    )
}

fn map_lookup(how: Lookup) -> AdlUseHow {
    match how {
        Lookup::Adl => AdlUseHow::Adl,
        Lookup::Both => AdlUseHow::Both,
        _ => AdlUseHow::Unqualified,
    }
}

/// Computes the signature associated set of a function or function template pattern's
/// parameter types (MF1, `09` §4 S4(a)), one parameter type at a time
/// ([`param_type_assoc`]); a parameter type whose set is unknown sets `assoc_unknown`.
fn assoc_from_param_types(
    ast: &Ast,
    sm: &SourceManager,
    param_types: &[QualType],
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> (bool, Vec<Digest>, Vec<Vec<Vec<u8>>>) {
    let mut unknown = false;
    let mut ent_keys: BTreeSet<Digest> = BTreeSet::new();
    let mut ns_paths: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();
    for &ty in param_types {
        let Some(set) = param_type_assoc(ast, ty) else {
            unknown = true;
            continue;
        };
        collect_assoc_items(
            ast,
            sm,
            &set,
            keys,
            params,
            ns_cache,
            file_cache,
            (&mut ent_keys, &mut ns_paths),
        );
    }
    (unknown, ent_keys.into_iter().collect(), ns_paths.into_iter().collect())
}

/// One parameter type's associated namespaces and entities for a signature row.
#[derive(Debug, Default, PartialEq, Eq)]
struct ParamAssoc {
    /// Associated namespaces (primary contexts; the translation unit for the global one).
    namespaces: Vec<DeclId>,
    /// Associated entities whose holding units' keys the row records.
    entities: Vec<DeclId>,
}

/// The associated set of parameter type `ty` (`09` §4 S4(a)); `None` when it is
/// unknown, which is never empty:
/// - a type that contains an error is unknown;
/// - a non-dependent type uses `associated_set_of_types` (its `Unknown` is U1–U7): its
///   classes and enumerations;
/// - a dependent type (`T`, `const T&`, `W<T>`, `const W<Ts>&...`,
///   `typename Outer<T>::Inner`, …) reads Kiln's dependent-mode associated set
///   (`kiln_ast::assoc::associated_entities_with_bringers`, Kiln `spec/ast.md` §29.2,
///   Kiln WP-4808 and WP-4926): the namespaces every specialization associates, and as
///   entities Kiln's associated classes and enumerations together with the entities
///   that brought each namespace (Kiln §18.7.4: `W` for `W<T>`, whose specializations
///   are all homed with `W`). A namespace that no single entity brought (a pack index's
///   intersection) is its own bringer and adds no entity. Being dependent is never
///   unknown: a bare template parameter contributes nothing. Kiln's answer is
///   incomplete by its own account, so unknown, when an associated class is a class
///   template specialization this unit never instantiated: the finished unit does not
///   hold its bases (Kiln §29.2 "What the finished unit cannot answer").
fn param_type_assoc(ast: &Ast, ty: QualType) -> Option<ParamAssoc> {
    let canon = ast.types.canonical(ty);
    let flags = ast.types.qflags(canon);
    if flags.contains(TypeFlags::CONTAINS_ERROR) {
        return None;
    }
    if !flags.intersects(TypeFlags::DEPENDENT | TypeFlags::UNEXPANDED_PACK) {
        let set = match associated_set_of_types(ast, &[ty]) {
            AssocSetResult::Known(set) => set,
            AssocSetResult::Unknown(_) => return None,
        };
        let entities = set.classes.iter().chain(&set.enums).copied().collect();
        return Some(ParamAssoc { namespaces: set.namespaces, entities });
    }
    let set = associated_entities_with_bringers(ast, ty);
    if set.classes.iter().any(|&c| is_uninstantiated_specialization(ast, c)) {
        return None;
    }
    let mut entities: Vec<DeclId> = set.classes.iter().chain(&set.enums).copied().collect();
    entities.extend(set.bringers_by_namespace().into_iter().flatten().filter(|&b| {
        !matches!(ast.decls.get(b).kind(), DeclKind::Namespace | DeclKind::TranslationUnit)
    }));
    Some(ParamAssoc { namespaces: set.namespaces, entities })
}

fn unit_holding_decl(
    ast: &Ast,
    keys: &Keys<'_>,
    params: &mut HolderCache,
    d: DeclId,
) -> Option<DeclId> {
    match unit_holding(ast, keys, params, d) {
        Holder::Unit(u) => Some(u),
        Holder::Text | Holder::Outside => None,
    }
}

/// True when an associated class, enumeration or namespace of Kiln's set is under
/// `--from`, or when the set is not whole: what is missing can be.
pub(super) fn recorded_set_reaches_from(
    ast: &Ast,
    set: Whole<&AdlSet>,
    ns_cache: &mut NsCache<'_>,
) -> bool {
    let Ok(set) = set else { return true };
    let mut entities = set.namespaces().iter().chain(set.classes()).chain(set.enums());
    entities.any(|&d| ns_cache.under_from(ast, d))
}

/// [`assoc_set_touches_from`] of a row's set; true for one that is not whole, since
/// what is missing can be under `--from`.
fn row_set_touches_from(ast: &Ast, set: &AssocSetResult, ns_cache: &mut NsCache<'_>) -> bool {
    set.as_known().is_none_or(|set| assoc_set_touches_from(ast, set, ns_cache))
}

fn assoc_set_touches_from(ast: &Ast, set: &AssocSet, ns_cache: &mut NsCache<'_>) -> bool {
    set.namespaces.iter().any(|&ns| ns_cache.under_from(ast, ns))
        || set.classes.iter().any(|&c| ns_cache.under_from(ast, c))
        || set.enums.iter().any(|&e| ns_cache.under_from(ast, e))
}

#[allow(clippy::too_many_arguments, reason = "shared per-TU extraction caches")]
fn encode_assoc_set(
    ast: &Ast,
    sm: &SourceManager,
    set: &AssocSet,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> (Vec<Digest>, Vec<Vec<Vec<u8>>>, bool) {
    let mut ent_keys: BTreeSet<Digest> = BTreeSet::new();
    let mut ns_paths: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();
    let mut any_under_from = false;
    for &c in &set.classes {
        if let Some(u) = unit_holding_decl(ast, keys, params, c) {
            if ns_cache.under_from(ast, u) {
                any_under_from = true;
            }
            if let Some(k) = unit_key(ast, sm, keys, file_cache, u) {
                ent_keys.insert(k);
            }
        }
    }
    for &e in &set.enums {
        if let Some(u) = unit_holding_decl(ast, keys, params, e) {
            if ns_cache.under_from(ast, u) {
                any_under_from = true;
            }
            if let Some(k) = unit_key(ast, sm, keys, file_cache, u) {
                ent_keys.insert(k);
            }
        }
    }
    for &ns in &set.namespaces {
        if ast.decls.get(ns).kind() == DeclKind::Namespace {
            let p = ns_cache
                .canonical_path(ast, ns)
                .unwrap_or_else(|| ns_cache.path_with_anon(ast, ns));
            if !p.is_empty() {
                if p.starts_with(&rule.from) {
                    any_under_from = true;
                }
                ns_paths.insert(p);
            }
        }
    }
    (ent_keys.into_iter().collect(), ns_paths.into_iter().collect(), any_under_from)
}

type AssocOut<'a> = (&'a mut BTreeSet<Digest>, &'a mut BTreeSet<Vec<Vec<u8>>>);

/// Adds the holding units' keys of `set`'s entities and the paths of its namespaces
/// (the global namespace has none) to `ent_keys` and `ns_paths`.
#[allow(clippy::too_many_arguments, reason = "shared per-TU extraction caches")]
fn collect_assoc_items(
    ast: &Ast,
    sm: &SourceManager,
    set: &ParamAssoc,
    keys: &mut Keys<'_>,
    params: &mut HolderCache,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    (ent_keys, ns_paths): AssocOut<'_>,
) {
    for &e in &set.entities {
        if let Some(u) = unit_holding_decl(ast, keys, params, e)
            && let Some(k) = unit_key(ast, sm, keys, file_cache, u)
        {
            ent_keys.insert(k);
        }
    }
    for &ns in &set.namespaces {
        if ast.decls.get(ns).kind() == DeclKind::Namespace {
            let p = ns_cache
                .canonical_path(ast, ns)
                .unwrap_or_else(|| ns_cache.path_with_anon(ast, ns));
            if !p.is_empty() {
                ns_paths.insert(p);
            }
        }
    }
}

fn is_namespace_member(ast: &Ast, d: DeclId) -> bool {
    let mut cur = ast.decls.get(d).ctx();
    for _ in 0..64 {
        let Some(p) = cur else { return false };
        match ast.decls.get(p).kind() {
            DeclKind::Namespace => return true,
            DeclKind::LinkageSpec | DeclKind::Export => cur = ast.decls.get(p).ctx(),
            _ => return false,
        }
    }
    false
}

fn is_hidden_friend_decl(ast: &Ast, d: DeclId, fn_decl: DeclId) -> bool {
    let check = |x: DeclId| {
        ast.decls.get(x).misc().friend() == FriendKind::Undeclared
            && ast.decls.lexical_ctx(x).is_some_and(|c| ast.decls.record(c).is_some())
    };
    check(d) || check(fn_decl)
}

fn merge_sorted_digests(dst: &mut Vec<Digest>, src: &[Digest]) {
    if src.is_empty() {
        return;
    }
    let mut set: BTreeSet<Digest> = dst.iter().copied().collect();
    set.extend(src.iter().copied());
    *dst = set.into_iter().collect();
}

fn merge_sorted_paths(dst: &mut Vec<Vec<Vec<u8>>>, src: &[Vec<Vec<u8>>]) {
    if src.is_empty() {
        return;
    }
    let mut set: BTreeSet<Vec<Vec<u8>>> = dst.iter().cloned().collect();
    set.extend(src.iter().cloned());
    *dst = set.into_iter().collect();
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::ids::DeclId;
    use slip_kiln::written::{AssocSet, AssocSetResult, AssocUnknown};

    use super::{SpecOperatorSet, SpecOperatorUnknown, assoc_fields_or_unknown, spec_operator_set};

    fn set(namespaces: &[u32], classes: &[u32]) -> AssocSet {
        let ids = |v: &[u32]| v.iter().map(|&n| DeclId::try_new(n).unwrap()).collect();
        AssocSet { namespaces: ids(namespaces), classes: ids(classes), enums: Vec::new() }
    }

    /// N-c1 (WP-192 fix round 3): a Kiln operator row of a specialisation for which the walk
    /// has no expression fails closed (`assoc_unknown`). It never takes Kiln's set in place
    /// of the walk's. The decision is tested here on synthetic sets (`DeclId`s built with
    /// `DeclId::try_new`, no AST); the translation unit that reaches it (an operator in an
    /// alias template's `decltype`) is
    /// `relocate_survey::survey_kind_17_operator_in_alias_template_decltype_fails_closed`.
    #[test]
    fn spec_operator_row_with_no_walked_expression_is_assoc_unknown() {
        let kiln = set(&[1], &[2]);
        let none: [&AssocSetResult; 0] = [];
        assert_eq!(
            spec_operator_set(none, Some(&kiln)),
            SpecOperatorSet::Unknown(SpecOperatorUnknown::NoExpression),
            "Kiln's set is not taken when no expression was walked"
        );
        assert_eq!(
            spec_operator_set(none, None),
            SpecOperatorSet::Unknown(SpecOperatorUnknown::NoExpression)
        );

        // The rest of the decision (fix round 2, WB1): the agreeing expression wins over an
        // earlier disagreeing or walk-unknown one; a walk-unknown is reported as such; only
        // disagreeing Known sets are `Disagree`.
        let other = AssocSetResult::Known(set(&[1], &[3]));
        let same = AssocSetResult::Known(set(&[1], &[2]));
        let unk = AssocSetResult::Unknown(AssocUnknown::DependentOrError);
        assert_eq!(
            spec_operator_set([&other, &unk, &same], Some(&kiln)),
            SpecOperatorSet::Agreed(&set(&[1], &[2]))
        );
        assert_eq!(
            spec_operator_set([&other, &unk], Some(&kiln)),
            SpecOperatorSet::Unknown(SpecOperatorUnknown::WalkUnknown)
        );
        assert_eq!(
            spec_operator_set([&other], Some(&kiln)),
            SpecOperatorSet::Unknown(SpecOperatorUnknown::Disagree)
        );
        assert_eq!(spec_operator_set([&other], None), SpecOperatorSet::Agreed(&set(&[1], &[3])));
    }

    /// N-B2 (WP-192 fix round 2): a per-specialisation row (named ADL or operator) with no
    /// Kiln associated set writes `assoc_unknown`, never `(false, [], [])` (which fails
    /// open: an S4 reader would see an empty, known set). A valid translation unit gives
    /// every such row a set (`kiln/spec/ast.md` §18.7.4: none only when overload
    /// resolution failed), so the decision is tested here, not through a TU.
    #[test]
    fn spec_row_without_kiln_set_is_assoc_unknown() {
        let none: Option<()> = None;
        let got = assoc_fields_or_unknown(none, |()| panic!("no set to encode"));
        assert_eq!(got, (true, Vec::new(), Vec::new()));
        let some = assoc_fields_or_unknown(Some(()), |()| (Vec::new(), vec![vec![b"x".to_vec()]]));
        assert_eq!(some, (false, Vec::new(), vec![vec![b"x".to_vec()]]));
    }

    /// WP-376: a type that contains an error is unknown, never empty (`09` §4 S4(a);
    /// spec/migrate.md §2.3 kind 16), dependent or not: Kiln's dependent-mode set of
    /// `void (T, <error>)` would be empty, and is not taken.
    #[test]
    fn wp376_param_type_with_error_is_unknown() {
        use std::sync::Arc;

        use slip_kiln::kiln::ast::Ast;
        use slip_kiln::kiln::ast::types::{BuiltinType, ExcSpec, FuncInfo, TypeContext};
        use slip_kiln::kiln::source::symbol::Interner;

        let mut ast = Ast::new(Arc::new(Interner::new()), TypeContext::default());
        let err = BuiltinType::Error.qual_type();
        let ptr = ast.types.pointer_to(err);
        let t = ast.types.template_type_parm(ast.tu, 0, 0, false).into();
        let void = BuiltinType::Void.qual_type();
        let dep = ast.types.function(void, &[t, err], FuncInfo::default(), ExcSpec::None);
        assert_eq!(super::param_type_assoc(&ast, err), None);
        assert_eq!(super::param_type_assoc(&ast, ptr), None);
        assert_eq!(super::param_type_assoc(&ast, dep), None);
        // Without the error the same shape is known and empty: a bare `T` associates nothing.
        let known = ast.types.function(void, &[t], FuncInfo::default(), ExcSpec::None);
        assert_eq!(super::param_type_assoc(&ast, known), Some(super::ParamAssoc::default()));
    }

    /// WP-376: a C++26 pack index over a partially-substituted pack (`Ts...[I]`) associates
    /// only what every element shares (Kiln WP-4926, `spec/ast.md` §29.2). Two classes of
    /// one namespace share the namespace and no class: Kiln names the namespace as its own
    /// bringer, and the row gets the namespace and no entity. Two copies of one class share
    /// the class, which is the entity.
    #[test]
    fn wp376_pack_index_intersection_namespace_is_no_entity() {
        use std::sync::Arc;

        use slip_kiln::kiln::ast::Ast;
        use slip_kiln::kiln::ast::builder::{AstBuilder, DeclHead};
        use slip_kiln::kiln::ast::decl::TagKind;
        use slip_kiln::kiln::ast::ids::{ExprId, QualType};
        use slip_kiln::kiln::ast::names::DeclName;
        use slip_kiln::kiln::ast::types::{TemplateArg, TypeContext};
        use slip_kiln::kiln::source::Loc;
        use slip_kiln::kiln::source::symbol::Interner;

        use super::ParamAssoc;

        let interner = Arc::new(Interner::new());
        let mut ast = Ast::new(Arc::clone(&interner), TypeContext::default());
        let tu = ast.tu;
        let name = |s: &str| DeclName::ident(interner.intern(s));
        let ns = AstBuilder::new(&mut ast).namespace(
            DeclHead::new(tu, name("legacy"), Loc::INVALID),
            false,
            None,
        );
        let a = AstBuilder::new(&mut ast).record(
            DeclHead::new(ns, name("A"), Loc::INVALID),
            TagKind::Struct,
            None,
        );
        let b = AstBuilder::new(&mut ast).record(
            DeclHead::new(ns, name("B"), Loc::INVALID),
            TagKind::Struct,
            None,
        );
        let a_ty: QualType = ast.types.record_type(a).into();
        let b_ty: QualType = ast.types.record_type(b).into();
        let index_of = |ast: &mut Ast, x: QualType, y: QualType| {
            let args = ast.types.arg_list(&[TemplateArg::ty(x), TemplateArg::ty(y)]);
            let pack = ast.types.subst_template_type_parm_pack(tu, 0, args);
            ast.types.pack_indexing(pack, ExprId::new(1), None, None)
        };
        let mixed = index_of(&mut ast, a_ty, b_ty);
        assert_eq!(
            super::param_type_assoc(&ast, mixed),
            Some(ParamAssoc { namespaces: vec![ns], entities: Vec::new() })
        );
        let same = index_of(&mut ast, a_ty, a_ty);
        let got = super::param_type_assoc(&ast, same).expect("known");
        assert_eq!(got.namespaces, vec![ns]);
        assert!(got.entities.iter().all(|&e| e == a) && got.entities.contains(&a), "{got:?}");
    }
}
