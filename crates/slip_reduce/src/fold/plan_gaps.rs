//! WP-992 (`spec/landed/migrate/WP-992.md`): the units that a plan is made without.
//! The fold makes such a plan only for a run that lists them and publishes nothing.

use std::borrow::Cow;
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
/// The kind of a translation unit that the front end did not parse.
const UNPARSED: &str = "unit_not_parsed";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlanGapKind {
    /// The survey of a translation unit was refused, so the plan has no fact of it.
    Observer,
    /// The front end did not parse a translation unit, or refused its command line
    /// (WP-1028). The plan has no fact of it either.
    Unparsed,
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

/// Why a plan can be made without the translation unit of a survey shard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut<'a> {
    /// `Observer` or `Unparsed`.
    pub kind: PlanGapKind,
    /// What the item of the unit says.
    pub words: Cow<'a, str>,
    pub place: Option<(&'a str, u64)>,
}

/// Whether a run that lists its causes makes the plan without the translation unit of
/// `shard`, and why: the extract refused it, the front end did not parse it, or the front end
/// refused its command line. A worker that ended in another way says nothing of the source,
/// so no plan is made without its unit.
#[must_use]
pub fn left_out(shard: &Shard) -> Option<LeftOut<'_>> {
    let said = &*shard.outcome.message;
    let unparsed = |what: &str| {
        let words = Cow::Owned(format!("{what}: {said}"));
        Some(LeftOut { kind: PlanGapKind::Unparsed, words, place: None })
    };
    match shard.outcome.status {
        Status::Ok => None,
        Status::Diagnosed => unparsed("this unit did not parse"),
        Status::Rejected => unparsed("the front end refused the command"),
        Status::Failed => RefusedUnit::read(said).map(|refused| LeftOut {
            kind: PlanGapKind::Observer,
            words: Cow::Borrowed(refused.words),
            place: refused.place,
        }),
    }
}

impl PlanGapKind {
    /// Whether the gap is a whole translation unit, a reader without facts.
    #[must_use]
    pub fn is_reader(self) -> bool {
        matches!(self, Self::Observer | Self::Unparsed)
    }
}

impl PlanGap {
    /// The gap that `shard` leaves, if the run lists it.
    pub(super) fn of_observer(
        options: &FoldOptions,
        shards: &dyn Shards,
        index: usize,
        shard: &Shard,
    ) -> Option<Self> {
        let left_out = left_out(shard).filter(|_| options.list_plan_gaps)?;
        Some(Self {
            kind: left_out.kind,
            what: shard.observer,
            name: None,
            file: Some(observer_error_file(shards, index, shard, shard.observer).into_bytes()),
            words: left_out.words.into_owned(),
            place: left_out.place.map(|(path, offset)| (path.as_bytes().to_vec(), offset)),
        })
    }

    /// The kind of the item: for a refusal of the extract its first word.
    #[must_use]
    pub fn word(&self) -> &str {
        match self.kind {
            PlanGapKind::Observer => first_word(&self.words),
            PlanGapKind::Unparsed => UNPARSED,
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
