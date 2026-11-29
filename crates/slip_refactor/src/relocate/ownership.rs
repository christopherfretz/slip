//! Ownership raw fact writer (`FACT_KIND_OWNERSHIP`, WP-175 decision 3).
//!
//! Reads `Output::made` and `Output::fixed` (`FixedAs::M`) directly from the
//! already-run `slip_digest::Output` (MF2: no second `slip_digest::digest`
//! call), computes `(KeyKind, namespace_path)` metadata ONLY for keys present
//! in those lists (MF2), and records explicit/partial specialisations under
//! `--from` using `Keys::owned` (`spec/verify.md` §2.1 bullet 2) so an owned
//! `template<> struct Tr<Mine>` of a dependency template is recorded as a
//! dependency entity (SF1: S1, never in `kept`).

use std::collections::{BTreeMap, HashMap, HashSet};

use slip_digest::FixedAs;
use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::TemplLinkKind;
use slip_model::Digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{MigrateRule, OwnershipEntry, OwnershipFact};
use slip_model::transform::is_file_path;

use super::{FileCache, NsCache, is_synthetic_or_invalid};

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
    // 1. Resolve metadata ONLY for keys in `needed_keys` (never keying unrelated headers).
    // 2. Collect explicit/partial specialisations under `--from` (whose Key.parent is
    //    their primary template rather than a namespace, so `own_lists` omits them)
    //    classified by the trusted base's `Keys::owned` (SF1).
    let mut meta: HashMap<Digest, EntityMeta> = HashMap::with_capacity(needed_keys.len());
    let mut spec_entries: Vec<(Vec<u8>, OwnershipEntry)> = Vec::new();
    let mut seen_specs: HashSet<Digest> = HashSet::new();

    for d in ast.decls.ids() {
        if !ns_cache.under_from(ast, d) {
            continue;
        }
        let is_spec = matches!(
            ast.templ_link(d).get(),
            Some((TemplLinkKind::Specialization | TemplLinkKind::PartialSpecialization, _))
        );
        if needed_keys.is_empty() && !is_spec {
            continue;
        }
        let e = keys.entity(d);
        if let Ok(key) = keys.key(e) {
            let id = key.id();
            if needed_keys.contains(&id) && !meta.contains_key(&id) {
                let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| rule.from.clone());
                meta.insert(id, EntityMeta { kind: key.kind, namespace_path: ns });
            }
            // SF1: record written explicit/partial specialisations under `--from` with their
            // exact `verify.md` §2.1 ownership so specialisations of a dependency template
            // are marked `dependency: true` (S1) and never enter `kept`.
            if is_spec
                && !is_synthetic_or_invalid(ast, d)
                && seen_specs.insert(id)
                && let Some((file, _)) = file_cache.loc_file(sm, ast.decls.get(d).loc())
            {
                let dependency = !keys.owned(e);
                let ns = ns_cache.canonical_path(ast, e).unwrap_or_else(|| rule.from.clone());
                let mut name = slip_digest::display_name(ast, e);
                if name.is_empty() {
                    name = format!("{id}");
                }
                spec_entries.push((
                    file,
                    OwnershipEntry {
                        key: id,
                        kind: key.kind,
                        dependency,
                        name,
                        namespace_path: ns,
                    },
                ));
            }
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

    for (file, ent) in spec_entries {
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
