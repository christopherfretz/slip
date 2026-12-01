//! The `ReadingFact` writer (fact kind 33, `spec/migrate.md` §2.2; WP-193
//! package K2, the reading guard of WA-K1; role rows from package K3, the
//! design revisit of 2026-12-01 §3.1).
//!
//! For every owned file the observer reads, one [`ReadInstance`] per reading
//! (the main file, each inclusion, import or `#embed` of it), in entry order:
//! the groups it skips, from Kiln's preprocessing record through
//! [`slip_kiln::readings`], and the role rows the members writer wrote for the
//! namespace definitions whose first token lies in it (one writer, one
//! population: this module walks no declaration). No byte of a file is read
//! here.
//!
//! Fail closed, toward refusal:
//! - an instance the record does not describe is opaque;
//! - an `Embedded` row names no file, so when the unit has one, every owned
//!   file gets an opaque reading too (ledger row 47, until Kiln gives the row
//!   its `FileId`);
//! - an owned input with no instance at all gets one opaque reading, unless the
//!   record says it was only probed (a `__has_include` query row names it) and
//!   has no unattributed row: then it is `probed_only`, read by no reading
//!   (review K finding 4). Kiln names no file in a `__has_embed` query row, so a
//!   file only `__has_embed` probes reads opaque and over-refuses until Kiln
//!   fills `Query.file` there too (re-check l finding 3; a Kiln request).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use slip_kiln::Unit;
use slip_kiln::kiln::source::FileId;
use slip_kiln::readings::Readings;
use slip_model::migrate::{OpeningRole, ReadInstance, ReadingFact};
use slip_model::transform::{FileClass, is_file_path};

use super::FileCache;
use super::members::RoleCand;

/// One reading before the path table: opaque, its skipped groups, its role
/// rows.
type Inst = (bool, Vec<(u64, u64)>, Vec<RoleCand>);

/// One [`ReadingFact`] per owned file the unit reads or probes, keyed by its
/// path. `roles` are the members writer's role rows ([`super::members`]).
pub(super) fn collect(
    unit: &Unit<'_>,
    rd: &Readings<'_>,
    roles: Vec<RoleCand>,
    file_cache: &mut FileCache<'_>,
) -> BTreeMap<Vec<u8>, ReadingFact> {
    // Per (file, instance): the role rows written for it.
    let mut by_inst: BTreeMap<(FileId, usize), Vec<RoleCand>> = BTreeMap::new();
    for r in roles {
        by_inst.entry((r.file, r.inst)).or_default().push(r);
    }

    let unattributed = !rd.unattributed().is_empty();
    let mut per_path: BTreeMap<Vec<u8>, Vec<Inst>> = BTreeMap::new();
    for file in rd.files() {
        if !file_cache.is_owned(file) {
            continue;
        }
        let Some(path) = file_cache.path(file).map(<[u8]>::to_vec) else { continue };
        // Two buffers of one path (never expected) are both its readings.
        let rows = per_path.entry(path).or_default();
        for (i, inst) in rd.instances(file).iter().enumerate() {
            let r = by_inst.remove(&(file, i)).unwrap_or_default();
            rows.push(if inst.opaque {
                (true, Vec::new(), Vec::new())
            } else {
                (false, inst.skipped.clone(), r)
            });
        }
        if unattributed {
            rows.push((true, Vec::new(), Vec::new()));
        }
    }
    let mut out: BTreeMap<Vec<u8>, ReadingFact> =
        per_path.into_iter().map(|(p, rows)| (p, build(rows))).collect();
    // An owned input the record gives no instance (read, but not entered: an
    // `#embed`ed resource, or any read the record does not row): opaque, unless
    // the record names it in a query row only (finding 4).
    let probed: HashSet<Vec<u8>> = if rd.is_complete() && !unattributed {
        rd.probed().into_iter().filter_map(|f| file_cache.path(f).map(<[u8]>::to_vec)).collect()
    } else {
        HashSet::new()
    };
    for input in unit.inputs() {
        if !is_file_path(&input.path)
            || out.contains_key(&input.path)
            || file_cache.ownership.class(&input.path) != FileClass::Owned
        {
            continue;
        }
        let fact = if probed.contains(&input.path) {
            ReadingFact { probed_only: true, ..ReadingFact::default() }
        } else {
            let opaque = ReadInstance { opaque: true, ..ReadInstance::default() };
            ReadingFact { instances: vec![opaque], ..ReadingFact::default() }
        };
        out.insert(input.path.clone(), fact);
    }
    out
}

/// The fact of one file from its instances, in entry order: the path table
/// (ascending) and each instance's role rows, sorted.
fn build(instances: Vec<Inst>) -> ReadingFact {
    let paths: Vec<Vec<Vec<u8>>> = instances
        .iter()
        .flat_map(|(_, _, r)| r.iter().map(|c| c.path.clone()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let index = |p: &Vec<Vec<u8>>| paths.binary_search(p).map_or(0, |i| i as u64);
    let instances = instances
        .into_iter()
        .map(|(opaque, skipped, cands)| {
            let mut roles: Vec<OpeningRole> = cands
                .iter()
                .map(|c| OpeningRole {
                    open: c.open,
                    component: c.component,
                    path: index(&c.path),
                    name: c.name,
                    spelled: c.spelled && c.name.is_some(),
                    inline: c.inline,
                    in_included_root: c.in_included_root,
                    under_from: c.under_from,
                    complete: c.complete,
                })
                .collect();
            roles.sort_unstable();
            ReadInstance { opaque, skipped, roles }
        })
        .collect();
    ReadingFact { paths, probed_only: false, instances }
}
