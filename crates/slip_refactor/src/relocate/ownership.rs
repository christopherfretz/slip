//! Ownership raw fact writer (`FACT_KIND_OWNERSHIP`, WP-175 decision 3).
//!
//! Reads `Output::made` and `Output::fixed` (`FixedAs::M`) directly from the
//! already-run `slip_digest::Output` (MF2: no second `slip_digest::digest`
//! call), skips `Namespace` / non-unit decls and memoises keys per entity
//! (MF2': linear in namespace openings), computes `(KeyKind, namespace_path)`
//! metadata ONLY for keys present in those lists, and records:
//! - explicit/partial specialisations under `--from` classified by `Keys::owned` (SF1),
//! - written deduction guides under `--from` classified by `Keys::owned` of their
//!   template (S1), and
//! - internal-linkage namespace-scope entities under `--from` (including entities
//!   in unnamed namespaces and read-only files that are in no program-wide list; W3).

use std::collections::{BTreeMap, HashMap, HashSet};

use slip_digest::FixedAs;
use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::linkage::Linkage;
use slip_model::Digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{MigrateRule, OwnershipEntry, OwnershipFact};
use slip_model::transform::is_file_path;

use super::{
    FileCache, NsCache, deduction_guide_template, is_synthetic_or_invalid, namespace_scope_unit,
};

struct EntityMeta {
    kind: KeyKind,
    namespace_path: Vec<Vec<u8>>,
}

#[allow(
    clippy::too_many_lines,
    reason = "merges made/fixed lists, lazy metadata lookup, and template specialisations"
)]
pub(super) fn collect(
    unit: &Unit<'_>,
    digest_out: &slip_digest::Output,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, OwnershipFact> {
    let ast = unit.ast();
    let sm = unit.sm();

    // Collect the exact set of pre-image keys that need (KeyKind, namespace_path) metadata.
    let mut needed_keys: HashSet<Digest> = HashSet::new();
    for m in &digest_out.made {
        if let Some(pre_key) = m.post {
            needed_keys.insert(pre_key);
        }
    }
    for f in &digest_out.fixed {
        if f.as_ == FixedAs::M {
            needed_keys.insert(f.key);
        }
    }

    // Single fast pass over AST declarations filtered in O(1) by `ns_cache.under_from`:
    // - Skip `Namespace` and non-entity decl kinds (MF2': avoids O(openings^2) re-keying).
    // - Memoise `(Digest, KeyKind)` per entity `DeclId` (MF2').
    // - Resolve metadata ONLY for keys in `needed_keys`.
    // - Collect explicit/partial specialisations (SF1), written deduction guides (S1),
    //   and internal-linkage namespace-scope entities (W3, e.g. read-only unnamed-ns entities).
    let mut meta: HashMap<Digest, EntityMeta> = HashMap::with_capacity(needed_keys.len());
    let mut keyed: HashMap<DeclId, Option<(Digest, KeyKind)>> = HashMap::new();
    let mut extra_entries: Vec<(Vec<u8>, OwnershipEntry)> = Vec::new();
    let mut seen_extra: HashSet<Digest> = HashSet::new();

    for d in ast.decls.ids() {
        let kind = ast.decls.get(d).kind();
        if matches!(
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
        ) || is_synthetic_or_invalid(ast, d)
        {
            continue;
        }
        if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
            continue;
        }
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        let is_spec = matches!(
            ast.templ_link(d).get(),
            Some((TemplLinkKind::Specialization | TemplLinkKind::PartialSpecialization, _))
        );
        let guide_template = deduction_guide_template(ast, d);
        let is_guide = guide_template.is_some();
        let e = keys.entity(d);
        let is_internal_unit = (ast.in_anonymous_namespace(e)
            || ast.linkage(e) == Linkage::Internal)
            && namespace_scope_unit(ast, keys, d) == e;

        if meta.len() >= needed_keys.len() && !is_spec && !is_guide && !is_internal_unit {
            continue;
        }
        let Some((id, key_kind)) =
            *keyed.entry(e).or_insert_with(|| keys.key(e).ok().map(|k| (k.id(), k.kind)))
        else {
            continue;
        };
        if needed_keys.contains(&id) && !meta.contains_key(&id) {
            let ns =
                ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
            let ns = if ns.is_empty() { rule.from.clone() } else { ns };
            meta.insert(id, EntityMeta { kind: key_kind, namespace_path: ns });
        }
        // SF1 / S1 / W3: record written specialisations, written deduction guides (classified by
        // `Keys::owned` of the template they guide), and internal-linkage namespace-scope units
        // (including read-only entities in unnamed namespaces that appear in no program-wide list).
        if (is_spec || is_guide || (is_internal_unit && !needed_keys.contains(&id)))
            && seen_extra.insert(id)
            && let Some((file, _)) = file_cache.loc_file(sm, ast.decls.get(d).loc())
        {
            let dependency = !keys.owned(e) || guide_template.is_some_and(|t| !keys.owned(t));
            let ns =
                ns_cache.canonical_path(ast, e).unwrap_or_else(|| ns_cache.path_with_anon(ast, e));
            let ns = if ns.is_empty() { rule.from.clone() } else { ns };
            let mut name = slip_digest::display_name(ast, e);
            if name.is_empty() {
                name = format!("{id}");
            }
            extra_entries.push((
                file,
                OwnershipEntry { key: id, kind: key_kind, dependency, name, namespace_path: ns },
            ));
        }
    }

    let fallback_file = unit.main_file().and_then(|f| file_cache.path(f).map(<[u8]>::to_vec));

    // Map: file -> (pre_image_key -> OwnershipEntry).
    let mut by_file: BTreeMap<Vec<u8>, BTreeMap<Digest, OwnershipEntry>> = BTreeMap::new();

    for m in &digest_out.made {
        let Some(pre_key) = m.post else { continue };
        let file = if is_file_path(&m.file) {
            m.file.clone()
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let (kind, namespace_path) = meta.get(&pre_key).map_or_else(
            || (KeyKind::Class, rule.from.clone()),
            |em| (em.kind, em.namespace_path.clone()),
        );
        let name = if m.name.is_empty() { format!("{pre_key}") } else { m.name.clone() };
        by_file.entry(file).or_default().entry(pre_key).or_insert(OwnershipEntry {
            key: pre_key,
            kind,
            dependency: false,
            name,
            namespace_path,
        });
    }

    for f in &digest_out.fixed {
        if f.as_ != FixedAs::M {
            continue;
        }
        let pre_key = f.key;
        let file = if is_file_path(&f.file) {
            f.file.clone()
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let (kind, namespace_path) = meta.get(&pre_key).map_or_else(
            || (KeyKind::Class, rule.from.clone()),
            |em| (em.kind, em.namespace_path.clone()),
        );
        let name = if f.name.is_empty() { format!("{pre_key}") } else { f.name.clone() };
        by_file
            .entry(file)
            .or_default()
            .entry(pre_key)
            .and_modify(|e| {
                e.dependency = true;
                if name < e.name {
                    e.name.clone_from(&name);
                }
            })
            .or_insert(OwnershipEntry {
                key: pre_key,
                kind,
                dependency: true,
                name,
                namespace_path,
            });
    }

    for (file, ent) in extra_entries {
        by_file
            .entry(file)
            .or_default()
            .entry(ent.key)
            .and_modify(|cur| {
                cur.dependency |= ent.dependency;
                if ent.name < cur.name {
                    cur.name.clone_from(&ent.name);
                }
            })
            .or_insert(ent);
    }

    let mut result = BTreeMap::new();
    for (file, entries) in by_file {
        if !entries.is_empty() {
            result.insert(file, OwnershipFact { entities: entries.into_values().collect() });
        }
    }
    result
}
