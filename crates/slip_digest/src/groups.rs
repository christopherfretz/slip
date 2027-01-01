//! Groups, detail and counters (`spec/digest.md` §11, §12).

use std::collections::BTreeMap;
use std::sync::Arc;

use slip_model::digests::{
    AltDigests, AltGroupSum, Alternate, Digests, Group, GroupClass, GroupSum, SCHEME, Unit,
    alt_group_units, group_digest, tu_alt_digest, tu_digest,
};
use slip_model::keys::KeyKind;
use slip_model::{Counter, Digest};

use crate::units::Written;
use crate::walk::FastMap;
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
    // The rule of `ns_refs::alternates` (WP-106 fix round 5, SF-B):
    // every refusal runs before the alternates, so an indeterminate unit
    // never has one.
    #[cfg(debug_assertions)]
    for u in written {
        debug_assert!(
            u.cause().is_none() || u.alternates().is_empty(),
            "an indeterminate unit has alternates (cause {:?})",
            u.cause()
        );
    }
    let any_alts = written.iter().any(|u| !u.alternates().is_empty());
    let differing: Option<Vec<GroupSum>> = match detail {
        Detail::Differing(sums) | Detail::GroupsAndOthers(_, sums) => {
            let mut v = sums.to_vec();
            v.sort();
            Some(v)
        }
        Detail::None | Detail::All | Detail::Groups(_) => None,
    };
    if !any_alts {
        return build_plain(written, detail, differing.as_deref());
    }
    build_with_alternates(written, detail, differing.as_deref())
}

fn build_with_alternates(
    written: &[Written],
    detail: &Detail<'_>,
    differing: Option<&[GroupSum]>,
) -> (Digests, Totals) {
    let mut by_group: BTreeMap<(GroupClass, &[u8]), Vec<Entry>> = BTreeMap::new();
    for u in written {
        let flags = unit_flags(u);
        let alternates = u.alternates().to_vec();
        by_group
            .entry((u.class, u.file.as_ref()))
            .or_default()
            .push(Entry { unit: Unit { key: u.key, digest: u.digest, flags }, alternates });
    }
    let mut totals = Totals::default();
    let mut groups: Vec<Group> = Vec::with_capacity(by_group.len());
    let mut alt_groups: Vec<AltGroupSum> = Vec::new();
    let mut all_alternates: Vec<Alternate> = Vec::new();
    for ((class, file), mut entries) in by_group {
        let file = file.to_vec();
        entries.sort_unstable_by(|a, b| {
            a.unit
                .key
                .cmp(&b.unit.key)
                .then_with(|| a.unit.digest.cmp(&b.unit.digest))
                .then_with(|| a.unit.flags.cmp(&b.unit.flags))
        });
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
        let (indeterminate, emitted) = count_unit_flags(&units);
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
        if keep_units(detail, differing, &g, alt_sum.as_ref()) {
            g.units = Some(units);
        }
        if let Some(a) = alt_sum {
            alt_groups.push(a);
        }
        all_alternates.extend(group_alts);
        record_group_totals(&mut totals, class, count, indeterminate, emitted);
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

fn count_unit_flags(units: &[Unit]) -> (u64, u64) {
    let mut indeterminate = 0u64;
    let mut emitted = 0u64;
    for u in units {
        if u.is_indeterminate() {
            indeterminate += 1;
        }
        if u.is_emitted() {
            emitted += 1;
        }
    }
    (indeterminate, emitted)
}

fn record_group_totals(
    totals: &mut Totals,
    class: GroupClass,
    count: u64,
    indeterminate: u64,
    emitted: u64,
) {
    totals.units += count;
    if class == GroupClass::Derived {
        totals.derived += count;
        totals.derived_emitted += emitted;
    }
    totals.indeterminate += indeterminate;
    totals.groups += 1;
}

type PtrBuckets = FastMap<(GroupClass, usize), (Arc<[u8]>, Vec<Unit>)>;

#[inline]
fn unit_flags(u: &Written) -> u64 {
    let flags = if u.cause().is_some() { Unit::INDETERMINATE } else { 0 };
    // The mark (`emitted.rs`, WP-155): part of no digest.
    let flags = if u.emitted { flags | Unit::EMITTED } else { flags };
    // An operand unit (§2.4, WP-156 fix round 5): `verify.md` §4
    // step 3 reads one on one side only against its parent.
    match u.kind {
        KeyKind::Operands => flags | Unit::OPERAND,
        KeyKind::InjectedFriend => flags | Unit::INJECTED_FRIEND,
        KeyKind::Substitution if u.substitution().is_some_and(|s| s.attempt) => {
            flags | Unit::SUBSTITUTION_ATTEMPT
        }
        _ => flags,
    }
}

/// Fast path of [`build`] when no unit carries alternates (every plain
/// `slip parse` walk; WP-210): buckets directly into `Vec<Unit>` keyed by
/// interned `(class, file_ptr)` to avoid per-unit `BTreeMap` path
/// comparisons and `Entry` allocations, then merges by `(class, file)`.
fn build_plain(
    written: &[Written],
    detail: &Detail<'_>,
    differing: Option<&[GroupSum]>,
) -> (Digests, Totals) {
    let mut by_ptr: PtrBuckets = FastMap::default();
    for u in written {
        let key = (u.class, u.file.as_ptr() as usize);
        let entry = by_ptr.entry(key).or_insert_with(|| (Arc::clone(&u.file), Vec::new()));
        entry.1.push(Unit { key: u.key, digest: u.digest, flags: unit_flags(u) });
    }
    let mut by_group: BTreeMap<(GroupClass, Vec<u8>), Vec<Unit>> = BTreeMap::new();
    for ((class, _), (file, units)) in by_ptr {
        match by_group.entry((class, file.to_vec())) {
            std::collections::btree_map::Entry::Vacant(v) => {
                v.insert(units);
            }
            std::collections::btree_map::Entry::Occupied(mut o) => {
                o.get_mut().extend(units);
            }
        }
    }
    let mut totals = Totals::default();
    let mut groups: Vec<Group> = Vec::with_capacity(by_group.len());
    for ((class, file), mut units) in by_group {
        units.sort_unstable_by(|a, b| {
            a.key
                .cmp(&b.key)
                .then_with(|| a.digest.cmp(&b.digest))
                .then_with(|| a.flags.cmp(&b.flags))
        });
        units.dedup_by(|b, a| {
            if a.key == b.key && a.digest == b.digest {
                a.flags |= b.flags;
                true
            } else {
                false
            }
        });
        let count = units.len() as u64;
        let (indeterminate, emitted) = count_unit_flags(&units);
        let digest = group_digest(&units);
        let mut g = Group { class, file, count, indeterminate, digest, units: None };
        if keep_units(detail, differing, &g, None) {
            g.units = Some(units);
        }
        record_group_totals(&mut totals, class, count, indeterminate, emitted);
        groups.push(g);
    }
    let tu = tu_digest(&groups);
    (Digests { scheme: SCHEME, tu, groups, alt: None }, totals)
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
        Detail::GroupsAndOthers(list, _) => {
            list.iter().any(|(c, f)| *c == g.class && *f == g.file)
                || differing.is_some_and(|v| v.binary_search(&g.sum()).is_err())
        }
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
