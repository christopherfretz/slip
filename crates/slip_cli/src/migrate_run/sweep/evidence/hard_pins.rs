//! WP-542. Try the text repairs on this map before changing the plan.
use super::*;

impl Audit {
    // A secondary diagnostic can be a consequence of another bad
    // argument. Its provisional spelling retry precedes the import.
    pub(in super::super) fn follow_diagnostic(
        &self,
        round: u64,
        at: &Site,
        ladders: &Ladders,
    ) -> bool {
        let origin = Origin::of(&Source::Site(at.clone()), ladders);
        self.signals
            .get(&(self.replay.unwrap_or(round), origin))
            .is_some_and(|s| s.first == Some(false) && s.quality() == ledger::Quality::Follow)
    }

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

    // The scheduler can offer a fresh turn while an older split is
    // waiting. That turn may propose more writes, but never a pin that
    // changes the map under an undecided write.
    pub(in super::super) fn defer_pins(&mut self) -> bool {
        let audit = &self.trace.ledger.audit;
        let schedule = &self.trace.decisions.schedule;
        let soft = |&id: &usize| !audit.elements[id].is_pin();
        let blocked = audit.retrying_spelling
            || !audit.stepping.is_empty()
            || audit.pending.iter().any(soft)
            || schedule.waiting.iter().chain(&schedule.running).flat_map(|g| &g.ids).any(soft);
        // The same reader and site may still fail after the writes
        // settle. Reconsider them on that judgment, using its evidence.
        self.waiting_for_pins |= blocked;
        blocked
    }
}

impl Trace {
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
#[cfg(test)]
mod zz_review_deferral;
