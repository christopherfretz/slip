//! Evidence follows a repair from the comparison that proposed it to
//! the next image, even when planning replaced every ladder in between.
use super::ledger::{Baseline, SiteId};
use super::*;

fn keys(ids: &BTreeSet<Digest>) -> Value {
    Value::Array(ids.iter().map(|id| Value::Str(id.to_string())).collect())
}

#[derive(Clone, PartialEq, Eq, Ord, PartialOrd)]
enum Origin {
    Site(SiteId),
    Unit(Digest),
}

impl Origin {
    fn of(source: &Source, ladders: &Ladders) -> Self {
        match source {
            Source::Site(at) => Self::Site(SiteId::new(ladders, at, ladders.sites[at].chosen())),
            Source::Unit(k) => Self::Unit(*k),
        }
    }
}

struct Request {
    site: Value,
    round: u64,
    signals: blame::Signals,
    spent: Option<u64>,
}

impl Request {
    fn json(&self) -> Value {
        json_obj(vec![
            ("origin", self.site.clone()),
            ("evidence_round", json_u64(self.round)),
            ("first_diagnostic", self.signals.first.map_or(Value::Null, Value::Bool)),
            ("readers", keys(&self.signals.readers)),
        ])
    }
}

struct Element {
    requesters: BTreeMap<Origin, Request>,
    change: Option<Site>,
    id: usize,
    round: u64,
    origin: Origin,
    source: Value,
    evidence_round: u64,
    kind: &'static str,
    keys: BTreeSet<Digest>,
    edges: BTreeMap<Digest, (Digest, &'static str)>,
    signals: blame::Signals,
    skipped: Value,
    text: Value,
    generation: u64,
    cause: Option<usize>,
    state: &'static str,
    harmed: BTreeSet<Digest>,
    deferred: bool,
    reapplied: usize,
}

impl Element {
    fn pin(&self, key: Digest, row: &mut Value) {
        let Value::Object(fields) = row else { return };
        let edge = self.edges.get(&key);
        fields.extend([
            ("element".into(), json_u64(self.id as u64)),
            ("origin".into(), self.source.clone()),
            ("first_diagnostic".into(), self.signals.first.map_or(Value::Null, Value::Bool)),
            ("direct".into(), Value::Bool(edge.is_none())),
            ("edge".into(), edge.map_or(Value::Null, |(_, name)| Value::Str((*name).into()))),
            ("via".into(), edge.map_or(Value::Null, |(k, _)| Value::Str(k.to_string()))),
            ("generation".into(), json_u64(self.generation)),
            ("cause".into(), self.cause.map_or(Value::Null, |id| json_u64(id as u64))),
        ]);
    }

    fn json(&self) -> Value {
        json_obj(vec![
            ("id", json_u64(self.id as u64)),
            ("requesters", Value::Array(self.requesters.values().map(Request::json).collect())),
            (
                "spent_repairs",
                Value::Array(
                    self.requesters
                        .values()
                        .filter_map(|r| {
                            Some(json_obj(vec![
                                ("kind", Value::Str(self.kind.into())),
                                ("origin", r.site.clone()),
                                ("verify_round", json_u64(r.spent?)),
                            ]))
                        })
                        .collect(),
                ),
            ),
            ("verify_round", json_u64(self.round)),
            ("origin", self.source.clone()),
            ("evidence_round", json_u64(self.evidence_round)),
            ("kind", Value::Str(self.kind.into())),
            ("keys", keys(&self.keys)),
            ("text", self.text.clone()),
            ("first_diagnostic", self.signals.first.map_or(Value::Null, Value::Bool)),
            ("readers", keys(&self.signals.readers)),
            ("skipped", self.skipped.clone()),
            ("state", Value::Str(self.state.into())),
            ("deferred", Value::Bool(self.deferred)),
            ("reapplied", json_u64(self.reapplied as u64)),
            ("generation", json_u64(self.generation)),
            ("cause", self.cause.map_or(Value::Null, |id| json_u64(id as u64))),
            ("helped", json_u64(self.signals.helped.len() as u64)),
            ("helped_readers", keys(&self.signals.helped)),
            ("harmed", json_u64(self.harmed.len() as u64)),
            ("harmed_readers", keys(&self.harmed)),
        ])
    }
}

#[derive(Default)]
pub(super) struct Audit {
    elements: Vec<Element>,
    imports: BTreeMap<SiteId, usize>,
    directives: BTreeMap<Site, usize>,
    rejected_placements: BTreeMap<Range, BTreeSet<Digest>>,
    pending: Vec<usize>,
    measured: Vec<usize>,
    judged: u64,
    signals: BTreeMap<(u64, Origin), blame::Signals>,
    causes: BTreeMap<Origin, usize>,
    pub(super) replay: Option<u64>,
}

impl Audit {
    pub(super) fn spent(&self) -> Value {
        json_u64(
            self.elements
                .iter()
                .flat_map(|e| e.requesters.values())
                .filter(|r| r.spent.is_some())
                .count() as u64,
        )
    }

    pub(super) fn json(&self) -> Value {
        Value::Array(self.elements.iter().map(Element::json).collect())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn propose(
        &mut self,
        round: u64,
        source: &Source,
        kind: &'static str,
        direct: &BTreeSet<Digest>,
        keys: &BTreeSet<Digest>,
        record: &Value,
        table: &Physical,
        ladders: &Ladders,
    ) -> usize {
        self.propose_write(round, source, kind, direct, keys, record, table, ladders, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn propose_write(
        &mut self,
        round: u64,
        source: &Source,
        kind: &'static str,
        direct: &BTreeSet<Digest>,
        keys: &BTreeSet<Digest>,
        record: &Value,
        table: &Physical,
        ladders: &Ladders,
        introduction: Option<&Site>,
    ) -> usize {
        let origin = Origin::of(source, ladders);
        let evidence_round = self.replay.unwrap_or(round);
        let signals =
            self.signals.get(&(evidence_round, origin.clone())).cloned().unwrap_or_default();
        let cause = self.causes.get(&origin).copied();
        let generation = cause.map_or(0, |id| self.elements[id].generation + 1);
        let id = self.elements.len();
        let state = if kind == "no_subject" { "unavailable" } else { "trial" };
        let request = Request {
            site: source.json(),
            round: evidence_round,
            signals: signals.clone(),
            spent: None,
        };
        // Several written sites can request the very same applied import.
        if let Some(slot) = introduction {
            let key = SiteId::new(ladders, slot, ladders.sites[slot].chosen());
            if let Some(&owner) = self.imports.get(&key)
                && matches!(self.elements[owner].state, "trial" | "accepted")
            {
                let e = &mut self.elements[owner];
                e.signals.readers.extend(signals.readers);
                e.signals.helped.extend(signals.helped);
                e.requesters.entry(origin).or_insert(request);
                return owner;
            }
            self.imports.insert(key, id);
        }
        self.elements.push(Element {
            requesters: BTreeMap::from([(origin.clone(), request)]),
            change: introduction.cloned(),
            id,
            round,
            origin,
            source: source.json(),
            evidence_round,
            kind,
            keys: keys.clone(),
            edges: table.closure_edges(direct),
            signals,
            skipped: record.get("skipped").cloned().unwrap_or(Value::Array(vec![])),
            text: record.get("text").cloned().unwrap_or(Value::Null),
            generation,
            cause,
            state,
            harmed: BTreeSet::new(),
            deferred: false,
            reapplied: 0,
        });
        if state == "trial" {
            self.pending.push(id);
        }
        id
    }

    pub(super) fn nomination(
        &mut self,
        round: u64,
        at: &Site,
        slot: &Site,
        kind: &'static str,
        table: &Physical,
        ladders: &Ladders,
    ) {
        let id = self.propose(
            round,
            &Source::Site(at.clone()),
            kind,
            &BTreeSet::new(),
            &BTreeSet::new(),
            &Value::Null,
            table,
            ladders,
        );
        self.elements[id].change = Some(slot.clone());
        self.directives.insert(slot.clone(), id);
    }

    pub(super) fn rejected_placement(&self, at: &Site) -> Option<&BTreeSet<Digest>> {
        let Site::Range(r) = at else { return None };
        self.rejected_placements.get(r)
    }

    // A co-location changes the placement of the declaration, not the
    // spelling of its triggering lookup. Judge the body by its surveyed
    // extent even when the new plan no longer offers that lookup.
    pub(super) fn charge_placements(
        &mut self,
        table: &Physical,
        ladders: &Ladders,
        blame: &mut blame::Round,
        round: u64,
    ) {
        for &id in &self.pending {
            let e = &mut self.elements[id];
            if e.kind != "co_location" {
                continue;
            }
            let Origin::Site(SiteId::Range(source)) = &e.origin else { continue };
            let mut readers = BTreeSet::new();
            let mut placed = BTreeSet::new();
            for (at, signal) in &blame.sites {
                if signal.quality() == ledger::Quality::Follow {
                    continue;
                }
                let Site::Range(r) = at else { continue };
                for d in table
                    .declarations
                    .get(&r.path)
                    .into_iter()
                    .flatten()
                    .filter(|d| d.lo <= r.lo && r.hi <= d.hi && !d.keys.is_disjoint(&e.keys))
                {
                    placed.extend(d.keys.intersection(&e.keys).copied());
                    readers.extend(&signal.helped);
                }
            }
            if readers.is_empty() {
                continue;
            }
            self.rejected_placements.insert(source.clone(), placed);
            let at = Site::Range(source.clone());
            if ladders.sites.contains_key(&at) {
                blame.repair_vote(&at, &readers);
            }
            e.requesters.get_mut(&e.origin).unwrap().spent = Some(round);
        }
    }

    pub(super) fn charge_directives(&self, ladders: &Ladders, blame: &mut blame::Round) {
        for (slot, &id) in &self.directives {
            if !matches!(self.elements[id].state, "trial" | "accepted")
                || ladders.sites.get(slot).is_none_or(|l| l.number() == 0)
            {
                continue;
            }
            if let Some(routes) = blame.routes.get(slot) {
                blame.repair_vote(slot, &routes.keys().copied().collect());
            }
        }
    }

    pub(super) fn spent_in(&mut self, blame: &blame::Round, round: u64) {
        for (slot, &id) in &self.directives {
            let e = &mut self.elements[id];
            if !blame.failures.contains_key(slot)
                || !matches!(e.state, "trial" | "accepted" | "refuted")
            {
                continue;
            }
            e.state = "reverted";
            for r in e.requesters.values_mut() {
                r.spent.get_or_insert(round);
            }
        }
    }

    pub(super) fn pin(&self, id: usize, key: Digest, row: &mut Value) {
        self.elements[id].pin(key, row);
    }

    pub(super) fn related(&self, key: Digest, row: &mut Value) {
        if let Some(element) = self.elements.iter().rev().find(|e| e.keys.contains(&key)) {
            element.pin(key, row);
        }
    }

    pub(super) fn settled(&self, key: Digest, row: &mut Value) {
        if let Some(element) =
            self.elements.iter().rev().find(|e| e.keys.contains(&key) && e.kind == "wrap")
        {
            element.pin(key, row);
        }
    }

    pub(super) fn refuted_trials(&mut self, failed: BTreeSet<Site>, ladders: &Ladders, round: u64) {
        for at in failed {
            let origin = Origin::of(&Source::Site(at), ladders);
            if let Some(element) = self.elements.iter_mut().rev().find(|e| {
                e.requesters.contains_key(&origin)
                    && matches!(e.kind, "wrap" | "forwarder" | "old_spelling_alias")
            }) {
                element.state = "refuted";
                element.requesters.get_mut(&origin).unwrap().spent.get_or_insert(round);
            }
        }
    }

    pub(super) fn remove_unjudged(&mut self) {
        self.pending.retain(|&id| {
            let e = &mut self.elements[id];
            if matches!(
                e.kind,
                "wrap"
                    | "forwarder"
                    | "old_spelling_alias"
                    | "directive_pair"
                    | "directive_retarget"
            ) {
                e.state = "reverted";
                false
            } else {
                true
            }
        });
    }

    pub(super) fn rollback(&mut self, round: u64) {
        for element in self.elements.iter_mut().rev().take_while(|e| e.round == round) {
            if element.state != "unavailable" {
                element.state = "reverted";
            }
        }
    }

    pub(super) fn measure(
        &mut self,
        previous: Option<&Baseline>,
        current: &Baseline,
        blame: &mut blame::Round,
        ladders: &Ladders,
        table: &Physical,
    ) {
        let round = current.verify_round;
        self.judged = round;
        let trial = std::mem::take(&mut self.pending);
        let origin = |at: &Site| Origin::Site(SiteId::new(ladders, at, ladders.sites[at].chosen()));
        for (at, signals) in &blame.sites {
            self.signals.insert((round, origin(at)), signals.clone());
        }
        for (&unit, signals) in &blame.declarations {
            self.signals.insert((round, Origin::Unit(unit)), signals.clone());
        }
        let Some(previous) = previous else { return };
        // Several repairs may name the same already-staying family.
        // Only movement introduced in this transition can harm a reader.
        let adopted: BTreeSet<_> = current.pins.difference(&previous.pins).copied().collect();
        // The reader trace measures cost. A site can also be a neighbour
        // in a reader already rejected on a different site, so trace
        // confirmed sites independently without charging that reader.
        for at in blame.failures.keys() {
            let site = SiteId::new(ladders, at, ladders.sites[at].chosen());
            if !previous.confirmed.contains(&site)
                || blame.sites.get(at).is_none_or(|s| s.quality() == ledger::Quality::Follow)
            {
                continue;
            }
            let participants = transition::participants(ladders, table, at);
            let mut links = Vec::new();
            for &id in &trial {
                let e = &self.elements[id];
                if participants.intersection(&e.keys).any(|k| adopted.contains(k)) {
                    self.causes.insert(Origin::Site(site.clone()), id);
                    links.push(json_u64(id as u64));
                }
            }
            blame.traced_sites.push(json_obj(vec![
                ("site", blame::location(at)),
                ("elements", Value::Array(links)),
            ]));
        }
        for &reader in current.rejected.intersection(&previous.accepted) {
            let first = blame.first.get(&reader);
            let findings = blame.finding_keys.get(&reader);
            let changed = |key: &Digest| previous.pins.contains(key) != current.pins.contains(key);
            let (target, participants) = match first {
                Some(blame::Target::Edited(at) | blame::Target::Unedited(at)) => {
                    (Some(Source::Site(at.clone())), transition::participants(ladders, table, at))
                }
                Some(blame::Target::Unit(k)) => (Some(Source::Unit(*k)), BTreeSet::from([*k])),
                _ => (None, BTreeSet::new()),
            };
            let mut links = Vec::new();
            for &id in &trial {
                let e = &mut self.elements[id];
                let diagnostic = participants.intersection(&e.keys).any(changed);
                let finding = findings.is_some_and(|keys| keys.intersection(&e.keys).any(changed));
                let routed = e.change.as_ref().is_some_and(|slot| {
                    blame.routes.get(slot).is_some_and(|uses| uses.contains_key(&reader))
                        || blame.sites.get(slot).is_some_and(|s| s.helped.contains(&reader))
                });
                if diagnostic || finding || routed {
                    e.harmed.insert(reader);
                    links.push(json_u64(id as u64));
                    // An independent finding cannot explain an unrelated first diagnostic.
                    if diagnostic && let Some(source) = &target {
                        self.causes.entry(Origin::of(source, ladders)).or_insert(id);
                    }
                }
            }
            blame.newly_rejected.push(json_obj(vec![
                ("reader", Value::Str(reader.to_string())),
                ("first", target.as_ref().map_or(Value::Null, Source::json)),
                ("elements", Value::Array(links)),
            ]));
        }
        self.measured = trial.iter().copied().filter(|&i| self.elements[i].is_pin()).collect();
        for id in trial {
            let e = &mut self.elements[id];
            let still_refuted = match &e.origin {
                Origin::Site(site) => current.refuted.contains(site),
                Origin::Unit(k) => blame.units.contains_key(k),
            };
            e.state = if still_refuted {
                "refuted"
            } else if blame.no_verdict.is_empty() {
                "accepted"
            } else {
                "trial"
            };
            blame.elements.push(json_obj(vec![
                ("element", json_u64(id as u64)),
                ("helped", json_u64(e.signals.helped.len() as u64)),
                ("harmed", json_u64(e.harmed.len() as u64)),
                ("harmed_readers", keys(&e.harmed)),
            ]));
        }
    }
}

// Decisions use the same participant join and first diagnostic as the audit.
#[derive(Default)]
pub(super) struct Decisions {
    decided: BTreeSet<(Origin, &'static str)>,
    retry: BTreeSet<usize>,
    deferred: BTreeSet<(usize, usize)>,
    halves: std::collections::VecDeque<Vec<usize>>,
    pub removed: usize,
}

impl Audit {
    pub(super) fn decide(
        &mut self,
        decisions: &mut Decisions,
        pins: &BTreeSet<Digest>,
        blame: &blame::Round,
        ladders: &Ladders,
    ) -> Option<BTreeSet<Digest>> {
        let mut batch = std::mem::take(&mut self.measured);
        batch.sort_by_key(|&id| (self.elements[id].keys.len(), id));
        let mut changed = false;
        let mut remaining = pins.clone();
        let lost = blame
            .newly_rejected
            .iter()
            .filter(|r| matches!(r.get("elements"),Some(Value::Array(v)) if v.is_empty()))
            .count();
        let halve = batch.len() > 1 && 2 * lost > blame.newly_rejected.len();
        for &id in &batch {
            let e = &mut self.elements[id];
            let direct = e.requesters.values().any(|r| r.spent.is_some())
                || match &e.origin {
                    Origin::Site(site) => blame.failures.keys().any(|at| {
                        SiteId::new(ladders, at, ladders.sites[at].chosen()) == *site
                            && blame
                                .sites
                                .get(at)
                                .is_some_and(|s| s.quality() != ledger::Quality::Follow)
                    }),
                    Origin::Unit(key) => {
                        blame.units.contains_key(key)
                            && blame
                                .declarations
                                .get(key)
                                .is_some_and(|s| s.quality() != ledger::Quality::Follow)
                    }
                };
            let prior = decisions.retry.contains(&id);
            decisions.decided.insert((e.origin.clone(), e.kind));
            let costly = e.harmed.len() > e.signals.helped.len();
            e.state = if direct || (halve && costly) {
                for r in e.requesters.values_mut() {
                    r.spent.get_or_insert(self.judged);
                }
                "reverted"
            } else if halve && e.harmed.is_empty() {
                "split"
            } else if !prior && costly {
                e.deferred = true;
                decisions.deferred.insert((e.harmed.len(), id));
                "deferred"
            } else {
                "accepted"
            };
            if e.state != "accepted" {
                changed = true;
                remaining.retain(|k| !e.keys.contains(k));
            }
        }
        if !changed {
            return None;
        }
        // Two elements may share an identity. Release a key only when
        // the last element requiring it has also been reverted.
        for e in &self.elements {
            if e.state == "accepted" && e.is_pin() {
                remaining.extend(e.keys.intersection(pins).copied());
            }
        }
        decisions.removed += pins.difference(&remaining).count();
        if halve {
            // Only unlinked trials still need an isolated judgment.
            batch.retain(|&id| self.elements[id].state == "split");
            let (left, right) = batch.split_at(batch.len() / 2);
            for half in [right, left].into_iter().filter(|h| !h.is_empty()) {
                decisions.halves.push_front(half.to_vec());
            }
        }
        (remaining != *pins).then_some(remaining)
    }

    pub(super) fn next_batch(
        &mut self,
        decisions: &mut Decisions,
        pins: &BTreeSet<Digest>,
    ) -> Option<BTreeSet<Digest>> {
        loop {
            let next = if let Some(group) = decisions.halves.pop_front() {
                group
            } else {
                let (_, id) = decisions.deferred.pop_first()?;
                decisions.retry.insert(id);
                vec![id]
            };
            let mut after = pins.clone();
            for id in next {
                let e = &mut self.elements[id];
                if e.keys.is_subset(pins) {
                    e.state = "covered";
                    continue;
                }
                e.reapplied += 1;
                after.extend(&e.keys);
                e.harmed.clear();
                e.state = "trial";
                self.pending.push(id);
            }
            if after != *pins {
                return Some(after);
            }
        }
    }

    pub(super) fn unrepaired(&self) -> Value {
        let mut settled = BTreeSet::new();
        let mut missing = Vec::new();
        for e in self.elements.iter().rev() {
            if matches!(e.state, "accepted" | "trial" | "covered") {
                settled.insert(&e.origin);
            } else if e.state == "reverted" && e.is_pin() && !settled.contains(&e.origin) {
                missing.push(e.source.clone());
            }
        }
        missing.reverse();
        Value::Array(missing)
    }

    pub(super) fn restore_decisions(
        decisions: &Decisions,
        ladders: &Ladders,
        trials: &mut Trials,
        units: &mut BTreeSet<Digest>,
    ) {
        for at in ladders.sites.keys() {
            let origin = Origin::of(&Source::Site(at.clone()), ladders);
            for kind in ["co_location", "hard_pin", "macro_body"] {
                if decisions.decided.contains(&(origin.clone(), kind)) {
                    trials.advance_past(at, kind);
                }
            }
        }
        for (origin, _) in &decisions.decided {
            if let Origin::Unit(k) = origin {
                units.insert(*k);
            }
        }
    }
}
impl Element {
    fn is_pin(&self) -> bool {
        !self.keys.is_empty()
            && !matches!(self.kind, "wrap" | "forwarder" | "old_spelling_alias" | "no_subject")
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod participant_tests {
    use super::*;

    #[test]
    fn wp509_only_the_newly_pinned_participant_harms_the_reader() {
        let [staying, moved, reader] = [1, 2, 3].map(|n| Digest([n; 32]));
        let at = site(b"/call.cpp", 10, 14);
        let mut proposals = Proposals::default();
        proposals.observe(at.clone(), &[staying, moved], Reason::None);
        let ladders = proposals.reduce(|_, _| Base { rank: 0, start: false });
        let table = Physical::default();
        let mut audit = Audit::default();
        for key in [staying, moved] {
            let keys = BTreeSet::from([key]);
            audit.propose(
                1,
                &Source::Unit(key),
                "hard_pin",
                &keys,
                &keys,
                &Value::Null,
                &table,
                &ladders,
            );
        }
        let previous = Baseline {
            pins: BTreeSet::from([staying]),
            chosen: BTreeMap::new(),
            rejected: BTreeSet::new(),
            accepted: BTreeSet::from([reader]),
            base_readers: BTreeSet::new(),
            refuted: BTreeSet::new(),
            confirmed: BTreeSet::new(),
            overlay: Digest([4; 32]),
            verify_round: 1,
            score: (0, 0, 1, 1),
        };
        let current = Baseline {
            pins: BTreeSet::from([staying, moved]),
            accepted: BTreeSet::new(),
            rejected: BTreeSet::from([reader]),
            overlay: Digest([5; 32]),
            verify_round: 2,
            score: (1, 1, 2, 2),
            ..previous.clone()
        };
        let mut blame = blame::Round::default();
        blame.first.insert(reader, blame::Target::Unedited(at));
        audit.measure(Some(&previous), &current, &mut blame, &ladders, &table);
        let [new] = blame.newly_rejected.as_slice() else { panic!() };
        assert_eq!(new.get("reader"), Some(&Value::Str(reader.to_string())));
        assert_eq!(new.get("elements"), Some(&Value::Array(vec![json_u64(1)])));
        let all = audit.json();
        for elements in [all.as_array().unwrap(), blame.elements.as_slice()] {
            let [old, new] = elements else { panic!() };
            assert_eq!(old.get("harmed"), Some(&json_u64(0)));
            assert_eq!(old.get("harmed_readers"), Some(&Value::Array(vec![])));
            assert_eq!(new.get("harmed"), Some(&json_u64(1)));
            assert_eq!(new.get("harmed_readers"), Some(&keys(&BTreeSet::from([reader]))));
        }
    }
}
