//! Existing-entity raw fact writer (`FACT_KIND_EXISTING`, WP-144 residents).
//!
//! Records **owned** entities already declared under `--to` (`09` §2, MF3),
//! split into program-wide (keyed by `KeyId`) and file-local (keyed by
//! `(KeyId, file)`) using `Keys::is_program_wide` (evaluated on
//! `Walk::representative(e)`, the exact WP-144 predicate).

use std::collections::BTreeMap;

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_model::Digest;
use slip_model::keys::{Key, KeyKind, Parent};
use slip_model::migrate::{ExistingEntry, ExistingFact, MigrateRule};
use slip_model::transform::FileClass;

use super::{FileCache, NsCache, is_synthetic_or_invalid};

type EntryMap = BTreeMap<Digest, ExistingEntry>;

/// Whether `key` (the key of entity `e`) has for parent the key of the
/// namespace that is `e`'s semantic parent (`Keys::key`: a key's `parent` is
/// the key of the enclosing entity).
fn keyed_in_namespace(ast: &Ast, keys: &mut Keys<'_>, e: DeclId, key: &Key) -> bool {
    let Parent::Unit(pid) = key.parent else { return false };
    let Some(p) = ast.semantic_parent(e) else { return false };
    if ast.decls.get(p).kind() != DeclKind::Namespace {
        return false;
    }
    let ns = keys.entity(p);
    keys.key(ns).is_ok_and(|k| k.kind == KeyKind::Namespace && k.id() == pid)
}

pub(super) fn collect(
    unit: &Unit<'_>,
    _rule: &MigrateRule,
    keys: &mut Keys<'_>,
    ns_cache: &mut NsCache<'_>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, ExistingFact> {
    let ast = unit.ast();
    let sm = unit.sm();
    // file -> (program_wide_map, local_map)
    let mut by_file: BTreeMap<Vec<u8>, (EntryMap, EntryMap)> = BTreeMap::new();

    for d in ast.decls.ids() {
        if is_synthetic_or_invalid(ast, d) {
            continue;
        }
        if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
            continue;
        }
        if ast.decls.get(d).kind() == DeclKind::Namespace {
            continue;
        }
        if !ns_cache.under_to(ast, d) {
            continue;
        }
        // MF3: residents must be owned (`09` §2) — reject declarations in read-only files
        // and any entity `verify.md` §2.1 classifies as a dependency entity.
        let Some((file, class)) = file_cache.loc_file(sm, ast.decls.get(d).loc()) else {
            continue;
        };
        if class == FileClass::ReadOnly {
            continue;
        }
        let e = keys.entity(d);
        if !keys.owned(e) {
            continue;
        }
        let Ok(key) = keys.key(e) else { continue };
        if key.kind == KeyKind::Namespace {
            continue;
        }
        // WP-197: a resident is what `Declared.existing` lists and `slip
        // declare`'s `existing` line accepts (`spec/verify.md` §2.3): an entity
        // keyed directly under a namespace. A class member (it follows its
        // class), a specialisation (keyed under its template), a friend keyed
        // in its class and a C-linkage entity are not.
        if !keyed_in_namespace(ast, keys, e, &key) {
            continue;
        }
        let key_id = key.id();
        let mut name = slip_digest::display_name(ast, e);
        if name.is_empty() {
            name = format!("{key_id}");
        }
        let entry = ExistingEntry { key: key_id, kind: key.kind, name };
        let buckets = by_file.entry(file).or_default();
        // Evaluate `is_program_wide` on `Walk::representative(e)` via `Keys::is_program_wide`.
        if keys.is_program_wide(e, key.kind) {
            buckets.0.entry(key_id).or_insert(entry);
        } else {
            buckets.1.entry(key_id).or_insert(entry);
        }
    }

    let mut out = BTreeMap::new();
    for (file, (pub_map, mut local_map)) in by_file {
        for k in pub_map.keys() {
            local_map.remove(k);
        }
        if !pub_map.is_empty() || !local_map.is_empty() {
            out.insert(
                file,
                ExistingFact {
                    program_wide: pub_map.into_values().collect(),
                    local: local_map.into_values().collect(),
                },
            );
        }
    }
    out
}
