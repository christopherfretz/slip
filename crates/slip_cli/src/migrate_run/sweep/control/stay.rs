//! WP-636. A rejection with no step left to try: a unit that moves stays. That
//! needs a new plan, since the names in the unit and those of its users are
//! then written for a unit that did not move. Its image is judged like any
//! other, and nothing here says that it is right.
use super::{
    BTreeMap, BTreeSet, Digest, EditSet, Measured, Physical, Projection, Value, apart, compare,
    json_obj, json_u64, protocol,
};
use crate::migrate_run::UnitTrack;
use crate::migrate_run::judge::{Basis, Driver};
use crate::migrate_run::second::trial;
use crate::migrate_run::sweep::site;
use slip_model::edits::Stance;
use slip_model::migrate::UnitRef;
use slip_model::{Phase, Shard};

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

impl Projection {
    /// Pin what is to stay after the search's last image was rejected, and
    /// give the round of that judgment. None if the search ended for another
    /// reason, if nothing is left to stay, or if the fold refuses that plan.
    /// `set` has the edits of that image. The searches so far took `judges` of
    /// the budget. If two more like the one before the latest stay do not fit in
    /// it, then all that the rejected readers read stays: a chain of stays does
    /// not take from the run what it does not touch.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn stay<I>(
        &mut self,
        result: &protocol::Outcome<I, Measured>,
        set: &EditSet,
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
        // THROWAWAY: what a stopped run would not write.
        let cut = basis.tracks.iter().filter(|t| rejected.contains(&t.observer.0)).map(|t| {
            let main = String::from_utf8_lossy(&t.main_path).into_owned();
            json_obj(vec![
                ("main", Value::Str(main)),
                ("why", Value::Str(m.rows.cause(t.observer))),
            ])
        });
        trial(
            "rejected",
            json_obj(vec![
                ("verify_round", json_u64(m.verdict.verify_round)),
                ("judgments_before", json_u64(judges)),
                ("judgments", json_u64(result.judgments)),
                ("movers", json_u64(movers.len() as u64)),
                ("readers", Value::Array(cut.collect())),
            ]),
        );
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
        // Then a type that a function which stays is found through, the units
        // that are named, what a name that no edit can write refers
        // to, the units around the names, and whole files.
        let (mut units, mut files) = (Units::new(), Vec::new());
        if last {
            (units, files) = self.whole_files(m, rejected, movers, basis.tracks, true);
        }
        if !apart.is_empty() {
            units = less;
        }
        let mut doubts: Vec<(Digest, bool, BTreeSet<Digest>)> = Vec::new();
        if units.is_empty() {
            units = Self::out_of_reach(set, m, rejected, movers, table, basis.tracks);
        }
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
            // An error can cause others, so the first one is tried alone. If
            // its reader has errors after that, then they are all taken: each
            // stay costs a plan.
            let again = m.errors.iter().filter(|(reader, _)| self.trace.erred.contains(reader));
            let again = again.flat_map(|(_, near)| near).map(|&key| (key, "diagnostic"));
            let around: Units =
                m.around.iter().map(|(&key, &why)| (key, why)).chain(again).collect();
            // A refusal names all that any use of its text needs: a macro's
            // body has one refusal for all its uses. So if it names a unit
            // around an error, only such units are taken.
            units = Self::refused_names(basis, m, rejected, movers);
            if units.keys().any(|key| around.contains_key(key)) {
                units.retain(|key, _| around.contains_key(key));
                let tried = m
                    .errors
                    .iter()
                    .filter(|(_, near)| near.iter().any(|key| units.contains_key(key)));
                self.trace.erred.extend(tried.map(|(reader, _)| reader));
            } else if units.is_empty() {
                units = around;
                self.trace.erred.extend(m.errors.keys());
            }
        }
        if units.is_empty() {
            (units, files) = self.whole_files(m, rejected, movers, basis.tracks, false);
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
        if apart.is_empty()
            && let Err(why) = refold(&with(&units), driver)
        {
            let why = Value::Str(why);
            let refused = json_obj(vec![("units", rows), ("files", files), ("why", why)]);
            self.trace.refused_stay = Some(refused);
            return None;
        }
        for (reader, named, units) in doubts {
            driver.images.hold(reader, named, units);
        }
        let round = m.verdict.verify_round;
        let why = m.unpublished(rejected, basis.tracks, self);
        trial(
            "stay",
            json_obj(vec![
                ("verify_round", json_u64(round)),
                ("units", rows.clone()),
                ("files", files.clone()),
            ]),
        );
        self.trace.stays.push(json_obj(vec![
            ("verify_round", json_u64(round)),
            ("judgments", json_u64(result.judgments)),
            ("units", rows),
            ("files", files),
            ("unpublished", why),
        ]));
        self.pin_related(&units, round);
        Some(round)
    }

    /// The moving types through which argument-dependent lookup found a function
    /// that this image leaves where it was. A plan lets such a type move, since
    /// it cannot tell if anything calls the function like that. So this is only
    /// asked about a reader that an error or a difference refutes, and which
    /// reads the function's file.
    fn out_of_reach(
        set: &EditSet,
        m: &Measured,
        rejected: &protocol::Readers,
        movers: &BTreeSet<Digest>,
        table: &Physical,
        tracks: &[UnitTrack],
    ) -> Units {
        let refuted = tracks.iter().filter(|t| rejected.contains(&t.observer.0));
        let refuted = refuted.filter(|t| m.rows.refuted(t.observer));
        let read: BTreeSet<_> = refuted.flat_map(|t| &t.inputs).collect();
        if read.is_empty() {
            return Units::new();
        }
        let (openings, moved) = Self::openings(table, set);
        let left: BTreeSet<_> = openings.into_iter().flat_map(|opening| opening.units).collect();
        let stays =
            |key: &Digest| !movers.contains(key) || (left.contains(key) && !moved.contains(key));
        let lost = table.reach_lost(&stays).into_iter().filter(|lost| {
            let function = match &lost.function {
                UnitRef::Keyed(key) => stays(key),
                UnitRef::Pinned | UnitRef::Fixed => true,
            };
            function && !stays(&lost.from) && read.contains(&lost.file)
        });
        lost.map(|lost| (lost.from, "adl_reach_lost")).collect()
    }

    /// The movers that a rejected reader's plan names where it refuses to write
    /// a name, at a place that an error or a difference refutes. Another reader
    /// can read the same text and find something else, so each reader's own
    /// refusal is read. One without a shard refused nothing.
    fn refused_names(
        basis: &Basis<'_>,
        m: &Measured,
        rejected: &protocol::Readers,
        movers: &BTreeSet<Digest>,
    ) -> Units {
        let shards = rejected.iter().filter_map(|id| {
            let read =
                basis.store.read_shard(&basis.plan_id, Phase::Map, basis.round, &Digest(*id));
            Shard::from_bytes(&read.ok()??).ok()?.edits
        });
        let mut named = Units::new();
        for edits in shards {
            for c in edits.claims.iter().filter(|c| c.stance == Stance::Refuse) {
                let at = site(&edits.files[c.file as usize].path, c.lo, c.hi);
                if m.failures.contains(&at) {
                    let keys = c.subjects.iter().filter(|key| movers.contains(key));
                    named.extend(keys.map(|&key| (key, "refused_name")));
                }
            }
        }
        named
    }

    /// The report of the units that stayed, and of those that could not.
    pub(super) fn stayed(&mut self) -> impl Iterator<Item = (String, Value)> + use<> {
        let stays = Value::Array(std::mem::take(&mut self.trace.stays));
        let refused = self.trace.refused_stay.take().map(|stay| ("refused_stay".into(), stay));
        [("stays".into(), stays)].into_iter().chain(refused)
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
            // With the files that only its compiler reads, if it is refused
            // for them (WP-713).
            let refusal = m.verdict.emitted.get(&track.observer);
            let more = refusal.into_iter().flat_map(|refusal| &refusal.unlisted);
            let all = track.inputs.iter().chain(more);
            let all = all.flat_map(|path| self.survey.moving(path, movers));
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
            units.extend(keys.iter().map(|&key| (key, reason)));
            files.push(Whole { reader: id, main, reason, why, held: keys.len(), units: keys });
        }
        (units, files)
    }
}
