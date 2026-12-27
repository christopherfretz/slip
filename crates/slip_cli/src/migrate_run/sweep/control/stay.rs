//! WP-636. A rejection with no step left to try: a unit that moves stays. That
//! needs a new plan, since the names in the unit and those of its users are
//! then written for a unit that did not move. Its image is judged like any
//! other, and nothing here says that it is right.
use super::holds::StayHold;
use super::{
    BTreeMap, BTreeSet, Digest, Measured, Physical, Projection, Value, compare, json_obj, json_u64,
    protocol,
};
use crate::migrate_run::UnitTrack;
use crate::migrate_run::judge::{Basis, Driver};

type Units = BTreeMap<Digest, &'static str>;

/// A reader for which every mover of a file stays, or of all it reads.
struct Whole {
    reader: Digest,
    main: Value,
    reason: &'static str,
    why: String,
    held: usize,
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
        driver: &Driver,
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
        // The units that are named come first, then those around the names,
        // then whole files.
        let (mut units, mut files) = (Units::new(), Vec::new());
        if last {
            (units, files) = self.whole_files(m, rejected, movers, basis.tracks, true);
        }
        let mut answered: BTreeSet<_> = files.iter().map(|file| file.reader).collect();
        if units.is_empty() {
            units.clone_from(&m.units);
            answered =
                units.keys().filter_map(|key| m.rows.named.get(key)).flatten().copied().collect();
        }
        if units.is_empty() {
            units.clone_from(&m.around);
            answered =
                units.keys().filter_map(|key| m.rows.near.get(key)).flatten().copied().collect();
            // An error can cause others, so the first one is tried alone. If
            // its reader has errors after that, then they are all taken: each
            // stay costs a plan.
            let again = m.errors.iter().filter(|(reader, _)| self.trace.erred.contains(reader));
            let again: Vec<_> = again.filter(|(_, near)| !near.is_empty()).collect();
            answered.extend(again.iter().map(|(reader, _)| **reader));
            units.extend(again.iter().flat_map(|(_, near)| *near).map(|&key| (key, "diagnostic")));
            self.trace.erred.extend(m.errors.keys());
        }
        if units.is_empty() {
            (units, files) = self.whole_files(m, rejected, movers, basis.tracks, false);
            answered = files.iter().map(|file| file.reader).collect();
        }
        if units.is_empty() {
            return None;
        }
        let rows = units.iter().map(|(key, why)| {
            json_obj(vec![
                ("key", Value::Str(key.to_string())),
                ("name", table.label(key).map_or(Value::Null, |name| Value::Str(name.into()))),
                ("reason", Value::Str((*why).into())),
            ])
        });
        let rows = Value::Array(rows.collect());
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
        let pins = self.pins.iter().chain(units.keys()).copied().collect();
        let follows = match basis.refold?(&pins, driver) {
            Ok(follows) => follows,
            Err(why) => {
                let why = Value::Str(why);
                let refused = json_obj(vec![("units", rows), ("files", files), ("why", why)]);
                self.trace.refused_stay = Some(refused);
                return None;
            }
        };
        let round = m.verdict.verify_round;
        let why = m.unpublished(rejected, basis.tracks, self);
        self.trace.stays.push(json_obj(vec![
            ("verify_round", json_u64(round)),
            ("judgments", json_u64(result.judgments)),
            ("units", rows),
            ("files", files),
            ("unpublished", why),
        ]));
        let answered: protocol::Readers = answered.iter().map(|reader| reader.0).collect();
        let mut answered: protocol::Readers = answered.intersection(rejected).copied().collect();
        if answered.is_empty() {
            // An issue of the whole image names the units, and no reader does.
            answered.clone_from(rejected);
        }
        let keys = units.iter().map(|(key, &why)| (key, why.to_owned()));
        let hold = StayHold::new(basis.round + 1, keys, &follows, table);
        self.trace.run.push(hold.rows(m.rows.ids(&answered)), basis.tracks);
        self.pin_related(&units, round);
        Some(round)
    }

    /// What the last image of a search says of the holds before it. An image
    /// for which a reader is lost was not judged.
    pub(super) fn read_holds<I>(
        &mut self,
        plan: u64,
        result: &protocol::Outcome<I, Measured>,
        movers: &BTreeSet<Digest>,
    ) {
        let Some(control) = &result.control else { return };
        let (m, rejected) = (&control.judgment.evidence, control.rejected());
        if m.verdict.missing.is_empty() {
            let published = result.stop == protocol::Stop::Published;
            self.trace.run.read(plan, m.rows.ids(&rejected), movers, published);
        }
    }

    /// The report of the units that stayed, and of those that could not.
    pub(super) fn stayed(&mut self) -> impl Iterator<Item = (String, Value)> + use<> {
        let stays = Value::Array(std::mem::take(&mut self.trace.stays));
        let refused = self.trace.refused_stay.take().map(|stay| ("refused_stay".into(), stay));
        let holds = std::mem::take(&mut self.trace.run).report();
        [("stays".into(), stays)].into_iter().chain(holds).chain(refused)
    }

    /// No unit is named, so every mover of the rejected reader's own file
    /// stays. If no edit can cure the reader, then every mover of each file
    /// that it reads stays at once. With a real difference beside that cause
    /// its own file goes first: less can cure the difference, and what
    /// accepts the reader then may not mind the cause. If all this keeps
    /// nothing back, then every mover of all that the rejected readers read
    /// stays, and at once if this is the `last` stay. Nothing wider is ever
    /// asked for.
    fn whole_files(
        &self,
        m: &Measured,
        rejected: &protocol::Readers,
        movers: &BTreeSet<Digest>,
        tracks: &[UnitTrack],
        last: bool,
    ) -> (Units, Vec<Whole>) {
        let read = |track: &UnitTrack| {
            let all = track.inputs.iter().flat_map(|path| self.survey.moving(path, movers));
            all.collect::<BTreeSet<_>>()
        };
        let rejected = || tracks.iter().filter(|t| rejected.contains(&t.observer.0));
        let first = rejected().map(|track| {
            let id = track.observer;
            let own: BTreeSet<_> = self.survey.moving(&track.main_path, movers).collect();
            match m.unverifiable.get(&id).filter(|u| !u.differs || own.is_empty()) {
                Some(u) => (id, "unverifiable", u.why.clone(), read(track)),
                None => (id, "file", m.rows.cause(id), own),
            }
        });
        let mut held: Vec<_> = if last { Vec::new() } else { first.collect() };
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
            files.push(Whole { reader: id, main, reason, why, held: keys.len() });
            units.extend(keys.into_iter().map(|key| (key, reason)));
        }
        (units, files)
    }
}
