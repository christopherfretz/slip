//! Content memory. Only a passing trial changes the live unit set.
use super::{
    BTreeMap, BTreeSet, Control, Delta, Digest, Files, ImageId, Judgment, Readers, Unit, UnitId,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Decision {
    Proposed,
    InTrial,
    Accepted,
    Refuted { control: ImageId, readers: Readers },
    Declined(&'static str),
    Withdrawn,
}

#[derive(Debug, Default)]
struct Refutation {
    attempts: u8,
    // A missing digest denotes the original bytes, including on restoration.
    inputs: BTreeMap<Vec<u8>, Option<Digest>>,
    retry: bool,
}

#[derive(Debug, Default)]
pub struct Ledger {
    pub history: Vec<(UnitId, Decision)>,
    pub requesters: BTreeMap<Delta, BTreeMap<Digest, Readers>>,
    refuted: BTreeMap<Delta, Refutation>,
    settled: BTreeSet<Delta>,
    live: BTreeSet<Delta>,
    declined: BTreeSet<Delta>,
    withdrawals: Vec<Unit>,
    pub(super) compounded: BTreeSet<Delta>,
}

impl Ledger {
    /// True for untried content or the one retry after an input changed.
    pub fn available(&self, delta: &Delta) -> bool {
        !matches!(delta, Delta::Insert { kind: "hard_pin", .. })
            && !self.settled.contains(delta)
            && !self.declined.contains(delta)
            && self.refuted.get(delta).is_none_or(|prior| prior.retry)
    }

    pub(super) fn collect(&mut self, proposals: Vec<Unit>, compounds: Vec<Unit>) -> Vec<Unit> {
        let mut units = Vec::new();
        // An extra repair is deliberately narrower than the retry after a
        // changed input. Only the unit joined with its repair gets this
        // exception, never the refuted unit alone.
        for unit in compounds {
            for delta in &unit.deltas {
                add_requests(self.requesters.entry(delta.clone()).or_default(), &unit.requesters);
            }
            Self::merge(&mut units, unit);
        }
        for mut unit in std::mem::take(&mut self.withdrawals).into_iter().chain(proposals) {
            for delta in &unit.deltas {
                add_requests(self.requesters.entry(delta.clone()).or_default(), &unit.requesters);
            }
            // Only live content satisfies a companion. A withdrawn or
            // refuted companion cannot silently turn a unit into a fragment.
            unit.deltas.retain(|d| !self.live.contains(d));
            if !unit.deltas.is_empty() && unit.deltas.iter().all(|d| self.available(d)) {
                Self::merge(&mut units, unit);
            }
        }
        units.sort_unstable_by(|a, b| a.deltas.cmp(&b.deltas));
        self.record(&units, &Decision::Proposed);
        units
    }

    pub(super) fn merge(units: &mut Vec<Unit>, mut unit: Unit) {
        // An intersecting pair of atomic units is itself indivisible.
        units.retain(|other| {
            if unit.deltas.is_disjoint(&other.deltas) {
                return true;
            }
            unit.deltas.extend(other.deltas.iter().cloned());
            add_requests(&mut unit.requesters, &other.requesters);
            false
        });
        units.push(unit);
    }

    pub(super) fn record(&mut self, units: &[Unit], decision: &Decision) {
        for unit in units {
            self.history.push((unit.deltas.clone(), decision.clone()));
        }
    }

    pub(super) fn decline(&mut self, units: &[Unit], reason: &'static str) {
        for unit in units {
            self.declined.extend(unit.deltas.iter().cloned());
        }
        self.record(units, &Decision::Declined(reason));
    }

    pub(super) fn refute<E>(
        &mut self,
        unit: &Unit,
        control: ImageId,
        files: &Files,
        trial: &Judgment<E>,
        readers: Readers,
    ) {
        let inputs = readers
            .iter()
            .flat_map(|id| trial.readers[id].inputs.iter())
            .map(|file| (file.clone(), files.get(file).copied()))
            .collect::<BTreeMap<_, _>>();
        for delta in &unit.deltas {
            let prior = self.refuted.entry(delta.clone()).or_default();
            prior.attempts += 1;
            prior.inputs.clone_from(&inputs);
            prior.retry = false;
        }
        self.record(std::slice::from_ref(unit), &Decision::Refuted { control, readers });
    }

    pub(super) fn commit<I, E>(
        &mut self,
        control: &mut Control<I, E>,
        units: &[Unit],
        next: &Judgment<E>,
        files: &Files,
    ) {
        self.declined.clear();
        for memory in self.refuted.values_mut() {
            memory.retry = memory.attempts == 1
                && memory.inputs.iter().any(|(path, old)| files.get(path) != old.as_ref());
        }
        for unit in units {
            control.accepted.retain(|prior| {
                if prior.iter().any(|old| unit.deltas.iter().any(|d| replaces(d, old))) {
                    for old in prior {
                        self.live.remove(old);
                    }
                    self.history.push((prior.clone(), Decision::Withdrawn));
                    return false;
                }
                true
            });
            self.settled.extend(unit.deltas.iter().cloned());
            if unit.deltas.iter().all(|d| matches!(d, Delta::Withdraw { .. })) {
                continue;
            }
            self.live.extend(unit.deltas.iter().cloned());
            control.accepted.insert(unit.deltas.clone());
            // Only rows present on entry count as requests. One that is gone
            // is positive evidence for keeping the insert, as is a requester
            // that is now accepted.
            let requested = unit
                .requesters
                .iter()
                .flat_map(|(&id, rows)| rows.iter().map(move |row| (id, row)))
                .filter(|(id, row)| {
                    control
                        .judgment
                        .readers
                        .get(id)
                        .is_some_and(|r| !r.accepted && r.rows.contains(*row))
                })
                .collect::<Vec<_>>();
            if !requested.is_empty()
                && requested.iter().all(|(id, row)| {
                    next.readers.get(id).is_some_and(|r| !r.accepted && r.rows.contains(*row))
                })
                && let Some(insert) = unit.deltas.iter().find(|d| matches!(d, Delta::Insert { .. }))
            {
                self.withdrawals
                    .push(Unit::one(Delta::Withdraw { target: Box::new(insert.clone()) }));
            }
        }
        self.record(units, &Decision::Accepted);
    }
}

fn replaces(new: &Delta, old: &Delta) -> bool {
    match (new, old) {
        (Delta::Withdraw { target }, _) => target.as_ref() == old,
        (Delta::Step { site, .. }, Delta::Step { site: prior, .. }) => site == prior,
        _ => false,
    }
}

pub(super) fn add_requests(to: &mut BTreeMap<Digest, Readers>, from: &BTreeMap<Digest, Readers>) {
    for (&id, rows) in from {
        to.entry(id).or_default().extend(rows);
    }
}
