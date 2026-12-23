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

struct Element {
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
    pending: Vec<usize>,
    signals: BTreeMap<(u64, Origin), blame::Signals>,
    causes: BTreeMap<Origin, usize>,
    pub(super) replay: Option<u64>,
}

impl Audit {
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
        let origin = Origin::of(source, ladders);
        let evidence_round = self.replay.unwrap_or(round);
        let signals =
            self.signals.get(&(evidence_round, origin.clone())).cloned().unwrap_or_default();
        let cause = self.causes.get(&origin).copied();
        let generation = cause.map_or(0, |id| self.elements[id].generation + 1);
        let id = self.elements.len();
        let state = if kind == "no_subject" { "unavailable" } else { "trial" };
        self.elements.push(Element {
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
        });
        if state == "trial" {
            self.pending.push(id);
        }
        id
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

    pub(super) fn refuted_trials(&mut self, failed: BTreeSet<Site>, ladders: &Ladders) {
        for at in failed {
            let origin = Origin::of(&Source::Site(at), ladders);
            if let Some(element) = self
                .elements
                .iter_mut()
                .rev()
                .find(|e| e.origin == origin && super::super::repairs::is_trial(e.kind))
            {
                element.state = "refuted";
            }
        }
    }

    pub(super) fn remove_unjudged(&mut self) {
        self.pending.retain(|&id| {
            let e = &mut self.elements[id];
            if super::super::repairs::is_trial(e.kind) {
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
        let unrejected = &previous.accepted | &previous.no_verdict;
        for &reader in current.rejected.intersection(&unrejected) {
            let first = blame.first.get(&reader);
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
                if participants.intersection(&e.keys).any(|key| adopted.contains(key)) {
                    e.harmed.insert(reader);
                    links.push(json_u64(id as u64));
                    if let Some(source) = &target {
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

#[cfg(test)]
mod tests {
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
            no_verdict: BTreeSet::new(),
            base_readers: BTreeSet::new(),
            refuted: BTreeSet::new(),
            overlay: Digest([4; 32]),
            verify_round: 1,
            score: (0, 0, 1, 1),
        };
        let current = Baseline {
            pins: BTreeSet::from([staying, moved]),
            accepted: BTreeSet::new(),
            no_verdict: BTreeSet::new(),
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
