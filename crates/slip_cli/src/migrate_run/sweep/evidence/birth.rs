//! A proposal belongs to the image that supplied its evidence. Join by
//! original reader inputs, including forced and transitive includes. An
//! import's edited file is often different from its requester's file.
use super::*;
use crate::migrate_run::UnitTrack;

pub(in super::super) type Parents = BTreeSet<usize>;

pub(super) fn ids(parents: &Parents) -> Value {
    Value::Array(parents.iter().map(|&id| json_u64(id as u64)).collect())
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
    pub(in super::super) fn parents(&self, at: &Site, ladders: &Ladders, round: u64) -> Parents {
        let origin = Origin::of(&Source::Site(at.clone()), ladders);
        self.contexts.get(&(round, origin)).cloned().unwrap_or_default()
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
        for &id in &audit.pending {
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
        self.trace.context.clear();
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
                self.trace.context.insert(at.clone(), parents.clone());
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
        self.exclude_missing(blame);
    }

    fn exclude_missing(&mut self, blame: &mut blame::Round) {
        let audit = &mut self.trace.ledger.audit;
        let mut excluded = BTreeSet::new();
        for (at, required) in &self.trace.required {
            if !required.is_subset(&audit.present) {
                let missing = required.difference(&audit.present).copied().collect();
                blame.context_missing.push(json_obj(vec![
                    ("site", blame::location(at)),
                    ("missing", ids(&missing)),
                ]));
                excluded.insert(at.clone());
            }
        }
        for &id in &audit.pending {
            let e = &mut audit.elements[id];
            if !e.birth.is_subset(&audit.present) {
                let missing = e.birth.difference(&audit.present).copied().collect();
                blame.context_missing.push(json_obj(vec![
                    ("element", json_u64(id as u64)),
                    ("missing", ids(&missing)),
                ]));
                e.state = "context_missing";
                excluded.extend(e.slots(&self.trials));
                for origin in e.requesters.keys() {
                    match origin {
                        Origin::Site(SiteId::Range(r)) => {
                            excluded.insert(Site::Range(r.clone()));
                        }
                        Origin::Unit(k) => {
                            blame.units.remove(k);
                        }
                        _ => {}
                    }
                }
            }
        }
        audit.pending.retain(|&id| audit.elements[id].state != "context_missing");
        for at in excluded {
            blame.failures.remove(&at);
            blame.sites.remove(&at);
            self.checked_slots.remove(&at);
            self.splits.remove(&at);
        }
    }
}
