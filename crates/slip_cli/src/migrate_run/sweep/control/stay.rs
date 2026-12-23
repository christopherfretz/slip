//! WP-636. A rejection that names a moving unit, with no step left to try:
//! the unit stays. That needs a new plan, since the names in the unit and
//! those of its users are then written for a unit that did not move. Its image
//! is judged like any other, and nothing here says that it is right.
use super::{
    BTreeMap, BTreeSet, Digest, Measured, Physical, Prepared, Projection, Value, json_obj,
    json_u64, protocol,
};
use crate::migrate_run::UnitTrack;

impl Projection {
    /// Pin the moving units that the search's last image was rejected for, and
    /// give the round of that judgment. None if the search ended for another
    /// reason, or if no moving unit is named.
    pub(super) fn stay(
        &mut self,
        result: &protocol::Outcome<Prepared, Measured>,
        movers: &BTreeSet<Digest>,
        table: &Physical,
        tracks: &[UnitTrack],
    ) -> Option<u64> {
        let ended = matches!(result.forward_stop, "nothing_to_propose" | "rounds_without_judgment")
            && matches!(result.stop, protocol::Stop::Rejected | protocol::Stop::GateRejected);
        let control = result.control.as_ref().filter(|_| ended)?;
        let m = &control.judgment.evidence;
        // The units that are named come first, then those around the names.
        let moving = |units: &BTreeMap<Digest, &'static str>| -> BTreeMap<_, _> {
            let units = units.iter().filter(|(key, _)| movers.contains(key));
            units.map(|(&key, &why)| (key, why)).collect()
        };
        let units =
            [&m.units, &m.around].into_iter().map(moving).find(|units| !units.is_empty())?;
        m.frame.restore(self);
        let round = m.verdict.verify_round;
        let rows = units.iter().map(|(key, why)| {
            json_obj(vec![
                ("key", Value::Str(key.to_string())),
                ("name", table.label(key).map_or(Value::Null, |name| Value::Str(name.into()))),
                ("reason", Value::Str((*why).into())),
            ])
        });
        let rows = Value::Array(rows.collect());
        let why = m.unpublished(&control.rejected(), tracks, self);
        self.trace.stays.push(json_obj(vec![
            ("verify_round", json_u64(round)),
            ("judgments", json_u64(result.judgments)),
            ("units", rows),
            ("unpublished", why),
        ]));
        self.pin_related(&units, round);
        Some(round)
    }
}
