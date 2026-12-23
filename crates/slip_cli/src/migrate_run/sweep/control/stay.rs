//! WP-636. A rejection with no step left to try: a unit that moves stays. That
//! needs a new plan, since the names in the unit and those of its users are
//! then written for a unit that did not move. Its image is judged like any
//! other, and nothing here says that it is right.
use super::{
    BTreeMap, BTreeSet, Digest, Measured, Physical, Prepared, Projection, Value, apart, compare,
    json_obj, json_u64, protocol,
};
use crate::migrate_run::UnitTrack;
use crate::migrate_run::judge::{Basis, Driver};

type Units = BTreeMap<Digest, &'static str>;

/// A reader for which every mover of a file stays, or of all it reads.
struct Whole {
    main: Value,
    reason: &'static str,
    why: String,
    held: usize,
}

impl Projection {
    /// Pin what is to stay after the search's last image was rejected, and
    /// give the round of that judgment. None if the search ended for another
    /// reason, if nothing is left to stay, or if the fold refuses that plan.
    pub(super) fn stay(
        &mut self,
        result: &protocol::Outcome<Prepared, Measured>,
        movers: &BTreeSet<Digest>,
        table: &Physical,
        basis: &Basis<'_>,
        driver: &Driver,
    ) -> Option<u64> {
        let ended = matches!(result.forward_stop, "nothing_to_propose" | "rounds_without_judgment")
            && matches!(result.stop, protocol::Stop::Rejected | protocol::Stop::GateRejected);
        let control = result.control.as_ref().filter(|_| ended)?;
        let m = &control.judgment.evidence;
        let rejected = control.rejected();
        // The units that are named come first, then those around the names.
        let moving = |units: &Units| -> Units {
            let units = units.iter().filter(|(key, _)| movers.contains(key));
            units.map(|(&key, &why)| (key, why)).collect()
        };
        // Before both comes less: the lookups that the plan itself breaks.
        let mut apart = apart::broken(&m.places, &rejected, &self.survey, movers, table);
        let refold = basis.refold?;
        let pins = self.pins.clone();
        let with =
            |units: Vec<Digest>| -> BTreeSet<_> { pins.iter().copied().chain(units).collect() };
        if !apart.is_empty() && refold(&with(apart.keys().copied().collect()), driver).is_err() {
            apart.clear();
        }
        let less = || (!apart.is_empty()).then(|| apart.iter().map(|(&k, a)| (k, a.why)).collect());
        let named = || {
            let named = [&m.units, &m.around].into_iter().map(moving);
            named.into_iter().find(|units| !units.is_empty())
        };
        let (units, files) = match less().or_else(named) {
            Some(units) => (units, Vec::new()),
            None => self.whole_files(m, &rejected, movers, basis.tracks),
        };
        if units.is_empty() {
            return None;
        }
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
            && let Err(why) = refold(&with(units.keys().copied().collect()), driver)
        {
            let why = Value::Str(why);
            let refused = json_obj(vec![("units", rows), ("files", files), ("why", why)]);
            self.trace.refused_stay = Some(refused);
            return None;
        }
        m.frame.restore(self);
        let round = m.verdict.verify_round;
        let why = m.unpublished(&rejected, basis.tracks, self);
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
    /// accepts the reader then may not mind the cause. Nothing wider is ever
    /// asked for.
    fn whole_files(
        &self,
        m: &Measured,
        rejected: &protocol::Readers,
        movers: &BTreeSet<Digest>,
        tracks: &[UnitTrack],
    ) -> (Units, Vec<Whole>) {
        let (mut units, mut files) = (Units::new(), Vec::new());
        for track in tracks.iter().filter(|t| rejected.contains(&t.observer.0)) {
            let id = track.observer;
            let own: BTreeSet<_> = self.survey.moving(&track.main_path, movers).collect();
            let wide = m.unverifiable.get(&id).filter(|u| !u.differs || own.is_empty());
            let (reason, why, held) = match wide {
                Some(u) => {
                    let all = track.inputs.iter().flat_map(|path| self.survey.moving(path, movers));
                    ("unverifiable", u.why.clone(), all.collect())
                }
                None => ("file", m.rows.cause(id), own),
            };
            if !held.is_empty() {
                let main = compare::main_of(tracks, id);
                files.push(Whole { main, reason, why, held: held.len() });
            }
            units.extend(held.into_iter().map(|key| (key, reason)));
        }
        files.sort_by_key(|file| std::cmp::Reverse(file.held));
        (units, files)
    }
}
