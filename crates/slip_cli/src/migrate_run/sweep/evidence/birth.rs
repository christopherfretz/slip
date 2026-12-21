//! A proposal belongs to the image that supplied its evidence. Join by
//! original reader inputs, including forced and transitive includes. An
//! import's edited file is often different from its requester's file.
use super::*;
use crate::migrate_run::UnitTrack;

pub(in super::super) type Parents = BTreeSet<usize>;

pub(in super::super) fn ids(parents: &Parents) -> Value {
    Value::Array(parents.iter().map(|&id| json_u64(id as u64)).collect())
}

impl Trace {
    // The current requirements also index ledger identities. Keep earlier
    // sets with their exact steps so losing a later parent can reveal them.
    pub(in super::super) fn record_step(
        &mut self,
        at: &Site,
        rung: Rung,
        round: u64,
        parents: Parents,
    ) {
        self.required.insert(at.clone(), parents.clone());
        self.predecessors.entry(at.clone()).or_default().push(Predecessor { rung, round, parents });
    }

    fn pop_step(&mut self, at: &Site) -> Option<Predecessor> {
        let removed = self.predecessors.get_mut(at).and_then(Vec::pop);
        if let Some(prior) = self.predecessors.get(at).and_then(|steps| steps.last()) {
            self.required.insert(at.clone(), prior.parents.clone());
            self.context.insert(at.clone(), prior.parents.clone());
        } else {
            self.predecessors.remove(at);
            self.required.remove(at);
            self.context.remove(at);
        }
        removed
    }

    pub(super) fn retire_step(&mut self, at: &Site, round: u64) {
        // A restored control may already have discarded the parked step.
        if self
            .predecessors
            .get(at)
            .and_then(|steps| steps.last())
            .is_some_and(|s| s.round == round)
        {
            self.pop_step(at);
        }
    }
}

impl Element {
    pub(super) fn slots(&self, trials: &Trials) -> BTreeSet<Site> {
        if let Some(at) = &self.change {
            return BTreeSet::from([at.clone()]);
        }
        if let Origin::Site(SiteId::Range(r)) = &self.origin {
            return trials.wrap_slots(&Site::Range(r.clone()));
        }
        BTreeSet::new()
    }

    fn present(&self, p: &Projection, pins: &BTreeSet<Digest>) -> bool {
        if !matches!(self.state, "trial" | "accepted" | "covered") {
            return false;
        }
        if self.is_pin() {
            return self.keys.iter().all(|k| p.pins.contains(k) || pins.contains(k));
        }
        let slots = self.slots(&p.trials);
        !slots.is_empty()
            && slots.iter().all(|at| {
                p.ladders.sites.get(at).is_some_and(|l| l.number() != 0)
                    && !p.ladders.dropped.contains_key(at)
            })
    }
}

impl Audit {
    pub(in super::super) fn admissible(&self, parents: &Parents) -> bool {
        parents.is_subset(&self.present)
    }

    // A spent repair consumes a slot in the original request's order.
    // Its successor still answers that request. A collateral change in
    // the failed trial cannot replace the evidence that opened the order.
    pub(super) fn request_round(&self, origin: &Origin, round: u64) -> u64 {
        self.elements
            .iter()
            .rev()
            .find_map(|e| {
                let request = e.requesters.get(origin)?;
                (request.spent == Some(round) && request.round < round).then_some(request.round)
            })
            .unwrap_or(round)
    }

    pub(in super::super) fn parents(&self, at: &Site, ladders: &Ladders, round: u64) -> Parents {
        let origin = Origin::of(&Source::Site(at.clone()), ladders);
        self.contexts
            .get(&(self.request_round(&origin, round), origin))
            .cloned()
            .unwrap_or_default()
    }

    // An alternative replaces the failed write at its own site. It
    // inherits that write's prerequisites, never the write it supersedes.
    fn dependencies(&self, origin: &Origin, visible: &Parents) -> Parents {
        let mut result = Parents::new();
        for &id in visible {
            let e = &self.elements[id];
            if !e.requesters.contains_key(origin) {
                result.insert(id);
            }
            result.extend(&e.birth);
        }
        result
    }
}

impl Projection {
    pub(in super::super) fn capture_birth(
        &mut self,
        round: u64,
        tracks: &[UnitTrack],
        table: &Physical,
        pins: &BTreeSet<Digest>,
        blame: &mut blame::Round,
    ) {
        let audit = &self.trace.ledger.audit;
        let present: Parents =
            audit.elements.iter().filter(|e| e.present(self, pins)).map(|e| e.id).collect();
        let mut edits: BTreeMap<&[u8], Parents> = BTreeMap::new();
        // An accepted write is still part of the measured control. A
        // later retry on that control must see the same participants as
        // the trial that just advanced it.
        for &id in &present {
            let e = &audit.elements[id];
            if e.is_pin() {
                for (at, l) in &self.ladders.sites {
                    if !l.subjects.is_disjoint(&e.keys) {
                        edits.entry(coordinates(at).0).or_default().insert(id);
                    }
                }
                for (path, rows) in &table.declarations {
                    if rows.iter().any(|row| !row.keys.is_disjoint(&e.keys)) {
                        edits.entry(path).or_default().insert(id);
                    }
                }
            } else if let Some(slot) = &e.change {
                edits.entry(coordinates(slot).0).or_default().insert(id);
            } else {
                for slot in e.slots(&self.trials) {
                    if let Some((at, _)) = self.ladders.sites.get_key_value(&slot) {
                        edits.entry(coordinates(at).0).or_default().insert(id);
                    }
                }
            }
        }
        let mut readers = BTreeMap::new();
        if !edits.is_empty() {
            for t in tracks {
                let visible: Parents = edits
                    .iter()
                    .filter(|(path, _)| t.inputs.contains(**path))
                    .flat_map(|(_, ids)| ids)
                    .copied()
                    .collect();
                if !visible.is_empty() {
                    readers.insert(t.observer, visible);
                }
            }
        }
        self.trace.context.clone_from(&self.trace.required);
        let audit = &mut self.trace.ledger.audit;
        for at in blame.failures.keys().chain(blame.sites.keys()) {
            let origin = Origin::of(&Source::Site(at.clone()), &self.ladders);
            let visible: Parents = tracks
                .iter()
                .filter(|t| t.inputs.contains(coordinates(at).0))
                .filter_map(|t| readers.get(&t.observer))
                .flatten()
                .copied()
                .collect();
            let mut parents = audit.dependencies(&origin, &visible);
            if let Some(prior) = self.trace.required.get(at) {
                parents.extend(prior);
            }
            if !parents.is_empty() {
                // A base-only spelling has no competing write. Its first
                // diagnostic still belongs to that original candidate
                // when an unrelated trial ends. The proposed repair has
                // the full reader context of the producing judgment.
                if self.ladders.sites[at].rungs().len() > 1 || self.trace.required.contains_key(at)
                {
                    self.trace.context.insert(at.clone(), parents.clone());
                }
                if blame.sites.get(at).is_none_or(|s| s.readers.is_empty()) {
                    let observers = tracks
                        .iter()
                        .filter(|t| t.inputs.contains(coordinates(at).0))
                        .filter(|t| {
                            readers
                                .get(&t.observer)
                                .is_some_and(|visible| !visible.is_disjoint(&parents))
                        })
                        .map(|t| t.observer)
                        .collect();
                    audit.context_readers.insert((round, origin.clone()), observers);
                }
                audit.contexts.insert((round, origin), parents);
            }
        }
        for (&key, signals) in &blame.declarations {
            let visible = signals
                .readers
                .iter()
                .filter_map(|id| readers.get(id))
                .flatten()
                .copied()
                .collect();
            let origin = Origin::Unit(key);
            let parents = audit.dependencies(&origin, &visible);
            if !parents.is_empty() {
                audit.contexts.insert((round, origin), parents);
            }
        }
        audit.present = present;
        self.exclude_missing(round, blame);
    }

    fn exclude_missing(&mut self, round: u64, blame: &mut blame::Round) {
        let audit = &mut self.trace.ledger.audit;
        let mut excluded = BTreeSet::new();
        for (at, required) in &self.trace.required {
            if !required.is_subset(&audit.present) {
                let missing = required.difference(&audit.present).copied().collect();
                blame.absent_parents.extend(&missing);
                blame.context_missing.push(json_obj(vec![
                    ("site", blame::location(at)),
                    ("missing", ids(&missing)),
                ]));
                excluded.insert(at.clone());
            }
        }
        for &id in &audit.pending {
            let e = &audit.elements[id];
            if !e.birth.is_subset(&audit.present) {
                let missing = e.birth.difference(&audit.present).copied().collect();
                blame.absent_parents.extend(&missing);
                blame.context_missing.push(json_obj(vec![
                    ("element", json_u64(id as u64)),
                    ("missing", ids(&missing)),
                ]));
                excluded.extend(e.slots(&self.trials));
                for origin in e.requesters.keys() {
                    match origin {
                        Origin::Site(SiteId::Range(r)) => {
                            excluded.insert(Site::Range(r.clone()));
                        }
                        Origin::Unit(k) => {
                            audit.excluded.insert((round, Origin::Unit(*k)));
                            blame.units.remove(k);
                        }
                        _ => {}
                    }
                }
            }
        }
        blame.exclude_sites(&excluded);
        for at in excluded {
            if self.ladders.sites.contains_key(&at) {
                audit
                    .excluded
                    .insert((round, Origin::of(&Source::Site(at.clone()), &self.ladders)));
            }
            self.trace.context.remove(&at);
            self.checked_slots.remove(&at);
            self.splits.remove(&at);
        }
    }
}

impl Audit {
    pub(in super::super) fn eligible(
        &self,
        round: u64,
        source: &Source,
        ladders: &Ladders,
    ) -> bool {
        self.eligible_at(self.replay.unwrap_or(round), Origin::of(source, ladders))
    }

    pub(super) fn eligible_at(&self, round: u64, origin: Origin) -> bool {
        let key = (round, origin);
        !self.excluded.contains(&key)
            && self.contexts.get(&key).is_none_or(|parents| self.admissible(parents))
    }

    // Dependency loss is a withdrawal of a proposal. Recording the cause
    // must never enable the separate file-reset phase or freeze a reader.
    pub(super) fn withdraw_child(&mut self, id: usize, missing: &Parents) {
        let e = &self.elements[id];
        let mut readers = e.signals.readers.clone();
        for &parent in missing {
            readers.extend(&self.elements[parent].harmed);
        }
        if readers.is_empty() {
            for (origin, request) in &e.requesters {
                if let Some(ids) = self.context_readers.get(&(request.round, origin.clone())) {
                    readers.extend(ids);
                }
            }
        }
        debug_assert!(!missing.is_empty() && !readers.is_empty());
        self.dependencies.events.push(json_obj(vec![
            ("cause", Value::Str("missing_parent".into())),
            ("verify_round", json_u64(self.judged)),
            ("evidence_round", json_u64(e.evidence_round)),
            ("element", json_u64(id as u64)),
            ("parents", ids(missing)),
            ("readers", keys(&readers)),
        ]));
        self.dependencies.readers.extend(readers);
        self.elements[id].state = "withdrawn";
    }

    // The unit of isolation is a connected set of proposals that must be
    // tried together. Work iteratively: dependency chains and cycles never
    // recurse. Preserve the previous pin-size ordering for independent ids.
    pub(super) fn groups(&self, ids: &[usize]) -> Vec<Vec<usize>> {
        let members: Parents = ids.iter().copied().collect();
        let mut edges: BTreeMap<usize, Parents> = BTreeMap::new();
        for &id in ids {
            for &parent in self.elements[id].birth.intersection(&members) {
                edges.entry(parent).or_default().insert(id);
                edges.entry(id).or_default().insert(parent);
            }
        }
        let mut seen = Parents::new();
        let mut groups = Vec::new();
        for &id in ids {
            if !seen.insert(id) {
                continue;
            }
            let mut group = vec![id];
            let mut next = 0;
            while next < group.len() {
                for &other in edges.get(&group[next]).into_iter().flatten() {
                    if seen.insert(other) {
                        group.push(other);
                    }
                }
                next += 1;
            }
            group.sort_unstable();
            groups.push(group);
        }
        groups
    }

    pub(super) fn split(&self, decisions: &mut Decisions, ids: &[usize]) {
        let (helpful, groups): (Vec<_>, Vec<_>) = self
            .groups(ids)
            .into_iter()
            .partition(|g| g.iter().any(|&id| self.elements[id].useful()));
        let groups: Vec<_> = helpful.into_iter().chain(groups).collect();
        let (left, right) = groups.split_at(groups.len() / 2);
        for half in [left, right].into_iter().filter(|half| !half.is_empty()) {
            let batch: Vec<_> = half.iter().flatten().copied().collect();
            decisions.schedule.enqueue(decisions.pass, &batch);
        }
    }
}

impl Projection {
    // Every path into the repair chooser, including a replay after a new
    // map, needs a vote for the preferred spelling in this exact context.
    pub(in super::super) fn can_pin(
        &self,
        at: &Site,
        table: &Physical,
        live: &BTreeSet<Digest>,
    ) -> bool {
        let Some(parents) = self.trace.required.get(at) else { return true };
        if !self.trace.ledger.audit.admissible(parents) {
            return false;
        }
        let l = &self.ladders.sites[at];
        let Some((_, best)) = l.rungs().first() else { return false };
        let ids =
            ledger::Identities::new(&self.ladders, table, live).with_context(&self.trace.required);
        self.trace.quality(&ids.choice(&self.ladders, at, best)).is_some()
    }

    // An absent ancestor withdraws a whole chain. Start with physical
    // membership so that a cycle that is fully present survives intact.
    pub(in super::super) fn withdraw_orphans(&mut self, pins: &BTreeSet<Digest>) -> bool {
        let audit = &self.trace.ledger.audit;
        if self.trace.required.is_empty() && audit.elements.iter().all(|e| e.birth.is_empty()) {
            return false;
        }
        let mut present: Parents =
            audit.elements.iter().filter(|e| e.present(self, pins)).map(|e| e.id).collect();
        loop {
            let gone: Vec<_> = present
                .iter()
                .copied()
                .filter(|&id| !audit.elements[id].birth.is_subset(&present))
                .collect();
            if gone.is_empty() {
                break;
            }
            for id in gone {
                present.remove(&id);
            }
        }
        let audit = &mut self.trace.ledger.audit;
        let mut slots = BTreeSet::new();
        let mut reset = BTreeSet::new();
        let mut changed = false;
        for id in 0..audit.elements.len() {
            let e = &audit.elements[id];
            if !matches!(e.state, "trial" | "accepted") || e.birth.is_subset(&present) {
                continue;
            }
            let missing = e.birth.difference(&present).copied().collect();
            audit.withdraw_child(id, &missing);
            let e = &audit.elements[id];
            changed = true;
            if e.is_pin() {
                reset.extend(&e.keys);
            } else {
                slots.extend(e.slots(&self.trials));
            }
        }
        audit.pending.retain(|&id| audit.elements[id].state != "withdrawn");
        for slot in &slots {
            self.ladders.undo(slot);
            self.paired.remove(slot);
            self.guards.remove(slot);
        }
        if !slots.is_empty() {
            self.trials.park(&slots, &mut self.pins);
        }
        if !reset.is_empty() {
            for e in &audit.elements {
                if e.is_pin() && present.contains(&e.id) {
                    reset.retain(|key| !e.keys.contains(key));
                }
            }
            self.pins.retain(|k| !reset.contains(k));
            if !pins.is_disjoint(&reset) {
                self.trace.replacement = Some(pins.difference(&reset).copied().collect());
            }
        }
        // Each new comparison inherits the preceding requirements. Only
        // a suffix can have lost a parent, and the newest rung goes first.
        let lost: Vec<_> = self
            .trace
            .required
            .iter()
            .filter(|(_, parents)| !parents.is_subset(&present))
            .map(|(at, _)| at.clone())
            .collect();
        for at in lost {
            changed = true;
            while self.trace.required.get(&at).is_some_and(|p| !p.is_subset(&present)) {
                let Some(step) = self.trace.pop_step(&at) else { break };
                // Pop the lost step even when the terminal check has
                // already reset its site. The reserved withdrawal cannot
                // put an edit back on that site.
                if self.trace.end.checks.is_none()
                    || !self.withdrawal.active()
                    || self.ladders.sites.get(&at).is_some_and(|site| site.number() != 0)
                {
                    self.ladders.retry(&at, &step.rung);
                }
                if let Some(history) = self.history.get_mut(&at)
                    && let Some(i) = history.iter().rposition(|row| row.0 == step.round)
                {
                    history.remove(i);
                }
            }
        }
        changed
    }
}
