//! Evidence follows a repair from the comparison that proposed it to
//! the next image, even when planning replaced every ladder in between.
use super::ledger::{Baseline, SiteId};

pub(super) mod birth;
mod carry;
pub(super) mod difference;
mod hard_pins;
mod identity;
pub(super) mod isolation;
use super::*;

pub(super) fn keys(ids: &BTreeSet<Digest>) -> Value {
    Value::Array(ids.iter().map(|id| Value::Str(id.to_string())).collect())
}

#[derive(Clone, PartialEq, Eq, Ord, PartialOrd)]
enum Origin {
    Reader(Digest),
    Site(SiteId),
    Unit(Digest),
}

impl Origin {
    fn of(source: &Source, ladders: &Ladders) -> Self {
        match source {
            // A route may name a read-only use with no ladder of its own.
            Source::Site(Site::Range(r)) => Self::Site(SiteId::Range(r.clone())),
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
    retained: Option<Box<carry::Retained>>,
    unavailable: Option<&'static str>,
    birth: birth::Parents,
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
    grew: bool,
    progress: bool,
    deferred: bool,
    reapplied: usize,
    memory: identity::Memory,
    isolation: Option<isolation::Evidence>,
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

    fn json(&self, provisional: bool) -> Value {
        let mut value = json_obj(vec![
            ("id", json_u64(self.id as u64)),
            ("birth_context", birth::ids(&self.birth)),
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
            (
                "state",
                Value::Str(
                    if provisional && self.state == "accepted" {
                        "provisional"
                    } else {
                        self.state
                    }
                    .into(),
                ),
            ),
            ("deferred", Value::Bool(self.deferred)),
            ("reapplied", json_u64(self.reapplied as u64)),
            ("isolation", self.isolation.as_ref().map_or(Value::Null, isolation::Evidence::json)),
            ("generation", json_u64(self.generation)),
            ("cause", self.cause.map_or(Value::Null, |id| json_u64(id as u64))),
            ("helped", json_u64(self.signals.helped.len() as u64)),
            ("helped_readers", keys(&self.signals.helped)),
            ("harmed", json_u64(self.harmed.len() as u64)),
            ("harmed_readers", keys(&self.harmed)),
        ]);
        if let Some(reason) = self.unavailable
            && let Value::Object(fields) = &mut value
        {
            fields.push(("unavailable_reason".into(), Value::Str(reason.into())));
        }
        value
    }
}

#[derive(Default)]
pub(super) struct Audit {
    advances: advance::Advances,
    contexts: BTreeMap<(u64, Origin), birth::Parents>,
    context_readers: BTreeMap<(u64, Origin), BTreeSet<Digest>>,
    excluded: BTreeSet<(u64, Origin)>,
    present: birth::Parents,
    pub(super) stepping: BTreeMap<Site, Rung>,
    stepped: BTreeMap<Site, Rung>,
    elements: Vec<Element>,
    owners: identity::Owners,
    directives: BTreeMap<Site, usize>,
    rejected_placements: BTreeMap<Range, BTreeSet<Digest>>,
    pending: Vec<usize>,
    measured: Vec<usize>,
    solo: bool,
    judged: u64,
    failed_bases: BTreeSet<(u64, SiteId)>,
    pub(super) retrying_spelling: bool,
    pub(super) dependencies: withdraw::Dependencies,
    signals: BTreeMap<(u64, Origin), blame::Signals>,
    causes: BTreeMap<Origin, usize>,
    pub(super) replay: Option<u64>,
}

impl Audit {
    /// A file reset can start at a reader whose error has no keyed
    /// declaration or ladder site. Preserve the whole set of requesters.
    pub(super) fn withdrawal(
        &mut self,
        round: u64,
        readers: &BTreeSet<Digest>,
        removed: BTreeSet<Digest>,
    ) -> usize {
        let id = self.elements.len();
        let mut requesters = BTreeMap::new();
        for &reader in readers {
            let site = json_obj(vec![("reader", Value::Str(reader.to_string()))]);
            let signals =
                blame::Signals { readers: BTreeSet::from([reader]), ..Default::default() };
            requesters
                .insert(Origin::Reader(reader), Request { site, round, signals, spent: None });
        }
        self.elements.push(Element {
            retained: None,
            unavailable: None,
            birth: BTreeSet::new(),
            isolation: None,
            requesters,
            change: None,
            id,
            round,
            origin: Origin::Reader(*readers.first().unwrap()),
            source: json_obj(vec![("readers", keys(readers))]),
            evidence_round: round,
            kind: "withdrawal",
            keys: removed,
            edges: BTreeMap::new(),
            signals: blame::Signals { readers: readers.clone(), ..Default::default() },
            skipped: Value::Array(vec![]),
            text: Value::Null,
            generation: 0,
            cause: None,
            state: "trial",
            harmed: BTreeSet::new(),
            grew: false,
            progress: false,
            deferred: false,
            reapplied: 0,
            memory: self.owners.memory(),
        });
        self.pending.push(id);
        id
    }

    pub(super) fn decide_withdrawal(&mut self, id: usize) -> Option<BTreeSet<Digest>> {
        let e = &mut self.elements[id];
        if e.harmed.is_empty() {
            return None;
        }
        e.state = "reverted";
        for request in e.requesters.values_mut() {
            request.spent = Some(self.judged);
        }
        Some(e.harmed.clone())
    }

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
        Value::Array(self.elements.iter().map(|e| e.json(self.provisional(e.id))).collect())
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
        self.propose_write(
            round,
            source,
            kind,
            direct,
            keys,
            record,
            table,
            ladders,
            None,
            None,
            BTreeSet::new(),
        )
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
        predicted: Option<BTreeSet<Digest>>,
        mut slots: BTreeSet<Site>,
    ) -> usize {
        let origin = Origin::of(source, ladders);
        let evidence_round = self.request_round(&origin, self.replay.unwrap_or(round));
        // A prediction associates readers with an import, but does not
        // supply a diagnostic, a vote or a confirmed benefit at this site.
        let signals = if let Some(readers) = predicted {
            blame::Signals { readers, ..Default::default() }
        } else {
            self.signals.get(&(evidence_round, origin.clone())).cloned().unwrap_or_default()
        };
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
        if let Some(slot) = introduction {
            slots.insert(slot.clone());
        } else if kind == "spelling_step"
            && let Source::Site(at) = source
        {
            slots.insert(at.clone());
        }
        if let Some(key) = identity::Identity::new(kind, keys, ladders, slots) {
            if let Some(&owner) = self.owners.ids.get(&key) {
                let e = &mut self.elements[owner];
                if e.state == "unjudged" {
                    // A map change discarded the draft before its first
                    // comparison. Resume that instance, spending no retry.
                    e.state = "trial";
                    self.pending.push(owner);
                } else if self.owners.eligible(e) {
                    e.memory.retried = true;
                    e.state = "trial";
                    e.round = round;
                    e.evidence_round = evidence_round;
                    e.reapplied += 1;
                    e.progress = false;
                    e.grew = false;
                    e.harmed.clear();
                    for old in e.requesters.values_mut() {
                        old.spent = None;
                    }
                    e.isolation = None;
                    e.retained = None;
                    e.signals = signals.clone();
                    e.birth.clear();
                    self.pending.push(owner);
                }
                if matches!(e.state, "trial" | "accepted") {
                    if let Some(parents) = self.contexts.get(&(evidence_round, origin.clone())) {
                        e.birth.extend(parents.iter().filter(|&&id| id != owner));
                    }
                    if let Some(at) = introduction {
                        e.change = Some(at.clone());
                    }
                }
                e.signals.readers.extend(signals.readers);
                e.signals.helped.extend(signals.helped);
                e.requesters.entry(origin).or_insert(request);
                return owner;
            }
            self.owners.ids.insert(key, id);
        }
        self.elements.push(Element {
            retained: None,
            unavailable: None,
            birth: self
                .contexts
                .get(&(evidence_round, origin.clone()))
                .cloned()
                .unwrap_or_default(),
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
            grew: false,
            progress: false,
            deferred: false,
            reapplied: 0,
            memory: self.owners.memory(),
            isolation: None,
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
    ) -> bool {
        let id = self.propose_write(
            round,
            &Source::Site(at.clone()),
            kind,
            &BTreeSet::new(),
            &BTreeSet::new(),
            &Value::Null,
            table,
            ladders,
            Some(slot),
            None,
            BTreeSet::new(),
        );
        if !self.adoptable(id) {
            return false;
        }
        self.directives.insert(slot.clone(), id);
        true
    }

    // Replanning can renumber a surviving pair. Keep the ownership of
    // the already judged insertion rather than creating a new trial.
    pub(super) fn carry_pair(&mut self, at: &Site, slot: &Site, ladders: &Ladders) {
        let origin = Origin::of(&Source::Site(at.clone()), ladders);
        if let Some(e) = self
            .elements
            .iter_mut()
            .rev()
            .find(|e| e.kind == "directive_pair" && e.origin == origin)
        {
            if let Some(old) = e.change.replace(slot.clone())
                && self.directives.get(&old) == Some(&e.id)
            {
                self.directives.remove(&old);
            }
            self.directives.insert(slot.clone(), e.id);
        }
    }

    pub(super) fn rejecting_readers(&self, at: &Site, round: u64) -> Option<&BTreeSet<Digest>> {
        let Site::Range(r) = at else { return None };
        let origin = Origin::Site(SiteId::Range(r.clone()));
        self.signals.get(&(round, origin)).map(|s| &s.readers)
    }

    pub(super) fn nomination_evidence(
        &self,
        at: &Site,
        round: u64,
    ) -> Option<(u64, BTreeSet<Digest>)> {
        let Site::Range(range) = at else { return None };
        let origin = Origin::Site(SiteId::Range(range.clone()));
        // A guard trial can narrow the failing population. The first
        // rejection established which readers need the original view.
        if let Some(e) = self
            .elements
            .iter()
            .rev()
            .find(|e| e.origin == origin && e.kind == "directive_retarget")
        {
            return Some((e.evidence_round, e.signals.readers.clone()));
        }
        let signals = self.signals.get(&(round, origin))?;
        Some((round, signals.readers.clone()))
    }

    pub(super) fn anchor(
        &mut self,
        round: u64,
        at: &Site,
        slot: &Site,
        record: &Value,
        table: &Physical,
        ladders: &Ladders,
    ) -> bool {
        let previous = self.replay;
        self.replay = self.nomination_evidence(at, round).map(|(round, _)| round);
        let id = self.propose_write(
            round,
            &Source::Site(at.clone()),
            "namespace_anchor",
            &BTreeSet::new(),
            &BTreeSet::new(),
            record,
            table,
            ladders,
            Some(slot),
            None,
            BTreeSet::new(),
        );
        self.replay = previous;
        if !self.adoptable(id) {
            return false;
        }
        self.directives.insert(slot.clone(), id);
        true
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
            if let Some(element) = self
                .elements
                .iter_mut()
                .filter(|e| {
                    e.requesters.contains_key(&origin)
                        && matches!(e.kind, "wrap" | "forwarder" | "old_spelling_alias")
                })
                .max_by_key(|e| (e.round, e.id))
            {
                element.state = "refuted";
                element.requesters.get_mut(&origin).unwrap().spent.get_or_insert(round);
            }
        }
    }

    pub(super) fn remove_unjudged(&mut self) {
        self.pending.retain(|&id| {
            let e = &mut self.elements[id];
            if e.isolation.is_none()
                && matches!(
                    e.kind,
                    "wrap"
                        | "forwarder"
                        | "old_spelling_alias"
                        | "directive_pair"
                        | "directive_retarget"
                )
            {
                e.state = "unjudged";
                false
            } else {
                true
            }
        });
    }

    pub(super) fn rollback(&mut self, round: u64) {
        // A changed-input retry can put an old id in this round.
        for element in self.elements.iter_mut().filter(|e| e.round == round) {
            if element.state != "unavailable" {
                element.state = "reverted";
            }
        }
    }

    pub(super) fn pending_pin_at(&self, r: &Range) -> bool {
        let origin = Origin::Site(SiteId::Range(r.clone()));
        self.pending.iter().any(|&id| {
            let e = &self.elements[id];
            e.is_pin() && (e.origin == origin || e.requesters.contains_key(&origin))
        })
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
        self.retrying_spelling = false;
        for site in &current.refuted {
            if current.chosen.get(site) == Some(&ledger::WriteId::Base) {
                self.failed_bases.insert((round, site.clone()));
            }
        }
        self.stepped = std::mem::take(&mut self.stepping);
        let trial = std::mem::take(&mut self.pending);
        // Earlier subsets can change the control while this proposal waits.
        // Its verdict is evidence about the control it actually faced.
        for &id in &trial {
            self.owners.compare(&mut self.elements[id]);
        }
        let solo = std::mem::take(&mut self.solo) && trial.len() == 1;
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
                let withdrawal = e.kind == "withdrawal" && previous.overlay != current.overlay;
                if diagnostic || finding || routed || solo || withdrawal {
                    e.harmed.insert(reader);
                    links.push(json_u64(id as u64));
                    // An independent finding cannot explain an unrelated first diagnostic.
                    if diagnostic && let Some(source) = &target {
                        self.causes.entry(Origin::of(source, ladders)).or_insert(id);
                    }
                }
            }
            if links.is_empty() {
                blame.uncharged.insert(reader);
            }
            blame.newly_rejected.push(json_obj(vec![
                ("reader", Value::Str(reader.to_string())),
                ("first", target.as_ref().map_or(Value::Null, Source::json)),
                ("elements", Value::Array(links)),
            ]));
        }
        if !previous.rejected.is_disjoint(&current.rejected) {
            blame.report_unplaced();
        }
        self.compare_sites(&trial, previous, current, ladders, table, blame);
        self.measured.clone_from(&trial);
        self.settle_trials(trial, current, blame);
    }

    fn settle_trials(&mut self, trial: Vec<usize>, current: &Baseline, blame: &mut blame::Round) {
        for id in trial {
            let e = &mut self.elements[id];
            if e.kind == "withdrawal" {
                e.signals.helped =
                    e.signals.readers.intersection(&current.accepted).copied().collect();
            }
            let still_refuted = match &e.origin {
                Origin::Reader(_) => !e.harmed.is_empty(),
                Origin::Site(site) => current.refuted.contains(site),
                Origin::Unit(k) => blame.units.contains_key(k),
            };
            e.state = if e.grew || still_refuted {
                "refuted"
            } else if !blame.uncharged.is_empty() {
                "unattributed"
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

mod advance;
mod own;
mod schedule;

// Decisions use the same participant join and first diagnostic as the audit.
#[derive(Default)]
pub(super) struct Decisions {
    decided: BTreeSet<(Origin, &'static str)>,
    retry: BTreeSet<usize>,
    deferred: BTreeSet<(usize, usize)>,
    pub(super) pass: u64,
    schedule: schedule::Schedule,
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
        batch.retain(|&id| self.elements[id].is_pin());
        batch.sort_by_key(|&id| (self.elements[id].keys.len(), id));
        let mut changed = false;
        let mut remaining = pins.clone();
        debug_assert!(batch.is_empty() || blame.uncharged.is_empty());
        for &id in &batch {
            let e = &mut self.elements[id];
            let direct = e.direct_rejection(blame, ladders);
            let prior = decisions.retry.contains(&id);
            decisions.decided.insert((e.origin.clone(), e.kind));
            let costly = e.harmed.len() > e.signals.helped.len();
            e.state = if direct {
                for r in e.requesters.values_mut() {
                    r.spent.get_or_insert(self.judged);
                }
                "reverted"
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
        // Distinct pin sets may overlap. Release a key only when
        // the last element requiring it has also been reverted.
        for e in &self.elements {
            if e.state == "accepted" && e.is_pin() {
                remaining.extend(e.keys.intersection(pins).copied());
            }
        }
        decisions.removed += pins.difference(&remaining).count();
        (remaining != *pins).then_some(remaining)
    }

    pub(super) fn next_batch(
        &mut self,
        decisions: &mut Decisions,
        pins: &BTreeSet<Digest>,
    ) -> Option<BTreeSet<Digest>> {
        loop {
            let (_, id) = decisions.deferred.pop_first()?;
            decisions.retry.insert(id);
            let e = &mut self.elements[id];
            if e.keys.is_subset(pins) {
                e.state = "covered";
                continue;
            }
            e.reapplied += 1;
            e.harmed.clear();
            e.state = "trial";
            // WP-522 ordinary cost retries also reserve the whole
            // judgment. Rebuilding the map may only replay old writes.
            decisions.schedule.reserve_solo(decisions.pass, id);
            self.pending.push(id);
            return Some(pins.union(&e.keys).copied().collect());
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
impl Decisions {
    pub(super) fn isolated(&self) -> bool {
        self.schedule.running.is_some()
    }

    pub(super) fn schedule(&self, pass: u64, budget: bool) -> Option<Value> {
        self.schedule.report(pass, budget)
    }
}

impl Element {
    fn useful(&self) -> bool {
        self.progress && self.harmed.is_empty()
    }

    fn direct_rejection(&self, blame: &blame::Round, ladders: &Ladders) -> bool {
        self.requesters.values().any(|r| r.spent.is_some())
            || match &self.origin {
                Origin::Reader(_) => false,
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
            }
    }

    fn is_pin(&self) -> bool {
        !self.keys.is_empty()
            && !matches!(
                self.kind,
                "withdrawal" | "wrap" | "forwarder" | "old_spelling_alias" | "no_subject"
            )
    }
}

#[cfg(test)]
mod tests;

impl Audit {
    // Map-local slot numbers may change. Only the original physical
    // nomination identifies a pair that has already lost its vote.
    pub(super) fn pair_spent(&self, at: &Site) -> bool {
        let Site::Range(r) = at else { return false };
        let origin = Origin::Site(SiteId::Range(r.clone()));
        self.elements.iter().any(|e| {
            e.kind == "directive_pair"
                && e.origin == origin
                && !self.owners.eligible(e)
                && e.requesters.values().any(|r| r.spent.is_some())
        })
    }

    pub(super) fn pair_trial(&self, at: &Site, round: u64) -> Option<Site> {
        let Site::Range(r) = at else { return None };
        let origin = Origin::Site(SiteId::Range(r.clone()));
        self.elements
            .iter()
            .rev()
            .find(|e| {
                e.kind == "directive_pair"
                    && e.origin == origin
                    && e.round == round
                    && e.state == "trial"
            })?
            .change
            .clone()
    }

    pub(super) fn routed_report(&self) -> String {
        let mut report = String::new();
        for e in &self.elements {
            let Origin::Site(SiteId::Range(owner)) = &e.origin else { continue };
            if e.kind != "directive_pair" || !e.requesters.keys().any(|r| r != &e.origin) {
                continue;
            }
            let _ = writeln!(
                report,
                "directive pair {}:{}..{} {} requesters={}",
                String::from_utf8_lossy(&owner.path),
                owner.lo,
                owner.hi,
                e.state,
                e.requesters.len()
            );
            for requester in e.requesters.keys() {
                if let Origin::Site(SiteId::Range(r)) = requester {
                    let _ = writeln!(
                        report,
                        "  requested by {}:{}..{}",
                        String::from_utf8_lossy(&r.path),
                        r.lo,
                        r.hi
                    );
                }
            }
        }
        report
    }

    // A restored base may repeat the comparison that requested the pair.
    // Let only its requesting sites continue with the next repair.
    pub(super) fn retry_requesters(&self, slot: &Site, progress: &mut Progress) {
        if let Some(&id) = self.directives.get(slot) {
            let element = &self.elements[id];
            progress.rungs.retain(|(at, _, _)| {
                let Site::Range(r) = at else { return true };
                let origin = Origin::Site(SiteId::Range(r.clone()));
                origin == element.origin || !element.requesters.contains_key(&origin)
            });
        }
    }

    pub(super) fn route_request(
        &mut self,
        slot: &Site,
        at: &Site,
        readers: BTreeSet<Digest>,
        round: u64,
        ladders: &Ladders,
    ) {
        let id = self.directives[slot];
        let source = Source::Site(at.clone());
        let origin = Origin::of(&source, ladders);
        let mut signals = self.signals.get(&(round, origin.clone())).cloned().unwrap_or_default();
        signals.readers = readers;
        signals.helped.retain(|id| signals.readers.contains(id));
        let e = &mut self.elements[id];
        if e.requesters.get(&e.origin).is_some_and(|r| r.signals.readers.is_empty()) {
            e.requesters.remove(&e.origin);
        }
        e.signals.readers.extend(&signals.readers);
        e.signals.helped.extend(&signals.helped);
        if let Some(parents) = self.contexts.get(&(round, origin.clone())) {
            e.birth.extend(parents.iter().filter(|&&parent| parent != id));
        }
        e.requesters.insert(origin, Request { site: source.json(), round, signals, spent: None });
    }
}
#[cfg(test)]
mod bound;
