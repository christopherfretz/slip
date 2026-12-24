//! WP-636. A rejection with no step left to try: a unit that moves stays. That
//! needs a new plan, since the names in the unit and those of its users are
//! then written for a unit that did not move. Its image is judged like any
//! other, and nothing here says that it is right.
use super::{
    BTreeMap, BTreeSet, Digest, Measured, Physical, Prepared, Projection, Value, compare, json_obj,
    json_u64, protocol, shared,
};
use crate::migrate_run::judge::{Basis, Driver};

type Units = BTreeMap<Digest, &'static str>;

/// A reader for which every mover of a file stays, or of all it reads, or
/// those that a text serves which another reader reads too.
struct Whole {
    main: Value,
    reason: &'static str,
    why: String,
    held: usize,
    shared: Option<(Value, Value)>,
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
        let named = [&m.units, &m.around].into_iter().map(moving).find(|units| !units.is_empty());
        let (units, files) = match named {
            Some(units) => (units, Vec::new()),
            None => self.whole_files(m, &rejected, movers, table, basis),
        };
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
            let mut fields = vec![
                ("main", file.main),
                ("reason", Value::Str(file.reason.into())),
                ("why", Value::Str(file.why)),
                ("held", json_u64(file.held as u64)),
            ];
            if let Some((place, other)) = file.shared {
                fields.extend([("place", place), ("other", other)]);
            }
            json_obj(fields)
        });
        let files = Value::Array(files.collect());
        // The search is over, so its answer stands if there is no such plan.
        let pins = self.pins.iter().chain(units.keys()).copied().collect();
        if let Err(why) = basis.refold?.0(&pins, driver) {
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

    /// No unit is named. A reader can be rejected at a text that another one
    /// reads too, and that needs to be different for the two. Then what this
    /// text serves stays. The reader's own movers would not change that.
    ///
    /// Else every mover of the reader's own file stays. If no edit can cure
    /// the reader, then every mover of each file that it reads stays at once.
    /// With a real difference beside that cause its own file goes first: less
    /// can cure the difference, and what accepts the reader then may not mind
    /// the cause. Nothing wider is ever asked for.
    fn whole_files(
        &self,
        m: &Measured,
        rejected: &protocol::Readers,
        movers: &BTreeSet<Digest>,
        table: &Physical,
        basis: &Basis<'_>,
    ) -> (Units, Vec<Whole>) {
        let tracks = basis.tracks;
        let texts = shared::Texts { p: self, m, movers, table, basis, rejected };
        let (mut units, mut files) = (Units::new(), Vec::new());
        for track in tracks.iter().filter(|t| rejected.contains(&t.observer.0)) {
            let id = track.observer;
            let main = || compare::main_of(tracks, id);
            let why = || m.rows.cause(id);
            let mut share = |texts: Vec<shared::Text>| {
                let reason = "shared_text";
                for text in &texts {
                    let shared = Some((text.place(), compare::main_of(tracks, text.other)));
                    let held = text.units.len();
                    files.push(Whole { main: main(), reason, why: why(), held, shared });
                    units.extend(text.units.iter().map(|&key| (key, reason)));
                }
                !texts.is_empty()
            };
            if share(texts.of_rows(track)) {
                continue;
            }
            let own: BTreeSet<_> = self.survey.moving(&track.main_path, movers).collect();
            let wide = m.unverifiable.get(&id).filter(|u| !u.differs || own.is_empty());
            let (reason, why, held) = match wide {
                Some(u) => {
                    let all = track.inputs.iter().flat_map(|path| self.survey.moving(path, movers));
                    ("unverifiable", u.why.clone(), all.collect())
                }
                None => ("file", why(), own),
            };
            // The rows can all lie where a name is used, and not at the text
            // through which it is found.
            if held.is_empty() && share(texts.directives(track)) {
                continue;
            }
            if !held.is_empty() {
                files.push(Whole { main: main(), reason, why, held: held.len(), shared: None });
            }
            units.extend(held.into_iter().map(|key| (key, reason)));
        }
        files.sort_by_key(|file| std::cmp::Reverse(file.held));
        (units, files)
    }
}
