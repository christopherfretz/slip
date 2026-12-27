//! WP-636. A rejection with no step left to try: a unit that moves stays. That
//! needs a new plan, since the names in the unit and those of its users are
//! then written for a unit that did not move. Its image is judged like any
//! other, and nothing here says that it is right.
use super::{
    BTreeMap, BTreeSet, Digest, Measured, Physical, Projection, Trace, Value, apart, compare,
    json_obj, json_u64, protocol,
};
use crate::migrate_run::UnitTrack;
use crate::migrate_run::judge::{Basis, Driver};
use crate::migrate_run::reach;

type Units = BTreeMap<Digest, &'static str>;

/// A reader for which every mover of a file stays, or of all it reads.
struct Whole {
    reader: Digest,
    units: BTreeSet<Digest>,
    main: Value,
    reason: &'static str,
    why: String,
    held: usize,
}

/// How much a stay of whole files takes at once.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The reader's own file, and all that it reads in the next stay.
    Narrow,
    /// TRIAL (WP-818): all that it reads, in one stay. Nothing in it is edited
    /// then, so the reader is unchanged.
    Wide,
    /// The last stay of the budget.
    Last,
}

impl Trace {
    /// WP-819: the units that a trial kept back before the first plan, or was
    /// to, had the fold not refused that plan. No image was judged for them.
    pub(in super::super::super) fn stay_at_plan(
        &mut self,
        units: Vec<Value>,
        folds: u64,
        refused: Option<String>,
    ) {
        let mut stay = vec![("units", Value::Array(units)), ("files", Value::Array(vec![]))];
        if let Some(why) = refused {
            stay.push(("why", Value::Str(why)));
            self.refused_stay = Some(json_obj(stay));
        } else {
            stay.push((reach::FOLDS, json_u64(folds)));
            self.stays.push(json_obj(stay));
        }
    }
}

impl Projection {
    /// Pin what is to stay after the search's last image was rejected, and
    /// give the round of that judgment. None if the search ended for another
    /// reason, if nothing is left to stay, or if the fold refuses that plan.
    /// The searches so far took `judges` of the budget. If two more like the one
    /// before the latest stay do not fit in it, then all that the rejected
    /// readers read stays: a chain of stays does not take from the run what it
    /// does not touch.
    pub(super) fn stay<I>(
        &mut self,
        result: &protocol::Outcome<I, Measured>,
        movers: &BTreeSet<Digest>,
        table: &Physical,
        basis: &Basis<'_>,
        driver: &mut Driver,
        judges: u64,
    ) -> Option<u64> {
        let left = basis.args.judge_rounds.saturating_sub(judges);
        let before = self.trace.stays.last().and_then(|stay| stay.get("judgments"));
        let last = left > 0 && left < 2 * before.and_then(Value::as_u64).unwrap_or(1);
        let ended = result.forward_stop == "nothing_to_propose"
            && matches!(result.stop, protocol::Stop::Rejected | protocol::Stop::GateRejected);
        let control = result.control.as_ref().filter(|_| ended)?;
        let (m, rejected) = (&control.judgment.evidence, &control.rejected());
        // A trial that was refused leaves no pin for the next plan.
        m.frame.restore(self);
        let refold = basis.refold?;
        let pins = self.pins.clone();
        let with = |units: &Units| pins.iter().chain(units.keys()).copied().collect();
        // First comes less than a unit that is named: the lookups that the plan
        // itself breaks. If the fold refuses that, the wider stays follow, and
        // the last stay of the budget has no room for a smaller one.
        let mut apart = BTreeMap::new();
        if !last {
            apart = apart::broken(&m.places, rejected, &self.survey, movers, table);
        }
        let less: Units = apart.iter().map(|(&key, unit)| (key, unit.why)).collect();
        if !less.is_empty() && refold(&with(&less), driver).is_err() {
            apart.clear();
        }
        // Then what a refuted site named before the edits: if it stays, the site
        // may name it again. Then come the units that are named, those around
        // the names, and whole files.
        let (mut units, mut files) = (Units::new(), Vec::new());
        if last {
            (units, files) = self.whole_files(m, rejected, movers, basis.tracks, Step::Last);
        }
        if !apart.is_empty() {
            units = less;
        }
        if units.is_empty() {
            units.clone_from(&m.before);
        }
        let mut doubts: Vec<(Digest, bool, BTreeSet<Digest>)> = Vec::new();
        if units.is_empty() {
            units.clone_from(&m.units);
            // A difference in what is emitted names units too. One stay for
            // them, and the reader is compared again.
            for (&reader, refusal) in &m.verdict.emitted {
                if self.trace.unconfirmed.insert(reader) && !refusal.movers.is_empty() {
                    units.extend(refusal.movers.iter().map(|&unit| (unit, "emitted")));
                    doubts.push((reader, true, refusal.movers.clone()));
                }
            }
        }
        if units.is_empty() {
            units.clone_from(&m.around);
            // An error can cause others, so the first one is tried alone. If
            // its reader has errors after that, then they are all taken: each
            // stay costs a plan.
            let again = m.errors.iter().filter(|(reader, _)| self.trace.erred.contains(reader));
            units.extend(again.flat_map(|(_, near)| near).map(|&key| (key, "diagnostic")));
            self.trace.erred.extend(m.errors.keys());
        }
        // A kept text still names what moves: hold what the plan's refusal of
        // that name says would have to stay.
        if units.is_empty() {
            for at in &m.failures {
                let named = self.refusals.named(at).filter(|key| movers.contains(key));
                units.extend(named.map(|key| (key, "refused_name")));
            }
        }
        if units.is_empty() {
            let stays = self.trace.stays.iter().filter_map(|stay| stay.get("units")?.as_array());
            let held = stays.flatten().filter_map(|unit| unit.get("key")?.as_str());
            let held: BTreeSet<_> = held.map(ToOwned::to_owned).collect();
            for track in basis.tracks.iter().filter(|t| rejected.contains(&t.observer.0)) {
                for path in &track.inputs {
                    let Some(roots) = table.roots.get(path) else { continue };
                    let beside = self.refusals.beside(&self.survey, path, roots, &held);
                    let beside = beside.intersection(movers);
                    units.extend(beside.map(|&key| (key, "refused_opening")));
                }
            }
        }
        if units.is_empty() {
            let step = if driver.trial.wide { Step::Wide } else { Step::Narrow };
            (units, files) = self.whole_files(m, rejected, movers, basis.tracks, step);
            // TRIAL (WP-818): if the fold cannot keep all that these readers
            // read, then all goes that the readers beside them read, once.
            if driver.trial.wide && !units.is_empty() && refold(&with(&units), driver).is_err() {
                let beside = self.beside(rejected, movers, basis.tracks);
                units.extend(beside.into_iter().map(|key| (key, "inputs")));
            }
        }
        if units.is_empty() {
            return None;
        }
        doubts.extend(
            files
                .iter_mut()
                .filter(|f| m.verdict.emitted.contains_key(&f.reader))
                .map(|file| (file.reader, false, std::mem::take(&mut file.units))),
        );
        let rows = units.iter().map(|(key, why)| {
            let mut row = vec![
                ("key", Value::Str(key.to_string())),
                ("name", table.label(key).map_or(Value::Null, |name| Value::Str(name.into()))),
                ("reason", Value::Str((*why).into())),
            ];
            row.extend(apart.get(key).map(|a| ("lookups", a.report(basis.tracks))));
            json_obj(row)
        });
        let mut rows: Vec<_> = rows.collect();
        let files = files.into_iter().map(|file| {
            json_obj(vec![
                ("main", file.main),
                ("reason", Value::Str(file.reason.into())),
                ("why", Value::Str(file.why)),
                ("held", json_u64(file.held as u64)),
            ])
        });
        let files = Value::Array(files.collect());
        // The search is over, so its answer stands if there is no such plan.
        // WP-819, a trial. The fold closes the ties of what stays, and what is
        // found only through all that stays then joins it, until nothing does.
        // Without the trial the units of `apart` were folded above.
        let mut staying: BTreeSet<_> = with(&units);
        let (mut reached, mut folds) = (BTreeMap::new(), 0);
        let refused = loop {
            if !reach::enabled() && !apart.is_empty() {
                break None;
            }
            let follows = match refold(&staying, driver) {
                Ok(follows) => follows,
                Err(why) => break Some(why),
            };
            folds += 1;
            if !reach::enabled() {
                break None;
            }
            let held = table.reach_group(&|key| {
                basis.fold.stay_set.contains(key)
                    || staying.contains(key)
                    || follows.contains_key(key)
            });
            if held.is_empty() {
                break None;
            }
            staying.extend(held.keys());
            reached.extend(held);
        };
        rows.extend(reach::rows(&reached, table));
        let rows = Value::Array(rows);
        if let Some(why) = refused {
            let why = Value::Str(why);
            let refused = json_obj(vec![("units", rows), ("files", files), ("why", why)]);
            self.trace.refused_stay = Some(refused);
            return None;
        }
        for (reader, named, units) in doubts {
            driver.images.hold(reader, named, units);
        }
        units.extend(reached.into_keys().map(|key| (key, reach::REASON)));
        let round = m.verdict.verify_round;
        let why = m.unpublished(rejected, basis.tracks, self);
        let mut stay = vec![
            ("verify_round", json_u64(round)),
            ("judgments", json_u64(result.judgments)),
            ("original_text_judgments", json_u64(result.last_judgments)),
            ("units", rows),
            ("files", files),
            ("unpublished", why),
        ];
        if reach::enabled() {
            stay.push((reach::FOLDS, json_u64(folds)));
        }
        self.trace.stays.push(json_obj(stay));
        self.pin_related(&units, round);
        let reached = units.iter().filter(|(_, why)| **why == reach::REASON);
        self.trace.causes.extend(reached.map(|(&key, &why)| (key, why.to_owned())));
        Some(round)
    }

    /// The report of the units that stayed, and of those that could not.
    pub(super) fn stayed(&mut self) -> impl Iterator<Item = (String, Value)> + use<> {
        let stays = Value::Array(std::mem::take(&mut self.trace.stays));
        let refused = self.trace.refused_stay.take().map(|stay| ("refused_stay".into(), stay));
        let plans = std::mem::take(&mut self.trace.plans);
        let plans = (!plans.is_empty()).then(|| ("plans".into(), Value::Array(plans)));
        [("stays".into(), stays)].into_iter().chain(refused).chain(plans)
    }

    /// No unit is named, so every mover of the rejected reader's own file
    /// stays. If no edit can cure the reader, then every mover of each file
    /// that it reads stays at once. With a real difference beside that cause
    /// its own file goes first: less can cure the difference, and what
    /// accepts the reader then may not mind the cause. If all this keeps
    /// nothing back, then every mover of all that the rejected readers read
    /// stays, and at once if this is the `last` stay. Nothing wider is ever
    /// asked for. In a [`Step::Wide`] a reader's own file does not go first.
    fn whole_files(
        &self,
        m: &Measured,
        rejected: &protocol::Readers,
        movers: &BTreeSet<Digest>,
        tracks: &[UnitTrack],
        step: Step,
    ) -> (Units, Vec<Whole>) {
        let read = |track: &UnitTrack| {
            // With the files that only its compiler reads, if it is refused
            // for them (WP-713).
            let refusal = m.verdict.emitted.get(&track.observer);
            let more = refusal.into_iter().flat_map(|refusal| &refusal.unlisted);
            let all = track.inputs.iter().chain(more);
            let all = all.flat_map(|path| self.survey.moving(path, movers));
            all.collect::<BTreeSet<_>>()
        };
        // What one that verify accepts by itself reads is no reason for
        // anything. The reader that was not compared is.
        let cause = |t: &&UnitTrack| {
            rejected.contains(&t.observer.0) && !m.bystanders.contains(&t.observer)
        };
        let alone = !tracks.iter().any(|t| cause(&t));
        let rejected =
            || {
                tracks.iter().filter(move |t| {
                    if alone { rejected.contains(&t.observer.0) } else { cause(t) }
                })
            };
        let first = rejected().map(|track| {
            let id = track.observer;
            let own: BTreeSet<_> = self.survey.moving(&track.main_path, movers).collect();
            match m.unverifiable.get(&id).filter(|u| !u.differs || own.is_empty()) {
                Some(u) => (id, "unverifiable", u.why.clone(), read(track)),
                None if step == Step::Wide => (id, "inputs", m.rows.cause(id), read(track)),
                None => (id, "file", m.rows.cause(id), own),
            }
        });
        let mut held: Vec<_> = if step == Step::Last { Vec::new() } else { first.collect() };
        if held.iter().all(|(.., units)| units.is_empty()) {
            let all = rejected().map(|track| {
                let id = track.observer;
                (id, "inputs", m.rows.cause(id), read(track))
            });
            held = all.collect();
        }
        held.retain(|(.., units)| !units.is_empty());
        let (mut units, mut files) = (Units::new(), Vec::new());
        for (id, reason, why, keys) in held {
            let main = compare::main_of(tracks, id);
            units.extend(keys.iter().map(|&key| (key, reason)));
            files.push(Whole { reader: id, main, reason, why, held: keys.len(), units: keys });
        }
        (units, files)
    }

    /// The movers of all files of each reader that reads a file with a mover
    /// which a rejected reader reads too.
    fn beside(
        &self,
        rejected: &protocol::Readers,
        movers: &BTreeSet<Digest>,
        tracks: &[UnitTrack],
    ) -> BTreeSet<Digest> {
        let edited = |path: &&Vec<u8>| self.survey.moving(path, movers).next().is_some();
        let own = tracks.iter().filter(|t| rejected.contains(&t.observer.0));
        let shared: BTreeSet<_> = own.flat_map(|t| &t.inputs).filter(edited).collect();
        let near = tracks.iter().filter(|t| t.inputs.iter().any(|path| shared.contains(path)));
        near.flat_map(|t| &t.inputs).flat_map(|path| self.survey.moving(path, movers)).collect()
    }
}
