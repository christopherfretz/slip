//! WP-542. Try the text repairs on this map before changing the plan.
use super::*;

impl Audit {
    // A hidden lookup has no refuted spelling to regenerate the import
    // from. Replay only an accepted write for that very request.
    pub(in super::super) fn accepted_alias(
        &self,
        at: &Range,
        slot: &slip_reduce::ladder::Insertion,
        text: &[u8],
    ) -> bool {
        let text =
            Rung::replace(vec![slip_reduce::ladder::Piece::Literal(text.to_vec())]).content_id();
        let place = SiteId::Insert { path: slot.path.clone(), at: slot.at, side: slot.side, text };
        let key = identity::Identity::Write(
            "old_spelling_alias",
            BTreeSet::from([(place, ledger::WriteId::Write(text))]),
        );
        self.owners.ids.get(&key).is_some_and(|&id| {
            let e = &self.elements[id];
            e.state == "accepted"
                && e.requesters.contains_key(&Origin::Site(SiteId::Range(at.clone())))
        })
    }
}

impl Projection {
    // Snapshot the last search judgment before terminal replay can
    // change the map. Ask the chooser on private copies so the report
    // cannot spend an attempt or install a write on the live projection.
    pub(in super::super) fn open_votes(
        &self,
        c: &Scheduled<'_>,
        blame: &blame::Round,
    ) -> Vec<Value> {
        let round = c.verdict.verify_round;
        let open: BTreeSet<_> = blame
            .failures
            .keys()
            .filter(|at| {
                self.ladders.sites.contains_key(*at)
                    && blame.sites.get(*at).is_some_and(|s| s.quality() != ledger::Quality::Follow)
                    && self.trace.ledger.audit.eligible(
                        round,
                        &Source::Site((*at).clone()),
                        &self.ladders,
                    )
            })
            .cloned()
            .collect();
        let cuts = self.alias_cuts(&open, &blame.failures, c.live, Some(c.context));
        let mut scratch = None;
        let mut requests = Vec::new();
        for at in &open {
            let l = &self.ladders.sites[at];
            let (kind, next) = if l.unit.is_none() && l.number() != 0 {
                let Some((_, next)) =
                    l.rungs().iter().skip_while(|(_, rung)| rung != l.chosen()).nth(1)
                else {
                    continue;
                };
                if next == &Rung::Base {
                    ("base", json_u64(0))
                } else {
                    ("spelling", json_u64(l.number() as u64 + 1))
                }
            } else {
                if !self.failed_base(at, round, None) || !self.can_pin(at, c.context.table, c.live)
                {
                    continue;
                }
                let (trials, ladders) =
                    scratch.get_or_insert_with(|| (self.trials.clone(), self.ladders.clone()));
                let choice = trials.choose(
                    c.context,
                    ladders,
                    at,
                    &cuts,
                    l.number() == 0,
                    self.repair_subjects(at, c.live),
                    c.live,
                    &self.pins,
                    round,
                    true,
                    None,
                );
                let kind = match choice {
                    Selection::HardPin(pin) => pin.kind,
                    Selection::Ready(write) if write.trial => write.kind,
                    Selection::Ready(_) | Selection::Deferred(_) => continue,
                };
                (kind, Value::Null)
            };
            requests.push(json_obj(vec![
                ("site", blame::location(at)),
                ("verify_round", json_u64(round)),
                ("rung", json_u64(l.number() as u64)),
                ("next_repair", Value::Str(kind.into())),
                ("next_rung", next),
            ]));
        }
        requests
    }

    // Undoing an insertion or exhausting a write can expose the old
    // spelling. Neither operation is a judgment of that spelling. A
    // rollback uses the vote of its restored image, as do anchor requests.
    pub(in super::super) fn failed_base(
        &self,
        at: &Site,
        round: u64,
        request: Option<u64>,
    ) -> bool {
        let audit = &self.trace.ledger.audit;
        let source = request.or(audit.replay).unwrap_or(round);
        let site = SiteId::new(&self.ladders, at, &Rung::Base);
        let ladder = &self.ladders.sites[at];
        // A member of an atomic definition cannot advance independently.
        // Only a failure of the selected unit can withdraw that definition.
        if ladder.unit.is_some() && ladder.number() != 0 {
            return self.trace.ledger.previous.as_ref().is_some_and(|image| {
                image.verify_round == source
                    && image.refuted.contains(&site)
                    && image.chosen.get(&site) == Some(&ledger::WriteId::from(ladder.chosen()))
            });
        }
        audit.failed_bases.contains(&(source, site))
    }

    // Recheck prerequisites against the current image. A repair of
    // another source in this reader does not settle this request.
    fn retained_vote(&self, source: &Source, evidence: u64) -> bool {
        let audit = &self.trace.ledger.audit;
        let origin = Origin::of(source, &self.ladders);
        audit.eligible_at(evidence, origin.clone())
            && !audit.elements.iter().any(|e| {
                !e.is_pin()
                    && e.round >= evidence
                    && e.state == "accepted"
                    && e.requesters.contains_key(&origin)
            })
    }

    // A fresh failure supersedes an earlier request. For an otherwise
    // unresolved site, keep the exact source and original judgment.
    pub(in super::super) fn resume_sites<'a>(
        &self,
        delayed: &'a BTreeMap<Site, DeferredSite>,
        failures: &BTreeMap<Site, &'static str>,
        repairs: &BTreeSet<Site>,
        round: u64,
        cx: Context<'_>,
        movers: &BTreeSet<Digest>,
    ) -> Vec<StagedPin<'a>> {
        let mut pins = Vec::new();
        for (at, vote) in delayed {
            if failures.contains_key(at)
                || repairs.contains(at)
                || self.ladders.sites.get(at).is_none_or(|l| l.number() != vote.rung)
                || self.checked_slots.get(at) == Some(&SiteAnswer::Confirmed)
                || !self.can_pin(at, cx.table, movers)
                || !self.retained_vote(&Source::Site(at.clone()), vote.evidence)
            {
                continue;
            }
            pins.push(StagedPin {
                target: vote.target.clone(),
                pin: vote.pin.clone(),
                request: Some(vote.evidence),
                cause: PinCause {
                    at,
                    round,
                    rung: vote.rung,
                    kind: vote.pin.kind,
                    reason: &vote.reason,
                },
            });
        }
        pins
    }

    pub(in super::super) fn offer_units(
        &mut self,
        units: &BTreeMap<Digest, &'static str>,
        round: u64,
        evidence: u64,
        cx: Context<'_>,
        movers: &BTreeSet<Digest>,
    ) -> bool {
        if units.is_empty() && self.deferred_units.is_empty() {
            return false;
        }
        for (&key, &reason) in units {
            self.deferred_units.insert(key, (evidence, reason));
        }
        if self.defer_pins() {
            return false;
        }
        let mut batches = BTreeMap::<u64, BTreeMap<_, _>>::new();
        for (key, (original, reason)) in std::mem::take(&mut self.deferred_units) {
            if original != evidence
                && (self.pins.contains(&key)
                    || !movers.contains(&key)
                    || !self.retained_vote(&Source::Unit(key), original))
            {
                continue;
            }
            batches.entry(original).or_default().insert(key, reason);
        }
        let replay = self.trace.ledger.audit.replay;
        let mut changed = false;
        for (original, batch) in batches {
            self.trace.ledger.audit.replay = Some(original);
            changed |= self.repair_units(&batch, round, cx, movers);
        }
        self.trace.ledger.audit.replay = replay;
        changed
    }

    // The scheduler can offer a fresh turn while an older split is
    // waiting. That turn may propose more writes, but never a pin that
    // changes the map under an undecided write.
    pub(in super::super) fn defer_pins(&mut self) -> bool {
        if super::super::measuring_without_pins() {
            return true;
        }
        let audit = &self.trace.ledger.audit;
        let schedule = &self.trace.decisions.schedule;
        let soft = |&id: &usize| !audit.elements[id].is_pin();
        let blocked = audit.pending.iter().any(soft)
            || schedule.waiting.iter().chain(&schedule.running).flat_map(|g| &g.ids).any(soft);
        // The original vote survives until a fresh judgment can settle it.
        self.waiting_for_pins |= blocked;
        blocked
    }
}

impl Trace {
    pub(in super::super) fn budget_report(&self) -> [(&'static str, Value); 2] {
        let reason = if self.budget_open.is_empty() {
            Value::Null
        } else {
            Value::Str("judge_budget_with_open_sites".into())
        };
        [("budget_open", Value::Array(self.budget_open.clone())), ("budget_end_reason", reason)]
    }

    pub(in super::super) fn unserved(
        &mut self,
        at: &Site,
        round: u64,
        reason: &'static str,
        skipped: Vec<Value>,
    ) {
        let row = json_obj(vec![
            ("site", blame::location(at)),
            ("verify_round", json_u64(round)),
            ("reason", Value::Str(reason.into())),
            ("skipped", Value::Array(skipped)),
        ]);
        self.unserved.insert(at.clone(), row);
    }

    // A fresh pin can replace the plan too. As with isolated trials,
    // carry existing choices without introducing new text repairs.
    pub(in super::super) fn replay_only(&self) -> bool {
        let audit = &self.ledger.audit;
        self.decisions.isolated() || audit.pending.iter().any(|&id| audit.elements[id].is_pin())
    }
}

#[cfg(test)]
impl Projection {
    // Physical repair fixtures supply their own votes. Record them on
    // the selected image before moving any cursor, as the driver does.
    pub(in super::super) fn judge_failures(
        &mut self,
        failures: &BTreeMap<Site, &'static str>,
        round: u64,
        live: &BTreeSet<Digest>,
        table: &Physical,
    ) {
        let mut blame = blame::Round::default();
        blame.failures.clone_from(failures);
        self.observe_judgment(
            1,
            table,
            &[],
            live,
            &publication_tests::checked(),
            &publication::Verdict { verify_round: round, checked: true, ..Default::default() },
            &BTreeSet::new(),
            &mut blame,
            Digest([round as u8; 32]),
        );
    }

    pub(in super::super) fn judged_step(
        &mut self,
        failures: &BTreeMap<Site, &'static str>,
        round: u64,
        limit: bool,
        live: &BTreeSet<Digest>,
        cx: Option<Context<'_>>,
    ) -> bool {
        if let Some(cx) = cx {
            self.judge_failures(failures, round, live, cx.table);
        }
        self.step(failures, round, limit, live, cx)
    }
}

#[cfg(test)]
mod tests;
