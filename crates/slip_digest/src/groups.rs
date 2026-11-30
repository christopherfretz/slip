//! Groups, detail and counters (`spec/digest.md` §11, §12).

use std::collections::BTreeMap;

use slip_model::digests::{
    AltDigests, AltGroupSum, Alternate, Digests, Group, GroupClass, GroupSum, SCHEME, Unit,
    alt_group_units, group_digest, tu_alt_digest, tu_digest,
};
use slip_model::keys::KeyKind;
use slip_model::{Counter, Digest};

use crate::units::Written;
use crate::{Cause, Detail};

/// What the counters count, after grouping.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Totals {
    pub units: u64,
    pub derived: u64,
    /// Derived units marked emitted unreferenced (WP-155).
    pub derived_emitted: u64,
    pub groups: u64,
    pub indeterminate: u64,
}

/// One written declaration before deduplication within its group.
struct Entry {
    unit: Unit,
    alternates: Vec<(Digest, Digest)>,
}

/// The `digests` section of the written units.
pub(crate) fn build(written: &[Written], detail: &Detail<'_>) -> (Digests, Totals) {
    let mut by_group: BTreeMap<(GroupClass, Vec<u8>), Vec<Entry>> = BTreeMap::new();
    for u in written {
        // The rule of `ns_refs::alternates` (WP-106 fix round 5, SF-B):
        // every refusal, the whole-TU ones too (`walk::refuse_k1_tu`,
        // `walk::refuse_k9_tu`, `walk::refuse_k6_tu`), runs before the
        // alternates, so an indeterminate unit never has one.
        debug_assert!(
            u.cause.is_none() || u.alternates.is_empty(),
            "an indeterminate unit has alternates (cause {:?})",
            u.cause
        );
        let flags = if u.cause.is_some() { Unit::INDETERMINATE } else { 0 };
        // The mark (`emitted.rs`, WP-155): part of no digest.
        let flags = if u.emitted { flags | Unit::EMITTED } else { flags };
        // An operand unit (§2.4, WP-156 fix round 5): `verify.md` §4
        // step 3 reads one on one side only against its parent.
        let flags = if u.kind == KeyKind::Operands { flags | Unit::OPERAND } else { flags };
        by_group.entry((u.class, u.file.clone())).or_default().push(Entry {
            unit: Unit { key: u.key, digest: u.digest, flags },
            alternates: u.alternates.clone(),
        });
    }
    let differing: Option<Vec<GroupSum>> = match detail {
        Detail::Differing(sums) => {
            let mut v = sums.to_vec();
            v.sort();
            Some(v)
        }
        Detail::None | Detail::All | Detail::Groups(_) => None,
    };
    let mut totals = Totals::default();
    let mut groups: Vec<Group> = Vec::with_capacity(by_group.len());
    let mut alt_groups: Vec<AltGroupSum> = Vec::new();
    let mut all_alternates: Vec<Alternate> = Vec::new();
    for ((class, file), mut entries) in by_group {
        entries.sort_by_key(|e| (e.unit.key, e.unit.digest, e.unit.flags));
        // Two units of one group with the same key and digest are one
        // unit (§11); it is indeterminate if either is. WP-143 F6: a unit
        // has an alternate only if EVERY declaration that writes it offers it.
        entries.dedup_by(|b, a| {
            if a.unit.key == b.unit.key && a.unit.digest == b.unit.digest {
                a.unit.flags |= b.unit.flags;
                a.alternates.retain(|x| b.alternates.contains(x));
                true
            } else {
                false
            }
        });
        let mut group_alts: Vec<Alternate> = Vec::new();
        let mut units: Vec<Unit> = Vec::with_capacity(entries.len());
        for mut e in entries {
            if e.unit.is_indeterminate() {
                e.alternates.clear();
            } else {
                for (alt_key, alt_digest) in e.alternates {
                    group_alts.push(Alternate {
                        class,
                        file: file.clone(),
                        written_key: e.unit.key,
                        written_digest: e.unit.digest,
                        alt_key,
                        alt_digest,
                    });
                }
            }
            units.push(e.unit);
        }
        let count = units.len() as u64;
        let indeterminate = units.iter().filter(|u| u.is_indeterminate()).count() as u64;
        let emitted = units.iter().filter(|u| u.is_emitted()).count() as u64;
        let digest = group_digest(&units);
        let alt_sum = if indeterminate == 0 && !group_alts.is_empty() {
            let alt_units = alt_group_units(&units, &group_alts);
            Some(AltGroupSum {
                class,
                file: file.clone(),
                count: alt_units.len() as u64,
                digest: group_digest(&alt_units),
            })
        } else {
            None
        };
        let mut g = Group { class, file, count, indeterminate, digest, units: None };
        if keep_units(detail, differing.as_deref(), &g, alt_sum.as_ref()) {
            g.units = Some(units);
        }
        if let Some(a) = alt_sum {
            alt_groups.push(a);
        }
        all_alternates.extend(group_alts);
        totals.units += count;
        if class == GroupClass::Derived {
            totals.derived += count;
            totals.derived_emitted += emitted;
        }
        totals.indeterminate += indeterminate;
        totals.groups += 1;
        groups.push(g);
    }
    let tu = tu_digest(&groups);
    let alt = if all_alternates.is_empty() {
        None
    } else {
        all_alternates.sort();
        all_alternates.dedup();
        let tu_alt = tu_alt_digest(&groups, &alt_groups);
        Some(AltDigests { tu: tu_alt, groups: alt_groups, alternates: all_alternates })
    };
    (Digests { scheme: SCHEME, tu, groups, alt }, totals)
}

fn keep_units(
    detail: &Detail<'_>,
    differing: Option<&[GroupSum]>,
    g: &Group,
    alt_sum: Option<&AltGroupSum>,
) -> bool {
    match detail {
        Detail::None => false,
        Detail::All => true,
        Detail::Groups(list) => list.iter().any(|(c, f)| *c == g.class && *f == g.file),
        Detail::Differing(_) => {
            g.indeterminate > 0
                || differing.is_none_or(|v| {
                    v.binary_search(&g.sum()).is_err()
                        && alt_sum.is_none_or(|a| {
                            let sum = GroupSum {
                                class: a.class,
                                file: a.file.clone(),
                                count: a.count,
                                indeterminate: 0,
                                digest: a.digest,
                            };
                            v.binary_search(&sum).is_err()
                        })
                })
        }
    }
}

/// The counters of §12, plus `digest.indeterminate.<cause>` and
/// `digest.indeterminate.pending.<area>` (one per indeterminate key, by
/// its first cause), sorted by name.
pub(crate) fn counters(
    totals: &Totals,
    collisions: u64,
    bytes: u64,
    causes: &[(Digest, Cause)],
) -> Vec<Counter> {
    let mut by_name: BTreeMap<String, u64> = BTreeMap::new();
    by_name.insert("digest.units".into(), totals.units);
    by_name.insert("digest.units.derived".into(), totals.derived);
    by_name.insert("digest.units.derived.emitted".into(), totals.derived_emitted);
    by_name.insert("digest.groups".into(), totals.groups);
    by_name.insert("digest.indeterminate".into(), totals.indeterminate);
    by_name.insert("digest.collisions".into(), collisions);
    by_name.insert("digest.bytes".into(), bytes);
    for (_, c) in causes {
        *by_name.entry(format!("digest.indeterminate.{}", c.name())).or_default() += 1;
        if let Cause::Pending(area) = c {
            *by_name.entry(format!("digest.indeterminate.pending.{}", area.name())).or_default() +=
                1;
        }
    }
    by_name.into_iter().map(|(name, value)| Counter { name, value }).collect()
}
