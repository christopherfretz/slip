//! One control, one cache of whole judgments, and a stack of pending halves.
use super::{
    BTreeMap, BTreeSet, Control, Decision, Digest, Driver, Files, Generation, ImageId, Judgment,
    Ledger, Outcome, Rc, Reader, Readers, Retry, State, Stop, Trial, Unit, UnitId,
};

type Judged<E> = (ImageId, Rc<Judgment<E>>);
type Current<D> = Control<<D as Driver>::Image, <D as Driver>::Evidence>;
type ResultOf<D> =
    Result<Outcome<<D as Driver>::Image, <D as Driver>::Evidence>, <D as Driver>::Error>;

// A B.4 request is about the image with its unit, never the control. Other
// halves may advance the control before the next generation. Retain the
// actual bytes needed to recheck E2 before exposing these rows.
struct Useful {
    unit: Unit,
    control: ImageId,
    inputs: BTreeMap<Vec<u8>, Option<Digest>>,
    regression: BTreeMap<Digest, Reader>,
}

struct Search<'a, D: Driver> {
    driver: &'a mut D,
    readers: Readers,
    cache: BTreeMap<ImageId, Rc<Judgment<D::Evidence>>>,
    observed: BTreeSet<(Digest, Digest)>,
    compounds: Vec<Useful>,
    budget: u64,
    reserve: u64,
    // Discovery may expand a declaration during verification. Keep the
    // immutable input as well as the authoritative judged identity.
    advertised: ImageId,
    out: Outcome<D::Image, D::Evidence>,
}

/// Judge first and search with the fixed set of command ids. Missing answers
/// are normalized to rejection before any comparison. Only fresh whole-image
/// judgments consume budget. A one-reader consistency check is counted apart.
/// The reserve always includes at least one judgment for the end state.
pub fn run<D: Driver>(
    driver: &mut D,
    first: D::Image,
    readers: Readers,
    budget: u64,
    reserve: u64,
) -> ResultOf<D> {
    let out = Outcome {
        control: None,
        ledger: Ledger::default(),
        generations: vec![],
        judgments: 0,
        reuses: 0,
        reader_retries: 0,
        states: vec![State::First],
        stop: Stop::BudgetExhausted,
        forward_stop: "reserve",
        failure_readers: Readers::new(),
        withdrawal_trial: None,
    };
    let advertised = driver.identity(&first);
    let mut search = Search {
        advertised,
        driver,
        readers,
        budget,
        reserve: reserve.max(1),
        cache: BTreeMap::new(),
        observed: BTreeSet::new(),
        compounds: vec![],
        out,
    };
    if budget > 0 {
        let (id, judgment) = search.judgment(&first, advertised)?;
        search.observe(&judgment);
        let mut control = Control { image: first, id, judgment, accepted: BTreeSet::new() };
        search.forward(&mut control)?;
        // A failed retry invalidates the trial, never the earlier whole
        // judgment. Only that control can supply the retreat's input.
        search.retreat(&mut control)?;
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
        answer.readers.retain(|id, _| self.readers.contains(id));
        for &reader in &self.readers {
            answer.readers.entry(reader).or_default();
        }
        // Only the final declaration has a completed judgment. An earlier
        // advertisement is never an alias for this cache entry.
        let id = ImageId { declared: self.driver.judged_id(id, &answer).declared, ..id };
        self.out.judgments += 1;
        let saved = self.cache.entry(id).or_insert_with(|| Rc::new(answer));
        Ok((id, Rc::clone(saved)))
    }

    fn observe(&mut self, judgment: &Judgment<D::Evidence>) -> u64 {
        let before = self.observed.len();
        for (&reader, r) in &judgment.readers {
            self.observed.extend(r.untargeted.iter().map(|&row| (reader, row)));
        }
        (self.observed.len() - before) as u64
    }

    fn reserved(&self) -> bool {
        self.budget - self.out.judgments <= self.reserve
    }

    fn forward(&mut self, control: &mut Current<D>) -> Result<(), D::Error> {
        while !self.reserved() {
            self.out.states.push(State::Generation);
            let offered = self.driver.propose(control, &self.out.ledger)?;
            let compounds = self.offer_compounds(control)?;
            let units = self.out.ledger.collect(offered, compounds);
            if units.is_empty() {
                self.out.forward_stop = "nothing_to_propose";
                break;
            }
            let before = self.out.judgments;
            let mut generation = Generation { proposed: units.clone(), ..Generation::default() };
            let mut halves = vec![units];
            while let Some(batch) = halves.pop() {
                if self.reserved() {
                    self.out.ledger.decline(&batch, "reserve");
                    continue;
                }
                if !self.trial(control, &batch, &mut halves, &mut generation)? {
                    self.out.forward_stop = self.out.stop.as_str();
                    for pending in &halves {
                        self.out.ledger.decline(pending, self.out.forward_stop);
                    }
                    break;
                }
            }
            generation.judgments = self.out.judgments - before;
            generation.rejected = control.rejected();
            generation.control = Some(control.id);
            generation.accepted.clone_from(&control.accepted);
            self.out.generations.push(generation);
            if matches!(
                self.out.stop,
                Stop::RegressionWithoutDifference | Stop::ReaderRetryDisagreed
            ) {
                break;
            }
        }
        Ok(())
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
        if id == control.id {
            trial.declined = Some("unchanged");
            self.out.ledger.decline(batch, "unchanged");
            return Ok(true);
        }
        let previous = self.driver.files(&control.image);
        let current = self.driver.files(&image);
        for (&reader, before) in &control.judgment.readers {
            let after = &judgment.readers[&reader];
            if before.accepted
                && !after.accepted
                && !changed_input(&after.inputs, previous, current)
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
        compare(&control.judgment, &judgment, trial);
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
        readers.insert(reader, corrected);
        let updated = Judgment { evidence, readers };
        if self.driver.judged_id(id, &updated).declared != id.declared {
            return Ok(Some(Stop::ReaderRetryDisagreed));
        }
        *answer = Rc::new(updated);
        self.cache.insert(id, Rc::clone(answer));
        Ok(None)
    }

    fn retreat(&mut self, control: &mut Current<D>) -> Result<(), D::Error> {
        self.out.states.push(State::Retreat);
        self.out.failure_readers = control.rejected();
        if !self.out.failure_readers.is_empty() {
            if self.out.judgments >= self.budget {
                return Ok(());
            }
            self.out.stop = Stop::Rejected;
            let Some(image) = self.driver.retreat(control)? else { return Ok(()) };
            let advertised = self.driver.identity(&image);
            let (id, answer) = self.judgment(&image, advertised)?;
            self.out.failure_readers =
                answer.readers.iter().filter_map(|(&id, r)| (!r.accepted).then_some(id)).collect();
            self.out.withdrawal_trial = Some(super::WithdrawalTrial {
                control: control.id,
                image: id,
                before: control.rejected(),
                after: self.out.failure_readers.clone(),
            });
            if !self.out.failure_readers.is_empty() {
                return Ok(());
            }
            if id.plan != control.id.plan
                || self.driver.identity(&image) != advertised
                || !self.driver.gate(&answer)
            {
                self.out.stop = Stop::GateRejected;
                return Ok(());
            }
            self.advertised = advertised;
            replace(control, image, id, answer);
        }
        let actual = self.driver.identity(&control.image);
        if actual != self.advertised || !self.driver.gate(&control.judgment) {
            self.out.stop = Stop::GateRejected;
            return Ok(());
        }
        self.out.states.push(State::Publish);
        self.out.stop = Stop::Published;
        Ok(())
    }
}

fn compare<E>(old: &Judgment<E>, new: &Judgment<E>, trial: &mut Trial) {
    for (&id, before) in &old.readers {
        let after = &new.readers[&id];
        match (before.accepted, after.accepted) {
            (true, false) => {
                trial.regressed.insert(id);
            }
            (false, true) => {
                trial.improved.insert(id);
            }
            (false, false) if before.rows != after.rows => {
                trial.changed.insert(id);
            }
            _ => (),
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
        // E2 proof for each isolated unit: which readers of the failed trial
        // see *exactly* its input bytes on that projection? Do not retain the
        // projected images, or judge them here.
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
                // A refused solo projection cannot exonerate this unit.
                if trial.regressed.contains(&reader)
                    && solo.is_none_or(|bytes| changed_input(inputs, bytes, base))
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
                // No E2 proof for a singleton, so isolate the whole group.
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
                if unit.deltas.is_disjoint(&self.out.ledger.compounded)
                    && let Some(improved) =
                        matching[&unit.deltas].intersection(&trial.improved).next()
                {
                    let inputs = readers
                        .iter()
                        .chain([improved])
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
