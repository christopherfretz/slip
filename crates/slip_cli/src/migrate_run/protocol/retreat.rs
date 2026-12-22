//! Replay from the immutable forward control. Every accepted projection
//! must preserve the reader set won so far. A failed shrink changes nothing.
use super::super::{RetreatTrial, WithdrawalTrial};
use super::{
    BTreeSet, Current, Digest, Driver, ImageId, Judgment, Ledger, Rc, Readers, Search, State, Stop,
    Unit, replace,
};

#[derive(Clone)]
enum Repair {
    Site(Unit),
    File(Digest),
}

struct Candidate<D: Driver> {
    advertised: ImageId,
    id: ImageId,
    image: D::Image,
    judgment: Rc<Judgment<D::Evidence>>,
}

impl<D: Driver> Search<'_, D> {
    pub(super) fn retreat(&mut self, base: &mut Current<D>, start: bool) -> Result<(), D::Error> {
        if start {
            self.out.states.push(State::Retreat);
        }
        self.out.failure_readers = base.rejected();
        let mut remaining = base.rejected();
        if !remaining.is_empty() && self.out.judgments < self.budget {
            self.out.stop = Stop::Rejected;
            let mut kept = Vec::<Repair>::new();
            let mut best = None;
            let mut units = Vec::new();
            if start && self.out.judgments + 1 < self.budget {
                for u in self.driver.site_retreat(base) {
                    Ledger::merge(&mut units, u);
                }
            }
            let sites: Vec<_> = units.into_iter().map(Repair::Site).collect();

            for (stage, reserve) in [("site", 1), ("file", 0)] {
                if remaining.is_empty() {
                    break;
                }
                if start
                    && stage == "file"
                    && self.out.judgments + 1 < self.budget
                    && self.pause_for_pins(base, &mut best, &kept)
                {
                    return Ok(());
                }
                let batch: Vec<Repair> = if reserve == 1 {
                    Vec::clone(&sites)
                } else {
                    remaining.iter().copied().map(Repair::File).collect()
                };
                let mut queue = vec![batch];
                while let Some(batch) = queue.pop() {
                    if batch.is_empty() || remaining.is_empty() {
                        continue;
                    }
                    if self.out.judgments + reserve >= self.budget {
                        break;
                    }
                    let mut trial = kept.clone();
                    trial.extend_from_slice(&batch);
                    let from = best.as_ref().map_or(base.id, |b: &Candidate<D>| b.id);
                    if let Some(next) = self.try_retreat(base, from, &remaining, &trial, stage)? {
                        remaining = rejected(&next.judgment);
                        best = Some(next);
                        kept = trial;
                    } else if batch.len() > 1 && self.out.judgments + reserve < self.budget {
                        let (a, b) = batch.split_at(batch.len().div_ceil(2));
                        queue.push(b.to_vec());
                        queue.push(a.to_vec());
                    }
                }
            }
            if !remaining.is_empty() {
                return Ok(());
            }
            let mut candidate = best.expect("empty rejection set requires a judged repair");
            // Try giving half back at once. Split only unsuccessful removals;
            // indices remain stable even after a different half succeeds.
            let mut live: BTreeSet<_> = (0..kept.len()).collect();
            let mut queue = std::collections::VecDeque::new();
            split(&mut queue, &live.iter().copied().collect::<Vec<_>>());
            while let Some(remove) = queue.pop_front() {
                if self.out.judgments >= self.budget {
                    break;
                }
                let trial: Vec<_> =
                    live.iter().filter(|i| !remove.contains(i)).map(|&i| kept[i].clone()).collect();
                if trial.is_empty() {
                    continue;
                }
                if let Some(next) =
                    self.try_retreat(base, candidate.id, &remaining, &trial, "shrink")?
                {
                    candidate = next;
                    live.retain(|i| !remove.contains(i));
                } else {
                    split(&mut queue, &remove);
                }
            }
            self.advertised = candidate.advertised;
            replace(base, candidate.image, candidate.id, candidate.judgment);
        }
        if !remaining.is_empty() {
            return Ok(());
        }
        if self.driver.identity(&base.image) != self.advertised || !self.driver.gate(&base.judgment)
        {
            self.out.stop = Stop::GateRejected;
            return Ok(());
        }
        self.out.failure_readers.clear();
        self.out.states.push(State::Publish);
        self.out.stop = Stop::Published;
        Ok(())
    }

    fn pause_for_pins(
        &mut self,
        base: &mut Current<D>,
        best: &mut Option<Candidate<D>>,
        kept: &[Repair],
    ) -> bool {
        let current = best.as_ref().map_or(&base.judgment, |c: &Candidate<D>| &c.judgment);
        let accepted: Vec<_> = kept
            .iter()
            .filter_map(|r| match r {
                Repair::Site(u) => Some(u.clone()),
                Repair::File(_) => None,
            })
            .collect();
        if self.driver.queue_pins(current, &accepted) {
            if let Some(c) = best.take() {
                replace(base, c.image, c.id, c.judgment);
                base.accepted.extend(accepted.into_iter().map(|u| u.deltas));
            }
            return true;
        }
        false
    }

    fn try_retreat(
        &mut self,
        base: &Current<D>,
        from: ImageId,
        before: &Readers,
        repairs: &[Repair],
        stage: &'static str,
    ) -> Result<Option<Candidate<D>>, D::Error> {
        let mut trial = RetreatTrial {
            stage,
            sites: vec![],
            files: Readers::new(),
            control: from,
            image: None,
            before: before.clone(),
            after: Readers::new(),
            decision: "unavailable",
        };
        for repair in repairs {
            match repair {
                Repair::Site(unit) => trial.sites.push(unit.clone()),
                Repair::File(id) => {
                    trial.files.insert(*id);
                }
            }
        }
        let Some(image) = self.driver.retreat(base, &trial.sites, &trial.files)? else {
            self.out.retreat_trials.push(trial);
            return Ok(None);
        };
        let advertised = self.driver.identity(&image);
        let (id, judgment) = self.judgment(&image, advertised)?;
        trial.image = Some(id);
        trial.after = rejected(&judgment);
        if stage == "file" && self.out.withdrawal_trial.is_none() {
            self.out.withdrawal_trial = Some(WithdrawalTrial {
                control: from,
                image: id,
                before: before.clone(),
                after: trial.after.clone(),
            });
        }
        trial.decision = if !trial.after.is_subset(before) {
            "regression"
        } else if !trial.after.is_empty() && trial.after == *before {
            "no_improvement"
        } else if id.plan != base.id.plan
            || self.driver.identity(&image) != advertised
            || (trial.after.is_empty() && !self.driver.gate(&judgment))
        {
            self.out.stop = Stop::GateRejected;
            "gate_rejected"
        } else {
            "kept"
        };
        if stage != "shrink" {
            self.out.failure_readers.clone_from(&trial.after);
        }
        let pass = trial.decision == "kept";
        self.out.retreat_trials.push(trial);
        if pass {
            self.driver.keep_retreat();
            Ok(Some(Candidate { advertised, id, image, judgment }))
        } else {
            Ok(None)
        }
    }
}

fn rejected<E>(judgment: &Judgment<E>) -> Readers {
    judgment.readers.iter().filter_map(|(&id, r)| (!r.accepted).then_some(id)).collect()
}

fn split(queue: &mut std::collections::VecDeque<Vec<usize>>, set: &[usize]) {
    if set.len() > 1 {
        let (a, b) = set.split_at(set.len().div_ceil(2));
        queue.push_back(a.to_vec());
        queue.push_back(b.to_vec());
    }
}
