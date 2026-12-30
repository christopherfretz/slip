//! WP-992 (`spec/landed/migrate/WP-992.md`): the units that a plan is made without.
//! The fold makes such a plan only for a run that lists them and publishes nothing.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::{
    DefinedFact, FACT_KIND_DEFINED, FACT_KIND_OWNERSHIP, FactBlob, OwnershipFact, local_unit_key,
};
use slip_model::refused_unit::{RefusedUnit, first_word};
use slip_model::{Shard, Status};

use super::{BlobStore, FoldError, FoldOptions, FoldOutput, observer_error_file};
use crate::Shards;

/// The kind of a unit that no members fact holds.
const UNPLACED: &str = "unit_unknown";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlanGapKind {
    /// The survey of a translation unit was refused, so the plan has no fact of it.
    Observer,
    /// A unit stays or a lookup names it, and no members fact holds it.
    Stayer,
    /// Only a unit that no members fact holds, which would have moved.
    Mover,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanGap {
    pub kind: PlanGapKind,
    /// The observer, or the unit.
    pub what: Digest,
    /// The unit's name, if a fact has it.
    pub name: Option<String>,
    /// The main file of the observer, or a file that declares the unit: one that
    /// defines it, if there is one, and the least of several. None if no fact has it.
    pub file: Option<Vec<u8>>,
    /// What the extract said, or the error with which the fold would end.
    pub words: String,
    /// The place that a refusal of the extract is about, a file and an offset, if it is
    /// about one (WP-1007).
    pub place: Option<(Vec<u8>, u64)>,
}

/// What the extract said if it refused the whole translation unit of `shard`. A worker that
/// ended in another way, and a source that does not parse, are no refusal of it.
#[must_use]
pub fn refusal(shard: &Shard) -> Option<RefusedUnit<'_>> {
    let failed = shard.outcome.status == Status::Failed;
    RefusedUnit::read(&shard.outcome.message).filter(|_| failed)
}

impl PlanGap {
    /// The gap that `shard` leaves, if the run lists it.
    pub(super) fn of_observer(
        options: &FoldOptions,
        shards: &dyn Shards,
        index: usize,
        shard: &Shard,
    ) -> Option<Self> {
        let refused = refusal(shard).filter(|_| options.list_plan_gaps)?;
        Some(Self {
            kind: PlanGapKind::Observer,
            what: shard.observer,
            name: None,
            file: Some(observer_error_file(shards, index, shard, shard.observer).into_bytes()),
            words: refused.words.to_owned(),
            place: refused.place.map(|(path, offset)| (path.as_bytes().to_vec(), offset)),
        })
    }

    /// The kind of the item: the first word of a refusal.
    #[must_use]
    pub fn word(&self) -> &str {
        match self.kind {
            PlanGapKind::Observer => first_word(&self.words),
            PlanGapKind::Stayer | PlanGapKind::Mover => UNPLACED,
        }
    }
}

/// `out` with the gaps of the readers before those of the units, by file.
pub(super) fn with_readers(mut out: FoldOutput, mut refused: Vec<PlanGap>) -> FoldOutput {
    refused.sort_by(|a, b| (&a.file, a.what).cmp(&(&b.file, b.what)));
    refused.append(&mut out.plan_gaps);
    FoldOutput { plan_gaps: refused, ..out }
}

/// The gaps of `units`: each unit with its name, and whether a lookup names it or
/// anything but the gap itself keeps it. The files are read from the facts again, which only a plan with a
/// gap pays for.
pub(super) fn of_units(
    units: BTreeMap<Digest, (Option<String>, bool)>,
    facts: impl Iterator<Item = Digest>,
    blobs: &dyn BlobStore,
) -> Result<Vec<PlanGap>, FoldError> {
    if units.is_empty() {
        return Ok(Vec::new());
    }
    let mut files = files(&units.keys().copied().collect(), facts, blobs)?;
    let gap = |(key, (name, stays)): (Digest, (Option<String>, bool))| {
        let (kind, error) = if stays {
            (PlanGapKind::Stayer, FoldError::UnitUnknown { key, name: name.clone() })
        } else {
            (PlanGapKind::Mover, FoldError::MoverUnknown { key, name: name.clone() })
        };
        let file = files.remove(&key).map(|(_, file)| file);
        PlanGap { kind, what: key, name, file, words: error.to_string(), place: None }
    };
    Ok(units.into_iter().map(gap).collect())
}

/// For each of `units`: false with a file that defines it, else true with one that
/// declares it.
fn files(
    units: &BTreeSet<Digest>,
    facts: impl Iterator<Item = Digest>,
    blobs: &dyn BlobStore,
) -> Result<BTreeMap<Digest, (bool, Vec<u8>)>, FoldError> {
    let mut files = BTreeMap::<Digest, (bool, Vec<u8>)>::new();
    for id in facts {
        let bad = |detail: String| FoldError::BadBlob { blob: id, detail };
        let bytes = blobs.get(&id).map_err(bad)?;
        let bytes = bytes.ok_or_else(|| bad("blob not found in store".to_owned()))?;
        let blob = FactBlob::from_bytes(&bytes).map_err(|e| bad(e.to_string()))?;
        let mut note = |key: Digest, only_declared: bool| {
            if units.contains(&key) {
                let at = (only_declared, blob.file.clone());
                let file = files.entry(key).or_insert_with(|| at.clone());
                if at < *file {
                    *file = at;
                }
            }
        };
        for row in &blob.rows {
            match row.kind {
                FACT_KIND_OWNERSHIP => {
                    let fact = OwnershipFact::from_bytes(&row.payload);
                    let fact = fact.map_err(|e| bad(format!("ownership row: {e}")))?;
                    fact.entities.iter().for_each(|e| note(e.key, true));
                    fact.local.iter().for_each(|e| note(local_unit_key(&e.key, &blob.file), true));
                }
                FACT_KIND_DEFINED => {
                    let fact = DefinedFact::from_bytes(&row.payload);
                    let fact = fact.map_err(|e| bad(format!("defined row: {e}")))?;
                    fact.defined.iter().for_each(|key| note(*key, false));
                    fact.declared_only.iter().for_each(|key| note(*key, true));
                }
                _ => {}
            }
        }
    }
    Ok(files)
}
