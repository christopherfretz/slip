//! Readers that never answered: a worker crashed, hung or ran out of memory
//! on every attempt that the pool gave it. Nobody read that reader's image.
//! That is no evidence for or against an edit, so the engine takes nothing
//! from it. It plans again with every file that the reader reads held as if
//! the caller had declared it read-only, and does not ask the reader again.
//! The run names each such reader and does not exit 0, in any mode.
//!
//! `evidence` is about the other case, a reader that did answer.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use slip_exec::pool::{Summary, Unanswered};
use slip_model::json::Value;
use slip_model::transform::{FileClass, Ownership};
use slip_model::{Digest, Observer, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{FoldOutput, StayWhy};

use super::{Failure, Result, json_obj, json_u64};

/// The reason of a unit that stays because of such a reader, and the stop of
/// a pass that one ended.
pub(super) const REASON: &str = "reader_lost";

/// A reader of one pool run, its main file, and what ended its worker.
pub(crate) type Lost = (Digest, Vec<u8>, Unanswered);

pub(crate) fn lost(summary: &Summary, readers: &[Observer]) -> Vec<Lost> {
    let main = |id| readers.iter().find(|o| o.id == id).map(|o| o.main.path.clone());
    let named = |&(id, why): &(Digest, Unanswered)| (id, main(id).unwrap_or_default(), why);
    summary.unanswered.iter().map(named).collect()
}

/// Which map or comparison the reader did not answer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Survey,
    /// The survey of the commands that the plan left out.
    ExcludedSurvey,
    /// The maps that look for facts and assumptions to place by.
    PlacementSurvey,
    PlanMap,
    PreImageMap,
    /// The comparison of the nth image of this plan, from 1.
    Verify(u64),
}

impl Stage {
    const fn name(self) -> &'static str {
        match self {
            Self::Survey => "survey",
            Self::ExcludedSurvey => "excluded_survey",
            Self::PlacementSurvey => "placement_survey",
            Self::PlanMap => "plan_map",
            Self::PreImageMap => "pre_image_map",
            Self::Verify(_) => "verify",
        }
    }

    /// The run has a survey of the reader, so it knows what to hold.
    const fn surveyed(self) -> bool {
        matches!(self, Self::PlanMap | Self::PreImageMap | Self::Verify(_))
    }
}

struct Row {
    reader: Digest,
    main: String,
    stage: Stage,
    round: u64,
    cause: Unanswered,
}

/// The owned units of the first plan, before any reader was held.
struct Sides {
    movers: BTreeMap<Digest, String>,
    stayers: BTreeMap<Digest, Option<StayWhy>>,
}

/// The readers without an answer, over a whole run and all its plans.
#[derive(Default)]
pub(super) struct Readers {
    rows: Vec<Row>,
    /// The images compared since the last plan with other held readers.
    images: Vec<Digest>,
    /// The readers that later plans do not ask, and their owned files.
    held: BTreeMap<Digest, BTreeSet<Vec<u8>>>,
    first: Option<Sides>,
    /// The movers of the first plan that the last one does not propose.
    stay: BTreeSet<Digest>,
    replans: u64,
    /// The ownership to plan again with, once a reader was held.
    next: Option<Ownership>,
}

impl Readers {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// How many losses the run has seen. [`Self::hold`] takes those after.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn note(&mut self, stage: Stage, round: u64, lost: Vec<Lost>) {
        self.rows.extend(lost.into_iter().map(|(reader, main, cause)| Row {
            reader,
            main: String::from_utf8_lossy(&main).into_owned(),
            stage,
            round,
            cause,
        }));
    }

    pub fn note_verify(&mut self, round: u64, image: Digest, lost: Vec<Lost>) {
        // A retry of one reader compares an image again.
        let known = self.images.iter().position(|id| *id == image);
        let n = known.unwrap_or_else(|| {
            self.images.push(image);
            self.images.len() - 1
        });
        self.note(Stage::Verify(n as u64 + 1), round, lost);
    }

    pub fn is_held(&self, reader: &Digest) -> bool {
        self.held.contains_key(reader)
    }

    /// Holds the readers lost since `since`, with the owned files each one
    /// reads according to its survey. `plan` is the plan that they belong
    /// to. False if there is none, or nothing owned would be left.
    pub fn hold(
        &mut self,
        since: usize,
        ownership: &Ownership,
        surveys: &dyn Shards,
        plan: &FoldOutput,
    ) -> Result<bool> {
        let lost = self.rows[since..].iter().filter(|r| r.stage.surveyed()).map(|r| r.reader);
        let lost: BTreeSet<_> = lost.filter(|id| !self.is_held(id)).collect();
        let mut readonly: BTreeSet<_> = ownership.readonly.iter().cloned().collect();
        let mut held = BTreeMap::new();
        for i in (0..surveys.len()).filter(|&i| lost.contains(&surveys.observer(i))) {
            let input = |e: String| Failure::Input(format!("migrate run: survey: {e}"));
            let bytes = surveys.open(i).map_err(input)?;
            let bytes = bytes.ok_or_else(|| input("a lost reader has no shard".to_owned()))?;
            let shard = Shard::from_bytes(&bytes).map_err(|e| input(e.to_string()))?;
            let mut files = BTreeSet::new();
            for file in shard.inputs.iter().flatten() {
                let path = Path::new(OsStr::from_bytes(&file.path));
                let real = slip_spelling::real_path(path)
                    .map_err(|e| Failure::Input(format!("{}: {}", path.display(), e.detail())))?;
                let real = real.as_os_str().as_bytes().to_vec();
                if ownership.class_of(&real).0 == FileClass::Owned {
                    files.insert(real);
                }
            }
            readonly.extend(files.iter().cloned());
            held.insert(shard.observer, files);
        }
        // An owned file that is an entry of its own changes lists.
        let owned = ownership.owned.iter().filter(|e| !readonly.contains(*e));
        let owned: Vec<_> = owned.cloned().collect();
        if held.is_empty() || owned.is_empty() {
            return Ok(false);
        }
        self.first.get_or_insert_with(|| {
            let label = |k: &Digest| plan.physical.as_ref().and_then(|t| t.label(k));
            let mut why: BTreeMap<_, _> = plan.stay_why.iter().map(|w| (w.key, w)).collect();
            Sides {
                movers: plan
                    .mover_units
                    .iter()
                    .map(|k| (*k, label(k).unwrap_or_default().to_owned()))
                    .collect(),
                stayers: plan.stayer_units.iter().map(|k| (*k, why.remove(k).cloned())).collect(),
            }
        });
        self.held.extend(held);
        self.images.clear();
        self.replans += 1;
        self.next = Some(Ownership {
            owned,
            readonly: readonly.into_iter().collect(),
            rebuilt: ownership.rebuilt.clone(),
        });
        Ok(true)
    }

    pub fn take_next(&mut self) -> Option<Ownership> {
        self.next.take()
    }

    /// Compares the first plan with this one, which has the readers held.
    pub fn planned(&mut self, plan: &FoldOutput) {
        if let Some(first) = &self.first {
            let movers = first.movers.keys();
            self.stay =
                movers.filter(|k| plan.mover_units.binary_search(k).is_err()).copied().collect();
        }
    }

    /// The units that stay for the held readers become stayers with that
    /// reason. A file that nobody may edit has no owned units, so the plan
    /// that holds it does not list them all.
    pub fn account(&mut self, fold: &mut FoldOutput) -> bool {
        let Some(first) = &self.first else { return false };
        let mut stayers: BTreeSet<_> = fold.stayer_units.iter().copied().collect();
        let known: BTreeSet<_> = fold.mover_units.iter().copied().collect();
        // A later pass may have moved one.
        self.stay.retain(|k| !known.contains(k));
        fold.stay_why.retain(|w| !self.stay.contains(&w.key));
        for key in &self.stay {
            stayers.insert(*key);
            fold.stay_why.push(StayWhy {
                key: *key,
                name: first.movers[key].clone(),
                rule: None,
                arm: REASON.to_owned(),
                via: Vec::new(),
                via_count: 0,
                at: None,
            });
        }
        let why: BTreeSet<_> = fold.stay_why.iter().map(|w| w.key).collect();
        for (key, reason) in first.stayers.iter().filter(|(k, _)| !known.contains(*k)) {
            if stayers.insert(*key) && !why.contains(key) {
                fold.stay_why.extend(reason.clone());
            }
        }
        fold.stay_why.sort_unstable_by_key(|w| w.key);
        fold.stayer_units = stayers.into_iter().collect();
        if let Some(table) = &mut fold.physical {
            table.partial = true;
        }
        true
    }

    pub fn json(&self) -> Value {
        let row = |r: &Row| {
            let image = if let Stage::Verify(n) = r.stage { json_u64(n) } else { Value::Null };
            json_obj(vec![
                ("observer", Value::Str(r.reader.to_string())),
                ("main", Value::Str(r.main.clone())),
                ("stage", Value::Str(r.stage.name().into())),
                ("round", json_u64(r.round)),
                ("image", image),
                ("cause", Value::Str(r.cause.name().into())),
                ("held", Value::Bool(self.is_held(&r.reader))),
            ])
        };
        let files: BTreeSet<_> = self.held.values().flatten().collect();
        json_obj(vec![
            ("readers", Value::Array(self.rows.iter().map(row).collect())),
            ("replans", json_u64(self.replans)),
            ("held_readers", json_u64(self.held.len() as u64)),
            ("held_files", json_u64(files.len() as u64)),
            ("held_movers", json_u64(self.stay.len() as u64)),
        ])
    }

    /// For the line that ends a run.
    pub fn line(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let readers: BTreeSet<_> = self.rows.iter().map(|r| r.reader).collect();
        let files: BTreeSet<_> = self.held.values().flatten().collect();
        format!(
            ", {} reader(s) lost, {} file(s) and {} mover(s) held for them",
            readers.len(),
            files.len(),
            self.stay.len()
        )
    }

    pub fn report(&self, err: &mut dyn Write) {
        for r in &self.rows {
            let image = match r.stage {
                Stage::Verify(n) => format!(" of image {n}"),
                _ => String::new(),
            };
            let held = if self.is_held(&r.reader) { "; the files it reads are held" } else { "" };
            let _ = writeln!(
                err,
                "slip: migrate run: {REASON}: reader {} ({}) gave no answer in {}{image} \
                 (round {}): {}{held}",
                r.reader,
                r.main,
                r.stage.name(),
                r.round,
                r.cause.name(),
            );
        }
    }
}
