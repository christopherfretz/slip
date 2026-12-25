//! One control, one cache of whole judgments, and a stack of pending halves.
use super::{
    BTreeMap, BTreeSet, Control, Decision, Delta, Digest, Driver, Files, Generation, ImageId,
    Judgment, Ledger, Outcome, ROUNDS_WITHOUT_JUDGMENT, Rc, Reader, Readers, Retry, State, Stop,
    Trial, Unit, UnitId,
};

type Judged<E> = (ImageId, Rc<Judgment<E>>);
type Current<D> = Control<<D as Driver>::Image, <D as Driver>::Evidence>;
type ResultOf<D> =
    Result<Outcome<<D as Driver>::Image, <D as Driver>::Evidence>, <D as Driver>::Error>;

// A refuted unit that also helped a reader. The request for an extra repair
// is about the image with this unit, never the control. Other halves may
// advance the control before the next generation. Retain the actual bytes, to
// check that every harmed and every helped reader would still see them before
// exposing their rows.
struct Useful {
    unit: Unit,
    control: ImageId,
    inputs: BTreeMap<Vec<u8>, Option<Digest>>,
    regression: BTreeMap<Digest, Reader>,
}

struct Search<'a, D: Driver> {
    driver: &'a mut D,
    // Every judgment must answer for these. Missing answers are rejections.
    readers: Readers,
    cache: BTreeMap<ImageId, Rc<Judgment<D::Evidence>>>,
    observed: BTreeSet<(Digest, Digest)>,
    compounds: Vec<Useful>,
    budget: u64,
    // Discovery may expand a declaration during verification. Keep the
    // immutable input as well as the authoritative judged identity.
    advertised: ImageId,
    // Identities whose whole judgment rejected a reader that a one-reader
    // check then accepted. Good enough to go on from, never to publish.
    reconciled: BTreeMap<ImageId, Readers>,
    // A whole judgment differed from the answer of record of its identity.
    contradicted: bool,
    // Generations in a row that spent no judgment.
    free: u64,
    out: Outcome<D::Image, D::Evidence>,
}

/// Judge first and search with the fixed set of command ids. Missing answers
/// are normalized to rejection before any comparison. Only fresh whole-image
/// judgments consume budget. A one-reader consistency check is counted apart.
/// The first image is judged whenever the budget is not zero.
/// The search also ends after `ROUNDS_WITHOUT_JUDGMENT` generations in a row
/// that spend none, so there are never more than that many times `budget`.
pub fn run<D: Driver>(
    driver: &mut D,
    first: D::Image,
    readers: Readers,
    budget: u64,
) -> ResultOf<D> {
    let out = Outcome {
        control: None,
        ledger: Ledger::default(),
        generations: vec![],
        judgments: 0,
        last_judgments: 0,
        reuses: 0,
        reader_retries: 0,
        states: vec![State::First],
        stop: Stop::BudgetExhausted,
        forward_stop: "budget",
        failure_readers: Readers::new(),
    };
    let advertised = driver.identity(&first);
    let mut search = Search {
        advertised,
        driver,
        readers,
        budget,
        cache: BTreeMap::new(),
        observed: BTreeSet::new(),
        compounds: vec![],
        reconciled: BTreeMap::new(),
        contradicted: false,
        free: 0,
        out,
    };
    if budget > 0 {
        let (id, judgment) = search.judgment(&first, advertised)?;
        search.observe(&judgment);
        // A reader outside the set that rejects the first image has to
        // accept a later one like any other.
        search.readers.extend(judgment.readers.keys());
        let mut control = Control { image: first, id, judgment, accepted: BTreeSet::new() };
        search.forward(&mut control)?;
        // A failed retry invalidates the trial, never the earlier whole
        // judgment. Only that control can be published.
        search.finish(&control);
        search.out.control = Some(control);
    } else {
        search.out.failure_readers = search.readers;
    }
    if search.out.stop != Stop::Published {
        search.out.states.push(State::Stopped);
    }
    Ok(search.out)
}

impl<D: Driver> Search<'_, D> {
    fn judgment(&mut self, image: &D::Image, id: ImageId) -> Result<Judged<D::Evidence>, D::Error> {
        if let Some(old) = self.cache.get(&id) {
            self.out.reuses += 1;
            return Ok((id, Rc::clone(old)));
        }
        let mut answer = self.driver.judge(image)?;
        // A rejection outside the set is kept. The compare step charges it.
        answer.readers.retain(|id, r| !r.accepted || self.readers.contains(id));
        for &reader in &self.readers {
            answer.readers.entry(reader).or_default();
        }
        // Only the final declaration has a completed judgment. An earlier
        // advertisement is never an alias for this cache entry.
        let id = ImageId { declared: self.driver.judged_id(id, &answer).declared, ..id };
        self.out.judgments += 1;
        let answer = Rc::new(answer);
        if let Some(old) = self.cache.insert(id, Rc::clone(&answer)) {
            self.contradict(&old, &answer);
        }
        Ok((id, answer))
    }

    /// Discovery can end on an identity that was judged before. `old` is its
    /// answer of record, corrected by any one-reader check. If the two
    /// differ, neither is evidence for the image, and evidence of the caller
    /// cannot be merged. The search ends without publication.
    fn contradict(&mut self, old: &Judgment<D::Evidence>, new: &Judgment<D::Evidence>) {
        let differ: Readers = old
            .readers
            .keys()
            .chain(new.readers.keys())
            .filter(|id| old.readers.get(*id) != new.readers.get(*id))
            .copied()
            .collect();
        if !differ.is_empty() {
            self.out.stop = Stop::Rejected;
        } else if self.driver.gate(old) != self.driver.gate(new) {
            self.out.stop = Stop::GateRejected;
        } else {
            return;
        }
        self.contradicted = true;
        self.out.failure_readers.extend(differ);
    }

    fn observe(&mut self, judgment: &Judgment<D::Evidence>) -> u64 {
        let before = self.observed.len();
        for (&reader, r) in &judgment.readers {
            self.observed.extend(r.untargeted.iter().map(|&row| (reader, row)));
        }
        (self.observed.len() - before) as u64
    }

    fn spent(&self) -> bool {
        self.out.judgments >= self.budget
    }

    fn forward(&mut self, control: &mut Current<D>) -> Result<(), D::Error> {
        while !self.spent() {
            if self.free >= ROUNDS_WITHOUT_JUDGMENT {
                self.out.forward_stop = "rounds_without_judgment";
                break;
            }
            self.out.states.push(State::Generation);
            let offered = self.driver.propose(control, &self.out.ledger)?;
            let compounds = self.offer_compounds(control)?;
            let units = self.out.ledger.collect(offered, compounds);
            if units.is_empty() {
                self.out.forward_stop = "nothing_to_propose";
                self.last_resort(control)?;
                break;
            }
            let before = self.out.judgments;
            let mut generation = Generation { proposed: units.clone(), ..Generation::default() };
            // The rule for a withdrawal is stricter, so it is never tried
            // together with other units. Those go first.
            let (withdrawals, others): (Vec<_>, Vec<_>) = units.into_iter().partition(withdraws);
            let mut halves = vec![withdrawals, others];
            halves.retain(|batch| !batch.is_empty());
            let mut stopped = false;
            while let Some(batch) = halves.pop() {
                if self.spent() {
                    self.out.ledger.decline(&batch, "budget");
                    continue;
                }
                if !self.trial(control, &batch, &mut halves, &mut generation)? {
                    stopped = true;
                    self.out.forward_stop = if self.contradicted {
                        "judgments_disagreed"
                    } else {
                        self.out.stop.as_str()
                    };
                    for pending in &halves {
                        self.out.ledger.decline(pending, self.out.forward_stop);
                    }
                    break;
                }
            }
            generation.judgments = self.out.judgments - before;
            self.free = if generation.judgments == 0 { self.free + 1 } else { 0 };
            generation.rejected = control.rejected();
            generation.control = Some(control.id);
            generation.accepted.clone_from(&control.accepted);
            self.out.generations.push(generation);
            if stopped {
                break;
            }
        }
        Ok(())
    }

    /// One judgment at most: the trial is not split if it fails, and nothing is
    /// proposed after it. It never takes the last one of the budget: if it
    /// fails, then the caller needs that one for another plan.
    fn last_resort(&mut self, control: &mut Current<D>) -> Result<(), D::Error> {
        if control.rejected().is_empty() || self.out.judgments + 1 >= self.budget {
            return Ok(());
        }
        let offered = self.driver.last_resort(control, &self.out.ledger)?;
        let batch = self.out.ledger.collect(offered, Vec::new());
        if batch.is_empty() {
            return Ok(());
        }
        let Some(image) = self.driver.project(control, &batch)? else {
            self.out.ledger.decline(&batch, "projection_unavailable");
            return Ok(());
        };
        let advertised = self.driver.identity(&image);
        if advertised.plan != control.id.plan || advertised == control.id {
            self.out.ledger.decline(&batch, "unchanged");
            return Ok(());
        }
        self.out.states.push(State::Trial);
        self.out.ledger.record(&batch, &Decision::InTrial);
        let before = self.out.judgments;
        let (id, judgment) = self.judgment(&image, advertised)?;
        let mut trial = Trial {
            control: Some(control.id),
            units: batch.iter().map(|u| u.deltas.clone()).collect(),
            image: Some(id),
            ..Trial::default()
        };
        compare(&control.judgment, &judgment, false, &mut trial);
        let better = trial.regressed.is_empty() && !trial.improved.is_empty();
        if better && !self.contradicted {
            self.out.states.push(State::Pass);
            self.observe(&judgment);
            self.out.ledger.commit(control, &batch, &judgment, self.driver.files(&image));
            self.advertised = advertised;
            replace(control, image, id, judgment);
        } else {
            let why = if self.contradicted {
                self.out.forward_stop = "judgments_disagreed";
                self.out.forward_stop
            } else {
                "last_resort"
            };
            trial.declined = Some(why);
            self.out.ledger.decline(&batch, why);
        }
        self.out.last_judgments = self.out.judgments - before;
        self.out.generations.push(Generation {
            control: Some(control.id),
            accepted: control.accepted.clone(),
            proposed: batch,
            trials: vec![trial],
            judgments: self.out.last_judgments,
            rejected: control.rejected(),
            untargeted: 0,
        });
        Ok(())
    }

    /// Publish the control or nothing. No judgment is spent here: the control
    /// can be published only if a whole judgment of exactly this image, not
    /// one put right by a one-reader check, accepted every reader.
    fn finish(&mut self, control: &Current<D>) {
        let mut rejected = control.rejected();
        if let Some(readers) = self.reconciled.get(&control.id) {
            rejected.extend(readers);
        }
        if self.contradicted {
            self.out.failure_readers.extend(rejected);
            return;
        }
        // A check that failed ended the search but says nothing of the
        // control. Its reader is named unless the control is published.
        if !rejected.is_empty() {
            self.out.failure_readers.extend(rejected);
            if matches!(self.out.forward_stop, "nothing_to_propose" | "rounds_without_judgment") {
                self.out.stop = Stop::Rejected;
            }
        } else if self.driver.identity(&control.image) != self.advertised
            || !self.driver.gate(&control.judgment)
        {
            self.out.stop = Stop::GateRejected;
        } else {
            self.out.failure_readers.clear();
            self.out.states.push(State::Publish);
            self.out.stop = Stop::Published;
        }
    }

    fn trial(
        &mut self,
        control: &mut Current<D>,
        batch: &[Unit],
        halves: &mut Vec<Vec<Unit>>,
        generation: &mut Generation,
    ) -> Result<bool, D::Error> {
        self.out.states.push(State::Trial);
        let trial = generation.trials.push_mut(Trial {
            control: Some(control.id),
            units: batch.iter().map(|u| u.deltas.clone()).collect(),
            ..Trial::default()
        });
        self.out.ledger.record(batch, &Decision::InTrial);
        let mut decline = |reason| {
            self.out.ledger.decline(batch, reason);
            trial.declined = Some(reason);
            Ok(true)
        };
        let Some(image) = self.driver.project(control, batch)? else {
            return decline("projection_unavailable");
        };
        let id = self.driver.identity(&image);
        trial.image = Some(id);
        if id.plan != control.id.plan {
            return decline("plan_changed");
        }
        if id == control.id {
            return decline("unchanged");
        }
        trial.reused = self.cache.contains_key(&id);
        let advertised = id;
        let (id, mut judgment) = self.judgment(&image, advertised)?;
        trial.image = Some(id);
        if self.contradicted {
            trial.declined = Some("judgments_disagreed");
            self.out.ledger.decline(batch, "judgments_disagreed");
            return Ok(false);
        }
        if id == control.id {
            trial.declined = Some("unchanged");
            self.out.ledger.decline(batch, "unchanged");
            return Ok(true);
        }
        let previous = self.driver.files(&control.image);
        let current = self.driver.files(&image);
        let answered = Rc::clone(&judgment);
        for (reader, after) in regressions(&control.judgment, &answered) {
            if !changed_input(&after.inputs, previous, current)
                && let Some(stop) = self.retry_reader(&image, id, reader, &mut judgment)?
            {
                self.out.stop = stop;
                self.out.states.push(State::Charge);
                self.out.ledger.decline(batch, stop.as_str());
                self.out.failure_readers.insert(reader);
                trial.regressed.insert(reader);
                trial.suspects.insert(reader, BTreeSet::new());
                return Ok(false);
            }
        }
        compare(&control.judgment, &judgment, batch.iter().any(withdraws), trial);
        if trial.regressed.is_empty() {
            self.out.states.push(State::Pass);
            generation.untargeted += self.observe(&judgment);
            self.out.ledger.commit(control, batch, &judgment, self.driver.files(&image));
            self.advertised = advertised;
            replace(control, image, id, judgment);
        } else {
            self.out.states.push(State::Charge);
            self.charge(control, batch, &image, &judgment, trial, halves)?;
        }
        Ok(true)
    }

    fn retry_reader(
        &mut self,
        image: &D::Image,
        id: ImageId,
        reader: Digest,
        answer: &mut Rc<Judgment<D::Evidence>>,
    ) -> Result<Option<Stop>, D::Error> {
        self.out.reader_retries += 1;
        let (corrected, evidence) = match self.driver.retry(image, reader, answer)? {
            Retry::Rejected => return Ok(Some(Stop::RegressionWithoutDifference)),
            Retry::Disagreed => return Ok(Some(Stop::ReaderRetryDisagreed)),
            Retry::Reconciled { reader, evidence } => (reader, evidence),
        };
        if !corrected.accepted {
            return Ok(Some(Stop::RegressionWithoutDifference));
        }
        // Never replace other readers or index a changed declaration under
        // the old key. A successful correction also fixes the cached answer.
        let mut readers = answer.readers.clone();
        if self.readers.contains(&reader) {
            readers.insert(reader, corrected);
        } else {
            readers.remove(&reader);
        }
        let updated = Judgment { evidence, readers };
        if self.driver.judged_id(id, &updated).declared != id.declared {
            return Ok(Some(Stop::ReaderRetryDisagreed));
        }
        self.reconciled.entry(id).or_default().insert(reader);
        *answer = Rc::new(updated);
        self.cache.insert(id, Rc::clone(answer));
        Ok(None)
    }
}

/// The readers that `new` rejects and `old` did not reject: accepted there, or
/// outside the set and not heard of.
fn regressions<'a, E>(
    old: &'a Judgment<E>,
    new: &'a Judgment<E>,
) -> impl Iterator<Item = (Digest, &'a Reader)> {
    new.readers
        .iter()
        .filter(|(id, after)| !after.accepted && old.readers.get(*id).is_none_or(|r| r.accepted))
        .map(|(&id, after)| (id, after))
}

fn withdraws(unit: &Unit) -> bool {
    unit.deltas.iter().any(|d| matches!(d, Delta::Withdraw { .. }))
}

/// A reader that stays rejected with other rows is `changed`, not regressed:
/// a step may fix one error and uncover the next. A withdrawal
/// must bring no row back.
fn compare<E>(old: &Judgment<E>, new: &Judgment<E>, withdrawal: bool, trial: &mut Trial) {
    trial.regressed.extend(regressions(old, new).map(|(id, _)| id));
    for (&id, before) in &old.readers {
        let after = &new.readers[&id];
        if !before.accepted && after.accepted {
            trial.improved.insert(id);
        } else if withdrawal && !before.accepted && !after.rows.is_subset(&before.rows) {
            trial.regressed.insert(id);
        } else if !before.accepted && before.rows != after.rows {
            trial.changed.insert(id);
        }
    }
}

pub(super) fn replace<I, E>(
    control: &mut Control<I, E>,
    image: I,
    id: ImageId,
    judgment: Rc<Judgment<E>>,
) {
    #[cfg(any(test, debug_assertions))]
    assert!(
        control.judgment.readers.iter().all(|(id, r)| !r.accepted || judgment.readers[id].accepted),
        "control regressed"
    );
    control.image = image;
    control.id = id;
    control.judgment = judgment;
}

fn changed_input(inputs: &BTreeSet<Vec<u8>>, a: &Files, b: &Files) -> bool {
    inputs.iter().any(|file| a.get(file) != b.get(file))
}

impl<D: Driver> Search<'_, D> {
    fn charge(
        &mut self,
        control: &Current<D>,
        batch: &[Unit],
        image: &D::Image,
        answer: &Judgment<D::Evidence>,
        trial: &mut Trial,
        halves: &mut Vec<Vec<Unit>>,
    ) -> Result<(), D::Error> {
        let base = self.driver.files(&control.image);
        let full = self.driver.files(image);
        // The proof for each unit alone: which readers of the failed trial
        // see *exactly* their input bytes on its own projection? Do not
        // retain the projected images, or judge them here.
        let mut matching = BTreeMap::<UnitId, Readers>::new();
        for unit in batch {
            let projected = if batch.len() == 1 {
                None
            } else {
                self.driver.project(control, std::slice::from_ref(unit))?
            };
            let solo = if batch.len() == 1 {
                Some(full)
            } else {
                projected
                    .as_ref()
                    .filter(|i| self.driver.identity(i).plan == control.id.plan)
                    .map(|i| self.driver.files(i))
            };
            let proof = matching.entry(unit.deltas.clone()).or_default();
            for &reader in trial.regressed.union(&trial.improved) {
                let inputs = &answer.readers[&reader].inputs;
                if solo.is_some_and(|bytes| !changed_input(inputs, bytes, full)) {
                    proof.insert(reader);
                }
                // A refused solo projection cannot exonerate this unit. Nor
                // can equal bytes if it is alone: a row came back with it.
                if trial.regressed.contains(&reader)
                    && (batch.len() == 1
                        || solo.is_none_or(|bytes| changed_input(inputs, bytes, base)))
                {
                    trial.suspects.entry(reader).or_default().insert(unit.deltas.clone());
                }
            }
        }
        let mut charged = BTreeMap::<UnitId, Readers>::new();
        for &reader in &trial.regressed {
            let suspects = trial.suspects.entry(reader).or_default();
            if let Some(only) =
                suspects.first().filter(|id| suspects.len() == 1 && matching[*id].contains(&reader))
            {
                trial.exact.insert(reader, only.clone());
                charged.entry(only.clone()).or_default().insert(reader);
            } else if suspects.len() < 2 {
                // The changed bytes only appear when projected together.
                // That proves nothing of one unit, so isolate the whole group.
                suspects.clone_from(&trial.units);
            }
        }
        if charged.is_empty() {
            self.out.states.push(State::Bisect);
            split(batch, trial, halves);
            return Ok(());
        }
        let mut residual = Vec::new();
        for unit in batch {
            if let Some(readers) = charged.remove(&unit.deltas) {
                let helped: Readers =
                    matching[&unit.deltas].intersection(&trial.improved).copied().collect();
                if !helped.is_empty() && unit.deltas.is_disjoint(&self.out.ledger.compounded) {
                    let inputs = readers
                        .union(&helped)
                        .flat_map(|id| answer.readers[id].inputs.iter())
                        .map(|path| (path.clone(), full.get(path).copied()))
                        .collect();
                    let regression =
                        readers.iter().map(|id| (*id, answer.readers[id].clone())).collect();
                    self.compounds.push(Useful {
                        unit: unit.clone(),
                        control: control.id,
                        inputs,
                        regression,
                    });
                }
                self.out.ledger.refute(unit, control.id, base, answer, readers);
            } else {
                residual.push(unit.clone());
            }
        }
        if !residual.is_empty() {
            halves.push(residual);
        }
        Ok(())
    }

    fn offer_compounds(&mut self, control: &Current<D>) -> Result<Vec<Unit>, D::Error> {
        let mut offers = Vec::new();
        for Useful { unit, control: prior, inputs, regression } in
            std::mem::take(&mut self.compounds)
        {
            if prior != control.id {
                let Some(solo) = self.driver.project(control, std::slice::from_ref(&unit))? else {
                    continue;
                };
                if self.driver.identity(&solo).plan != prior.plan
                    || inputs.iter().any(|(p, v)| self.driver.files(&solo).get(p) != v.as_ref())
                {
                    continue;
                }
            }
            let ledger = &mut self.out.ledger;
            if let Some(mut extra) = self.driver.compound(control, &unit, &regression)?
                && !extra.deltas.is_empty()
                && extra.deltas.iter().all(|d| ledger.available(d))
                && extra.deltas.is_disjoint(&unit.deltas)
            {
                extra.deltas.extend(unit.deltas);
                super::ledger::add_requests(&mut extra.requesters, &unit.requesters);
                ledger.compounded.extend(extra.deltas.iter().cloned());
                offers.push(extra);
            }
        }
        Ok(offers)
    }
}

fn split(batch: &[Unit], trial: &mut Trial, halves: &mut Vec<Vec<Unit>>) {
    let mut counts = BTreeMap::new();
    for suspects in trial.suspects.values() {
        for unit in suspects {
            *counts.entry(unit).or_insert(0_usize) += 1;
        }
    }
    let (mut suspects, mut clean): (Vec<_>, Vec<_>) =
        batch.iter().cloned().partition(|u| counts.contains_key(&u.deltas));
    debug_assert!(suspects.len() >= 2, "a singleton regression has exact attribution");
    suspects.sort_unstable_by(|a, b| {
        counts[&b.deltas].cmp(&counts[&a.deltas]).then_with(|| a.deltas.cmp(&b.deltas))
    });
    let second = suspects.split_off(suspects.len().div_ceil(2));
    suspects.append(&mut clean);
    trial.split =
        Some([&suspects, &second].map(|half| half.iter().map(|u| u.deltas.clone()).collect()));
    halves.push(second);
    halves.push(suspects);
}
