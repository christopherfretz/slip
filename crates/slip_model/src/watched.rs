//! The `watched_rows` section, id 37 of a map shard (`spec/model.md` §8,
//! `spec/landed/edits/WP-154.md` §5.5).
//!
//! Plain data and [`WatchedRows::from_records`] to intern strings, merge equal
//! `(file, lo, hi, name, seats)` records by taking the sorted union of `specs`,
//! and sort the section into canonical form. The binary and JSON forms and the
//! invariants are in `formats`.

use std::collections::{BTreeMap, BTreeSet};

use crate::Digest;
use crate::digests::GroupClass;
use crate::edits::KeyId;

/// A declared, determinate unit and an offset in the stream its digest is of
/// (`spec/landed/edits/WP-154.md` §5.5, §6.6 step 10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Seat {
    pub class: GroupClass,
    pub key: KeyId,
    pub digest: Digest,
    pub off: u64,
}

/// One row with an entity on a watched entry (§5.5): the specialisation's key
/// in the pre-image (absent if it has none) and its display name as an index
/// into [`WatchedRows::strings`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WatchedSpec {
    pub spec: Option<KeyId>,
    pub display: u64,
}

/// One watched dependent entry recorded by the map walk (§5.5).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Watched {
    /// Index into [`WatchedRows::strings`]: the subject path (canonical absolute file path).
    pub file: u64,
    pub lo: u64,
    pub hi: u64,
    /// Index into [`WatchedRows::strings`]: the name as written (one plain identifier).
    pub name: u64,
    /// Strictly ascending by `(class, key, digest, off)`; may be empty.
    pub seats: Vec<Seat>,
    /// Strictly ascending by `(spec, display)`; may be empty.
    pub specs: Vec<WatchedSpec>,
}

/// An un-interned watched entry handed to [`WatchedRows::from_records`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchedRecord {
    pub file: Vec<u8>,
    pub lo: u64,
    pub hi: u64,
    pub name: Vec<u8>,
    pub seats: Vec<Seat>,
    /// Each `(spec, display)` row with an entity.
    pub specs: Vec<(Option<KeyId>, String)>,
}

/// The `watched_rows` section, id 37 of a map shard (§5.5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct WatchedRows {
    /// Strictly ascending; every path, name and display of the section, once.
    pub strings: Vec<Vec<u8>>,
    /// Strictly ascending by `(file, lo, hi, name, seats)`.
    pub entries: Vec<Watched>,
}

type EntryKey = (u64, u64, u64, u64, Vec<Seat>);

impl WatchedRows {
    /// Builds a canonical `WatchedRows` from raw records: interns every path,
    /// name and display string in sorted order, sorts and deduplicates each
    /// record's `seats`, and merges records with equal `(file, lo, hi, name,
    /// seats)` by taking the sorted union of their `specs` (WP-154 §5.5).
    pub fn from_records(records: impl IntoIterator<Item = WatchedRecord>) -> WatchedRows {
        let mut pool: BTreeSet<Vec<u8>> = BTreeSet::new();
        let mut raw: Vec<WatchedRecord> = records.into_iter().collect();
        for r in &mut raw {
            r.seats.sort();
            r.seats.dedup();
            pool.insert(r.file.clone());
            pool.insert(r.name.clone());
            for (_, display) in &r.specs {
                pool.insert(display.as_bytes().to_vec());
            }
        }
        let strings: Vec<Vec<u8>> = pool.into_iter().collect();
        let intern = |bytes: &[u8]| -> u64 {
            strings
                .binary_search_by(|s| s.as_slice().cmp(bytes))
                .expect("every string was inserted into pool") as u64
        };
        let mut merged: BTreeMap<EntryKey, BTreeSet<WatchedSpec>> = BTreeMap::new();
        for r in raw {
            let key = (intern(&r.file), r.lo, r.hi, intern(&r.name), r.seats);
            let specs = merged.entry(key).or_default();
            for (spec, display) in r.specs {
                specs.insert(WatchedSpec { spec, display: intern(display.as_bytes()) });
            }
        }
        let entries = merged
            .into_iter()
            .map(|((file, lo, hi, name, seats), specs)| Watched {
                file,
                lo,
                hi,
                name,
                seats,
                specs: specs.into_iter().collect(),
            })
            .collect();
        WatchedRows { strings, entries }
    }
}
