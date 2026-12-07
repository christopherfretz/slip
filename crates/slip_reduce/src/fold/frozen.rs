//! Design 11 §1: stay seeds from round-zero facts of unvouched owned files.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use slip_model::Digest;
use slip_model::migrate::{OwnedRefsFact, OwnershipFact, local_unit_key};

/// The first failed map of a selected observer. The caller keeps this record for
/// the rest of the run, including rounds in which the observer maps again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrozenMapFailure {
    pub main_file: Vec<u8>,
    pub round: u64,
    pub cause: String,
}

/// An unvouched file and the kind-29 blobs whose account was incomplete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrozenFile {
    pub path: Vec<u8>,
    pub incomplete_blobs: BTreeSet<Digest>,
}

/// Direct S8 evidence for one frozen observer, without fixed-point additions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrozenObserver {
    pub observer: Digest,
    pub failure: FrozenMapFailure,
    pub files: Vec<FrozenFile>,
    /// Unit keys with names from ownership facts, in key order.
    pub units: BTreeMap<Digest, String>,
    /// Units directly pinned by this observer alone, even if another rule holds them.
    pub marginal_units: usize,
}

/// Round explanation, ordered by descending marginal units, then main path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrozenExplain {
    pub observers: Vec<FrozenObserver>,
    pub movers: u64,
    pub stayers: u64,
    pub s8_units: u64,
}

impl FrozenExplain {
    /// Text stored as `frozen-explain.<round>`.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for entry in &self.observers {
            let main = String::from_utf8_lossy(&entry.failure.main_file);
            let _ = writeln!(
                text,
                "observer\t{}\tmain={main:?}\tfirst_failed={}\tcause={:?}\tunits={}\tmarginal={}",
                entry.observer,
                entry.failure.round,
                entry.failure.cause,
                entry.units.len(),
                entry.marginal_units,
            );
            for file in &entry.files {
                let path = String::from_utf8_lossy(&file.path);
                let _ = writeln!(text, "file\t{path:?}");
                for blob in &file.incomplete_blobs {
                    let _ = writeln!(text, "incomplete\t{path:?}\t{blob}");
                }
            }
            for (key, name) in &entry.units {
                let _ = writeln!(text, "unit\t{key}\t{name:?}");
            }
        }
        let _ = writeln!(
            text,
            "totals\tmovers={}\tstayers={}\ts8_units={}",
            self.movers, self.stayers, self.s8_units,
        );
        text
    }
}

/// Paths come from the round-zero shard inputs. `FileRef.path` is already a
/// canonical real path (spec/model.md §6).
pub(super) fn unvouched_files<'a>(
    observers: &[Digest],
    owned_inputs: &'a [Vec<Vec<u8>>],
    frozen: &BTreeMap<Digest, FrozenMapFailure>,
) -> BTreeSet<&'a [u8]> {
    if frozen.is_empty() {
        return BTreeSet::new();
    }
    let mut all_readers_frozen = BTreeMap::new();
    for (observer, files) in observers.iter().zip(owned_inputs) {
        let reader_frozen = frozen.contains_key(observer);
        for file in files {
            *all_readers_frozen.entry(file.as_slice()).or_insert(true) &= reader_frozen;
        }
    }
    all_readers_frozen
        .into_iter()
        .filter_map(|(file, all_frozen)| all_frozen.then_some(file))
        .collect()
}

#[derive(Debug, Default)]
pub(super) struct BlobSeeds<'a> {
    pub(super) file: &'a [u8],
    pub(super) incomplete: Option<Digest>,
    pub(super) units: BTreeSet<Digest>,
}

impl BlobSeeds<'_> {
    /// S8a. A member already carries its unit's fold key, including any file scope.
    pub(super) fn declares(&mut self, fact: &OwnershipFact) {
        self.units.extend(
            fact.entities.iter().filter_map(|e| if e.is_unit { Some(e.key) } else { e.unit }),
        );
        self.units.extend(fact.local.iter().filter_map(|e| {
            if e.is_unit { Some(local_unit_key(&e.key, self.file)) } else { e.unit }
        }));
    }

    /// S8b. The survey already supplied the units, including namespace witnesses.
    pub(super) fn names(&mut self, blob: Digest, fact: OwnedRefsFact) {
        self.units.extend(fact.units);
        self.incomplete = fact.incomplete.then_some(blob);
    }
}

/// List the observer's unvouched owned inputs and attach any S8 evidence.
/// The union of these units seeds S8.
pub(super) fn explain_observer(
    observer: Digest,
    failure: &FrozenMapFailure,
    owned_inputs: &[Vec<u8>],
    unvouched: &BTreeSet<&[u8]>,
    blob_ids: &[u32],
    blobs: &HashMap<u32, BlobSeeds<'_>>,
) -> FrozenObserver {
    let mut files: BTreeMap<&[u8], BTreeSet<Digest>> = owned_inputs
        .iter()
        .map(Vec::as_slice)
        .filter(|path| unvouched.contains(path))
        .map(|path| (path, BTreeSet::new()))
        .collect();
    let mut units = BTreeMap::new();
    for id in blob_ids {
        let Some(blob) = blobs.get(id) else { continue };
        let Some(incomplete) = files.get_mut(blob.file) else { continue };
        incomplete.extend(blob.incomplete);
        units.extend(blob.units.iter().map(|k| (*k, String::new())));
    }
    FrozenObserver {
        observer,
        failure: failure.clone(),
        files: files
            .into_iter()
            .map(|(path, incomplete_blobs)| FrozenFile { path: path.to_vec(), incomplete_blobs })
            .collect(),
        units,
        marginal_units: 0,
    }
}
