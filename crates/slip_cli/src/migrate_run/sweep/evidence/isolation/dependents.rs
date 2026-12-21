//! A rollback keeps the previously judged cursor. Freeze successors from
//! the failed bundle separately and project them only with their parents.
use super::*;

pub(super) struct Dependent {
    pub(super) site: Site,
    parents: birth::Parents,
    before: Rung,
    after: Arc<Frame>,
    proposals: Vec<usize>,
    round: u64,
    applied: bool,
}

impl Isolation {
    pub(super) fn park_dependents(
        &mut self,
        p: &mut Projection,
        failures: &mut BTreeMap<Site, &'static str>,
        cx: Context<'_>,
        live: &BTreeSet<Digest>,
    ) {
        let mut held = blame::Round::default();
        let mut links = BTreeMap::new();
        failures.retain(|at, why| {
            let parents = p.trace.ledger.audit.parents(at, &p.ladders, self.round);
            if !parents.iter().any(|id| self.active.contains(id)) {
                return true;
            }
            links.insert(at.clone(), parents);
            held.failures.insert(at.clone(), *why);
            false
        });
        if links.is_empty() {
            return;
        }
        let before = Frame::capture(p);
        // The parked step is absent from the rollback and cannot be stripped a second time.
        let independent = std::mem::take(&mut p.trace.ledger.audit.stepping);
        let start = p.trace.ledger.audit.pending.len();
        let paired = p.paired.clone();
        p.step_before_replan(&mut held, self.round, cx, live);
        let after = Arc::new(Frame::capture(p));
        let audit = &mut p.trace.ledger.audit;
        let proposed = audit.pending.split_off(start);
        for &id in &proposed {
            audit.elements[id].state = "parked";
        }
        for (site, parents) in links {
            let origin = Origin::of(&Source::Site(site.clone()), &before.projected);
            let proposals: Vec<_> = proposed
                .iter()
                .copied()
                .filter(|&id| audit.elements[id].requesters.contains_key(&origin))
                .collect();
            let old = before.projected.sites[&site].chosen();
            if old != p.ladders.sites[&site].chosen() || !proposals.is_empty() {
                self.dependents.push(Dependent {
                    site,
                    parents,
                    before: old.clone(),
                    after: after.clone(),
                    proposals,
                    round: self.round,
                    applied: false,
                });
            }
        }
        before.restore(p);
        p.trace.ledger.audit.stepping = independent;
        p.paired = paired;
    }

    pub(super) fn project_dependents(&mut self, p: &mut Projection) -> bool {
        let mut changed = false;
        for d in &mut self.dependents {
            let audit = &mut p.trace.ledger.audit;
            if d.applied
                || !d
                    .parents
                    .iter()
                    .all(|&id| self.active.contains(&id) || audit.elements[id].state == "accepted")
            {
                continue;
            }
            // A new map must still offer the exact predecessor. Never
            // create a replacement choice from an unrelated map.
            if p.ladders.sites.get(&d.site).is_none_or(|l| l.chosen() != &d.before)
                || p.ladders.dropped.contains_key(&d.site)
            {
                continue;
            }
            let mut slots = BTreeSet::new();
            for &id in &d.proposals {
                slots.extend(audit.elements[id].slots(&d.after.trials));
            }
            slots.remove(&d.site);
            let next = d.after.projected.sites[&d.site].chosen();
            if !p.ladders.retry(&d.site, next) {
                continue;
            }
            if !slots.is_empty() && !install(&slots, &d.after, p) {
                // The site existed at this exact cursor before retry and
                // install is atomic. Its original rung is still available.
                p.ladders.retry(&d.site, &d.before);
                continue;
            }
            p.paired.extend(d.after.paired.intersection(&slots).cloned());
            p.trace.record_step(&d.site, d.before.clone(), d.round, d.parents.clone());
            let audit = &mut p.trace.ledger.audit;
            for &id in &d.proposals {
                audit.elements[id].state = "trial";
                if !audit.pending.contains(&id) {
                    audit.pending.push(id);
                }
            }
            d.applied = true;
            changed = true;
        }
        changed
    }

    // A bare cursor step can remove the only write in a file. Its
    // prerequisite made the step replayable, not necessarily harmful.
    pub(in super::super::super) fn withdrawn_sites(
        &self,
        ladders: &Ladders,
        blame: &mut blame::Round,
    ) {
        for d in &self.dependents {
            if d.applied
                && d.proposals.is_empty()
                && d.before != Rung::Base
                && ladders.sites.get(&d.site).is_some_and(|l| l.number() == 0)
            {
                blame.withdrawn_sites.insert(d.site.clone());
            }
        }
    }

    fn restore_cursors(
        &mut self,
        p: &mut Projection,
        blame: &blame::Round,
        tracks: &[UnitTrack],
    ) -> bool {
        let Some(control) = &self.control else { return false };
        let current = p.trace.ledger.previous.as_ref().unwrap();
        let hurt = current
            .rejected
            .intersection(&control.judged.accepted)
            .chain(&blame.new_unlocated)
            .copied()
            .collect::<BTreeSet<_>>();
        if hurt.is_empty() {
            return false;
        }
        let sole = p.trace.ledger.audit.groups(&self.active).len() == 1;
        let mut removed = false;
        self.dependents.retain(|d| {
            if !d.applied || !d.proposals.is_empty() {
                return true;
            }
            let direct = blame.withdrawn_sites.contains(&d.site)
                && hurt.iter().any(|r| matches!(blame.first.get(r), Some(blame::Target::Unedited(at)) if at == &d.site));
            // With no direct location, input membership selects a comparison,
            // never a vote. Keep all writes of the active set in that probe.
            let probe = sole && tracks.iter().any(|t| hurt.contains(&t.observer)
                && t.inputs.contains(coordinates(&d.site).0));
            if !(direct || probe)
                || !p.ladders.retry(&d.site, &d.before)
            {
                return true;
            }
            p.trace.retire_step(&d.site, d.round);
            if let Some(votes) = p.history.get_mut(&d.site) {
                votes.retain(|&(round, _, _)| round != d.round);
            }
            removed = true;
            false
        });
        removed
    }

    pub(super) fn remove_failed_children(
        &mut self,
        p: &mut Projection,
        blame: &blame::Round,
        tracks: &[UnitTrack],
    ) -> bool {
        let mut removed = false;
        let audit = &mut p.trace.ledger.audit;
        self.dependents.retain(|d| {
            if !d.applied
                || !d.proposals.iter().any(|&id| {
                    let e = &audit.elements[id];
                    matches!(e.state, "refuted" | "reverted")
                        || e.direct_rejection(blame, &p.ladders)
                })
            {
                return true;
            }
            for &id in &d.proposals {
                let e = &mut audit.elements[id];
                let slots = e.slots(&d.after.trials);
                for at in &slots {
                    p.ladders.undo(at);
                    p.paired.remove(at);
                    p.guards.remove(at);
                }
                p.trials.park(&slots, &mut p.pins);
                if e.state != "reverted" {
                    e.state = "refuted";
                }
            }
            removed = true;
            false
        });
        // If a named child failed, remove it first. A cursor probe must
        // differ from its preceding judgment only in the restored steps.
        if removed || self.restore_cursors(p, blame, tracks) {
            removed = true;
            let audit = &mut p.trace.ledger.audit;
            audit.pending.clone_from(&self.active);
            for d in self.dependents.iter().filter(|d| d.applied) {
                audit.pending.extend(&d.proposals);
            }
            audit.pending.sort_unstable();
            audit.pending.dedup();
            for &id in &audit.pending {
                audit.elements[id].state = "trial";
                audit.elements[id].harmed.clear();
            }
            audit.solo = audit.pending.len() == 1;
        }
        removed
    }

    pub(super) fn retire_dependents(&mut self, p: &mut Projection, advanced: bool) {
        self.dependents.retain_mut(|d| {
            let audit = &mut p.trace.ledger.audit;
            let missing: birth::Parents = d
                .parents
                .iter()
                .copied()
                .filter(|&id| {
                    matches!(
                        audit.elements[id].state,
                        "reverted" | "refuted" | "unavailable" | "withdrawn"
                    )
                })
                .collect();
            let gone = !missing.is_empty();
            if !gone && d.applied && advanced {
                return false;
            }
            if gone || d.applied {
                for &id in &d.proposals {
                    let e = &mut audit.elements[id];
                    if e.state != "refuted" {
                        if gone {
                            audit.withdraw_child(id, &missing);
                        } else {
                            e.state = "parked";
                        }
                    }
                }
                if d.applied {
                    p.trace.retire_step(&d.site, d.round);
                }
                d.applied = false;
            }
            if gone && let Some(history) = p.history.get_mut(&d.site) {
                history.retain(|&(round, _, _)| round != d.round);
            }
            !gone
        });
    }
}
