//! WP-556. Keep the observations separate from the ledger. A diagnostic
//! can name an uneditable range or no range at all. Neither is a vote.
use super::*;
use protocol::{Decision, Ledger, UnitId, report::unit_id};

#[derive(Default)]
pub(super) struct Report {
    rounds: BTreeMap<u64, Round>,
}

#[derive(Default)]
struct Round {
    retry: bool,
    terminal: bool,
    sites: BTreeMap<Site, Refutation>,
    unlocated: BTreeMap<Digest, usize>,
    batches: Vec<Batch>,
}

#[derive(Default)]
struct Refutation {
    readers: BTreeSet<Digest>,
    failure: bool,
    requested: bool,
}

pub(super) struct Skip {
    reason: String,
    cause: Option<String>,
}

impl From<&str> for Skip {
    fn from(reason: &str) -> Self {
        Self { reason: reason.into(), cause: None }
    }
}

impl Skip {
    pub(super) fn picker(row: Option<&Value>, fallback: &str) -> Self {
        let field = |name| row?.get(name)?.as_str();
        Self {
            reason: field("reason").unwrap_or(fallback).into(),
            cause: field("cause").map(str::to_owned),
        }
    }
}

enum Answer {
    Offered(UnitId),
    Skipped(Skip),
    Prior(&'static str, UnitId),
}

impl Answer {
    fn prior(ledger: &[(UnitId, Decision)], delta: &Delta) -> Self {
        let Some((id, state)) = ledger.iter().rev().find(|(id, _)| id.contains(delta)) else {
            return Self::Skipped("unavailable".into());
        };
        let reason = match state {
            Decision::Refuted { .. } => "already_refuted",
            Decision::Withdrawn => "withdrawn",
            Decision::Accepted => "already_accepted",
            Decision::Declined(_) => "already_declined",
            Decision::InTrial | Decision::Proposed => "already_pending",
        };
        Self::Prior(reason, id.clone())
    }

    fn json(&self, kind: &str, proposed: &[&UnitId], prior: &[(UnitId, Decision)]) -> Value {
        let mut fields = vec![("kind", Value::Str(kind.into()))];
        match self {
            Self::Skipped(skip) => {
                fields.push(("reason", Value::Str(skip.reason.clone())));
                if let Some(cause) = &skip.cause {
                    fields.push(("cause", Value::Str(cause.clone())));
                }
            }
            Self::Prior(why, id) => {
                fields.push(("reason", Value::Str((*why).into())));
                fields.push(("prior_unit", unit_id(id)));
            }
            Self::Offered(deltas) => {
                // The ledger merges overlapping units and removes live
                // companions. Report the identity of the resulting unit.
                if let Some(id) = proposed.iter().find(|id| !id.is_disjoint(deltas)) {
                    fields.push(("unit", unit_id(id)));
                } else if let Some(d) =
                    deltas.iter().find(|d| prior.iter().any(|(u, _)| u.contains(d)))
                {
                    return Self::prior(prior, d).json(kind, proposed, prior);
                } else {
                    fields.push(("reason", Value::Str("not_collected".into())));
                }
            }
        }
        json_obj(fields)
    }
}

#[derive(Default)]
pub(super) struct Batch {
    start: Option<usize>,
    actions: BTreeMap<Site, Vec<(&'static str, Answer)>>,
}

impl Batch {
    pub(super) fn forward(ledger: &Ledger) -> Self {
        Self { start: Some(ledger.history.len()), ..Self::default() }
    }

    fn add(&mut self, at: &Site, kind: &'static str, answer: Answer) {
        self.actions.entry(at.clone()).or_default().push((kind, answer));
    }

    pub(super) fn skip(&mut self, at: &Site, kind: &'static str, why: impl Into<Skip>) {
        self.add(at, kind, Answer::Skipped(why.into()));
    }

    pub(super) fn offer(&mut self, at: &Site, kind: &'static str, unit: &Unit) {
        self.add(at, kind, Answer::Offered(unit.deltas.clone()));
    }

    pub(super) fn blocked(&mut self, at: &Site, kind: &'static str, ledger: &Ledger, d: &Delta) {
        self.add(at, kind, Answer::prior(&ledger.history, d));
    }

    pub(super) fn unavailable(
        &mut self,
        stage: &'static str,
        ladders: &Ladders,
        at: &Site,
    ) -> bool {
        let reason = if ladders.dropped.contains_key(at) {
            "dropped"
        } else {
            match ladders.sites.get(at) {
                None => "no_recorded_rejected_range",
                Some(l) if l.unit.is_some() => "atomic",
                Some(_) => return false,
            }
        };
        self.skip(at, stage, reason);
        true
    }

    pub(super) fn available(
        &mut self,
        at: &Site,
        kind: &'static str,
        ledger: &Ledger,
        result: std::result::Result<Delta, Skip>,
    ) -> Option<Delta> {
        match result {
            Ok(d) if ledger.available(&d) => return Some(d),
            Ok(d) => self.blocked(at, kind, ledger, &d),
            Err(why) => self.skip(at, kind, why),
        }
        None
    }
}

impl Round {
    fn record(&mut self, mut batch: Batch) {
        // The expected set comes from the judge, independently of the
        // proposal loops. An early continue in either loop cannot erase it.
        let forward = batch.start.is_some();
        let kind = if forward { "forward" } else { "retreat_tier_1" };
        for (at, row) in &self.sites {
            if batch.actions.get(at).is_none_or(Vec::is_empty) {
                let reason = if forward && !row.failure {
                    "no_forward_refutation"
                } else if !forward && !row.requested {
                    "no_recorded_rejected_range"
                } else {
                    #[cfg(test)]
                    panic!("unexplained {kind} site {at:?}");
                    #[cfg(not(test))]
                    "unexplained"
                };
                batch.skip(at, kind, reason);
            }
        }
        self.batches.push(batch);
    }
}

impl Report {
    pub(super) fn observe(
        &mut self,
        round: u64,
        readers: &BTreeMap<protocol::Digest, protocol::Reader>,
        requests: &compare::Requests,
        blame: &blame::Round,
        retry: bool,
    ) {
        let mut entry = Round { retry, ..Round::default() };
        let rejected = |id: &Digest| readers.get(&id.0).is_some_and(|r| !r.accepted);
        let mut located = BTreeSet::new();
        for (at, rows) in requests {
            for id in rows.keys().copied().map(Digest).filter(rejected) {
                let site = entry.sites.entry(at.clone()).or_default();
                site.requested = true;
                site.readers.insert(id);
                located.insert(id);
            }
        }
        for at in blame.failures.keys() {
            let site = entry.sites.entry(at.clone()).or_default();
            site.failure = true;
            if let Some(signals) = blame.sites.get(at) {
                for id in signals.readers.iter().copied().filter(rejected) {
                    site.readers.insert(id);
                    located.insert(id);
                }
            }
        }
        for (&id, reader) in readers {
            let id = Digest(id);
            if !reader.accepted && (!located.contains(&id) || !reader.untargeted.is_empty()) {
                entry.unlocated.insert(id, reader.untargeted.len());
            }
        }
        self.rounds.insert(round, entry);
    }

    // Only completed forward batches are known here. No retreat or trial result is inferred.
    pub(super) fn forward_snapshot(&self, round: u64, ledger: &Ledger) -> Value {
        let data = &self.rounds[&round];
        let sites = data.rows(&ledger.history, &[], &mut BTreeMap::new());
        json_obj(vec![("verify_round", json_u64(round)), ("sites", Value::Array(sites))])
    }

    pub(super) fn terminal(&mut self, round: u64) {
        if let Some(entry) = self.rounds.get_mut(&round) {
            entry.terminal = true;
        }
    }

    pub(super) fn record(&mut self, round: u64, batch: Batch) {
        self.rounds.get_mut(&round).expect("proposals follow a judgment").record(batch);
    }

    pub(super) fn finish(
        mut self,
        result: &protocol::Outcome<Prepared, Measured>,
        report: &mut Value,
    ) {
        if let Some(c) = &result.control {
            self.terminal(c.judgment.evidence.verdict.verify_round);
        }
        let retreat: Vec<_> = result
            .retreat_trials
            .iter()
            .find(|t| t.stage == "site")
            .into_iter()
            .flat_map(|t| t.sites.iter().map(|u| &u.deltas))
            .collect();
        let mut summary = BTreeMap::new();
        let mut rounds = Vec::new();
        for (round, data) in self.rounds {
            let sites = data.rows(&result.ledger.history, &retreat, &mut summary);
            rounds.push(json_obj(vec![
                ("verify_round", json_u64(round)),
                ("reader_retry", Value::Bool(data.retry)),
                ("sites", Value::Array(sites)),
            ]));
        }
        let counts =
            Value::Object(summary.into_iter().map(|(why, count)| (why, json_u64(count))).collect());
        let value = json_obj(vec![("rounds", Value::Array(rounds)), ("by_reason", counts)]);
        if let Value::Object(fields) = report {
            fields.push(("site_offers".into(), value));
        }
    }
}

impl Round {
    fn rows(
        &self,
        history: &[(UnitId, Decision)],
        retreat: &[&UnitId],
        summary: &mut BTreeMap<String, u64>,
    ) -> Vec<Value> {
        let mut rows = Vec::new();
        let mut push = |id: Option<Digest>, at: Option<&Site>, replies: Vec<Value>, missing| {
            for reply in &replies {
                if let Some(why) = reply.get("reason").and_then(Value::as_str) {
                    *summary.entry(why.into()).or_default() += 1;
                }
            }
            rows.push(json_obj(vec![
                ("reader", id.map_or(Value::Null, |id| Value::Str(id.to_string()))),
                ("site", at.map_or(Value::Null, blame::location)),
                ("unlocated_rows", json_u64(missing)),
                ("repairs", Value::Array(replies)),
            ]));
        };
        let skip = |kind, why: &str| Answer::Skipped(why.into()).json(kind, &[], &[]);
        let mut actions = BTreeMap::<&Site, Vec<Value>>::new();
        for batch in &self.batches {
            let (units, prior) = if let Some(index) = batch.start {
                let units = history[index..]
                    .iter()
                    .take_while(|(_, d)| matches!(d, Decision::Proposed))
                    .map(|(id, _)| id)
                    .collect::<Vec<_>>();
                (units, &history[..index])
            } else {
                (retreat.to_vec(), &[][..])
            };
            for (at, replies) in &batch.actions {
                actions
                    .entry(at)
                    .or_default()
                    .extend(replies.iter().map(|(kind, answer)| answer.json(kind, &units, prior)));
            }
        }
        for (at, site) in &self.sites {
            let mut replies = actions.remove(at).unwrap_or_default();
            if self.batches.iter().all(|batch| batch.start.is_none()) {
                let why = if self.retry {
                    "reader_retry"
                } else if self.terminal {
                    "budget"
                } else {
                    "not_control"
                };
                replies.push(skip("forward", why));
            }
            if self.terminal && self.batches.iter().all(|b| b.start.is_some()) {
                replies.push(skip("retreat_tier_1", "budget"));
            }
            if site.readers.is_empty() {
                push(None, Some(at), replies, 0);
            } else {
                for &id in &site.readers {
                    push(Some(id), Some(at), replies.clone(), 0);
                }
            }
        }
        for (&id, &count) in &self.unlocated {
            push(Some(id), None, vec![skip("forward", "no_recorded_rejected_range")], count as u64);
        }
        rows
    }
}

#[cfg(test)]
mod tests;
