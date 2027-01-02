//! WP-896. The other spellings of the names that keep their text, for the names
//! that a judgment refuses. The names with one offer are a group and step
//! together, so that the uses of a name cost no more judgments than one use.
use super::proposals::{Fit, Step, fit, step};
use super::*;
use slip_reduce::ladder::Piece;
use std::collections::VecDeque;

/// The text that the names keep, and the key of what it bound.
pub(in super::super) type Group = (Vec<u8>, Digest);

/// The spellings of each group that failed, in the whole run.
pub(in super::super) type Failed = BTreeMap<Group, BTreeSet<Vec<u8>>>;

/// One spelling for each place of a group.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Choice {
    group: Group,
    pub steps: Vec<Step>,
    texts: BTreeSet<Vec<u8>>,
}

#[derive(Default)]
pub(super) struct Late {
    /// The file of each place with an offer, and the key of what it bound.
    pub names: Option<BTreeMap<Site, (Vec<u8>, Digest)>>,
    files: BTreeMap<Vec<u8>, Vec<u8>>,
    /// The groups of the places that were asked for.
    pub groups: BTreeMap<Site, Option<Group>>,
    /// Those that take a spelling at all their places.
    wide: BTreeSet<Group>,
    /// What the last trial wrote, and the image that it had.
    pub trial: Vec<Choice>,
    pub image: Option<protocol::ImageId>,
    /// It wrote texts of the front end too (`front_end`).
    pub beside: bool,
    /// The places that each image failed at: by the name itself, and at all.
    pub judged: BTreeMap<protocol::ImageId, [BTreeSet<Site>; 2]>,
}

/// WP-1122. The late spellings that a run with more judgments goes on with.
#[derive(Default)]
pub(super) struct Untried {
    /// Of each name that the image refuses, in the order of the search.
    pub at: BTreeMap<Site, Vec<Vec<u8>>>,
    /// The judgments of the run until now.
    pub judges: u64,
    /// The search did not end for another reason than its limit.
    pub goes_on: bool,
}

fn text(rung: &Rung) -> Option<&Vec<u8>> {
    match rung {
        Rung::Write { pieces, .. } => match &pieces[..] {
            [Piece::Literal(text)] => Some(text),
            _ => None,
        },
        Rung::Base => None,
    }
}

/// The ladder of a kept name that can step.
fn kept<'l>(ladders: &'l Ladders, at: &Site) -> Option<&'l Ladder> {
    let steps = |l: &&Ladder| l.is_kept() && l.unit.is_none() && !ladders.dropped.contains_key(at);
    ladders.sites.get(at).filter(steps)
}

/// The places where a late spelling is written.
fn standing<'a>(
    sites: impl Iterator<Item = (&'a Site, &'a Ladder)>,
) -> impl Iterator<Item = &'a Site> {
    let written = |(at, l): (_, &Ladder)| (l.is_kept() && *l.chosen() != Rung::Base).then_some(at);
    sites.filter_map(written)
}

/// The choices of a trial that did not stand which have failed. `judged` is what its image
/// failed at. Where that names none of them, any can be the cause, but not `beside` texts of
/// the front end: it can be one of those.
fn failed<'t>(
    trial: &'t [Choice],
    judged: Option<&[BTreeSet<Site>; 2]>,
    beside: bool,
) -> Vec<&'t Choice> {
    let named = |failures: &BTreeSet<Site>| {
        let names = |c: &&Choice| c.steps.iter().any(|(_, at, _)| failures.contains(at));
        trial.iter().filter(names).collect::<Vec<_>>()
    };
    let named = judged.into_iter().flatten().map(named).find(|named| !named.is_empty());
    named.unwrap_or_else(|| if beside { Vec::new() } else { trial.iter().collect() })
}

impl Engine<'_, '_> {
    /// The places that keep what stands there: a text of the front end that `m` does not
    /// refute, and a name that the digest settles (WP-1128).
    fn holding(&self, m: &Measured) -> BTreeSet<Site> {
        let mut holding = self.front_end.holding(m);
        holding.extend(self.withheld.iter().cloned());
        holding
    }

    /// Half of the judgments of the run are for what goes on without a late
    /// spelling.
    pub(super) fn late_is_over(&self) -> bool {
        self.judges.saturating_mul(2) >= self.basis.args.judge_rounds
    }

    /// Whether these steps of other sites are given up with the late spellings that
    /// brought them up, since those have had their half of the judgments.
    pub(super) fn gives_up_late(&self, m: &Measured, batch: &[Unit]) -> bool {
        let other = |delta: &Delta| {
            let step = self.steps.get(delta);
            step.is_none_or(|(at, _)| m.frame.sites.get(at).is_none_or(|l| !l.is_kept()))
        };
        let holding = self.holding(m);
        self.late_is_over()
            && standing(m.frame.sites.iter()).any(|at| !holding.contains(at))
            && batch.iter().flat_map(|unit| &unit.deltas).any(other)
    }

    pub(super) fn group(&mut self, at: &Site) -> Result<Option<Group>> {
        if let Some(group) = self.late.groups.get(at) {
            return Ok(group.clone());
        }
        let offers = self.offers;
        let names = self.late.names.get_or_insert_with(|| offers.names().collect());
        let group = match (names.get(at), at) {
            (Some((path, key)), Site::Range(place)) => {
                if !self.late.files.contains_key(path) {
                    let disk = &DiskFiles as &dyn slip_apply::Files;
                    let read = self.basis.pass.map_or(disk, |p| p).read(path);
                    let name = String::from_utf8_lossy(path);
                    let bytes = read.map_err(|e| Failure::Input(format!("{name}: {e}")))?;
                    self.late.files.insert(path.clone(), bytes);
                }
                let bytes = &self.late.files[path];
                bytes.get(place.lo as usize..place.hi as usize).map(|b| (b.to_vec(), *key))
            }
            _ => None,
        };
        self.late.groups.insert(at.clone(), group.clone());
        Ok(group)
    }

    /// The places of the plan with this offer.
    fn places(&mut self, group: &Group) -> Result<BTreeSet<Site>> {
        let same = |(at, (_, key)): (&Site, &(_, Digest))| (*key == group.1).then(|| at.clone());
        let same: Vec<_> = self.late.names.iter().flatten().filter_map(same).collect();
        let mut places = BTreeSet::new();
        for at in same {
            if kept(&self.p.ladders, &at).is_some() && self.group(&at)?.as_ref() == Some(group) {
                places.insert(at);
            }
        }
        Ok(places)
    }

    fn grouped(
        &mut self,
        places: impl IntoIterator<Item = Site>,
    ) -> Result<BTreeMap<Group, BTreeSet<Site>>> {
        let mut out = BTreeMap::<_, BTreeSet<_>>::new();
        for at in places {
            if kept(&self.p.ladders, &at).is_some()
                && let Some(group) = self.group(&at)?
            {
                out.entry(group).or_default().insert(at);
            }
        }
        Ok(out)
    }

    /// Read the last trial, if the control is not its image. The groups that its
    /// failures name have failed with their spellings, and the others have not
    /// ([`failed`]). They are not tried again, and the groups are.
    pub(super) fn read_trial(&mut self) {
        let trial = std::mem::take(&mut self.late.trial);
        let beside = std::mem::take(&mut self.late.beside);
        let ladders = &self.p.ladders;
        let stands =
            |(_, at, rung): &Step| ladders.sites.get(at).is_some_and(|l| l.chosen() == rung);
        if trial.iter().flat_map(|c| &c.steps).all(stands) {
            return;
        }
        let judged = self.late.image.take().and_then(|id| self.late.judged.get(&id));
        for choice in failed(&trial, judged, beside) {
            let failed = self.p.trace.late.entry(choice.group.clone()).or_default();
            failed.extend(choice.texts.iter().cloned());
        }
    }

    /// The late spellings that are left at each name that the image of `m` refuses: none that
    /// the image has, and none that failed. Nothing is noted here, so the search is as it was.
    pub(super) fn untried(&mut self, m: &Measured) -> Result<Untried> {
        let stands =
            |(_, at, rung): &Step| m.frame.sites.get(at).is_some_and(|l| l.chosen() == rung);
        let trial = &self.late.trial;
        let judged = self.late.image.and_then(|id| self.late.judged.get(&id));
        // The last trial can be unread, and one without a judgment says nothing.
        let unread = judged.filter(|_| !trial.iter().flat_map(|c| &c.steps).all(stands));
        let unread = unread.map(|judged| failed(trial, Some(judged), self.late.beside));
        let unread: Vec<_> = unread.into_iter().flatten().cloned().collect();
        let mut out = Untried { judges: self.judges, goes_on: true, ..Untried::default() };
        for at in &m.misnamed {
            let steps = |l: &&Ladder| {
                l.is_kept() && l.unit.is_none() && !self.p.ladders.dropped.contains_key(at)
            };
            let Some(ladder) = m.frame.sites.get(at).filter(steps) else { continue };
            let Some(group) = self.group(at)? else { continue };
            let mut gone = self.p.trace.late.get(&group).cloned().unwrap_or_default();
            gone.extend(unread.iter().filter(|c| c.group == group).flat_map(|c| &c.texts).cloned());
            gone.extend(text(ladder.chosen()).cloned());
            let here = self.tried.get(at).into_iter().flatten();
            gone.extend(here.filter_map(|((rung, _), _)| text(rung).cloned()));
            gone.insert(group.0);
            let mut left = Vec::new();
            for text in ladder.late().iter().filter_map(|(_, rung)| text(rung)) {
                if gone.insert(text.clone()) {
                    left.push(text.clone());
                }
            }
            if !left.is_empty() {
                out.at.insert(at.clone(), left);
            }
        }
        Ok(out)
    }

    /// The next spelling of each group with a refused name, as one choice.
    pub(super) fn next_late(&mut self, m: &Measured) -> Result<Option<Unit>> {
        m.frame.restore(self.p);
        self.read_trial();
        if self.late_is_over() {
            return Ok(None);
        }
        let choices = self.choices(m, &BTreeSet::new())?;
        let (taken, left) = self.fit_choices(m, &[], choices)?;
        for (choice, why) in left {
            let failed = self.p.trace.late.entry(choice.group).or_default();
            failed.extend(choice.texts);
            let steps = choice.steps.into_iter();
            self.unavailable.extend(steps.map(|(delta, ..)| (delta, why.clone())));
        }
        let unit = self.choice(m, taken);
        Ok((!unit.deltas.is_empty()).then_some(unit))
    }

    /// The choices that an image can hold together with `texts`.
    pub(super) fn fit_choices(
        &mut self,
        m: &Measured,
        texts: &[Step],
        choices: Vec<VecDeque<Choice>>,
    ) -> Result<Fit<Choice>> {
        fit(choices, |choices| {
            let steps = texts.iter().chain(choices.iter().flat_map(|c| &c.steps));
            self.apply(&m.frame, steps.map(|(delta, ..)| delta));
            Ok(self.prepare(None)?.err().map(|refused| refused.why))
        })
    }

    /// The one unit of a trial of these choices.
    pub(super) fn choice(&mut self, m: &Measured, taken: Vec<Choice>) -> Unit {
        let mut unit = Unit { whole: true, ..Unit::default() };
        for (delta, at, _) in taken.iter().flat_map(|c| &c.steps) {
            add(&mut unit, m.unit(delta.clone(), at));
        }
        self.late.trial = taken;
        unit
    }

    /// For each group with a refused name, the choices that are left, in order.
    /// First the refused names step. If a judgment refuses others of the group
    /// after that, then all its places in the plan do. None for the entities of `without`.
    pub(super) fn choices(
        &mut self,
        m: &Measured,
        without: &BTreeSet<Digest>,
    ) -> Result<Vec<VecDeque<Choice>>> {
        m.frame.restore(self.p);
        let holding = self.holding(m);
        let written = standing(self.p.ladders.sites.iter()).filter(|at| !holding.contains(at));
        let written: Vec<_> = written.cloned().collect();
        let written = self.grouped(written)?;
        let mut out = Vec::new();
        let refused: Vec<_> = self.asking(&m.misnamed).cloned().collect();
        for (group, refused) in self.grouped(refused)? {
            if without.contains(&group.1) {
                continue;
            }
            let standing = written.get(&group);
            let (failing, kept): (BTreeSet<_>, _) =
                refused.into_iter().partition(|at| standing.is_some_and(|all| all.contains(at)));
            for at in &failing {
                let failed = text(self.p.ladders.sites[at].chosen()).cloned();
                self.p.trace.late.entry(group.clone()).or_default().extend(failed);
            }
            if !kept.is_empty() && standing.is_some() {
                self.late.wide.insert(group.clone());
            }
            let places = if self.late.wide.contains(&group) {
                self.places(&group)?.difference(&holding).cloned().collect()
            } else {
                failing
                    .into_iter()
                    .chain(kept)
                    .chain(standing.into_iter().flatten().cloned())
                    .collect()
            };
            out.push(self.spellings(&group, &places));
        }
        Ok(out)
    }

    fn spellings(&mut self, group: &Group, places: &BTreeSet<Site>) -> VecDeque<Choice> {
        let ladders = &self.p.ladders;
        let mut failed = self.p.trace.late.get(group).cloned().unwrap_or_default();
        // The offer often has the text of the place among its spellings.
        failed.insert(group.0.clone());
        let mut out = VecDeque::new();
        loop {
            let (mut steps, mut texts) = (Vec::new(), BTreeSet::new());
            for at in places {
                let l = &ladders.sites[at];
                let next = l.late().iter().map(|(_, rung)| rung);
                let mut next = next.filter_map(|rung| Some((rung, text(rung)?)));
                let Some((rung, text)) = next.find(|(_, text)| !failed.contains(*text)) else {
                    continue;
                };
                texts.insert(text.clone());
                if rung != l.chosen() {
                    let delta = step(ladders, at, rung);
                    self.steps.insert(delta.clone(), (at.clone(), rung.clone()));
                    steps.push((delta, at.clone(), rung.clone()));
                }
            }
            if steps.is_empty() {
                return out;
            }
            failed.extend(texts.iter().cloned());
            out.push_back(Choice { group: group.clone(), steps, texts });
        }
    }

    /// Give the places of the groups that no spelling cured their text back, so
    /// that what holds is decided on the image with the text. It was judged before,
    /// unless a spelling cured another group.
    pub(super) fn back(&mut self, m: &Measured, ledger: &protocol::Ledger) -> Result<Option<Unit>> {
        m.frame.restore(self.p);
        let holding = self.holding(m);
        let written = standing(self.p.ladders.sites.iter()).filter(|at| !holding.contains(at));
        let written: Vec<_> = written.cloned().collect();
        if written.is_empty() {
            return Ok(None);
        }
        let refused: Vec<_> = self.asking(&m.failures).cloned().collect();
        let refused = self.grouped(refused)?;
        let mut unit = Unit::default();
        for (group, places) in self.grouped(written)? {
            if !refused.contains_key(&group) {
                continue;
            }
            for at in places {
                let delta = step(&self.p.ladders, &at, &Rung::Base);
                if ledger.available(&delta) {
                    add(&mut unit, m.unit(delta.clone(), &at));
                    self.steps.insert(delta, (at, Rung::Base));
                }
            }
        }
        Ok((!unit.deltas.is_empty()).then_some(unit))
    }
}

pub(super) fn add(unit: &mut Unit, part: Unit) {
    unit.deltas.extend(part.deltas);
    for (reader, rows) in part.requesters {
        unit.requesters.entry(reader).or_default().extend(rows);
    }
}
