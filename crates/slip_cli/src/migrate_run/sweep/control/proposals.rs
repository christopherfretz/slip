//! The next rung of each site that the control's comparison refuted.
use super::*;
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;

pub(super) fn site_id(ladders: &Ladders, at: &Site, rung: &Rung) -> Digest {
    let mut e = Encoder::new();
    ledger::SiteId::new(ladders, at, rung).encode(&mut e);
    tagged_digest("slip.control.site.v1", e.as_bytes())
}

fn step(ladders: &Ladders, at: &Site, rung: &Rung) -> Delta {
    Delta::Step { site: site_id(ladders, at, rung).0, write: rung.content_id().0 }
}

impl Engine<'_, '_> {
    /// Replay each step on the restored control. It must give exactly the
    /// content its delta names, in a half of a trial too.
    pub(super) fn apply_units(&mut self, units: &[Unit]) -> bool {
        units.iter().flat_map(|u| &u.deltas).all(|delta| {
            let Some((at, rung)) = self.steps.get(delta) else { return false };
            self.p.ladders.retry(at, rung) && step(&self.p.ladders, at, rung) == *delta
        })
    }

    pub(super) fn next_units(&mut self, m: &Measured, ledger: &protocol::Ledger) -> Vec<Unit> {
        m.frame.restore(self.p);
        let ladders = &self.p.ladders;
        let refuted: BTreeSet<_> =
            m.failures.union(&m.requests.keys().cloned().collect()).cloned().collect();
        let mut units = Vec::new();
        for at in &refuted {
            let Some(l) = ladders.sites.get(at) else { continue };
            // One half of an atomic group never steps alone.
            if l.unit.is_some() || ladders.dropped.contains_key(at) {
                continue;
            }
            // The original spelling is no answer while the entity moves.
            let moves = !l.subjects.is_disjoint(&self.movers);
            let next = l
                .rungs()
                .iter()
                .map(|(_, rung)| rung)
                .skip_while(|rung| *rung != l.chosen())
                .skip(1)
                .filter(|rung| !moves || **rung != Rung::Base)
                .find(|rung| ledger.available(&step(ladders, at, rung)));
            let Some(rung) = next else { continue };
            let delta = step(ladders, at, rung);
            self.steps.insert(delta.clone(), (at.clone(), rung.clone()));
            let mut unit = Unit::one(delta);
            unit.requesters = m.requests.get(at).cloned().unwrap_or_default();
            units.push(unit);
        }
        units
    }
}
