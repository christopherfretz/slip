//! The next rung of each site that the control's comparison refuted.
use super::*;
use slip_model::hash::tagged_digest;
use slip_model::migrate::body::Delivery;
use slip_model::wire::Encoder;
use slip_reduce::ladder::Insertion;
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

/// Whether an edit at `at` moves a declaration: it names a namespace around
/// one, itself or in the macro body that writes the opening, or it ends or opens
/// a namespace between two of them. Which declarations stay behind is not for
/// the text of one place to say: `stay` does, with the cause.
pub(super) fn opening(table: &Physical, at: &Site) -> bool {
    let Site::Range(r) = at else { return !directive(table, at) };
    let mut roots = table.roots.get(&r.path).into_iter().flatten();
    let body = table.bodies.sites.get(r);
    roots.any(|root| root.sites.contains(&(r.lo, r.hi)))
        || body.is_some_and(|body| {
            body.observations.iter().any(|row| matches!(row.delivery, Delivery::Opening(_)))
        })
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

/// The edits that `ladders` have at the places of `failures`. Left out are a
/// directive, for what it has to name can change when more of its namespace
/// stays, and an opening, for that depends on what stays.
pub(super) fn refused(
    ladders: &Ladders,
    table: &Physical,
    failures: &BTreeSet<Site>,
) -> impl Iterator<Item = (Site, Rung)> {
    let names = failures.iter().filter(|at| !directive(table, at) && !opening(table, at));
    let edits = names.filter_map(|at| Some((at.clone(), ladders.sites.get(at)?.chosen().clone())));
    edits.filter(|(_, rung)| *rung != Rung::Base)
}

impl Engine<'_, '_> {
    /// At the end of a search, remember for the next plan what it refused: the
    /// edits that its last control has at the places of `failures`, and those
    /// that it stepped past. One that is refused at first and then accepted, as
    /// another edit was put right, is not among them.
    pub(super) fn remember_refuted(&mut self, m: &Measured) {
        self.refuse(m);
        let ladders = &self.p.ladders;
        for ((at, rung), cause) in &self.refused {
            if m.failures.contains(at) || ladders.sites[at].chosen() != rung {
                let edit = (ledger::SiteId::new(ladders, at, rung), rung.into());
                *self.p.trace.ledger.refuted_edits.entry(edit).or_default() |= cause;
            }
        }
    }

    /// Note the edits that this control, which is the projection, has at the
    /// places that its comparison refuted.
    fn refuse(&mut self, m: &Measured) {
        for edit in refused(&self.p.ladders, self.context.table, &m.failures) {
            let cause = m.causes.contains(&edit.0);
            *self.refused.entry(edit).or_default() |= cause;
        }
    }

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
    /// are left, in order. Only the `last` ones include the original text of a
    /// site whose entity moves, and never that of an opening.
    pub(super) fn wanted(
        &mut self,
        m: &Measured,
        ledger: &protocol::Ledger,
        last: bool,
    ) -> Vec<VecDeque<Step>> {
        m.frame.restore(self.p);
        self.refuse(m);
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
            // The original spelling is seldom an answer while the entity moves.
            let moves = !l.subjects.is_disjoint(&self.movers);
            // A directive names a scope, not the entity. Its original text
            // is right where part of the namespace stays behind, and it needs
            // no companion where the other part is not in this image.
            let table = self.context.table;
            let original = !moves || directive(table, at) || last && !opening(table, at);
            let next: VecDeque<_> = l
                .rungs()
                .iter()
                .map(|(_, rung)| rung)
                .skip_while(|rung| *rung != l.chosen())
                .skip(1)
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
    ///
    /// The steps back to edits that an earlier plan's judgments refuted wait
    /// until there is no other step: that one may be all that these places
    /// need. Then those of one file are one unit. A list of names that is wrong
    /// as a whole, one macro argument for each, is not split down to every
    /// single name. A file in which no edit can have been the cause goes before
    /// the others: a wrong file tried with it would break its readers again.
    pub(super) fn next_units(
        &mut self,
        m: &Measured,
        ledger: &protocol::Ledger,
        last: bool,
    ) -> Result<Vec<Unit>> {
        let wanted = self.wanted(m, ledger, last);
        let (taken, left) = fit(wanted, |steps| {
            self.apply(&m.frame, steps.iter().map(|(delta, ..)| delta));
            Ok(self.prepare(None)?.err().map(|refused| refused.why))
        })?;
        self.unavailable.extend(left.into_iter().map(|((delta, ..), why)| (delta, why)));
        let (mut units, mut again) = (Vec::new(), BTreeMap::<_, (bool, Unit)>::new());
        for (delta, at, rung) in taken {
            let unit = m.unit(delta, &at);
            if let Some(cause) = self.p.was_refuted(&at, &rung) {
                let file = again.entry(coordinates(&at).0.to_vec()).or_default();
                file.0 |= cause;
                file.1.join(unit);
            } else {
                units.push(unit);
            }
        }
        for causes in [false, true] {
            if units.is_empty() {
                let files = again.values().filter(|file| file.0 == causes);
                units = files.map(|(_, unit)| unit.clone()).collect();
            }
        }
        Ok(units)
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
