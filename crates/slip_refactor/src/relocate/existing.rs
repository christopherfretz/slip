//! Existing-entity raw fact writer (`FACT_KIND_EXISTING`, WP-144 residents).
//!
//! Records **owned** entities already declared under `--to` (`09` §2, MF3),
//! split into program-wide (keyed by `KeyId`) and file-local (keyed by
//! `(KeyId, file)`) using `Keys::is_program_wide` (evaluated on
//! `Walk::representative(e)`, the exact WP-144 predicate).
//!
//! An entry says whether the file defines the entity or only declares it (WP-805).

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind, Defaulted};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_model::Digest;
use slip_model::migrate::{ExistingEntry, ExistingFact, MigrateRule};
use slip_model::transform::FileClass;

use super::defined::is_var_definition;
use super::{FileCache, NsCache};

type EntryMap = BTreeMap<Digest, ExistingEntry>;

/// Whether `d` declares its entity and does not define it: a class or enumeration
/// without its body, a function without one, an `extern` variable, and a template of
/// one of these. A declaration of any other kind (an alias, a using-declaration, a
/// concept) is all there is of its entity, so it counts as the definition.
///
/// A deleted function and one defaulted here have no body, and are definitions
/// ([dcl.fct.def.delete], [dcl.fct.def.default]).
fn only_declares(ast: &Ast, d: DeclId) -> bool {
    let d = ast.template_info(d).and_then(|t| t.pattern).unwrap_or(d);
    if let Some(f) = ast.decls.function(d) {
        return ast.definition(d) != Some(d)
            && !f.spec.is_deleted()
            && f.spec.defaulted() == Defaulted::No;
    }
    if ast.decls.var(d).is_some() {
        return !is_var_definition(ast, d);
    }
    let kind = ast.decls.get(d).kind();
    (ast.decls.record(d).is_some() || kind == DeclKind::Enum) && ast.definition(d) != Some(d)
}

/// Adds one declaration's entry: the entity is only declared here if every declaration
/// of it is.
fn add(map: &mut EntryMap, entry: ExistingEntry) {
    match map.entry(entry.key) {
        Entry::Vacant(slot) => {
            slot.insert(entry);
        }
        Entry::Occupied(mut slot) => slot.get_mut().declared_only &= entry.declared_only,
    }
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
        if !keys.owned(e) {
            continue;
        }
        let Some((key_id, kind)) = keys.resident_key(e) else { continue };
        let mut name = slip_digest::display_name(ast, e);
        if name.is_empty() {
            name = format!("{key_id}");
        }
        let declared_only = only_declares(ast, d);
        let entry = ExistingEntry { key: key_id, kind, name, declared_only };
        let buckets = by_file.entry(file).or_default();
        // Evaluate `is_program_wide` on `Walk::representative(e)` via `Keys::is_program_wide`.
        if keys.is_program_wide(e, kind) {
            add(&mut buckets.0, entry);
        } else {
            add(&mut buckets.1, entry);
        }
    }

    let mut out = BTreeMap::new();
    for (file, (mut pub_map, mut local_map)) in by_file {
        for (k, entry) in &mut pub_map {
            if let Some(local) = local_map.remove(k) {
                entry.declared_only &= local.declared_only;
            }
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
