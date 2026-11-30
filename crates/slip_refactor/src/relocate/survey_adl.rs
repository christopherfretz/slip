//! Signatures (`FACT_KIND_SIGNATURES`, kind 16) and ADL / operator uses
//! (`FACT_KIND_ADL_USES`, kind 17) raw fact writers (`09` §3.3, §4 S4, §6.2 R6a/R6b,
//! §11.1 operator bridges; WP-192).
//!
//! Pure functions of one translation unit, the migration rule, and the file
//! ownership classes: never reads a stay set, policy, or basis.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, FriendKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::{DeclId, QualType};
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::source::SourceManager;
use slip_kiln::written::{
    AssocSet, AssocSetResult, DetailedRef, Lookup, Role, associated_set_of_types,
};
use slip_model::Digest;
use slip_model::migrate::{
    AdlUseEntry, AdlUseHow, AdlUsesFact, MigrateRule, SignatureEntry, SignaturesFact,
};
use slip_model::transform::FileClass;

use super::{FileCache, NsCache, is_synthetic_or_invalid, namespace_scope_unit, unit_key};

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
    let sigs = collect_signatures(unit, rule, keys, ns_cache, file_cache);
    let adl = collect_adl_uses(unit, all_refs, rule, keys, ns_cache, file_cache);
    (sigs, adl)
}

fn collect_signatures(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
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
        if !is_hidden_friend && !is_namespace_member(ast, d) {
            continue;
        }
        let Some((file, class)) = file_cache.loc_file(sm, node.loc()) else { continue };
        if class == FileClass::ReadOnly {
            continue;
        }

        let unit_ent =
            if is_hidden_friend { keys.entity(d) } else { namespace_scope_unit(ast, keys, d) };
        let Some(key) = unit_key(ast, sm, keys, file_cache, unit_ent) else { continue };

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
            assoc_from_param_types(ast, sm, &param_types, keys, ns_cache, file_cache);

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

type OpAssocEntry = (bool, Vec<Digest>, Vec<Vec<Vec<u8>>>, bool);

fn collect_adl_uses(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, AdlUsesFact> {
    let mut by_file: BTreeMap<Vec<u8>, BTreeSet<AdlUseEntry>> = BTreeMap::new();
    collect_adl_refs_and_ops(unit, all_refs, rule, keys, ns_cache, file_cache, &mut by_file);
    collect_adl_specs(unit, rule, keys, ns_cache, file_cache, &mut by_file);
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

fn collect_adl_refs_and_ops(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    by_file: &mut BTreeMap<Vec<u8>, BTreeSet<AdlUseEntry>>,
) {
    let ast = unit.ast();
    let sm = unit.sm();
    // Memoise operator parameter-type associated sets per operator `DeclId` so we
    // avoid walking all 150k+ read-only stdlib AST expressions in `operator_exprs`.
    let mut op_assoc_cache: HashMap<(DeclId, bool), OpAssocEntry> = HashMap::new();
    for r in all_refs {
        if r.role == Role::Operator {
            record_operator_use(
                unit,
                r,
                rule,
                keys,
                ns_cache,
                file_cache,
                (&mut op_assoc_cache, by_file),
            );
            continue;
        }
        let is_udl = r.role == Role::UdSuffix;
        if r.how != Lookup::Adl && !(is_udl && r.how != Lookup::Member) {
            continue;
        }
        let callee_ent = namespace_scope_unit(ast, keys, r.referent);
        let callee_under_from = ns_cache.under_from(ast, callee_ent);
        let assoc_under_from =
            r.adl.as_ref().is_some_and(|set| assoc_set_touches_from(ast, set, ns_cache));
        if !callee_under_from && !assoc_under_from {
            continue;
        }
        let Some((file, _)) = file_cache.loc_file(sm, r.name.lo) else { continue };
        let (assoc_entities, assoc_namespaces, _) = match &r.adl {
            Some(set) => encode_assoc_set(ast, sm, set, rule, keys, ns_cache, file_cache),
            None => (Vec::new(), Vec::new(), false),
        };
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
            assoc_unknown: false,
            assoc_entities,
            assoc_namespaces,
        });
    }
}

type OpUseState<'a> = (
    &'a mut HashMap<(DeclId, bool), OpAssocEntry>,
    &'a mut BTreeMap<Vec<u8>, BTreeSet<AdlUseEntry>>,
);

fn record_operator_use(
    unit: &Unit<'_>,
    r: &DetailedRef,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    (op_assoc_cache, by_file): OpUseState<'_>,
) {
    if r.how == Lookup::Member {
        return;
    }
    let ast = unit.ast();
    let sm = unit.sm();
    let decl = r.referent;
    let callee_under_from = ns_cache.under_from(ast, decl);
    let shadow_under_from = r.using_shadow.is_some_and(|sh| ns_cache.under_from(ast, sh.shadow));
    let (assoc_unknown, assoc_entities, assoc_namespaces, assoc_touches) = op_assoc_cache
        .entry((decl, shadow_under_from))
        .or_insert_with(|| {
            let param_types: Vec<QualType> = ast
                .decls
                .function(decl)
                .map(|f| {
                    ast.lists
                        .iter::<DeclId>(f.params)
                        .filter_map(|p| ast.decls.get(p).ty())
                        .collect()
                })
                .unwrap_or_default();
            if param_types.is_empty() {
                return (false, Vec::new(), Vec::new(), false);
            }
            match associated_set_of_types(ast, &param_types) {
                AssocSetResult::Known(set) => {
                    let touches = assoc_set_touches_from(ast, &set, ns_cache);
                    if !callee_under_from && !shadow_under_from && !touches {
                        (false, Vec::new(), Vec::new(), false)
                    } else {
                        let (ents, nss, _) =
                            encode_assoc_set(ast, sm, &set, rule, keys, ns_cache, file_cache);
                        (false, ents, nss, touches)
                    }
                }
                AssocSetResult::Unknown(_) => (true, Vec::new(), Vec::new(), false),
            }
        })
        .clone();
    if !callee_under_from && !shadow_under_from && !assoc_touches {
        return;
    }
    let Some((file, _)) = file_cache.loc_file(sm, r.name.lo) else { return };
    let callee_ent = namespace_scope_unit(ast, keys, decl);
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

fn collect_adl_specs(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    by_file: &mut BTreeMap<Vec<u8>, BTreeSet<AdlUseEntry>>,
) {
    let ast = unit.ast();
    let sm = unit.sm();
    // Per-specialisation rows (including read-only templates instantiated with owned types).
    // Iterate `ast.written_refs.specs()` directly (skipping non-ADL rows before any allocation).
    for (_, inst) in ast.written_refs.specs() {
        if inst.how != Lookup::Adl {
            continue;
        }
        let Some(raw_callee) = inst.entity else { continue };
        let e = ast.written_refs.get(inst.entry);
        if e.entity.is_some() {
            continue;
        }
        let callee_under_from = ns_cache.under_from(ast, raw_callee);
        let kset_opt = inst.adl.map(|adl_id| ast.written_refs.adl_set_of(adl_id));
        let assoc_under_from = kset_opt.as_ref().is_some_and(|kset| {
            kset.namespaces().iter().any(|&ns| ns_cache.under_from(ast, ns))
                || kset.classes().iter().any(|&c| ns_cache.under_from(ast, c))
                || kset.enums().iter().any(|&en| ns_cache.under_from(ast, en))
        });
        if !callee_under_from && !assoc_under_from {
            continue;
        }
        let Some((file, _)) = file_cache.loc_file(sm, e.range.lo) else { continue };
        let callee_ent = namespace_scope_unit(ast, keys, raw_callee);
        let (assoc_entities, assoc_namespaces, _) = match kset_opt {
            Some(kset) => {
                let set = AssocSet {
                    namespaces: kset.namespaces().to_vec(),
                    classes: kset.classes().to_vec(),
                    enums: kset.enums().to_vec(),
                };
                encode_assoc_set(ast, sm, &set, rule, keys, ns_cache, file_cache)
            }
            None => (Vec::new(), Vec::new(), false),
        };
        let Some(callee_key) = unit_key(ast, sm, keys, file_cache, callee_ent) else {
            continue;
        };
        let mut callee_name = slip_digest::display_name(ast, callee_ent);
        if callee_name.is_empty() {
            callee_name = format!("{callee_key}");
        }
        let raw_name = ast.decls.get(raw_callee).name();
        let is_operator = raw_name.as_operator().is_some()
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
            how: AdlUseHow::Adl,
            op_spelling,
            assoc_unknown: false,
            assoc_entities,
            assoc_namespaces,
        });
    }
}

fn map_lookup(how: Lookup) -> AdlUseHow {
    match how {
        Lookup::Adl => AdlUseHow::Adl,
        Lookup::Both => AdlUseHow::Both,
        _ => AdlUseHow::Unqualified,
    }
}

fn assoc_from_param_types(
    ast: &Ast,
    sm: &SourceManager,
    param_types: &[QualType],
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> (bool, Vec<Digest>, Vec<Vec<Vec<u8>>>) {
    if param_types.is_empty() {
        return (false, Vec::new(), Vec::new());
    }
    let mut unknown = false;
    let mut ent_keys: BTreeSet<Digest> = BTreeSet::new();
    let mut ns_paths: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();
    for &ty in param_types {
        match associated_set_of_types(ast, &[ty]) {
            AssocSetResult::Known(set) => {
                collect_assoc_items(
                    ast,
                    sm,
                    &set,
                    keys,
                    ns_cache,
                    file_cache,
                    (&mut ent_keys, &mut ns_paths),
                );
            }
            AssocSetResult::Unknown(_) => {
                unknown = true;
            }
        }
    }
    (unknown, ent_keys.into_iter().collect(), ns_paths.into_iter().collect())
}

fn assoc_set_touches_from(ast: &Ast, set: &AssocSet, ns_cache: &mut NsCache<'_>) -> bool {
    set.namespaces.iter().any(|&ns| ns_cache.under_from(ast, ns))
        || set.classes.iter().any(|&c| ns_cache.under_from(ast, c))
        || set.enums.iter().any(|&e| ns_cache.under_from(ast, e))
}

fn encode_assoc_set(
    ast: &Ast,
    sm: &SourceManager,
    set: &AssocSet,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> (Vec<Digest>, Vec<Vec<Vec<u8>>>, bool) {
    let mut ent_keys: BTreeSet<Digest> = BTreeSet::new();
    let mut ns_paths: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();
    let mut any_under_from = false;
    for &c in &set.classes {
        let u = namespace_scope_unit(ast, keys, c);
        if ns_cache.under_from(ast, u) {
            any_under_from = true;
        }
        if let Some(k) = unit_key(ast, sm, keys, file_cache, u) {
            ent_keys.insert(k);
        }
    }
    for &e in &set.enums {
        let u = namespace_scope_unit(ast, keys, e);
        if ns_cache.under_from(ast, u) {
            any_under_from = true;
        }
        if let Some(k) = unit_key(ast, sm, keys, file_cache, u) {
            ent_keys.insert(k);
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

fn collect_assoc_items(
    ast: &Ast,
    sm: &SourceManager,
    set: &AssocSet,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    (ent_keys, ns_paths): AssocOut<'_>,
) {
    for &c in &set.classes {
        let u = namespace_scope_unit(ast, keys, c);
        if let Some(k) = unit_key(ast, sm, keys, file_cache, u) {
            ent_keys.insert(k);
        }
    }
    for &e in &set.enums {
        let u = namespace_scope_unit(ast, keys, e);
        if let Some(k) = unit_key(ast, sm, keys, file_cache, u) {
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
