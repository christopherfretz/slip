//! Existing-entity raw fact writer (`FACT_KIND_EXISTING`, WP-144 residents).
//!
//! Records **owned** entities already declared under `--to` (`09` §2, MF3),
//! split into program-wide (keyed by `KeyId`) and file-local (keyed by
//! `(KeyId, file)`) using `Keys::is_program_wide` (evaluated on
//! `Walk::representative(e)`, the exact WP-144 predicate).

use std::collections::BTreeMap;

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_model::Digest;
use slip_model::migrate::{ExistingEntry, ExistingFact, MigrateRule};
use slip_model::transform::FileClass;

use super::{FileCache, NsCache};

type EntryMap = BTreeMap<Digest, ExistingEntry>;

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
        // Implicit declarations can be independent digest units, e.g.
        // each shadow introduced by a written using-declaration.
        let node = ast.decls.get(d);
        if node.has(DeclFlags::INVALID) || node.kind() == DeclKind::Namespace {
            continue;
        }
        if !ns_cache.under_to(ast, d) {
            continue;
        }
        // MF3: residents must be owned (`09` §2) — reject declarations in read-only files
        // and any entity `verify.md` §2.1 classifies as a dependency entity.
        let Some((file, class)) = file_cache.expansion_file(sm, node.loc()) else {
            continue;
        };
        if class == FileClass::ReadOnly {
            continue;
        }
        let e = keys.entity(d);
        if let Some(path) = std::env::var_os("SLIP_RES_LOG") {
            let own = keys.owned(e);
            let key = keys.resident_key(e).map_or(String::new(), |(k, _)| format!("{k}"));
            let line = format!(
                "{}\towned={own}\tdef={}\t{:?}\t{}\t{key}\n",
                String::from_utf8_lossy(&file),
                node.misc().is_definition(),
                node.kind(),
                slip_digest::display_name(ast, e),
            );
            use std::io::Write as _;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = f.write_all(line.as_bytes());
            }
        }
        if !keys.owned(e) {
            continue;
        }
        let Some((key_id, kind)) = keys.resident_key(e) else { continue };
        let mut name = slip_digest::display_name(ast, e);
        if name.is_empty() {
            name = format!("{key_id}");
        }
        let entry = ExistingEntry { key: key_id, kind, name };
        let buckets = by_file.entry(file).or_default();
        // Evaluate `is_program_wide` on `Walk::representative(e)` via `Keys::is_program_wide`.
        if keys.is_program_wide(e, kind) {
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
