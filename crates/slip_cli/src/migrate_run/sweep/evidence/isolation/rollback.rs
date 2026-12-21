//! The first rollback may carry spelling steps or new nominations.
//! If it still has unexplained harm, judge the stripped image first.
//! Keep those steps as ordinary reservations, with their exact writes.
use super::*;

impl Isolation {
    pub(super) fn strip(
        &mut self,
        p: &mut Projection,
        blame: &mut blame::Round,
        table: &Physical,
        live: &BTreeSet<Digest>,
    ) -> bool {
        if self.control.is_some() || self.stripped || !p.trace.ledger.complete {
            return false;
        }
        let current = p.trace.ledger.previous.as_ref().unwrap();
        let readers: BTreeSet<_> = self
            .uncharged
            .intersection(&current.rejected)
            .chain(&blame.uncharged)
            .copied()
            .collect();
        if readers.is_empty() {
            return false;
        }
        let source = Arc::new(Frame::capture(p));
        let audit = &mut p.trace.ledger.audit;
        let mut ids = std::mem::take(&mut audit.measured);
        let choices = ledger::Identities::new(&p.ladders, table, live);
        for &id in &ids {
            let f = Frozen::capture(&p.trace.ledger.audit.elements[id], p, &choices);
            self.frozen.insert(id, f);
        }
        let audit = &mut p.trace.ledger.audit;
        for (at, prior) in std::mem::take(&mut audit.stepped) {
            self.steps.entry(at).or_insert(prior);
        }
        for (at, old) in std::mem::take(&mut self.steps) {
            let Some(ladder) = p.ladders.sites.get(&at) else { continue };
            if ladder.chosen() == &old
                || !ladder.rungs().iter().any(|(_, r)| *r == old)
                || ladder.unit.is_some()
                || p.ladders.dropped.contains_key(&at)
            {
                continue;
            }
            let choice = choices.choice(&p.ladders, &at, ladder.chosen());
            let id = audit.propose(
                self.round,
                &Source::Site(at.clone()),
                "spelling_step",
                &BTreeSet::new(),
                &BTreeSet::new(),
                &Value::Null,
                table,
                &p.ladders,
            );
            audit.pending.pop();
            self.frozen.insert(
                id,
                Frozen {
                    choices: BTreeSet::from([choice]),
                    slots: BTreeSet::from([at]),
                    prior: Some(old),
                    ..Default::default()
                },
            );
            ids.push(id);
        }
        if ids.is_empty() {
            return false;
        }
        let mut parked = BTreeSet::new();
        for &id in &ids {
            let f = &self.frozen[&id];
            for at in &f.slots {
                if let Some(old) = &f.prior {
                    let restored = p.ladders.retry(at, old);
                    debug_assert!(restored);
                } else {
                    p.ladders.undo(at);
                    p.paired.remove(at);
                    parked.insert(at.clone());
                }
            }
            let e = &mut audit.elements[id];
            e.state = "unattributed";
            e.isolation = Some(Evidence {
                round: current.verify_round,
                uncharged: readers.clone(),
                state: "queued",
                control: None,
                since: vec![],
            });
            self.sources.insert(id, source.clone());
        }
        p.trials.park(&parked, &mut p.pins);
        let d = &mut p.trace.decisions;
        d.schedule.rollback();
        d.schedule.split(d.pass, &ids);
        self.active = ids;
        self.stripped = true;
        blame.isolation = Some(self.row(p, "steps_queued", &BTreeSet::new()));
        self.active.clear();
        true
    }
}

impl Frozen {
    pub(super) fn replay(&self, source: &Frame, p: &mut Projection) -> bool {
        if let Some(prior) = &self.prior {
            let at = self.slots.first().unwrap();
            let Some(l) = p.ladders.sites.get(at) else { return false };
            let written = &source.projected.sites[at];
            return l.chosen() == prior
                && l.rungs() == written.rungs()
                && l.subjects == written.subjects
                && p.ladders.retry(at, written.chosen());
        }
        !self.slots.is_empty() && install(&self.slots, source, p)
    }
}
