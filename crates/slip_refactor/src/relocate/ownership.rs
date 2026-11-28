//! Ownership raw fact writer (`FACT_KIND_OWNERSHIP`, WP-175 decision 3).
//!
//! Reads `Output::made` and `Output::fixed` (`FixedAs::M`) directly from
//! `slip_digest::digest` (the lists WP-146 built on `main`), without
//! re-deriving ownership here.

use std::collections::{BTreeMap, HashMap};

use slip_digest::{Detail, FixedAs, Input, Options, ReadOnly, ReadOnlyFiles};
use slip_kiln::Unit;
use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::keys::{KeyKind, RuleTable};
use slip_model::migrate::{MigrateRule, OwnershipEntry, OwnershipFact};
use slip_model::transform::{Ownership, is_file_path};

use super::EntityMeta;

pub(super) fn collect(
    unit: &Unit<'_>,
    input: &Input<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    entity_meta: &HashMap<Digest, EntityMeta>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<BTreeMap<Vec<u8>, OwnershipFact>, String> {
    let key_rule = rule.to_key_rule();
    let rules = RuleTable::new(vec![key_rule]).map_err(|e| format!("rule table: {e}"))?;
    let ro_files = ReadOnlyFiles::new(Some(ownership), unit.sm(), subject_path);
    let options = Options {
        rules: &rules,
        read_only: ReadOnly::files(&ro_files),
        existing: &[],
        existing_local: &[],
        detail: Detail::None,
        names: false,
        rule_use: true,
    };
    let out = slip_digest::digest(input, &options);

    let fallback_file = unit.main_file().map(subject_path).filter(|p| is_file_path(p));

    // Map: file -> (pre_image_key -> OwnershipEntry).
    let mut by_file: BTreeMap<Vec<u8>, BTreeMap<Digest, OwnershipEntry>> = BTreeMap::new();

    for m in out.made {
        let Some(pre_key) = m.post else { continue };
        let file = if is_file_path(&m.file) {
            m.file
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let (kind, namespace_path) = entity_meta.get(&pre_key).map_or_else(
            || (KeyKind::Class, rule.from.clone()),
            |em| (em.kind, em.namespace_path.clone()),
        );
        let name = if m.name.is_empty() { format!("{pre_key}") } else { m.name };
        by_file.entry(file).or_default().entry(pre_key).or_insert(OwnershipEntry {
            key: pre_key,
            kind,
            dependency: false,
            name,
            namespace_path,
        });
    }

    for f in out.fixed {
        if f.as_ != FixedAs::M {
            continue;
        }
        let pre_key = f.key;
        let file = if is_file_path(&f.file) {
            f.file
        } else if let Some(fb) = &fallback_file {
            fb.clone()
        } else {
            continue;
        };
        let (kind, namespace_path) = entity_meta.get(&pre_key).map_or_else(
            || (KeyKind::Class, rule.from.clone()),
            |em| (em.kind, em.namespace_path.clone()),
        );
        let name = if f.name.is_empty() { format!("{pre_key}") } else { f.name };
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

    let mut result = BTreeMap::new();
    for (file, entries) in by_file {
        if !entries.is_empty() {
            result.insert(file, OwnershipFact { entities: entries.into_values().collect() });
        }
    }
    Ok(result)
}
