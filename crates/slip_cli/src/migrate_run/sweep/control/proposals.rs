//! The next rung of each site that the control's comparison refuted.
use super::*;
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;
use slip_reduce::ladder::{Insertion, Piece};
use slip_refactor::relocate::requalify::PAIR_ORDER;
use std::collections::VecDeque;

pub(super) fn site_id(ladders: &Ladders, at: &Site, rung: &Rung) -> Digest {
    let mut e = Encoder::new();
    ledger::SiteId::new(ladders, at, rung).encode(&mut e);
    tagged_digest("slip.control.site.v1", e.as_bytes())
}

pub(super) fn step(ladders: &Ladders, at: &Site, rung: &Rung) -> Delta {
    Delta::Step { site: site_id(ladders, at, rung).0, write: rung.content_id().0 }
}

/// One step, and where it leads.
pub(super) type Step = (Delta, Site, Rung);

/// Whether `at` is the target of a written using-directive, or the slot
/// after its semicolon where a pair writes the companion directive. A wrap
/// can open at the same offset, in a slot of its own.
pub(super) fn directive(table: &Physical, at: &Site) -> bool {
    let (Site::Range(Range { path, .. }) | Site::Insert(Insertion { path, .. })) = at;
    table.directives.get(path).is_some_and(|rows| match at {
        Site::Range(r) => rows.values().flatten().any(|d| (d.0, d.1) == (r.lo, r.hi)),
        Site::Insert(i) => {
            (i.side, i.rank) == PAIR_ORDER && rows.keys().any(|&(_, end)| end == i.at)
        }
    })
}

impl Engine<'_, '_> {
    /// Set the projection to the control and replay each step on it. A step
    /// must give exactly the content its delta names, in a half of a trial
    /// too.
    pub(super) fn apply<'d>(
        &mut self,
        control: &Frame,
        mut deltas: impl Iterator<Item = &'d Delta>,
    ) -> bool {
        control.restore(self.p);
        deltas.all(|delta| {
            let Some((at, rung)) = self.steps.get(delta) else { return false };
            self.p.ladders.retry(at, rung) && step(&self.p.ladders, at, rung) == *delta
        })
    }

    /// For each site that the control's comparison refuted, the steps that
    /// are left, in order.
    pub(super) fn wanted(
        &mut self,
        m: &Measured,
        ledger: &protocol::Ledger,
    ) -> Vec<VecDeque<Step>> {
        m.frame.restore(self.p);
        let ladders = &self.p.ladders;
        let mut wanted = Vec::new();
        for at in &refuted(m) {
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
            let original = !moves || directive(self.context.table, at);
            let next: VecDeque<_> = l
                .after_chosen()
                .filter(|rung| original || **rung != Rung::Base)
                .map(|rung| (step(ladders, at, rung), at.clone(), rung.clone()))
                .filter(|(delta, ..)| ledger.available(delta))
                .collect();
            wanted.push(next);
        }
        for (delta, at, rung) in wanted.iter().flatten() {
            self.steps.insert(delta.clone(), (at.clone(), rung.clone()));
        }
        wanted
    }

    /// The next step of each refuted site. A step that no image can take is
    /// passed over, for the one after it, and does not hold up the others.
    /// The path of a kept name waits until no other site has a step: the name
    /// can be wrong only because of what another site writes, as an alias. It
    /// is written in the first half of the judgments of the run. The rest is
    /// for the plans that hold what no path cures.
    pub(super) fn next_units(
        &mut self,
        m: &Measured,
        ledger: &protocol::Ledger,
    ) -> Result<Vec<Unit>> {
        let wanted = self.wanted(m, ledger);
        let [others, mut kept] = kept_last(wanted, &self.p.ladders);
        if self.judges.saturating_mul(2) >= self.basis.args.judge_rounds {
            kept.clear();
        }
        for steps in &mut kept {
            let all = std::mem::take(steps);
            for step in all {
                if !self.stands(m, &step)? {
                    steps.push_back(step);
                }
            }
        }
        for sites in [others, kept] {
            let (taken, left) = fit(sites, |steps| {
                self.apply(&m.frame, steps.iter().map(|(delta, ..)| delta));
                Ok(self.prepare(None)?.err().map(|refused| refused.why))
            })?;
            self.unavailable.extend(left.into_iter().map(|((delta, ..), why)| (delta, why)));
            if !taken.is_empty() {
                return Ok(taken.into_iter().map(|(delta, at, _)| m.unit(delta, &at)).collect());
            }
        }
        Ok(self.back(m, ledger).into_iter().collect())
    }

    /// Whether the step writes the text that the place has in the source, which
    /// is often among the spellings of a kept name. The files of the two images
    /// tell. Only a text of the same length can be that one.
    fn stands(&mut self, m: &Measured, (delta, at, rung): &Step) -> Result<bool> {
        let (Site::Range(place), Rung::Write { pieces, .. }) = (at, rung) else {
            return Ok(false);
        };
        let [Piece::Literal(text)] = &pieces[..] else { return Ok(false) };
        if text.len() != (place.hi - place.lo) as usize {
            return Ok(false);
        }
        m.frame.restore(self.p);
        let base = step(&self.p.ladders, at, &Rung::Base);
        self.steps.insert(base.clone(), (at.clone(), Rung::Base));
        let mut files = Vec::new();
        for delta in [delta, &base] {
            self.apply(&m.frame, [delta].into_iter());
            files.push(self.prepare(None)?.ok().map(|image| image.files));
        }
        Ok(files[0].is_some() && files[0] == files[1])
    }

    /// The kept names that no path cured get their text back when no refuted
    /// site has a step left. So what holds is decided on the image that has the
    /// text, which was judged before unless a path cured another name.
    fn back(&mut self, m: &Measured, ledger: &protocol::Ledger) -> Option<Unit> {
        m.frame.restore(self.p);
        let ladders = &self.p.ladders;
        let mut unit = Unit::default();
        for at in m.failures.iter().cloned() {
            let kept = ladders.sites.get(&at).filter(|l| l.is_kept() && *l.chosen() != Rung::Base);
            let delta = step(ladders, &at, &Rung::Base);
            if kept.is_none() || !ledger.available(&delta) {
                continue;
            }
            let part = m.unit(delta.clone(), &at);
            unit.deltas.extend(part.deltas);
            for (reader, rows) in part.requesters {
                unit.requesters.entry(reader).or_default().extend(rows);
            }
            self.steps.insert(delta, (at, Rung::Base));
        }
        (!unit.deltas.is_empty()).then_some(unit)
    }
}

/// The sites that the comparison of the control refuted, or that a row names.
fn refuted(m: &Measured) -> BTreeSet<Site> {
    m.failures.iter().chain(m.requests.keys()).cloned().collect()
}

/// The steps of the other sites, and then those of the kept names.
pub(super) fn kept_last(
    wanted: Vec<VecDeque<Step>>,
    ladders: &Ladders,
) -> [Vec<VecDeque<Step>>; 2] {
    let kept = |steps: &VecDeque<Step>| {
        steps.front().is_some_and(|(_, at, _)| ladders.sites[at].is_kept())
    };
    let (kept, others) = wanted.into_iter().partition(kept);
    [others, kept]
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
