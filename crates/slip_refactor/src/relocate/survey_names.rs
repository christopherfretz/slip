//! Names (`FACT_KIND_NAMES`, kind 18), root-entities (`FACT_KIND_ROOT_ENTITIES`, kind 19),
//! shadows (`FACT_KIND_SHADOWS`, kind 20), read-only references (`FACT_KIND_READONLY_REFS`,
//! kind 27, Deliverable 2 closure input), and generated file facts (`FACT_KIND_GENERATED`,
//! kind 28) raw fact writers (`09` §3.3, §6.2 R5/R10/R11, §10, §11.1; WP-192).
//!
//! Pure functions of one translation unit, the migration rule, and the file
//! ownership classes: never reads a stay set, policy, or basis.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, EnumData, FriendKind, NamespaceData, TemplLinkKind};
use slip_kiln::kiln::ast::ids::{DeclId, QualType};
use slip_kiln::kiln::ast::names::DeclNameView;
use slip_kiln::kiln::ast::types::{TypeNames, TypeView};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_kiln::written::{DetailedRef, Lookup, Role};
use slip_model::Digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    DestChainWrite, DestClosureEdge, DestDecl, DestDeclKind, GeneratedFact, MigrateRule, NamesFact,
    ReadOnlyRefEntry, ReadOnlyRefsFact, RootEntitiesFact, RootEntityEntry, ShadowEntry,
    ShadowScopeKind, ShadowsFact, WrittenIdent,
};
use slip_model::transform::FileClass;

use super::defined::is_var_definition;
use super::holder::{self, Holder, HolderCache, unit_holding};
use super::{FileCache, NsCache, is_synthetic_or_invalid, unit_key};

pub(super) struct NamesSurveyOutput {
    pub names: BTreeMap<Vec<u8>, NamesFact>,
    pub root_entities: BTreeMap<Vec<u8>, RootEntitiesFact>,
    pub shadows: BTreeMap<Vec<u8>, ShadowsFact>,
    pub readonly_refs: BTreeMap<Vec<u8>, ReadOnlyRefsFact>,
    pub generated: BTreeMap<Vec<u8>, GeneratedFact>,
    /// All identifiers declared in any namespace in `--to`'s closure in this TU
    /// (fed to the one-pass directive table builder in `survey_directives.rs`).
    pub dest_closure_idents: HashSet<Vec<u8>>,
}

#[derive(Default)]
struct PerFileNames {
    written: BTreeMap<Vec<u8>, BTreeSet<Vec<Vec<u8>>>>,
    dest_decls: BTreeSet<DestDecl>,
    dest_closures: BTreeSet<DestClosureEdge>,
}

#[derive(Default)]
struct PerFileRootEntities {
    entities: BTreeMap<(Digest, Digest, Vec<u8>), RootEntityEntry>,
    dest_chain_writes: BTreeSet<DestChainWrite>,
}

#[derive(Default)]
struct PerFileGenerated {
    opens_root: bool,
    included_in_root: bool,
    mentions_root_qualifier: bool,
    referenced_keys: BTreeSet<Digest>,
}

type PerFileReadOnlyRefs = BTreeMap<Vec<u8>, BTreeMap<(Digest, u64, u64), ReadOnlyRefEntry>>;

#[allow(
    clippy::too_many_lines,
    reason = "single-pass collection of destination closure, names, root entities, shadows, readonly refs and generated facts"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    all_refs: &[DetailedRef],
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> NamesSurveyOutput {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut params = HolderCache::default();

    // WP-394: under a nested rule (`outer::legacy => outer::acme`) a path that names
    // `--from` or `--to` starts with the root (`outer::legacy::x`) or, written
    // relative to the parent, with the renamed component (`legacy::x` inside
    // `outer`). Both are first identifiers Slip may write or must read; under a
    // root rule they are the same identifier.
    let from_root = rule.from[0].as_slice();
    let from_leaf = rule.from.last().map_or(from_root, Vec::as_slice);
    let to_root = rule.to[0].as_slice();
    let to_leaf = rule.to.last().map_or(to_root, Vec::as_slice);
    let heads = [from_root, from_leaf, to_root, to_leaf];

    let mut names_by_file: BTreeMap<Vec<u8>, PerFileNames> = BTreeMap::new();
    let mut root_by_file: BTreeMap<Vec<u8>, PerFileRootEntities> = BTreeMap::new();
    let mut ro_refs_by_file: PerFileReadOnlyRefs = BTreeMap::new();
    let mut gen_by_file: BTreeMap<Vec<u8>, PerFileGenerated> = BTreeMap::new();

    // Ensure every rebuilt file read by this TU gets a `GeneratedFact` entry.
    for inp in unit.inputs() {
        if file_cache.ownership.class(&inp.path) == FileClass::Rebuilt {
            gen_by_file.entry(inp.path.clone()).or_default();
        }
    }

    // Pass 1: discover namespaces under `--to` and compute their closure (inline + using-directives),
    // track which non-global scopes enclose places in owned files (for shadows),
    // track shadow declarations of the `heads`, and collect `RootEntityEntry` + `GeneratedFact` openings.
    let mut to_ns_primary: HashSet<DeclId> = HashSet::new();
    let mut udir_edges: HashMap<DeclId, Vec<(DeclId, Vec<u8>)>> = HashMap::new();
    // Track owned file declarations only lazily for `ShadowsFact` (populated only if `shadow_decls` is non-empty!).
    let mut owned_decl_ctxs: Vec<(FileId, Option<DeclId>)> = Vec::new();
    let mut shadow_decls: Vec<(DeclId, Vec<u8>, ShadowScopeKind)> = Vec::new();
    // Scopes that have a `using namespace <to>` (for R11 `dest_chain_writes`).
    let mut scopes_using_to: HashSet<DeclId> = HashSet::new();

    for d in ast.decls.ids() {
        if is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let node = ast.decls.get(d);
        let kind = node.kind();

        // Track scopes enclosing declarations in owned files (just `(FileId, ctx)` — zero alloc!).
        if let Some((fid, class)) = file_cache.expansion_class(sm, node.loc()) {
            if class == FileClass::Owned {
                owned_decl_ctxs.push((fid, node.ctx()));
            } else if class == FileClass::Rebuilt
                && ns_cache.under_from(ast, d)
                && let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec)
            {
                let g = gen_by_file.entry(file).or_default();
                if kind == DeclKind::Namespace {
                    g.opens_root = true;
                } else {
                    g.included_in_root = true;
                }
            }
        }

        // Destination closure discovery.
        if kind == DeclKind::Namespace && ns_cache.under_to(ast, d) {
            to_ns_primary.insert(ast.primary_context(d));
        } else if kind == DeclKind::UsingDirective
            && let Some(target) = ast.using_target(d)
            && ast.decls.get(target).kind() == DeclKind::Namespace
        {
            let target_primary = ast.primary_context(target);
            if ns_cache.under_to(ast, target_primary)
                && let Some(ctx) = node.ctx()
            {
                scopes_using_to.insert(ast.primary_context(ctx));
            }
            if let Some(ctx) = immediate_namespace(ast, node.ctx()) {
                let parent_primary = ast.primary_context(ctx);
                if let Some((file, _)) = file_cache.expansion_file(sm, node.loc()) {
                    udir_edges.entry(parent_primary).or_default().push((target_primary, file));
                }
            }
        }

        // Shadow declarations: non-global scope declaring one of the `heads`
        // (walking through transparent `LinkageSpec`/`Export` blocks, WA2 bug class).
        if let Some(parent_ctx) = transparent_enclosing_scope(ast, node.ctx())
            && ast.decls.get(parent_ctx).kind() != DeclKind::TranslationUnit
            && !matches!(
                kind,
                DeclKind::UsingDirective
                    | DeclKind::LinkageSpec
                    | DeclKind::Export
                    | DeclKind::AccessSpec
            )
            && let DeclNameView::Identifier(sym) = ast.names.view(node.name())
        {
            let ident_bytes = ast.symbols().as_str(sym).as_bytes();
            if heads.contains(&ident_bytes) {
                let scope_primary = ast.primary_context(parent_ctx);
                let scope_kind = classify_shadow_scope(ast, scope_primary);
                shadow_decls.push((scope_primary, ident_bytes.to_vec(), scope_kind));
            }
        }

        // Root entities (`FACT_KIND_ROOT_ENTITIES` kind 19): entities declared under `--from`.
        if !matches!(
            kind,
            DeclKind::Namespace
                | DeclKind::Field
                | DeclKind::ParmVar
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
                | DeclKind::AccessSpec
                | DeclKind::StaticAssert
                | DeclKind::UsingDirective
                | DeclKind::LinkageSpec
                | DeclKind::Export
        ) && !matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _)))
            && ns_cache.under_from(ast, d)
            && let Some((file, _)) = file_cache.expansion_file(sm, node.loc())
        {
            let is_hidden_friend = node.misc().friend() == FriendKind::Undeclared
                && ast.decls.lexical_ctx(d).is_some_and(|c| ast.decls.record(c).is_some());
            let e = keys.entity(d);
            let unit_target =
                if is_hidden_friend { ast.decls.lexical_ctx(d).unwrap_or(d) } else { d };
            let unit_k_opt = match unit_holding(ast, keys, &mut params, unit_target) {
                Holder::Unit(u) => unit_key(ast, sm, keys, file_cache, u),
                Holder::Text | Holder::Outside => None,
            };
            if let Ok(key_obj) = keys.key(e)
                && key_obj.kind != KeyKind::Namespace
                && let Some(unit_k) = unit_k_opt
                && let Some(ident) = decl_ident_bytes(ast, d)
            {
                let key_id = key_obj.id();
                let mut name = slip_digest::display_name(ast, e);
                if name.is_empty() {
                    name = format!("{key_id}");
                }
                let ns_path = ns_cache
                    .canonical_path(ast, e)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
                let ns_path = if ns_path.is_empty() { rule.from.clone() } else { ns_path };
                let is_defined = is_decl_defined(ast, d, e);
                let bucket = root_by_file.entry(file).or_default();
                bucket
                    .entities
                    .entry((key_id, unit_k, ident.clone()))
                    .and_modify(|cur| {
                        cur.is_defined |= is_defined;
                        cur.is_hidden_friend &= is_hidden_friend;
                    })
                    .or_insert(RootEntityEntry {
                        key: key_id,
                        unit: unit_k,
                        kind: key_obj.kind,
                        ident,
                        name,
                        namespace_path: ns_path,
                        is_hidden_friend,
                        is_defined,
                    });
            }
        }
    }

    // Compute transitive closure of destination namespaces (inline children + using-directives).
    let mut dest_closure_ns: HashSet<DeclId> = to_ns_primary.clone();
    let mut work: Vec<DeclId> = to_ns_primary.into_iter().collect();
    while let Some(ns) = work.pop() {
        let from_path =
            ns_cache.canonical_path(ast, ns).unwrap_or_else(|| ns_cache.path_with_anon(ast, ns));
        for &child in ast.lookup.inline_children(ns) {
            let child_p = ast.primary_context(child);
            if dest_closure_ns.insert(child_p) {
                work.push(child_p);
            }
            if !from_path.is_empty() {
                let to_path = ns_cache
                    .canonical_path(ast, child_p)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, child_p));
                if !to_path.is_empty()
                    && to_path != from_path
                    && let Some((file, _)) =
                        file_cache.expansion_file(sm, ast.decls.get(child).loc())
                {
                    names_by_file
                        .entry(file)
                        .or_default()
                        .dest_closures
                        .insert(DestClosureEdge { from_ns: from_path.clone(), to_ns: to_path });
                }
            }
        }
        if let Some(edges) = udir_edges.get(&ns) {
            for (target, file) in edges {
                if dest_closure_ns.insert(*target) {
                    work.push(*target);
                }
                if !from_path.is_empty() {
                    let to_path = ns_cache
                        .canonical_path(ast, *target)
                        .unwrap_or_else(|| ns_cache.path_with_anon(ast, *target));
                    if !to_path.is_empty() && to_path != from_path {
                        names_by_file
                            .entry(file.clone())
                            .or_default()
                            .dest_closures
                            .insert(DestClosureEdge { from_ns: from_path.clone(), to_ns: to_path });
                    }
                }
            }
        }
    }

    // Pass 2: collect `dest_decls` for every namespace in `dest_closure_ns` (only if non-empty!).
    let mut dest_closure_idents: HashSet<Vec<u8>> = HashSet::new();
    if !dest_closure_ns.is_empty() {
        for d in ast.decls.ids() {
            if is_synthetic_or_invalid(ast, d) {
                continue;
            }
            if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
                continue;
            }
            let node = ast.decls.get(d);
            // An unscoped enumerator is a name of the namespace of its enumeration.
            let enumeration = node.ctx().filter(|_| node.kind() == DeclKind::EnumConstant);
            let around = match enumeration {
                Some(e) => {
                    let data = ast.decls.enumeration(e);
                    if data.is_none_or(|data| data.flags & EnumData::SCOPED != 0) {
                        continue;
                    }
                    ast.decls.get(e).ctx()
                }
                None => node.ctx(),
            };
            let Some(parent_ns) = immediate_namespace(ast, around) else { continue };
            let parent_primary = ast.primary_context(parent_ns);
            if !dest_closure_ns.contains(&parent_primary) {
                continue;
            }
            let Some(ident) = decl_ident_bytes(ast, d) else { continue };
            let Some((file, _)) = file_cache.expansion_file(sm, node.loc()) else { continue };
            let ns_path = ns_cache
                .canonical_path(ast, parent_primary)
                .unwrap_or_else(|| ns_cache.path_with_anon(ast, parent_primary));
            if ns_path.is_empty() {
                continue;
            }
            let (kind, is_inline) = classify_dest_decl(ast, keys, d);
            // The directive table does not ask for enumerators.
            if enumeration.is_none() {
                dest_closure_idents.insert(ident.clone());
            }
            names_by_file.entry(file).or_default().dest_decls.insert(DestDecl {
                ns_path,
                ident,
                kind,
                is_inline,
            });
        }
    }

    // Pass 3: scan written references for:
    // - `NamesFact::written` (first identifiers in owned/rebuilt files outside local scopes),
    // - `RootEntitiesFact::dest_chain_writes` (R11 arrivals in contexts whose chain holds `--to`),
    // - `ReadOnlyRefsFact` (Deliverable 2: read-only file references to keys under `--from`),
    // - `GeneratedFact` (rebuilt file references to keys under `--from` & root qualifiers).
    for r in all_refs {
        let Some((fid, class)) = file_cache.expansion_class(sm, r.name.lo) else { continue };

        // Deliverable 2: ReadOnlyRefsFact (raw keys under `--from` referenced by a read-only file).
        if class == FileClass::ReadOnly {
            if ast.decls.get(r.referent).kind() != DeclKind::Namespace
                && ns_cache.under_from(ast, r.referent)
                && let Holder::Unit(ref_unit) = unit_holding(ast, keys, &mut params, r.referent)
                && ns_cache.under_from(ast, ref_unit)
                && let Some(key) = unit_key(ast, sm, keys, file_cache, ref_unit)
                && let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec)
            {
                let (line, col) = loc_line_col(sm, r.name.lo);
                let mut name = slip_digest::display_name(ast, ref_unit);
                if name.is_empty() {
                    name = format!("{key}");
                }
                ro_refs_by_file
                    .entry(file)
                    .or_default()
                    .entry((key, line, col))
                    .or_insert(ReadOnlyRefEntry { key, name, line, col });
            }

            // R11 `dest_chain_writes` in a read-only file: only when the enclosing
            // context is under `--to` or uses `--to`!
            if !r.global
                && !r.found_in.is_local()
                && !matches!(r.role, Role::Operator | Role::UdSuffix)
                && !matches!(r.how, Lookup::Member | Lookup::Injected | Lookup::Builtin)
                && holder::lexical_writer_of_detailed(ast, &mut params, r).is_some_and(|enc| {
                    ns_cache.under_to(ast, enc)
                        || (!scopes_using_to.is_empty()
                            && enclosing_uses_to(ast, Some(enc), &scopes_using_to))
                })
                && let Some(first_ident) = first_ident_at(sm, r.first)
                && let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec)
            {
                root_by_file.entry(file).or_default().dest_chain_writes.insert(DestChainWrite {
                    ident: first_ident,
                    is_readonly: true,
                    is_adl_call: matches!(r.how, Lookup::Adl | Lookup::Both),
                });
            }
            continue;
        }

        let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec) else { continue };
        let enc_writer = holder::lexical_writer_of_detailed(ast, &mut params, r);

        // Track enclosing scopes for owned references too (for `ShadowsFact`), only if needed.
        if class == FileClass::Owned && !shadow_decls.is_empty() {
            owned_decl_ctxs.push((fid, enc_writer));
        }

        // GeneratedFact: rebuilt file references to `--from` and root qualifiers.
        if class == FileClass::Rebuilt {
            let g = gen_by_file.entry(file.clone()).or_default();
            if let Some(first_ident) = first_ident_at(sm, r.first)
                && (first_ident == from_root || first_ident == from_leaf)
            {
                g.mentions_root_qualifier = true;
            }
            if ast.decls.get(r.referent).kind() != DeclKind::Namespace
                && ns_cache.under_from(ast, r.referent)
                && let Holder::Unit(ref_unit) = unit_holding(ast, keys, &mut params, r.referent)
                && ns_cache.under_from(ast, ref_unit)
                && let Some(key) = unit_key(ast, sm, keys, file_cache, ref_unit)
            {
                g.referenced_keys.insert(key);
            }
        }

        // Skip global-qualified (`::x`), local-scope, member/injected/builtin, and operators
        // for `NamesFact::written` and `dest_chain_writes`.
        if r.global
            || r.found_in.is_local()
            || matches!(r.role, Role::Operator | Role::UdSuffix)
            || matches!(r.how, Lookup::Member | Lookup::Injected | Lookup::Builtin)
        {
            continue;
        }
        let Some(first_ident) = first_ident_at(sm, r.first) else { continue };
        let ctx_ns = enc_writer
            .map(|enc| {
                ns_cache
                    .canonical_path(ast, enc)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, enc))
            })
            .unwrap_or_default();

        names_by_file
            .entry(file.clone())
            .or_default()
            .written
            .entry(first_ident.clone())
            .or_default()
            .insert(ctx_ns.clone());

        // R11 `dest_chain_writes`: context chain already contains `--to`.
        let in_dest_chain = ctx_ns.starts_with(&rule.to)
            || (!scopes_using_to.is_empty()
                && enclosing_uses_to(ast, enc_writer, &scopes_using_to));
        if in_dest_chain {
            root_by_file.entry(file).or_default().dest_chain_writes.insert(DestChainWrite {
                ident: first_ident,
                is_readonly: false,
                is_adl_call: matches!(r.how, Lookup::Adl | Lookup::Both),
            });
        }
    }

    // Also include dependent names in owned/rebuilt files for `NamesFact::written`,
    // iterating `ast.written_refs.iter()` directly so read-only stdlib rows are skipped.
    for (dep_id, dep) in ast.written_refs.iter() {
        if dep.entity.is_some() || matches!(dep.role, Role::Operator | Role::UdSuffix) {
            continue;
        }
        let Some((fid, class)) = file_cache.expansion_class(sm, dep.range.lo) else { continue };
        if class == FileClass::ReadOnly {
            continue;
        }
        let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec) else { continue };
        let Some(ident) = first_ident_at(sm, dep.range.lo) else { continue };
        let ctx_ns = holder::lexical_writer_of(ast, dep_id, &mut params)
            .map(|enc| {
                ns_cache
                    .canonical_path(ast, enc)
                    .unwrap_or_else(|| ns_cache.path_with_anon(ast, enc))
            })
            .unwrap_or_default();
        names_by_file.entry(file).or_default().written.entry(ident).or_default().insert(ctx_ns);
    }

    // Also check per-specialisation rows (`ast.written_refs.specs()`) in read-only templates
    // for `ReadOnlyRefsFact` (checking `under_from` before any path/line allocation), and in
    // rebuilt templates for `GeneratedFact::referenced_keys` (WP-192 fix round 2, WB1 class:
    // a dependent reference resolved only in instantiations has no main-entry entity).
    for (_, inst) in ast.written_refs.specs() {
        let Some(raw_ent) = inst.entity else { continue };
        if ast.decls.get(raw_ent).kind() == DeclKind::Namespace
            || !ns_cache.under_from(ast, raw_ent)
        {
            continue;
        }
        let e = ast.written_refs.get(inst.entry);
        if e.entity.is_some() {
            continue;
        }
        let Some((fid, class)) = file_cache.expansion_class(sm, e.range.lo) else { continue };
        if class == FileClass::Rebuilt {
            if let Holder::Unit(ref_unit) = unit_holding(ast, keys, &mut params, raw_ent)
                && ns_cache.under_from(ast, ref_unit)
                && let Some(key) = unit_key(ast, sm, keys, file_cache, ref_unit)
                && let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec)
            {
                gen_by_file.entry(file).or_default().referenced_keys.insert(key);
            }
            continue;
        }
        if class != FileClass::ReadOnly {
            continue;
        }
        if let Holder::Unit(ref_unit) = unit_holding(ast, keys, &mut params, raw_ent)
            && ns_cache.under_from(ast, ref_unit)
            && let Some(key) = unit_key(ast, sm, keys, file_cache, ref_unit)
            && let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec)
        {
            let (line, col) = loc_line_col(sm, e.range.lo);
            let mut name = slip_digest::display_name(ast, ref_unit);
            if name.is_empty() {
                name = format!("{key}");
            }
            ro_refs_by_file
                .entry(file)
                .or_default()
                .entry((key, line, col))
                .or_insert(ReadOnlyRefEntry { key, name, line, col });
        }
    }

    // Build `ShadowsFact` per owned file: every shadow decl whose scope encloses a place in `file`.
    // Only materialize `owned_enclosing_scopes` when at least one shadow decl exists!
    let mut shadows_by_file: BTreeMap<Vec<u8>, BTreeSet<ShadowEntry>> = BTreeMap::new();
    if !shadow_decls.is_empty() {
        let mut owned_enclosing_scopes: HashMap<DeclId, BTreeSet<Vec<u8>>> = HashMap::new();
        for (fid, ctx) in owned_decl_ctxs {
            if let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec) {
                record_enclosing_scopes(ast, ctx, &file, &mut owned_enclosing_scopes);
            }
        }
        for (scope_primary, ident, scope_kind) in shadow_decls {
            if let Some(files) = owned_enclosing_scopes.get(&scope_primary) {
                for file in files {
                    shadows_by_file
                        .entry(file.clone())
                        .or_default()
                        .insert(ShadowEntry { ident: ident.clone(), scope_kind });
                }
            }
        }
    }

    let names = names_by_file
        .into_iter()
        .filter_map(|(file, acc)| {
            let written: Vec<WrittenIdent> = acc
                .written
                .into_iter()
                .map(|(ident, ctxs)| WrittenIdent { ident, contexts: ctxs.into_iter().collect() })
                .collect();
            let dest_decls: Vec<DestDecl> = acc.dest_decls.into_iter().collect();
            let dest_closures: Vec<DestClosureEdge> = acc.dest_closures.into_iter().collect();
            if written.is_empty() && dest_decls.is_empty() && dest_closures.is_empty() {
                None
            } else {
                Some((file, NamesFact { written, dest_decls, dest_closures }))
            }
        })
        .collect();

    let root_entities = root_by_file
        .into_iter()
        .filter_map(|(file, acc)| {
            let entities: Vec<RootEntityEntry> = acc.entities.into_values().collect();
            let dest_chain_writes: Vec<DestChainWrite> =
                acc.dest_chain_writes.into_iter().collect();
            if entities.is_empty() && dest_chain_writes.is_empty() {
                None
            } else {
                Some((file, RootEntitiesFact { entities, dest_chain_writes }))
            }
        })
        .collect();

    let shadows = shadows_by_file
        .into_iter()
        .filter_map(|(file, set)| {
            if set.is_empty() {
                None
            } else {
                Some((file, ShadowsFact { entries: set.into_iter().collect() }))
            }
        })
        .collect();

    let readonly_refs = ro_refs_by_file
        .into_iter()
        .filter_map(|(file, map)| {
            if map.is_empty() {
                None
            } else {
                Some((file, ReadOnlyRefsFact { refs: map.into_values().collect() }))
            }
        })
        .collect();

    let generated = gen_by_file
        .into_iter()
        .map(|(file, acc)| {
            (
                file,
                GeneratedFact {
                    opens_root: acc.opens_root,
                    included_in_root: acc.included_in_root,
                    mentions_root_qualifier: acc.mentions_root_qualifier,
                    referenced_keys: acc.referenced_keys.into_iter().collect(),
                },
            )
        })
        .collect();

    NamesSurveyOutput {
        names,
        root_entities,
        shadows,
        readonly_refs,
        generated,
        dest_closure_idents,
    }
}

pub(super) fn immediate_namespace(ast: &Ast, start: Option<DeclId>) -> Option<DeclId> {
    let mut cur = start;
    for _ in 0..32 {
        let c = cur?;
        match ast.decls.get(c).kind() {
            DeclKind::Namespace => return Some(c),
            DeclKind::LinkageSpec | DeclKind::Export => cur = ast.decls.get(c).ctx(),
            _ => return None,
        }
    }
    None
}

fn classify_dest_decl(ast: &Ast, keys: &mut Keys<'_>, d: DeclId) -> (DestDeclKind, bool) {
    let node = ast.decls.get(d);
    match node.kind() {
        DeclKind::Namespace => {
            let is_inline = ast.decls.namespace(ast.first(d)).is_some_and(NamespaceData::is_inline);
            (DestDeclKind::Namespace, is_inline)
        }
        DeclKind::Function => {
            let e = keys.entity(d);
            match keys.key_id(e) {
                Ok(k) => (DestDeclKind::Function(k), false),
                Err(_) => (DestDeclKind::Other, false),
            }
        }
        DeclKind::FunctionTemplate => {
            let e = keys.entity(d);
            let Ok(k) = keys.key_id(e) else {
                return (DestDeclKind::Other, false);
            };
            if is_greedy_function_template(ast, d) {
                (DestDeclKind::GreedyTemplate(k), false)
            } else {
                (DestDeclKind::Function(k), false)
            }
        }
        _ => (DestDeclKind::Other, false),
    }
}

/// True iff function template `d` has at least one parameter whose type is a
/// bare template type parameter (`T`, `const T &`, `T &&`; `09` §6.2 R6b (ii)).
fn is_greedy_function_template(ast: &Ast, d: DeclId) -> bool {
    let Some(pat) = ast.template_info(d).and_then(|i| i.pattern) else { return false };
    let Some(f) = ast.decls.function(pat) else { return false };
    for p in ast.lists.iter::<DeclId>(f.params) {
        let Some(ty) = ast.decls.get(p).ty() else { continue };
        if is_bare_template_type_param(ast, ty) {
            return true;
        }
    }
    false
}

fn is_bare_template_type_param(ast: &Ast, ty: QualType) -> bool {
    let mut cur = ast.types.canonical(ty);
    for _ in 0..8 {
        match ast.types.view(cur.ty()) {
            TypeView::LValueRef(inner) | TypeView::RValueRef(inner) => {
                cur = ast.types.canonical(inner);
            }
            TypeView::TemplateTypeParm(_) | TypeView::CanonTemplateTypeParm { .. } => return true,
            _ => return false,
        }
    }
    false
}

fn decl_ident_bytes(ast: &Ast, d: DeclId) -> Option<Vec<u8>> {
    let mut s = String::new();
    ast.write_decl_name(d, false, &mut s);
    let b = s.into_bytes();
    if b.is_empty() || b.contains(&0) { None } else { Some(b) }
}

fn transparent_enclosing_scope(ast: &Ast, start: Option<DeclId>) -> Option<DeclId> {
    let mut cur = start;
    for _ in 0..32 {
        let c = cur?;
        match ast.decls.get(c).kind() {
            DeclKind::LinkageSpec | DeclKind::Export => cur = ast.decls.get(c).ctx(),
            _ => return Some(c),
        }
    }
    None
}

fn is_decl_defined(ast: &Ast, d: DeclId, e: DeclId) -> bool {
    if ast.definition(e).is_some()
        || ast.definition(d).is_some()
        || is_var_definition(ast, d)
        || is_var_definition(ast, e)
    {
        return true;
    }
    if let Some(info) = ast.template_info(e)
        && let Some(pat) = info.pattern
        && (ast.definition(pat).is_some() || is_var_definition(ast, pat))
    {
        return true;
    }
    false
}

fn record_enclosing_scopes(
    ast: &Ast,
    start: Option<DeclId>,
    file: &[u8],
    map: &mut HashMap<DeclId, BTreeSet<Vec<u8>>>,
) {
    let mut cur = start;
    for _ in 0..64 {
        let Some(c) = cur else { break };
        if ast.decls.get(c).kind() == DeclKind::TranslationUnit {
            break;
        }
        let primary = ast.primary_context(c);
        let set = map.entry(primary).or_default();
        if !set.contains(file) {
            set.insert(file.to_vec());
        }
        cur = ast.decls.get(c).ctx();
    }
}

fn enclosing_uses_to(ast: &Ast, start: Option<DeclId>, scopes: &HashSet<DeclId>) -> bool {
    if scopes.is_empty() {
        return false;
    }
    let mut cur = start;
    for _ in 0..64 {
        let Some(c) = cur else { break };
        if scopes.contains(&ast.primary_context(c)) {
            return true;
        }
        cur = ast.decls.get(c).ctx();
    }
    false
}

fn classify_shadow_scope(ast: &Ast, scope: DeclId) -> ShadowScopeKind {
    match ast.decls.get(scope).kind() {
        DeclKind::Namespace => ShadowScopeKind::Namespace,
        DeclKind::CXXRecord
        | DeclKind::ClassTemplateSpecialization
        | DeclKind::ClassTemplatePartialSpecialization => ShadowScopeKind::Class,
        k if k.is_function() => ShadowScopeKind::Function,
        _ => ShadowScopeKind::Other,
    }
}

pub(super) fn first_ident_at(sm: &SourceManager, loc: Loc) -> Option<Vec<u8>> {
    if !loc.is_valid() {
        return None;
    }
    let spell = sm.spelling_loc(loc);
    let (file, off) = sm.offset_of(spell)?;
    let text = sm.text(file).as_bytes();
    let start = off as usize;
    if start >= text.len() {
        return None;
    }
    let b0 = text[start];
    if !(b0.is_ascii_alphabetic() || b0 == b'_') {
        return None;
    }
    let mut end = start + 1;
    while end < text.len() && (text[end].is_ascii_alphanumeric() || text[end] == b'_') {
        end += 1;
    }
    Some(text[start..end].to_vec())
}

pub(super) fn loc_line_col(sm: &SourceManager, loc: Loc) -> (u64, u64) {
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    sm.line_col(exp).map_or((1, 1), |lc| (u64::from(lc.line.max(1)), u64::from(lc.col.max(1))))
}
