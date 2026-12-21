//! A new mapped error can surface alongside a parser recovery diagnostic.
//! Keep the write which cleared its own site only while that reader makes
//! progress. No textual relation between the two diagnostics is assumed.
use super::*;

#[derive(Default)]
pub(super) struct Advances {
    pending: BTreeMap<Digest, BTreeSet<usize>>,
    history: BTreeMap<Digest, Vec<(u64, Site, BTreeSet<usize>)>>,
}

impl Audit {
    pub(in super::super) fn advances(&self) -> Value {
        let rows = self
            .advances
            .history
            .iter()
            .map(|(reader, history)| {
                let steps = history
                    .iter()
                    .map(|(round, at, ids)| {
                        json_obj(vec![
                            ("verify_round", json_u64(*round)),
                            ("site", blame::location(at)),
                            ("elements", birth::ids(ids)),
                        ])
                    })
                    .collect();
                json_obj(vec![
                    ("reader", Value::Str(reader.to_string())),
                    ("count", json_u64(history.len() as u64)),
                    ("steps", Value::Array(steps)),
                    (
                        "pending",
                        self.advances
                            .pending
                            .get(reader)
                            .map_or_else(|| Value::Array(vec![]), birth::ids),
                    ),
                ])
            })
            .collect();
        Value::Array(rows)
    }

    pub(super) fn provisional(&self, id: usize) -> bool {
        self.advances.pending.values().any(|active| active.contains(&id))
    }
}

impl Projection {
    pub(super) fn requires_split(
        &self,
        blame: &blame::Round,
        isolating: bool,
        fresh: bool,
    ) -> bool {
        let audit = &self.trace.ledger.audit;
        let grew = audit.measured.iter().any(|&id| audit.elements[id].grew);
        let spent_single = audit.spent_single(self.last_round);
        let fresh_failed = fresh
            && (grew
                || !blame.new_unlocated.is_empty()
                || !blame.newly_rejected.is_empty()
                || audit
                    .measured
                    .iter()
                    .any(|&id| audit.elements[id].direct_rejection(blame, &self.ladders)));
        !audit.measured.is_empty()
            && (fresh_failed
                || (!isolating
                    && ((grew && !spent_single)
                        || !blame.uncharged.is_empty()
                        || !blame.new_unlocated.is_empty())))
    }

    // A control, a restore and an unsuccessful replay are observations,
    // not opportunities to consume another site in the chain.
    pub(super) fn surfaced(
        &self,
        blame: &blame::Round,
        live: &BTreeSet<Digest>,
    ) -> BTreeMap<Digest, (Site, BTreeSet<usize>)> {
        let audit = &self.trace.ledger.audit;
        let mut result = BTreeMap::new();
        if !audit.measured.iter().any(|&id| audit.elements[id].progress) {
            return result;
        }
        for (at, signals) in &blame.sites {
            if !blame.failures.contains_key(at)
                || !matches!(at, Site::Range(_))
                || self.trials.exhausted.contains(at)
                || !self.ladders.sites.contains_key(at)
                || !audit.eligible(self.last_round, &Source::Site(at.clone()), &self.ladders)
                || self.repair_subjects(at, live).is_empty()
            {
                continue;
            }
            let origin = Origin::of(&Source::Site(at.clone()), &self.ladders);
            for &reader in &signals.readers {
                if result.contains_key(&reader)
                    || audit
                        .advances
                        .history
                        .get(&reader)
                        .is_some_and(|steps| steps.iter().any(|(_, s, _)| s == at))
                    || audit.elements.iter().any(|e| {
                        e.requesters.get(&origin).is_some_and(|r| {
                            r.spent.is_none()
                                && audit
                                    .signals
                                    .get(&(r.round, origin.clone()))
                                    .is_some_and(|s| s.readers.contains(&reader))
                        })
                    })
                {
                    continue;
                }
                let cleared: BTreeSet<_> = audit
                    .measured
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let e = &audit.elements[id];
                        e.progress
                            && e.signals.helped.contains(&reader)
                            && !e.harmed.contains(&reader)
                            && !audit
                                .signals
                                .get(&(e.evidence_round, origin.clone()))
                                .is_some_and(|s| s.readers.contains(&reader))
                            && e.requesters.keys().any(|o| {
                                let saw = |round| {
                                    audit
                                        .signals
                                        .get(&(round, o.clone()))
                                        .is_some_and(|s| s.readers.contains(&reader))
                                };
                                saw(e.evidence_round) && !saw(self.last_round)
                            })
                    })
                    .collect();
                if !cleared.is_empty() {
                    result.insert(reader, (at.clone(), cleared));
                }
            }
        }
        result
    }
}

impl Audit {
    pub(super) fn advance_readers(
        &mut self,
        current: &Baseline,
        steps: BTreeMap<Digest, (Site, BTreeSet<usize>)>,
        blame: &mut blame::Round,
    ) {
        let a = &mut self.advances;
        a.pending.retain(|reader, ids| {
            ids.retain(|id| self.elements[*id].state == "accepted");
            if ids.is_empty() || current.accepted.contains(reader) {
                return false;
            }
            if current.rejected.contains(reader) && !steps.contains_key(reader) {
                // The last write did not clear this reader. Put the whole
                // chain back on the measured rollback, once per identity.
                self.measured.extend(ids.iter().copied());
                blame.new_unlocated.insert(*reader);
                return false;
            }
            true
        });
        self.measured.sort_unstable();
        self.measured.dedup();
        for (reader, (at, ids)) in steps {
            a.pending.entry(reader).or_default().extend(&ids);
            a.history.entry(reader).or_default().push((current.verify_round, at, ids));
        }
    }
}
