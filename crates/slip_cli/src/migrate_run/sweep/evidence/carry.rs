//! The planner consumes keys. The comparison also consumes the repair
//! choices that earned acceptance on earlier maps and controls.
use super::*;
use slip_reduce::ladder::{Ladder, Piece};

type ResultOf<T> = std::result::Result<T, &'static str>;

pub(super) struct Retained {
    kind: &'static str,
    origin: Origin,
    keys: BTreeSet<Digest>,
    choices: BTreeSet<ledger::Choice>,
    // The planner and repair chooser regenerate their own offers. Only
    // judge-created slots may need an offer installed on a fresh map.
    offer: Option<Offer>,
}

#[derive(PartialEq)]
struct Anchor {
    extent: (u64, u64),
    owner: (u64, u64, Digest, bool),
}

fn anchor(origin: &Origin, table: &Physical) -> Option<Anchor> {
    let Origin::Site(SiteId::Range(r)) = origin else { return None };
    let (&extent, rows) = table.directives.get(&r.path)?.range(..=(r.lo, u64::MAX)).next_back()?;
    let &owner = rows.first()?;
    (rows.len() == 1 && extent.1 >= r.hi && owner.0 <= r.lo && owner.1 >= r.hi)
        .then_some(Anchor { extent, owner })
}

struct Offer {
    site: Site,
    ladder: Ladder,
    anchor: Option<Anchor>,
    reader: Option<Digest>,
    guard: Option<(Digest, String)>,
    opening: Option<(anchors::Anchor, anchors::Request)>,
}

impl Offer {
    fn capture(p: &Projection, e: &Element, table: &Physical) -> Option<Self> {
        let at = e.change.as_ref()?;
        if p.trace.ledger.audit.directives.get(at) != Some(&e.id) {
            return None;
        }
        let reader = match at {
            Site::Range(r) => p.ladders.nominations.get(r).copied(),
            Site::Insert(_) => None,
        };
        let opening = p
            .trials
            .anchors
            .get(at)
            .and_then(|a| Some((a.clone(), p.trials.requests.get(&a.origin)?.clone())));
        Some(Self {
            site: at.clone(),
            ladder: p.ladders.sites.get(at)?.clone(),
            anchor: anchor(&e.origin, table),
            reader,
            guard: p.guards.get(at).cloned(),
            opening,
        })
    }

    fn install(&self, p: &mut Projection, e: &Element, table: &Physical) -> ResultOf<()> {
        let at = &self.site;
        if p.trace.ledger.audit.directives.get(at) != Some(&e.id) {
            return Err("owner_changed");
        }
        if p.ladders.dropped.contains_key(at) {
            return Err("slot_dropped");
        }
        if p.trace.terminal_resets.get(at) == Some(self.ladder.chosen()) {
            return Err("terminal_reset");
        }
        if self.reader.is_some() || matches!(at, Site::Insert(_)) {
            let Some(saved) = &self.anchor else { return Err("anchor_missing") };
            if anchor(&e.origin, table).as_ref() != Some(saved)
                || !self.ladder.subjects.contains(&saved.owner.2)
            {
                return Err("anchor_missing");
            }
        }
        let current = p.ladders.sites.get(at);
        if current.is_some_and(|l| {
            l.unit.is_some() || (l.number() != 0 && l.chosen() != self.ladder.chosen())
        }) {
            return Err("slot_changed");
        }
        match (at, self.reader) {
            (Site::Range(r), Some(reader)) => {
                if current.is_some_and(|l| {
                    (l.rungs().len() > 1 && l.rungs() != self.ladder.rungs())
                        || (!l.subjects.is_empty() && l.subjects != self.ladder.subjects)
                }) || p.ladders.nominations.get(r).is_some_and(|old| *old != reader)
                {
                    return Err("slot_changed");
                }
                p.ladders.nominations.insert(r.clone(), reader);
                p.ladders.sites.insert(at.clone(), self.ladder.clone());
            }
            (Site::Insert(slot), _) if current.is_none() => {
                let Rung::Write { pieces, token: Some(token) } = self.ladder.chosen() else {
                    return Err("slot_changed");
                };
                let [Piece::Literal(text)] = pieces.as_slice() else { return Err("slot_changed") };
                let Some(&key) = self.ladder.subjects.first() else { return Err("slot_changed") };
                if self.ladder.subjects.len() != 1
                    || !p.ladders.insert_repair(&[(slot.clone(), *token, text.clone())], key)
                {
                    return Err("slot_changed");
                }
            }
            _ => {
                let Some(l) = current else { return Err("site_missing") };
                if l.subjects != self.ladder.subjects || !p.ladders.retry(at, self.ladder.chosen())
                {
                    return Err("slot_changed");
                }
            }
        }
        if let Some(guard) = &self.guard {
            p.guards.insert(at.clone(), guard.clone());
        }
        if let Some((opening, request)) = &self.opening {
            p.trials.anchors.insert(at.clone(), opening.clone());
            p.trials.requests.insert(opening.origin.clone(), request.clone());
        }
        Ok(())
    }
}

impl Retained {
    fn project(
        &self,
        p: &mut Projection,
        e: &mut Element,
        table: &Physical,
        pins: &BTreeSet<Digest>,
    ) -> ResultOf<()> {
        if self.kind != e.kind || self.origin != e.origin || self.keys != e.keys {
            return Err("identity_changed");
        }
        if e.is_pin() {
            if !e.keys.iter().all(|key| pins.contains(key) || p.pins.contains(key)) {
                return Err("pin_missing");
            }
        } else if e.kind == "withdrawal" {
            if !e.keys.is_subset(&p.withdrawal.entities)
                || !p.withdrawal.events.iter().any(|event| {
                    event.get("element") == Some(&json_u64(e.id as u64))
                        && event.get("verify_round") == Some(&json_u64(e.round))
                })
            {
                return Err("withdrawal_missing");
            }
        } else if let Some(offer) = &self.offer {
            if e.change.as_ref() != Some(&offer.site) {
                return Err("identity_changed");
            }
            offer.install(p, e, table)?;
        } else if let Some(at) = &e.change {
            // An insertion's rank is local to the plan. Match the same
            // write, bound token and unit before crediting a new slot.
            let Some(expected) = self.choices.first() else { return Err("site_missing") };
            let same = |at: &Site| {
                p.ladders.sites.get(at).is_some_and(|l| {
                    l.number() != 0 && SiteId::new(&p.ladders, at, l.chosen()) == expected.site
                })
            };
            if !same(at) {
                let Some(new) = p.trials.live_slots().find(|s| same(s)) else {
                    return Err("site_missing");
                };
                e.change = Some(new.clone());
            }
        }
        Ok(())
    }

    fn matches(&self, p: &Projection, e: &Element, ids: &ledger::Identities<'_>) -> bool {
        let slots = e.slots(&p.trials);
        !self.choices.is_empty()
            && slots.len() == self.choices.len()
            && slots.iter().all(|at| {
                !p.ladders.dropped.contains_key(at)
                    && p.ladders.sites.get(at).is_some_and(|l| {
                        l.number() != 0
                            && self.choices.contains(&ids.choice(&p.ladders, at, l.chosen()))
                    })
            })
    }

    fn discard(&self, p: &mut Projection, e: &Element) {
        let Some(offer) = &self.offer else { return };
        let at = &offer.site;
        if p.trace.ledger.audit.directives.get(at).is_some_and(|&owner| owner != e.id) {
            return;
        }
        p.trace.ledger.audit.directives.remove(at);
        if p.ladders
            .sites
            .get(at)
            .is_some_and(|l| l.unit.is_none() && l.chosen() == offer.ladder.chosen())
        {
            p.ladders.undo(at);
            if let Site::Range(r) = at
                && offer.reader.is_some()
            {
                p.ladders.nominations.remove(r);
                p.ladders.sites.remove(at);
            }
            p.guards.remove(at);
            p.paired.remove(at);
            if let Some(a) = p.trials.anchors.remove(at) {
                p.trials.requests.remove(&a.origin);
            }
        }
    }
}

impl Audit {
    // The ordinary cursor may also have a record of the same offer.
    // Let the accepted owner reconstruct and validate it exactly once.
    pub(in super::super) fn retained_pair(&self, at: &Site, ladders: &Ladders) -> bool {
        let origin = Origin::of(&Source::Site(at.clone()), ladders);
        self.elements.iter().any(|e| {
            e.kind == "directive_pair"
                && e.state == "accepted"
                && e.origin == origin
                && e.retained.as_ref().is_some_and(|r| r.offer.is_some())
        })
    }
}

impl Projection {
    // A successful reset can remove a keyless write without removing
    // any entity. Retire it only once rollback is no longer possible.
    pub(in super::super) fn retire_reset(&mut self, before: &Ladders) {
        for e in &mut self.trace.ledger.audit.elements {
            if e.state != "accepted" || e.is_pin() || e.retained.is_none() {
                continue;
            }
            if e.slots(&self.trials).iter().any(|at| {
                before.sites.get(at).is_some_and(|l| l.number() != 0)
                    && self.ladders.sites.get(at).is_none_or(|l| l.number() == 0)
            }) {
                e.state = "withdrawn";
                if let Some(iso) = &mut e.isolation {
                    iso.state = "withdrawn";
                }
            }
        }
    }

    pub(in super::super) fn retain_accepted(&mut self, table: &Physical, live: &BTreeSet<Digest>) {
        let mut ids = None;
        // Both the ordinary pin decision and an advancing isolation
        // control can settle a provisional verdict after measurement.
        for id in 0..self.trace.ledger.audit.elements.len() {
            let e = &self.trace.ledger.audit.elements[id];
            if e.state != "accepted" || e.retained.is_some() {
                continue;
            }
            let slots = e.slots(&self.trials);
            let choices = slots
                .iter()
                .filter_map(|at| {
                    let l = self.ladders.sites.get(at)?;
                    let ids = ids
                        .get_or_insert_with(|| ledger::Identities::new(&self.ladders, table, live));
                    Some(ids.choice(&self.ladders, at, l.chosen()))
                })
                .collect();
            let retained = Retained {
                kind: e.kind,
                origin: e.origin.clone(),
                keys: e.keys.clone(),
                choices,
                offer: Offer::capture(self, e, table),
            };
            self.trace.ledger.audit.elements[id].retained = Some(Box::new(retained));
        }
    }

    pub(in crate::migrate_run) fn carry_accepted(
        &mut self,
        table: &Physical,
        live: &BTreeSet<Digest>,
        pins: &BTreeSet<Digest>,
    ) {
        self.restored = false;
        // A failed projection is discarded before any comparison. Keep
        // the previous acceptance until we have a viable map to inspect.
        if self.trace.isolation.as_deref().is_some_and(isolation::Isolation::failed_projection) {
            return;
        }
        let mut elements = std::mem::take(&mut self.trace.ledger.audit.elements);
        let mut check = vec![];
        for e in &mut elements {
            let Some(retained) = &e.retained else { continue };
            if e.state != "accepted" {
                if matches!(e.state, "refuted" | "reverted" | "withdrawn" | "unavailable") {
                    retained.discard(self, e);
                }
                continue;
            }
            let retained = e.retained.take().unwrap();
            if let Err(reason) = retained.project(self, e, table, pins) {
                retained.discard(self, e);
                e.unavailable(reason);
            } else if !e.is_pin() && e.kind != "withdrawal" {
                check.push(e.id);
            }
            e.retained = Some(retained);
        }
        if !check.is_empty() {
            let live = live.difference(&self.pins).copied().collect();
            let ids = ledger::Identities::new(&self.ladders, table, &live);
            for id in check {
                let e = &mut elements[id];
                let retained = e.retained.as_ref().unwrap();
                if !retained.matches(self, e, &ids) {
                    retained.discard(self, e);
                    e.unavailable("choice_changed");
                } else if retained.offer.is_some() {
                    e.reapplied += 1;
                }
            }
        }
        self.trace.ledger.audit.elements = elements;
    }
}

impl Element {
    fn unavailable(&mut self, reason: &'static str) {
        self.state = "unavailable";
        self.unavailable = Some(reason);
        if let Some(iso) = &mut self.isolation {
            iso.state = "unavailable";
        }
    }
}

#[cfg(test)]
mod tests;
