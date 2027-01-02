//! The next rung of each site that the control's comparison refuted.
use super::*;
use slip_model::hash::tagged_digest;
use slip_model::migrate::MigrateRule;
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
///
/// Not the target of one that is in a block for every reader: no record names that
/// directive, so what its name finds is an answer, as for any other name (WP-1076).
pub(in super::super) fn directive(table: &Physical, at: &Site) -> bool {
    let (Site::Range(Range { path, .. }) | Site::Insert(Insertion { path, .. })) = at;
    table.directives.get(path).is_some_and(|rows| match at {
        Site::Range(r) => {
            table.in_block.get(r) != Some(&true)
                && rows.values().flatten().any(|d| (d.0, d.1) == (r.lo, r.hi))
        }
        Site::Insert(i) => {
            (i.side, i.rank) == PAIR_ORDER && rows.keys().any(|&(_, end)| end == i.at)
        }
    })
}

/// The name in the using-directive that begins at `lo`.
pub(super) fn name_of_directive(table: &Physical, path: &[u8], lo: u64) -> Option<Site> {
    let (_, owners) = table.directives.get(path)?.range((lo, 0)..=(lo, u64::MAX)).next()?;
    let &(lo, hi, ..) = owners.first()?;
    Some(Site::Range(Range { path: path.to_vec(), lo, hi }))
}

/// Where the using-directive begins that has this name.
pub(super) fn start_of_directive(table: &Physical, name: &Range) -> Option<u64> {
    let of_name = |owner: &(u64, u64, _, _)| (owner.0, owner.1) == (name.lo, name.hi);
    let mut written = table.directives.get(&name.path)?.iter();
    written.find(|(_, owners)| owners.iter().any(of_name)).map(|(&(lo, _), _)| lo)
}

/// What a directive says in an image: the text at its name, and the companion after its
/// semicolon where a pair writes one.
pub(super) type Form = (Rung, Option<Rung>);

/// The [`Form`] of the directive whose name is at `at`. None if `at` is no such name.
pub(super) fn form<'a>(
    table: &Physical,
    ladder: impl Fn(&Site) -> Option<&'a Ladder>,
    at: &Site,
) -> Option<Form> {
    let chosen = ladder(at)?.chosen().clone();
    let companion = ladder(&companion(table, at)?).map(|l| l.chosen().clone());
    Some((chosen, companion.filter(|rung| *rung != Rung::Base)))
}

/// Where a pair writes the second directive, for the directive whose name is at `at`.
fn companion(table: &Physical, at: &Site) -> Option<Site> {
    let Site::Range(name) = at else { return None };
    let mut rows = table.directives.get(&name.path)?.iter();
    let (&(_, end), _) =
        rows.find(|(_, owners)| owners.iter().any(|o| (o.0, o.1) == (name.lo, name.hi)))?;
    let (side, rank) = PAIR_ORDER;
    Some(Site::Insert(Insertion { path: name.path.clone(), at: end, side, rank }))
}

/// Whether the text that a site had before is an answer. The original spelling
/// is none while the entity moves. A directive names a scope, not the entity.
/// Its original text is right where part of the namespace stays behind, and it
/// needs no companion where the other part is not in this image.
pub(super) fn original(
    table: &Physical,
    at: &Site,
    subjects: &BTreeSet<Digest>,
    movers: &BTreeSet<Digest>,
) -> bool {
    subjects.is_disjoint(movers) || directive(table, at)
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
            let ladders = &mut self.p.ladders;
            let chosen = if self.front_end.steps.contains(delta) {
                ladders.choose_late(at, rung)
            } else if let Some(reader) = self.alone.get(delta) {
                if let (Site::Range(name), &Some(reader)) = (at, reader) {
                    ladders.renamed.insert(name.clone(), reader);
                }
                ladders.choose_next(at, rung)
            } else {
                ladders.retry(at, rung)
            };
            chosen && step(ladders, at, rung) == *delta
        })
    }

    /// For each site that the control's comparison refuted, the steps that
    /// are left, in order. A name that keeps its text has none here (`late`).
    pub(super) fn wanted(
        &mut self,
        m: &Measured,
        ledger: &protocol::Ledger,
    ) -> Vec<VecDeque<Step>> {
        m.frame.restore(self.p);
        let ladders = &self.p.ladders;
        let mut wanted = Vec::new();
        for at in self.asking(&refuted(m)) {
            let Some(l) = ladders.sites.get(at) else { continue };
            // One half of an atomic group never steps alone.
            if l.is_kept() || l.unit.is_some() || ladders.dropped.contains_key(at) {
                continue;
            }
            let original = original(self.context.table, at, &l.subjects, &self.movers);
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

    /// WP-1045: for each pair whose old name a reader refutes and whose new one none does, the
    /// new name alone. The reader has no part that stays, and the others may not need it. It is
    /// one step of the two sites, and goes before what is left for the old name.
    pub(super) fn new_alone(&mut self, m: &Measured, ledger: &protocol::Ledger) -> Vec<Vec<Step>> {
        let (table, ladders) = (self.context.table, &self.p.ladders);
        let refuted = refuted(m);
        let free = |at: &Site| {
            let l = ladders.sites.get(at)?;
            let bound = l.is_kept() || l.unit.is_some() || ladders.dropped.contains_key(at);
            (!bound).then_some(l)
        };
        let mut out = Vec::new();
        for at in refuted.iter().filter(|at| !self.withheld.contains(at)) {
            let Some(second) = companion(table, at).filter(|at| !refuted.contains(at)) else {
                continue;
            };
            let Some((_, l)) = free(at).zip(free(&second)) else { continue };
            let text = l.chosen().text();
            // Behind an empty opening the new name is declared by nothing else.
            let name = text.as_ref().and_then(|text| text.strip_prefix(b"using namespace "));
            let Some(name) = name.and_then(|name| name.strip_suffix(b";")) else { continue };
            let new = Rung::replace(vec![Piece::Literal(name.to_vec())]);
            let steps = [(at, new), (&second, Rung::Base)];
            let steps = steps.map(|(at, rung)| (step(ladders, at, &rung), at.clone(), rung));
            let reader = m.requests.get(at).and_then(|readers| readers.keys().next());
            let reader = reader.copied().map(Digest);
            if steps.iter().all(|(delta, ..)| ledger.available(delta)) {
                self.alone.extend(steps.iter().map(|(delta, ..)| (delta.clone(), reader)));
                out.push(steps.to_vec());
            }
        }
        for (delta, at, rung) in out.iter().flatten() {
            self.steps.insert(delta.clone(), (at.clone(), rung.clone()));
        }
        out
    }

    /// WP-1045: for each directive that says the new name alone while the reader that asked for
    /// that is still refused, the old name in full with the new one after it. What the reader
    /// says now is at the names it does not find, so no row asks at the directive.
    pub(super) fn whole(&mut self, m: &Measured, ledger: &protocol::Ledger) -> Vec<Unit> {
        let (table, ladders) = (self.context.table, &self.p.ladders);
        let mut out = Vec::new();
        for (delta, &reader) in &self.alone {
            let Some((at @ Site::Range(name), new)) = self.steps.get(delta) else { continue };
            let Some(reader) = reader.filter(|id| !m.overruled.contains(&id.0)) else { continue };
            if ladders.sites.get(at).is_none_or(|l| l.chosen() != new || l.unit.is_some()) {
                continue;
            }
            let asked = self.asking(m.requests.keys()).map(|at| &m.requests[at]);
            let asked = asked.filter_map(|readers| readers.get(&reader.0));
            let rows: protocol::Readers = asked.flatten().copied().collect();
            let Some(lo) = start_of_directive(table, name) else { continue };
            let old = self.p.survey.directives.get(&(name.path.clone(), lo));
            let Some(old) = old.filter(|names| names.len() == 1).and_then(|n| n.first()) else {
                continue;
            };
            let Some(new) = new.text().filter(|text| !text.contains(&b';') && !rows.is_empty())
            else {
                continue;
            };
            let old = format!("::{}", MigrateRule::format_path(old));
            // The pair of the plan said that already.
            let said =
                |l: &Ladder| l.rungs().iter().any(|(_, r)| r.text() == Some(old.clone().into()));
            if ladders.sites.get(at).is_some_and(said) {
                continue;
            }
            let mut both = format!("{old}; using namespace ");
            both.push_str(&String::from_utf8_lossy(&new));
            let both = Rung::replace(vec![Piece::Literal(both.into_bytes())]);
            let next = step(ladders, at, &both);
            if ledger.available(&next) {
                out.push((next, at.clone(), both, reader, rows));
            }
        }
        let mut units = Vec::new();
        for (delta, at, rung, reader, rows) in out {
            self.steps.insert(delta.clone(), (at, rung));
            self.alone.insert(delta.clone(), Some(reader));
            let requesters = BTreeMap::from([(reader.0, rows)]);
            units.push(Unit { deltas: BTreeSet::from([delta]), requesters, ..Unit::default() });
        }
        units
    }

    /// Those of `places` that the search may write another spelling at.
    pub(super) fn asking<'s>(
        &self,
        places: impl IntoIterator<Item = &'s Site>,
    ) -> impl Iterator<Item = &'s Site> {
        places.into_iter().filter(|at| !self.withheld.contains(*at))
    }

    /// WP-1128: the next units where a name can be settled by the digest. The search ends on
    /// an image that is refused for the readers of such names alone, if its end accepts it.
    /// In another image these names keep their text while the other places step. If nothing
    /// else steps and the end does not accept the image, they step as any refuted name.
    pub(super) fn next_or_end(
        &mut self,
        c: &Control,
        ledger: &protocol::Ledger,
    ) -> Result<Vec<Unit>> {
        let m = &c.judgment.evidence;
        self.withheld.clear();
        self.ends_accepted = false;
        // A line of the steps file is about the image that the whole search ends on.
        let (basis, plain) = (self.basis, self.driver.waivers.is_empty());
        let may_end = plain && conflicts::can_publish(self.p, basis, basis.fold);
        if may_end && !m.settled.is_empty() {
            let accepts = self.end_accepts(c)?;
            if !(accepts && m.only_settled()) {
                self.withheld = m.settled.keys().cloned().collect();
                let units = self.next_units(m, ledger)?;
                if !units.is_empty() {
                    return Ok(units);
                }
            }
            if accepts {
                self.ends_accepted = true;
                return Ok(Vec::new());
            }
            self.withheld.clear();
        }
        self.next_units(m, ledger)
    }

    /// The texts of the front end come first (`front_end`).
    ///
    /// The next step of each refuted site. A step that no image can take is
    /// passed over, for the one after it, and does not hold up the others.
    /// The names that keep their text wait until no other site has a step: such a
    /// name can be wrong only because of what another site writes, as an alias.
    /// They step in the first half of the judgments of the run. What they brought
    /// up is not searched in the other half (`gives_up_late`).
    pub(super) fn next_units(
        &mut self,
        m: &Measured,
        ledger: &protocol::Ledger,
    ) -> Result<Vec<Unit>> {
        let whole = self.whole(m, ledger);
        if !whole.is_empty() {
            return Ok(whole);
        }
        let texts = self.next_of_front_end(m, ledger)?;
        let wanted = self.wanted(m, ledger).into_iter();
        let mut wanted: Vec<VecDeque<_>> =
            wanted.map(|steps| steps.into_iter().map(|step| vec![step]).collect()).collect();
        for steps in self.new_alone(m, ledger) {
            let same = |site: &&mut VecDeque<Vec<Step>>| {
                site.front().is_some_and(|first| first[0].1 == steps[0].1)
            };
            match wanted.iter_mut().find(same) {
                Some(site) => site.push_front(steps),
                None => wanted.push([steps].into()),
            }
        }
        if !texts.steps.is_empty() {
            let others = wanted.iter().any(|steps| !steps.is_empty());
            let units = self.propose_texts(m, texts, others)?;
            if !units.is_empty() {
                return Ok(units);
            }
        }
        let (taken, left) = fit(wanted, |steps| {
            self.apply(&m.frame, steps.iter().flatten().map(|(delta, ..)| delta));
            Ok(self.prepare(None)?.err().map(|refused| refused.why))
        })?;
        for (steps, why) in left {
            self.unavailable.extend(steps.into_iter().map(|(delta, ..)| (delta, why.clone())));
        }
        if !taken.is_empty() {
            return Ok(taken.into_iter().map(|steps| unit_of(m, steps)).collect());
        }
        let unit = match self.next_late(m)? {
            None => self.back(m, ledger)?,
            unit => unit,
        };
        Ok(unit.into_iter().collect())
    }
}

/// These steps as one, for the readers that ask for a step at the first of their sites.
fn unit_of(m: &Measured, steps: Vec<Step>) -> Unit {
    let mut steps = steps.into_iter();
    let mut unit = steps.next().map(|(delta, at, _)| m.unit(delta, &at)).unwrap_or_default();
    unit.deltas.extend(steps.map(|(delta, ..)| delta));
    unit
}

/// The sites that the comparison of the control refuted, or that a row names. Not one that
/// only readers name which the end of the search accepts (WP-1045).
fn refuted(m: &Measured) -> BTreeSet<Site> {
    let settled = |at: &Site| {
        let mut readers = m.requests.get(at).into_iter().flat_map(BTreeMap::keys).peekable();
        readers.peek().is_some() && readers.all(|id| m.overruled.contains(id))
    };
    m.failures.iter().chain(m.requests.keys()).filter(|at| !settled(at)).cloned().collect()
}

/// The steps to try, and those no image can take, with the reason.
pub(super) type Fit<S> = (Vec<S>, Vec<(S, String)>);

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
