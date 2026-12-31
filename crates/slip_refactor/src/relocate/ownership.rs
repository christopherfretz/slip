//! Ownership raw fact writer (`FACT_KIND_OWNERSHIP`, WP-175 decision 3, WP-222 FR1).
//!
//! Reads `Output::made` and `Output::fixed` (`FixedAs::M`) directly from the
//! already-run `slip_digest::Output` (MF2: no second `slip_digest::digest`
//! call), resolves each entry directly from its carried `entity: DeclId` via
//! the pre-image `Keys` (WP-222 FR1: no re-keying under rules, no location/name
//! heuristics, fail closed with `unit_unknown: ownership_unkeyed` when an entity
//! has no pre-image key), and records:
//! - explicit/partial specialisations under `--from` classified by `Keys::owned` (SF1),
//! - written deduction guides under `--from` classified by `Keys::owned` of their
//!   template (S1), and
//! - internal-linkage namespace-scope entities under `--from` (including entities
//!   in unnamed namespaces and read-only files that are in no program-wide list; W3), and
//! - owned namespace-scope units under `--from` in no program-wide list (a namespace
//!   alias, a using-declaration, a function of C language linkage; WP-193 SF-D1).

use std::collections::{BTreeMap, HashSet};

use slip_digest::FixedAs;
use slip_digest::query::{Keys, is_made_guide};
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::templates::SpecKind;
use slip_kiln::kiln::source::SourceManager;
use slip_model::Digest;
use slip_model::migrate::{MigrateRule, OwnershipEntry, OwnershipFact};
use slip_model::transform::{FileClass, is_file_path};

use super::holder::{HolderCache, unit_or_closure};
use super::{
    FileCache, FriendTies, NsCache, deduction_guide_template, is_internal_linkage,
    is_synthetic_or_invalid, namespace_scope_unit, unit_key,
};

#[derive(Default)]
struct PerFileOwnership {
    entities: BTreeMap<Digest, OwnershipEntry>,
    local: BTreeMap<Digest, OwnershipEntry>,
}

/// Named extract-error prefix when a `made` or `fixed` (`FixedAs::M`) entity
/// carried by `slip_digest::Output` has no pre-image key (WP-222 FR1 F2).
pub(super) const OWNERSHIP_UNKEYED: &str = "unit_unknown: ownership_unkeyed";

/// Output of [`collect`]: per-file ownership facts plus the N4 counter of
/// declarations in unlisted files that could not be keyed.
pub(super) struct Collected {
    pub(super) rows: BTreeMap<Vec<u8>, OwnershipFact>,
    pub(super) unlisted_unkeyed: u64,
}

#[allow(
    clippy::too_many_lines,
    reason = "merges made/fixed lists with template specialisations, guides, and internal units"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    digest_out: &slip_digest::Output,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> Result<Collected, String> {
    let ast = unit.ast();
    let sm = unit.sm();

    // Single fast pass over AST declarations filtered in O(1) by `ns_cache.under_from`:
    // - Skip `Namespace` and non-entity decl kinds (MF2': avoids O(openings^2) re-keying).
    // - Record `unlisted_decls` for any declaration under `--from` in a file covered by
    //   neither `--owned` nor `--readonly` (OWN-G2), so unlisted declaring
    //   files are never hidden when another read-only file declared the same entity first.
    // - Collect candidate explicit/partial specialisations (SF1), written deduction
    //   guides (S1), internal-linkage namespace-scope entities (W3 & MF-B), and owned
    //   plain units (SF-D1) to merge after `made`/`fixed`.
    let mut holders = HolderCache::default();
    let mut extra_candidates: Vec<(DeclId, DeclId, bool, Option<DeclId>)> = Vec::new();
    let mut seen_extra: HashSet<DeclId> = HashSet::new();
    let mut unlisted_decls: Vec<(slip_kiln::kiln::source::FileId, DeclId, DeclId)> = Vec::new();
    let mut seen_unlisted: HashSet<(slip_kiln::kiln::source::FileId, DeclId)> = HashSet::new();

    for d in ast.decls.ids() {
        let kind = ast.decls.get(d).kind();
        // Using-shadows and content-keyed units (`UsingDirective`, `StaticAssert`,
        // `FileScopeAsm`, `ConstevalBlock`, `UsingEnum`) have no ownership row of their own.
        if slip_digest::query::no_ownership_row(kind) {
            continue;
        }
        if matches!(
            kind,
            DeclKind::Namespace
                | DeclKind::Field
                | DeclKind::ParmVar
                | DeclKind::TemplateTypeParm
                | DeclKind::NonTypeTemplateParm
                | DeclKind::TemplateTemplateParm
                | DeclKind::AccessSpec
                | DeclKind::LinkageSpec
        ) || is_skipped_row(ast, kind, d)
        {
            continue;
        }
        if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
            continue;
        }
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        let e = keys.entity(d);
        if let Some((fid, FileClass::ReadOnly)) =
            file_cache.expansion_class(sm, ast.decls.get(d).loc())
            && !file_cache.is_listed(fid)
            && seen_unlisted.insert((fid, e))
        {
            unlisted_decls.push((fid, d, e));
        }
        let is_spec =
            ast.spec_info(d).is_some_and(|(_, si)| si.kind == SpecKind::ExplicitSpecialization)
                || ast.partial_spec_info(d).is_some();
        let guide_template = deduction_guide_template(ast, d);
        let is_guide = guide_template.is_some();
        // WP-232: an internal-linkage namespace-scope anonymous union's `IndirectField`
        // (e.g. `namespace { union { T s2; int k2; }; }`) is not listed in `made`/`fixed`
        // (it is TU-local) and its `namespace_scope_unit` is the anonymous union record,
        // not itself; record it in `local` with `is_unit = false, unit = Some(union_key)`
        // just as `made` records external-linkage `static union` `IndirectField`s in
        // `entities`, so SF-I2 keeps it whenever its union stays.
        let is_ns_indirect_field = kind == DeclKind::IndirectField
            && ast.decls.get(d).ctx().is_some_and(|c| {
                matches!(
                    ast.decls.get(c).kind(),
                    DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export
                )
            });
        let is_internal_unit = is_internal_linkage(ast, e)
            && (namespace_scope_unit(ast, keys, d) == e || is_ns_indirect_field);
        // SF-D1 (WP-193 FR4): an owned namespace-scope unit the digest lists in neither
        // `made` nor `fixed` (a namespace alias, a using-declaration, a function of C
        // language linkage, whose keys no rule changes) can still be a mover a pin names:
        // record it under its name, so the policy resolver finds `stay <pin>`. Only an
        // owned one: a dependency's is never a pinned mover, and recording it would add
        // an S1 stay no rule asked for.
        let is_plain_unit = d == e
            && !is_spec
            && !is_guide
            && !is_internal_unit
            && keys.owned(e)
            && namespace_scope_unit(ast, keys, d) == e;
        if !is_spec && !is_guide && !is_internal_unit && !is_plain_unit {
            continue;
        }
        if !seen_extra.insert(e) {
            continue;
        }
        extra_candidates.push((d, e, is_spec, guide_template));
    }

    let fallback_file = unit.main_file().and_then(|f| file_cache.path(f).map(<[u8]>::to_vec));

    // Map: file -> (program-wide entries, file-local internal-linkage entries).
    let mut by_file: BTreeMap<Vec<u8>, PerFileOwnership> = BTreeMap::new();
    let mut program_wide_keys: HashSet<Digest> = HashSet::new();

    for m in &digest_out.made {
        let file = if is_file_path(&m.file) {
            m.file.clone()
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let e = keys.entity(m.entity);
        let key = keys.key(e).map_err(|why| {
            let name = if m.name.is_empty() {
                slip_digest::display_name(ast, e)
            } else {
                m.name.clone()
            };
            format!(
                "{OWNERSHIP_UNKEYED}: made entity {name} at {}:{}:{} has no pre-image key ({why:?})",
                String::from_utf8_lossy(&file),
                m.line,
                m.column,
            )
        })?;
        let pre_key = key.id();
        let kind = key.kind;
        let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
        let namespace_path = if ns.is_empty() { rule.from.clone() } else { ns };
        let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, &mut holders, e, e);
        let designator = keys.designator(e);
        let name = if m.name.is_empty() { format!("{pre_key}") } else { m.name.clone() };
        program_wide_keys.insert(pre_key);
        by_file.entry(file).or_default().entities.entry(pre_key).or_insert(OwnershipEntry {
            key: pre_key,
            kind,
            dependency: false,
            is_unit,
            unit: unit_of,
            designator,
            designator_known: true,
            name,
            namespace_path,
        });
    }

    for f in &digest_out.fixed {
        if f.as_ != FixedAs::M {
            continue;
        }
        let file = if is_file_path(&f.file) {
            f.file.clone()
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let e = keys.entity(f.entity);
        let key = keys.key(e).map_err(|why| {
            let name = if f.name.is_empty() {
                slip_digest::display_name(ast, e)
            } else {
                f.name.clone()
            };
            format!(
                "{OWNERSHIP_UNKEYED}: fixed entity {name} at {}:{}:{} has no pre-image key ({why:?})",
                String::from_utf8_lossy(&file),
                f.line,
                f.column,
            )
        })?;
        let pre_key = key.id();
        let kind = key.kind;
        let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
        let namespace_path = if ns.is_empty() { rule.from.clone() } else { ns };
        let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, &mut holders, e, e);
        let designator = keys.designator(e);
        let name = if f.name.is_empty() { format!("{pre_key}") } else { f.name.clone() };
        program_wide_keys.insert(pre_key);
        by_file
            .entry(file)
            .or_default()
            .entities
            .entry(pre_key)
            .and_modify(|cur| {
                cur.dependency = true;
                if name < cur.name {
                    cur.name.clone_from(&name);
                    if designator.is_some() {
                        cur.designator.clone_from(&designator);
                    }
                } else if cur.designator.is_none() && designator.is_some() {
                    cur.designator.clone_from(&designator);
                }
            })
            .or_insert(OwnershipEntry {
                key: pre_key,
                kind,
                dependency: true,
                is_unit,
                unit: unit_of,
                designator,
                designator_known: true,
                name,
                namespace_path,
            });
    }

    let mut extra_public: Vec<(Vec<u8>, OwnershipEntry)> = Vec::new();
    let mut extra_local: Vec<(Vec<u8>, OwnershipEntry)> = Vec::new();

    for (d, e, is_spec, guide_template) in extra_candidates {
        let is_guide = guide_template.is_some();
        let Ok(key) = keys.key(e) else { continue };
        let (id, key_kind) = (key.id(), key.kind);
        if !is_spec && !is_guide && program_wide_keys.contains(&id) {
            continue;
        }
        // P-b SF-1 (`spec/model.md` §3.1, one function): a TU-local entity's file is the
        // one `unit_id_of` scopes its unit id by (the file of its first declaration in
        // this TU), so the fold's `local_unit_key(KeyId, file)` over this blob's file is
        // that unit id; no file of its own is worked out here. A program-wide one is filed
        // where `d` is written.
        let Ok((_, local_file)) = keys.unit_id_and_file(e) else { continue };
        let file = match &local_file {
            Some(f) => Some(f.clone()),
            None => file_cache.expansion_file(sm, ast.decls.get(d).loc()).map(|(f, _)| f),
        };
        if let Some(file) = file {
            let dependency = !keys.owned(e) || guide_template.is_some_and(|t| !keys.owned(t));
            let ns =
                ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
            let ns = if ns.is_empty() { rule.from.clone() } else { ns };
            let mut name = slip_digest::display_name(ast, e);
            if name.is_empty() {
                name = format!("{id}");
            }
            let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, &mut holders, d, e);
            let designator = keys.designator(e);
            let entry = OwnershipEntry {
                key: id,
                kind: key_kind,
                dependency,
                is_unit,
                unit: unit_of,
                designator,
                designator_known: true,
                name,
                namespace_path: ns,
            };
            if local_file.is_some() {
                extra_local.push((file, entry));
            } else {
                extra_public.push((file, entry));
            }
        }
    }

    for (file, ent) in extra_public {
        by_file
            .entry(file)
            .or_default()
            .entities
            .entry(ent.key)
            .and_modify(|cur| {
                cur.dependency |= ent.dependency;
                cur.is_unit |= ent.is_unit;
                cur.unit = if cur.is_unit { None } else { cur.unit.or(ent.unit) };
                if ent.name < cur.name {
                    cur.name.clone_from(&ent.name);
                    if ent.designator.is_some() {
                        cur.designator.clone_from(&ent.designator);
                    }
                } else if cur.designator.is_none() && ent.designator.is_some() {
                    cur.designator.clone_from(&ent.designator);
                }
            })
            .or_insert(ent);
    }

    for (file, ent) in extra_local {
        let bucket = by_file.entry(file).or_default();
        if bucket.entities.contains_key(&ent.key) {
            continue;
        }
        bucket
            .local
            .entry(ent.key)
            .and_modify(|cur| {
                cur.dependency |= ent.dependency;
                cur.is_unit |= ent.is_unit;
                cur.unit = if cur.is_unit { None } else { cur.unit.or(ent.unit) };
                if ent.name < cur.name {
                    cur.name.clone_from(&ent.name);
                    if ent.designator.is_some() {
                        cur.designator.clone_from(&ent.designator);
                    }
                } else if cur.designator.is_none() && ent.designator.is_some() {
                    cur.designator.clone_from(&ent.designator);
                }
            })
            .or_insert(ent);
    }

    // OWN-G2: ensure every unlisted file declaring a keyed entity under `--from` carries
    // an `OwnershipFact` entry even when another read-only file declared the same entity
    // earlier (`first_read_only` filed `fixed(M)` there) or the entity is not in `fixed(M)`
    // (e.g. a namespace alias, using-declaration, or `extern "C"` function).
    // N4: count declarations in unlisted files that cannot be keyed instead of dropping
    // them silently.
    let mut unlisted_unkeyed: u64 = 0;
    for (fid, d, e) in unlisted_decls {
        let Some(file) = file_cache.path(fid).map(<[u8]>::to_vec) else { continue };
        let Ok(key) = keys.key(e) else {
            unlisted_unkeyed = unlisted_unkeyed.saturating_add(1);
            continue;
        };
        let (id, key_kind) = (key.id(), key.kind);
        let Ok((_, local_file)) = keys.unit_id_and_file(e) else {
            unlisted_unkeyed = unlisted_unkeyed.saturating_add(1);
            continue;
        };
        let bucket = by_file.entry(file).or_default();
        if bucket.entities.contains_key(&id) || bucket.local.contains_key(&id) {
            continue;
        }
        let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
        let ns = if ns.is_empty() { rule.from.clone() } else { ns };
        let mut name = slip_digest::display_name(ast, e);
        if name.is_empty() {
            name = format!("{id}");
        }
        let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, &mut holders, d, e);
        let designator = keys.designator(e);
        let entry = OwnershipEntry {
            key: id,
            kind: key_kind,
            dependency: true,
            is_unit,
            unit: unit_of,
            designator,
            designator_known: true,
            name,
            namespace_path: ns,
        };
        if local_file.is_some() {
            bucket.local.insert(id, entry);
        } else {
            bucket.entities.insert(id, entry);
        }
    }

    let mut result = BTreeMap::new();
    for (file, acc) in by_file {
        if !acc.entities.is_empty() || !acc.local.is_empty() {
            result.insert(
                file,
                OwnershipFact {
                    entities: acc.entities.into_values().collect(),
                    local: acc.local.into_values().collect(),
                },
            );
        }
    }
    Ok(Collected { rows: result, unlisted_unkeyed })
}

/// Give friend link ends and written members an ownership entry when the digest
/// does not list them. This includes a hidden friend in a class template's pattern
/// (WP-192 C2). The entry is a dependency iff the entity is not owned (`Keys::owned`)
/// and is filed under the dependency or owned file where it is declared.
#[allow(clippy::too_many_arguments)]
pub(super) fn add_link_endpoints(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
    ties: &FriendTies,
    rows: &mut BTreeMap<Vec<u8>, OwnershipFact>,
) {
    if ties.endpoints.is_empty() {
        return;
    }
    let ast = unit.ast();
    let sm = unit.sm();
    let present: HashSet<Digest> =
        rows.values().flat_map(|fact| fact.entities.iter().map(|e| e.key)).collect();
    let mut holders = HolderCache::default();
    let mut added: BTreeMap<Vec<u8>, Vec<OwnershipEntry>> = BTreeMap::new();
    for (&tie_key, &e) in &ties.endpoints {
        // A TU-local unit is in `local` already (W3 lists every one under `--from`, a
        // pattern's friend included); were one missing, WA3 would fail the fold closed.
        if present.contains(&tie_key) || is_internal_linkage(ast, e) || !ns_cache.under_from(ast, e)
        {
            continue;
        }
        let Ok(key) = keys.key(e) else { continue };
        let (id, kind) = (key.id(), key.kind);
        // The entry must name the key the link carries.
        if id != tie_key {
            continue;
        }
        let Some((file, _)) = file_cache.expansion_file(sm, ast.decls.get(e).loc()) else {
            continue;
        };
        let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
        let ns = if ns.is_empty() { rule.from.clone() } else { ns };
        let mut name = slip_digest::display_name(ast, e);
        if name.is_empty() {
            name = format!("{id}");
        }
        let (is_unit, unit_of) = unit_of(ast, sm, keys, file_cache, &mut holders, e, e);
        let designator = keys.designator(e);
        let dependency = !keys.owned(e);
        let entry = OwnershipEntry {
            key: id,
            kind,
            dependency,
            is_unit,
            unit: unit_of,
            designator,
            designator_known: true,
            name,
            namespace_path: ns,
        };
        added.entry(file).or_default().push(entry);
    }
    for (file, entries) in added {
        let fact = rows
            .entry(file)
            .or_insert_with(|| OwnershipFact { entities: Vec::new(), local: Vec::new() });
        fact.entities.extend(entries);
        fact.entities.sort_by_key(|e| e.key);
    }
}

/// SF-I2 (FR9): whether `e` (seen at declaration `d`) is its own namespace-scope unit,
/// and, when it is not, the fold key of the unit whose text writes it (`None` when that
/// unit has no key or no file: the policy then cannot name the entity through it, and
/// says so). For a member of a class local to a lambda that is the declaration that holds
/// the lambda (WP-569), so a policy entry that covers the member reaches it.
fn unit_of(
    ast: &Ast,
    sm: &SourceManager,
    keys: &mut Keys<'_>,
    file_cache: &mut FileCache<'_>,
    holders: &mut HolderCache,
    d: DeclId,
    e: DeclId,
) -> (bool, Option<Digest>) {
    // WP-993: a deduction guide that the front end made has no text, so no members fact
    // holds it. It goes where the template goes that it deduces, by the front end's name
    // of the guide.
    let guided = if is_made_guide(ast, d) { deduction_guide_template(ast, d) } else { None };
    let u = unit_or_closure(ast, keys, holders, guided.unwrap_or(d));
    if u == e {
        return (true, None);
    }
    (false, unit_key(ast, sm, keys, file_cache, u))
}

/// A synthetic or invalid declaration has no row of its own, except (SF-H1, FR8) an
/// anonymous union's member (`IndirectField`): Kiln marks it implicit, but the digest
/// lists it, and its metadata says it is no unit of its own (its unit is the union's).
fn is_skipped_row(ast: &Ast, kind: DeclKind, d: DeclId) -> bool {
    if kind == DeclKind::IndirectField {
        return ast.decls.get(d).has(DeclFlags::INVALID);
    }
    is_synthetic_or_invalid(ast, d)
}
