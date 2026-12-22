//! The first rollback may carry spelling steps or new nominations.
//! If it still has unexplained harm, judge the stripped image first.
//! Keep those steps as ordinary reservations, with their exact writes.
use super::*;

impl Isolation {
    // A stripped control can itself reject a different reader. Name it
    // on that judgment, without using the new rejection as evidence
    // about any missing rows from the original bundle.
    pub(super) fn control_row(&self, p: &Projection, blame: &blame::Round) -> Value {
        let control = self.control.as_ref().unwrap();
        let mut independent: BTreeSet<_> = self
            .uncharged
            .intersection(&control.judged.rejected)
            .filter(|id| !self.original_rows.adds(id, &control.rows))
            .copied()
            .collect();
        if self.stripped {
            independent.extend(blame.uncharged.difference(&self.uncharged).copied());
        }
        let mut row = self.row(p, "control", &independent);
        if self.stripped && !blame.uncharged.is_subset(&independent) {
            let unmatched = blame.uncharged.difference(&independent).copied().collect();
            if let Value::Object(fields) = &mut row {
                fields.push(("unexplained".into(), keys(&unmatched)));
            }
        }
        row
    }

    pub(super) fn strip(
        &mut self,
        p: &mut Projection,
        blame: &mut blame::Round,
        table: &Physical,
        live: &BTreeSet<Digest>,
        tracks: &[UnitTrack],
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
        let context = Arc::new(ContextBeforeStrip::capture(blame, &ids, &self.frozen, tracks));
        let mut parked = BTreeSet::new();
        for &id in &ids {
            let f = self.frozen.get_mut(&id).unwrap();
            f.context = Some(context.clone());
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

// WP-528 joins the other direction above this layer. Here the stripped
// edits are the absent part of a reader's original comparison.
pub(super) struct ContextBeforeStrip {
    readers: BTreeMap<Digest, BTreeSet<usize>>,
    seen: BTreeSet<(Source, Digest)>,
}

impl ContextBeforeStrip {
    fn capture(
        blame: &blame::Round,
        ids: &[usize],
        frozen: &BTreeMap<usize, Frozen>,
        tracks: &[UnitTrack],
    ) -> Self {
        let mut readers = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for t in tracks {
            let visible: BTreeSet<_> = ids
                .iter()
                .copied()
                .filter(|id| {
                    frozen[id].slots.iter().any(|slot| t.inputs.contains(coordinates(slot).0))
                })
                .collect();
            if !visible.is_empty() {
                readers.insert(t.observer, visible);
            }
        }
        for (at, signals) in &blame.sites {
            seen.extend(signals.readers.iter().map(|&r| (Source::Site(at.clone()), r)));
        }
        for (&unit, signals) in &blame.declarations {
            seen.extend(signals.readers.iter().map(|&r| (Source::Unit(unit), r)));
        }
        Self { readers, seen }
    }
}

impl Isolation {
    pub(super) fn defer_missing(
        &self,
        p: &Projection,
        blame: &mut blame::Round,
        batch: &mut Batch,
    ) {
        let mut deferred = Vec::new();
        let mut ready = |source: Source, signals: Option<&blame::Signals>| {
            let Some(signals) = signals else { return true };
            let mut complete = signals.readers.is_empty();
            for &reader in &signals.readers {
                let missing: Vec<_> = p
                    .trace
                    .decisions
                    .schedule
                    .waiting
                    .iter()
                    .flat_map(|g| g.ids.iter().copied())
                    .filter(|id| {
                        self.frozen[id].context.as_ref().is_some_and(|c| {
                            c.readers.get(&reader).is_some_and(|set| set.contains(id))
                                && !c.seen.contains(&(source.clone(), reader))
                        })
                    })
                    .collect();
                if missing.is_empty() {
                    complete = true;
                } else {
                    deferred.push(json_obj(vec![
                        ("reader", Value::Str(reader.to_string())),
                        ("source", source.json()),
                        ("elements", ids(&missing)),
                    ]));
                }
            }
            complete
        };
        batch.failures.retain(|at, _| ready(Source::Site(at.clone()), blame.sites.get(at)));
        batch.units.retain(|k, _| ready(Source::Unit(*k), blame.declarations.get(k)));
        if !deferred.is_empty()
            && let Some(Value::Object(fields)) = &mut blame.isolation
        {
            fields.push(("deferred_failures".into(), Value::Array(deferred)));
        }
    }
}

impl Projection {
    pub(in crate::migrate_run::sweep) fn awaiting_step(&self, slot: &Site) -> bool {
        self.trace.isolation.as_ref().is_some_and(|q| {
            self.trace.decisions.schedule.waiting.iter().flat_map(|g| &g.ids).any(|id| {
                q.frozen.get(id).is_some_and(|f| f.context.is_some() && f.slots.contains(slot))
            })
        })
    }
}
