//! Existing-entity raw fact writer (`FACT_KIND_EXISTING`, WP-144 residents).
//!
//! Records entities already declared under `--to`, split into program-wide
//! (keyed by `KeyId`) and file-local (keyed by `(KeyId, file)`) using
//! `slip_digest::is_program_wide` (the exact WP-144 predicate).

use std::collections::BTreeMap;

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclKind, TemplLinkKind};
use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{ExistingEntry, ExistingFact, MigrateRule};

use super::{enclosing_named_namespace_prefix, file_path_of_loc, is_synthetic_or_invalid};

type EntryMap = BTreeMap<Digest, ExistingEntry>;

pub(super) fn collect(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    keys: &mut Keys<'_>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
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
        let ns_prefix = enclosing_named_namespace_prefix(ast, d);
        if !ns_prefix.starts_with(&rule.to) {
            continue;
        }
        let e = keys.entity(d);
        let Ok(key) = keys.key(e) else { continue };
        if key.kind == KeyKind::Namespace {
            continue;
        }
        let key_id = key.id();
        let Some(file) = file_path_of_loc(sm, ast.decls.get(d).loc(), subject_path) else {
            continue;
        };
        let mut name = slip_digest::display_name(ast, e);
        if name.is_empty() {
            name = format!("{key_id}");
        }
        let entry = ExistingEntry { key: key_id, kind: key.kind, name };
        let buckets = by_file.entry(file).or_default();
        if slip_digest::is_program_wide(ast, d, key.kind) {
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
