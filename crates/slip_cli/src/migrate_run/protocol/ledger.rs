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
    /// Its trial passed and the image has it, but these readers, which its change can
    /// reach, had no verdict there. A later judgment in which they have one confirms it.
    Unconfirmed {
        readers: Readers,
    },
    Refuted {
        control: ImageId,
        readers: Readers,
    },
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
    /// The deltas of [`Decision::Unconfirmed`]. They are not offered again before these
    /// readers have a verdict: a second trial would say no more than the first.
    unconfirmed: BTreeMap<Delta, Readers>,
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
            && !self.unconfirmed.contains_key(delta)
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
        self.keep_out(unit, files, trial, &readers);
        self.record(std::slice::from_ref(unit), &Decision::Refuted { control, readers });
    }

    /// The trial of `unit` alone left `readers` without a verdict, and made no other
    /// reader worse. That refutes nothing. It is tried again as a refuted unit is: once,
    /// after a change of what these readers read.
    pub(super) fn set_aside<E>(
        &mut self,
        unit: &Unit,
        files: &Files,
        trial: &Judgment<E>,
        readers: &Readers,
    ) {
        self.keep_out(unit, files, trial, readers);
        self.record(std::slice::from_ref(unit), &Decision::Declined(NO_VERDICT));
    }

    fn keep_out<E>(&mut self, unit: &Unit, files: &Files, trial: &Judgment<E>, readers: &Readers) {
        if unit.whole {
            self.choices.insert(unit.deltas.clone());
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
    }

    pub(super) fn commit<I, E>(
        &mut self,
        control: &mut Control<I, E>,
        units: &[Unit],
        next: &Judgment<E>,
        files: &Files,
        // Those without a verdict in `next` that read what the units changed.
        lost: &Readers,
    ) {
        self.declined.clear();
        for memory in self.refuted.values_mut() {
            memory.retry = memory.attempts == 1
                && memory.inputs.iter().any(|(path, old)| files.get(path) != old.as_ref());
        }
        let mut whole = control.accepted.clone();
        for unit in units {
            self.replace(&mut control.accepted, unit);
            let asked = unit.requesters.keys().filter(|id| is_lost(next, id));
            let lost: Readers = lost.iter().chain(asked).copied().collect();
            for delta in &unit.deltas {
                if lost.is_empty() {
                    self.unconfirmed.remove(delta);
                    self.settled.insert(delta.clone());
                } else if !self.settled.contains(delta) {
                    self.unconfirmed.insert(delta.clone(), lost.clone());
                }
            }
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
        let confirmed = self.confirm(next, &control.accepted);
        for unit in units {
            let decision = self.standing(&unit.deltas);
            self.history.push((unit.deltas.clone(), decision));
        }
        for unit in confirmed {
            self.history.push((unit, Decision::Accepted));
        }
        // Only the result counts: no entry for what two units of this batch
        // made of a third in between.
        for gone in whole.difference(&control.accepted) {
            self.history.push((gone.clone(), Decision::Withdrawn));
        }
        for rest in control.accepted.difference(&whole) {
            self.history.push((rest.clone(), self.standing(rest)));
        }
    }

    /// Whether `delta` is settled, and the readers whose verdict it waits for.
    #[cfg(test)]
    pub(super) fn kept(&self, delta: &Delta) -> (bool, Option<&Readers>) {
        (self.settled.contains(delta), self.unconfirmed.get(delta))
    }

    /// What is known of a unit that the control has.
    fn standing(&self, unit: &UnitId) -> Decision {
        let readers = unit.iter().filter_map(|delta| self.unconfirmed.get(delta));
        let readers: Readers = readers.flatten().copied().collect();
        if readers.is_empty() { Decision::Accepted } else { Decision::Unconfirmed { readers } }
    }

    /// `next` has a verdict of readers that had none. What the control still has of what
    /// waited for them is settled. What it no longer has was never confirmed, so it can be
    /// offered again. Returns the units of `accepted` that are confirmed by this.
    fn confirm<E>(&mut self, next: &Judgment<E>, accepted: &BTreeSet<UnitId>) -> Vec<UnitId> {
        let mut heard = BTreeSet::new();
        self.unconfirmed.retain(|delta, readers| {
            readers.retain(|id| is_lost(next, id));
            if readers.is_empty() {
                heard.insert(delta.clone());
            }
            !readers.is_empty()
        });
        self.settled.extend(heard.intersection(&self.live).cloned());
        let waits = |unit: &UnitId| unit.iter().any(|delta| self.unconfirmed.contains_key(delta));
        let now = accepted.iter().filter(|unit| !unit.is_disjoint(&heard) && !waits(unit));
        now.cloned().collect()
    }

    /// The control has the units of `prior` again and not those of `now`.
    pub(super) fn go_back(&mut self, now: &BTreeSet<UnitId>, prior: &BTreeSet<UnitId>) {
        self.live = prior.iter().flatten().cloned().collect();
        self.withdrawals.clear();
        for gone in now.difference(prior) {
            self.history.push((gone.clone(), Decision::Withdrawn));
        }
        for back in prior.difference(now) {
            self.history.push((back.clone(), self.standing(back)));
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

/// Why a unit is declined whose trial left a reader without a verdict.
const NO_VERDICT: &str = "no_verdict";

/// Whether nothing answers for `reader` in `judgment`.
fn is_lost<E>(judgment: &Judgment<E>, reader: &Digest) -> bool {
    judgment.readers.get(reader).is_none_or(|answer| answer.lost)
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
