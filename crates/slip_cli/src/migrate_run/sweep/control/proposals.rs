//! The next rung of each site that the control's comparison refuted.
use super::*;
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;
use slip_reduce::ladder::Insertion;
use slip_refactor::relocate::requalify::PAIR_ORDER;
use std::collections::VecDeque;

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

    /// Whether `at` is the target of a written using-directive, or the slot
    /// after its semicolon where a pair writes the companion directive.
    fn directive(&self, at: &Site) -> bool {
        let (Site::Range(Range { path, .. }) | Site::Insert(Insertion { path, .. })) = at;
        self.context.table.directives.get(path).is_some_and(|rows| match at {
            Site::Range(r) => rows.values().flatten().any(|d| (d.0, d.1) == (r.lo, r.hi)),
            Site::Insert(i) => {
                (i.side, i.rank) == PAIR_ORDER && rows.keys().any(|&(_, end)| end == i.at)
            }
        })
    }

    /// The next step of each refuted site. A step that no image can take is
    /// passed over, for the one after it, and does not hold up the others.
    pub(super) fn next_units(
        &mut self,
        m: &Measured,
        ledger: &protocol::Ledger,
    ) -> Result<Vec<Unit>> {
        m.frame.restore(self.p);
        let ladders = &self.p.ladders;
        let refuted: BTreeSet<_> =
            m.failures.union(&m.requests.keys().cloned().collect()).cloned().collect();
        let mut wanted = Vec::new();
        for at in &refuted {
            let Some(l) = ladders.sites.get(at) else { continue };
            // One half of an atomic group never steps alone.
            if l.unit.is_some() || ladders.dropped.contains_key(at) {
                continue;
            }
            // The original spelling is no answer while the entity moves.
            let moves = !l.subjects.is_disjoint(&self.movers);
            // A directive names a scope, not the entity. Its original text
            // is right where part of the namespace stays behind, and it needs
            // no companion where the other part is not in this image.
            let last = (moves && self.directive(at) && *l.chosen() != Rung::Base)
                .then_some(&Rung::Base);
            let next: VecDeque<_> = l
                .rungs()
                .iter()
                .map(|(_, rung)| rung)
                .skip_while(|rung| *rung != l.chosen())
                .skip(1)
                .filter(|rung| !moves || **rung != Rung::Base)
                .chain(last)
                .map(|rung| (step(ladders, at, rung), at.clone(), rung.clone()))
                .filter(|(delta, ..)| ledger.available(delta))
                .collect();
            wanted.push(next);
        }
        for (delta, at, rung) in wanted.iter().flatten() {
            self.steps.insert(delta.clone(), (at.clone(), rung.clone()));
        }
        let (taken, left) = fit(wanted, |steps| {
            m.frame.restore(self.p);
            for (_, at, rung) in steps {
                self.p.ladders.retry(at, rung);
            }
            Ok(self.prepare(None)?.err().map(|refused| refused.why))
        })?;
        self.unavailable.extend(left.into_iter().map(|((delta, ..), why)| (delta, why)));
        Ok(taken
            .into_iter()
            .map(|(delta, at, _)| {
                let mut unit = Unit::one(delta);
                unit.requesters = m.requests.get(&at).cloned().unwrap_or_default();
                unit
            })
            .collect())
    }
}

/// The steps to try, and those no image can take, with the reason.
type Fit<S> = (Vec<S>, Vec<(S, String)>);

/// Take the first step of each site that an image can hold together with
/// those taken before it. `refused` answers for a set of steps. The usual
/// answer is that all of them fit, and it takes one question.
pub(super) fn fit<S: Clone>(
    sites: Vec<VecDeque<S>>,
    mut refused: impl FnMut(&[S]) -> Result<Option<String>>,
) -> Result<Fit<S>> {
    let (mut taken, mut left) = (Vec::new(), Vec::new());
    let mut groups = vec![sites];
    while let Some(mut group) = groups.pop() {
        group.retain(|steps| !steps.is_empty());
        if group.is_empty() {
            continue;
        }
        let mut trial = taken.clone();
        trial.extend(group.iter().map(|steps| steps[0].clone()));
        match refused(&trial)? {
            None => taken = trial,
            Some(why) if group.len() == 1 => {
                left.extend(group[0].pop_front().map(|step| (step, why)));
                groups.push(group);
            }
            Some(_) => {
                groups.push(group.split_off(group.len() / 2));
                groups.push(group);
            }
        }
    }
    Ok((taken, left))
}
