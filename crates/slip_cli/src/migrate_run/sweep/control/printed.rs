//! WP-886. What printed arguments name stays on trial. An entity that stays can
//! itself take a right image away: a call that finds its function only through a
//! class does not compile once that class alone stays. Then what was held is given
//! back, and the run goes on from where it was, as if no such step had been
//! taken (`spec/landed/migrate/WP-863.md` §6).
use super::holds::RowId;
use super::stay::{Units, Whole};
use super::*;
use crate::migrate_run::UnitTrack;
use crate::migrate_run::second::{Refusal, Stayed};

/// The words of a refusal and the first symbol that differs.
type Said = (String, Option<String>);

/// The run before a stay, as far as a stay changes it.
pub(super) struct Before {
    /// How many holds and entries of the report there were.
    holds: usize,
    stays: usize,
    narrow: BTreeMap<Digest, Narrow>,
    erred: BTreeSet<Digest>,
    openings: BTreeSet<(Vec<u8>, u64)>,
    stayed: Stayed,
    /// Why the readers were rejected.
    rows: BTreeSet<RowId>,
    said: BTreeMap<Digest, Said>,
}

/// The steps for printed arguments that one stay has.
#[derive(Default)]
pub(super) struct Taken {
    /// What stays for each reader that prints.
    names: BTreeMap<Digest, BTreeSet<Digest>>,
    /// What would have stayed for these readers without the step.
    instead: BTreeSet<Digest>,
}

struct Trial {
    before: Before,
    taken: Taken,
    /// What the fold keeps back with it.
    follows: BTreeSet<Digest>,
}

/// The trials of the run that were not given back.
#[derive(Default)]
pub(in super::super) struct Printing {
    trials: Vec<Trial>,
    /// The readers that have no such step any more.
    over: BTreeSet<Digest>,
    /// Something was given back.
    again: bool,
    /// No reader has such a step any more.
    off: bool,
}

/// What a stay is about to hold.
pub(super) struct Next<'a> {
    pub units: &'a Units,
    pub files: &'a [Whole],
    pub answered: &'a BTreeSet<Digest>,
    /// The readers that have a step for their printed arguments in it.
    pub prints: &'a BTreeSet<Digest>,
    /// What it holds for what the emitted code of a reader names.
    pub doubts: &'a [(Digest, bool, BTreeSet<Digest>)],
}

impl Taken {
    pub fn add(&mut self, reader: Digest, names: BTreeSet<Digest>, instead: BTreeSet<Digest>) {
        self.names.insert(reader, names);
        self.instead.extend(instead);
    }

    pub fn readers(&self) -> BTreeSet<Digest> {
        self.names.keys().copied().collect()
    }
}

impl Printing {
    /// Whether `reader` can have such a step. It and a step after it cost a plan
    /// each, the way back another one, and then come the steps that there are
    /// without it. The `left` judgments have to do for that if a plan takes `each`.
    pub fn may(&self, reader: Digest, left: u64, each: u64) -> bool {
        !self.off && !self.over.contains(&reader) && left >= each.saturating_mul(6)
    }

    pub(super) fn begin(&mut self, before: Before, taken: Taken) {
        self.trials.push(Trial { before, taken, follows: BTreeSet::new() });
    }

    /// `keys` stay with what the last trial holds.
    pub fn follow(&mut self, keys: impl IntoIterator<Item = Digest>) {
        if let Some(trial) = self.trials.last_mut() {
            trial.follows.extend(keys);
        }
    }

    /// Every reader for which something stays on trial.
    pub fn readers(&self) -> BTreeSet<Digest> {
        self.trials.iter().flat_map(|trial| trial.taken.readers()).collect()
    }
}

impl Projection {
    pub(super) fn before(
        &self,
        m: &Measured,
        (rejected, open): (&protocol::Readers, &protocol::Readers),
        driver: &Driver,
    ) -> Before {
        Before {
            holds: self.trace.run.len(),
            stays: self.trace.stays.len(),
            narrow: self.trace.unconfirmed.clone(),
            erred: self.trace.erred.clone(),
            openings: self.trace.refused_before.clone(),
            stayed: driver.images.stayed(),
            rows: m.row_ids(rejected, open).into_iter().collect(),
            said: m.verdict.emitted.iter().map(|(&id, refusal)| (id, said(refusal))).collect(),
        }
    }

    /// What stays for a changed text if there is no step for printed arguments. If the
    /// reader is on trial already, the first step has it.
    pub(super) fn without_printing(
        &self,
        m: &Measured,
        (reader, refusal): (Digest, &Refusal),
        movers: &BTreeSet<Digest>,
        tracks: &[UnitTrack],
    ) -> BTreeSet<Digest> {
        if self.trace.printing.readers().contains(&reader) {
            return BTreeSet::new();
        }
        let narrow = self.trace.unconfirmed.get(&reader).cloned();
        if narrow.unwrap_or_default().takes(refusal) {
            return refusal.movers.clone();
        }
        let reader = protocol::Readers::from([reader.0]);
        self.whole_files(m, &reader, movers, tracks, false).0.into_keys().collect()
    }

    /// The readers whose printed names have to be given back, for they may be why
    /// `next` holds what would not have to stay without them. That is so if a reader
    /// is rejected for a reason that it did not have before, and it is one of these
    /// readers or declares such a name in a file that it reads.
    pub(super) fn blamed(
        &self,
        m: &Measured,
        rejected: &protocol::Readers,
        next: &Next<'_>,
        tracks: &[UnitTrack],
    ) -> BTreeSet<Digest> {
        let printing = &self.trace.printing;
        let all = printing.readers();
        if next.units.is_empty() || all.is_empty() {
            return all;
        }
        let taken = printing.trials.iter().map(|trial| &trial.taken);
        let ours: BTreeSet<_> =
            taken.flat_map(|t| t.names.values().flatten().chain(&t.instead)).collect();
        let mut blamed = BTreeSet::new();
        for &reader in next.answered {
            // The steps for a changed text are those that there are without the trial.
            let texts = m.verdict.emitted.get(&reader).is_some_and(|refusal| refusal.texts);
            let narrow = next.doubts.iter().any(|doubt| doubt.0 == reader);
            if narrow && texts && (all.contains(&reader) || next.prints.contains(&reader)) {
                continue;
            }
            if next.of(m, reader).iter().all(|unit| ours.contains(unit)) {
                continue;
            }
            let rows = m.row_ids(rejected, &protocol::Readers::from([reader.0]));
            let now = m.verdict.emitted.get(&reader).map(said);
            let track = tracks.iter().find(|track| track.observer == reader);
            let declares = |names: &BTreeSet<Digest>| {
                let files = track.into_iter().flat_map(|track| &track.inputs);
                files.into_iter().any(|path| self.survey.moving(path, names).next().is_some())
            };
            for Trial { before, taken, follows } in &printing.trials {
                let old = rows.iter().all(|row| before.rows.contains(row));
                if old && now.as_ref() == before.said.get(&reader) {
                    continue;
                }
                if all.contains(&reader) {
                    blamed.extend(taken.names.contains_key(&reader).then_some(reader));
                    continue;
                }
                let tied = declares(follows);
                let names = taken.names.iter().filter(|(_, names)| tied || declares(names));
                blamed.extend(names.map(|(reader, _)| *reader));
            }
        }
        blamed
    }

    /// Give back what stays since the first step for the printed arguments of one
    /// of `readers`, which have no other such step. The next plan is that of the
    /// image which was judged before it. The second time no reader has one any
    /// more, so there are at most two ways back.
    pub(super) fn give_back(
        &mut self,
        mut readers: BTreeSet<Digest>,
        table: &Physical,
        driver: &mut Driver,
        (round, judgments, why): (u64, u64, Value),
    ) -> Option<u64> {
        let printing = &mut self.trace.printing;
        if std::mem::replace(&mut printing.again, true) {
            printing.off = true;
            readers = printing.readers();
        }
        let of = |trial: &Trial| trial.taken.names.keys().any(|reader| readers.contains(reader));
        let first = printing.trials.iter().position(of)?;
        let before = printing.trials.drain(first..).next()?.before;
        printing.over.extend(readers);
        self.trace.unconfirmed = before.narrow;
        self.trace.erred = before.erred;
        self.trace.refused_before = before.openings;
        driver.images.give_back(&before.stayed);
        let back = self.trace.run.give_back(before.holds);
        self.pins.retain(|key| !back.contains(key));
        let name = |key| table.label(key).map_or(Value::Null, |name| Value::Str(name.into()));
        let back = back
            .iter()
            .map(|key| json_obj(vec![("key", Value::Str(key.to_string())), ("name", name(key))]));
        self.trace.stays.push(json_obj(vec![
            ("verify_round", json_u64(round)),
            ("judgments", json_u64(judgments)),
            ("units", Value::Array(vec![])),
            ("files", Value::Array(vec![])),
            ("given_back", Value::Array(back.collect())),
            ("kept_stays", json_u64(before.stays as u64)),
            ("unpublished", why),
        ]));
        Some(round)
    }
}

impl Next<'_> {
    /// What stays for `reader`: all of it, if nothing says for whom.
    fn of(&self, m: &Measured, reader: Digest) -> BTreeSet<Digest> {
        if let Some((_, _, units)) = self.doubts.iter().find(|doubt| doubt.0 == reader) {
            return units.clone();
        }
        if let Some(file) = self.files.iter().find(|file| file.reader == reader) {
            return file.units.clone();
        }
        let has = |unit: &Digest| {
            let rows = [&m.rows.named, &m.rows.near].map(|rows| rows.get(unit));
            rows.into_iter().flatten().any(|readers| readers.contains(&reader))
                || m.errors.get(&reader).is_some_and(|near| near.contains(unit))
        };
        let own: BTreeSet<_> = self.units.keys().filter(|unit| has(unit)).copied().collect();
        if own.is_empty() { self.units.keys().copied().collect() } else { own }
    }
}

fn said(refusal: &Refusal) -> Said {
    (refusal.why.clone(), refusal.first.clone())
}
