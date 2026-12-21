//! Keep the identity of a judged repair across planner and control changes.
//! A fresh reduction and the next comparison remain authoritative.
use super::*;
use slip_reduce::ladder::Ladder;

pub(super) struct Retained {
    kind: &'static str,
    origin: Origin,
    slot: Site,
    choice: ledger::Choice,
    ladder: Ladder,
    reader: Option<Digest>,
    guard: Option<(Digest, String)>,
}

impl Retained {
    fn apply(
        &self,
        p: &mut Projection,
        table: &Physical,
        live: &BTreeSet<Digest>,
    ) -> std::result::Result<(), &'static str> {
        let at = &self.slot;
        if p.ladders.dropped.contains_key(at) {
            return Err("slot_dropped");
        }
        let current = p.ladders.sites.get(at);
        let mut next = self.ladder.clone();
        if let (Site::Range(r), Some(_)) = (at, self.reader) {
            // Diagnostics add nominations after planning. The survey must
            // still identify precisely the same single written anchor.
            let same = table.directives.get(&r.path).is_some_and(|rows| {
                rows.values().any(|owners| {
                    owners.len() == 1
                        && owners.iter().any(|&(lo, hi, k, _)| {
                            (lo, hi) == (r.lo, r.hi) && self.ladder.subjects.contains(&k)
                        })
                })
            });
            if !same {
                return Err("anchor_missing");
            }
            if current.is_some_and(|l| {
                l.unit.is_some() || (l.number() != 0 && l.chosen() != next.chosen())
            }) {
                return Err("slot_changed");
            }
        } else {
            let Some(l) = current else { return Err("site_missing") };
            if l.subjects != next.subjects
                || !l.rungs().iter().any(|(_, rung)| rung == next.chosen())
            {
                return Err("slot_changed");
            }
            next = l.clone();
        }
        let old = p.ladders.sites.insert(at.clone(), next);
        let valid = p.ladders.retry(at, self.ladder.chosen()) && {
            let ids = ledger::Identities::new(&p.ladders, table, live);
            ids.choice(&p.ladders, at, self.ladder.chosen()) == self.choice
        };
        if !valid {
            if let Some(old) = old {
                p.ladders.sites.insert(at.clone(), old);
            } else {
                p.ladders.sites.remove(at);
            }
            return Err("choice_changed");
        }
        if let (Site::Range(r), Some(reader)) = (at, self.reader) {
            p.ladders.nominations.insert(r.clone(), reader);
        }
        if let Some(guard) = &self.guard {
            p.guards.insert(at.clone(), guard.clone());
        }
        Ok(())
    }
}

impl Projection {
    pub(in super::super) fn retain_accepted(&mut self, table: &Physical, live: &BTreeSet<Digest>) {
        let audit = &mut self.trace.ledger.audit;
        let mut ids = None;
        for &id in &audit.measured {
            let e = &mut audit.elements[id];
            if e.state != "accepted" || e.retained.is_some() {
                continue;
            }
            let Some(at @ Site::Range(r)) = &e.change else { continue };
            let Some(l) = self.ladders.sites.get(at).filter(|l| l.number() != 0) else { continue };
            let ids =
                ids.get_or_insert_with(|| ledger::Identities::new(&self.ladders, table, live));
            e.retained = Some(Box::new(Retained {
                kind: e.kind,
                origin: e.origin.clone(),
                slot: at.clone(),
                choice: ids.choice(&self.ladders, at, l.chosen()),
                ladder: l.clone(),
                reader: self.ladders.nominations.get(r).copied(),
                guard: self.guards.get(at).cloned(),
            }));
        }
    }

    pub(in crate::migrate_run) fn carry_accepted(
        &mut self,
        table: &Physical,
        live: &BTreeSet<Digest>,
    ) {
        self.restored = false;
        let audit = &mut self.trace.ledger.audit;
        let mut elements = std::mem::take(&mut audit.elements);
        for e in &mut elements {
            if e.state != "accepted" {
                continue;
            }
            let Some(retained) = &e.retained else { continue };
            let result = if retained.kind != e.kind
                || retained.origin != e.origin
                || e.change.as_ref() != Some(&retained.slot)
            {
                Err("identity_changed")
            } else {
                retained.apply(self, table, live)
            };
            if let Err(reason) = result {
                e.state = "unavailable";
                e.unavailable = Some(reason);
                if let Some(iso) = &mut e.isolation {
                    iso.state = "unavailable";
                }
            } else {
                e.reapplied += 1;
            }
        }
        self.trace.ledger.audit.elements = elements;
    }
}
