//! Content memory. Only a passing trial changes the live unit set.
use super::{
    BTreeMap, BTreeSet, Control, Delta, Digest, Files, ImageId, Judgment, Readers, Unit, UnitId,
};
use std::ops::Bound;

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
    /// The refuted units that are one choice ([`Unit::whole`]).
    choices: BTreeSet<UnitId>,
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
            if !unit.deltas.is_empty()
                && !self.choices.contains(&unit.deltas)
                && unit.deltas.iter().all(|d| self.available(d))
            {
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
            unit.whole &= other.whole;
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

    pub(in super::super) fn decline(&mut self, units: &[Unit], reason: &'static str) {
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
        if unit.whole {
            self.choices.insert(unit.deltas.clone());
            self.record(std::slice::from_ref(unit), &Decision::Refuted { control, readers });
            return;
        }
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
        let mut whole = control.accepted.clone();
        for unit in units {
            self.replace(&mut control.accepted, unit);
            self.settled.extend(unit.deltas.iter().cloned());
            // Two units joined over a common part can write one site twice.
            let kept = last_writes(&unit.deltas);
            if only_withdraws(&kept) {
                continue;
            }
            whole.insert(unit.deltas.clone());
            self.live.extend(kept.iter().cloned());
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
            {
                // Each on its own: one may be of use to another reader.
                let inserts = kept.iter().filter(|d| matches!(d, Delta::Insert { .. }));
                self.withdrawals.extend(
                    inserts.map(|d| Unit::one(Delta::Withdraw { target: Box::new(d.clone()) })),
                );
            }
            control.accepted.insert(kept);
        }
        self.record(units, &Decision::Accepted);
        // Only the result counts: no entry for what two units of this batch
        // made of a third in between.
        for gone in whole.difference(&control.accepted) {
            self.history.push((gone.clone(), Decision::Withdrawn));
        }
        for rest in control.accepted.difference(&whole) {
            self.history.push((rest.clone(), Decision::Accepted));
        }
    }

    /// The control has the units of `prior` again and not those of `now`.
    pub(super) fn go_back(&mut self, now: &BTreeSet<UnitId>, prior: &BTreeSet<UnitId>) {
        self.live = prior.iter().flatten().cloned().collect();
        self.withdrawals.clear();
        for gone in now.difference(prior) {
            self.history.push((gone.clone(), Decision::Withdrawn));
        }
        for back in prior.difference(now) {
            self.history.push((back.clone(), Decision::Accepted));
        }
    }

    /// Take the deltas that `unit` replaces out of the accepted units. The
    /// other parts of such a unit are still in the image, so they stay.
    fn replace(&mut self, accepted: &mut BTreeSet<UnitId>, unit: &Unit) {
        let gone = |old: &Delta| unit.deltas.iter().any(|d| replaces(d, old));
        for prior in accepted.extract_if(.., |p| p.iter().any(gone)).collect::<Vec<_>>() {
            let (old, rest): (UnitId, UnitId) = prior.into_iter().partition(gone);
            for delta in &old {
                self.live.remove(delta);
            }
            if !only_withdraws(&rest) {
                accepted.insert(rest);
            }
        }
    }
}

/// Such a unit leaves nothing of its own in the image. True of an empty set.
fn only_withdraws(deltas: &UnitId) -> bool {
    deltas.iter().all(|d| matches!(d, Delta::Withdraw { .. }))
}

/// The deltas of a unit without those that a later one of them replaces.
fn last_writes(deltas: &UnitId) -> UnitId {
    let later = |d| deltas.range((Bound::Excluded(d), Bound::Unbounded));
    deltas.iter().filter(|old| !later(*old).any(|new| replaces(new, old))).cloned().collect()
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
