//! WP-987, `spec/landed/migrate/WP-987.md`. At a name that the re-parse of an image
//! refutes, the texts that the front end gives for it there are proposed before any
//! other spelling. Each is written over the range that the front end gives, and the
//! next judgment decides: a list is only an offer. Nothing here reads a spelling.
use super::proposals::{Step, fit, step};
use super::*;
use slip_model::spelling_answers::{
    Answer, Calibration, Decided, Glue, Proved, SpellingList, SpellingText, Word as _,
};
use slip_reduce::ladder::Piece;
use std::collections::VecDeque;

/// How many texts one place is given.
const TRIES: usize = 4;

/// What the readers said of the names at one place: by reader, and by the number of
/// the obligation.
pub(super) type Answers = BTreeMap<(Digest, u64), Answer>;

/// What the readers of one image said.
#[derive(Default)]
pub(in super::super) struct Said {
    pub at: BTreeMap<Site, Answers>,
    /// Of the names that no site of the plan has: by file and offset before the edits.
    pub nowhere: BTreeMap<(Vec<u8>, u64), Answers>,
}

/// A text that every reader with an answer at the place gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Offered {
    pub text: SpellingText,
    /// What it replaces in the image.
    pub range: (u64, u64),
    /// Of the first list that has it.
    said: (Calibration, Proved),
}

/// Whether nothing but the judgment is open for a candidate. The range has to be there
/// and to agree with what the front end counts in front of the name.
fn usable(list: &SpellingList) -> std::result::Result<Vec<Offered>, &'static str> {
    let site = &list.site;
    let mut texts = list.candidates.iter().filter(|c| {
        c.decided == Decided::Binds
            && c.glues != Glue::Yes
            && c.text.replaced == site.written_components
    });
    let first = texts.next().ok_or("no_usable")?;
    let bare = !site.written_rooted && site.written_components == 0;
    let range = list.written.filter(|(lo, hi)| (lo == hi) == bare).ok_or("no_range")?;
    let offered = |c: &slip_model::spelling_answers::Candidate| Offered {
        text: c.text.clone(),
        range,
        said: (site.calibration, c.proved),
    };
    Ok(std::iter::once(first).chain(texts).map(offered).collect())
}

/// The texts that every answer at a place lists as usable, in the order of the least
/// reader's list, or why there is none.
pub(super) fn common(answers: &Answers) -> std::result::Result<Vec<Offered>, &'static str> {
    let lists = answers.values().map(|answer| match answer {
        Answer::Listed(list) => Ok(list),
        Answer::NotAsked(_) | Answer::Refused(_) | Answer::Failed(_) => Err("no_list"),
    });
    let lists = lists.collect::<std::result::Result<Vec<_>, _>>()?;
    let lists = lists.into_iter().map(usable).collect::<std::result::Result<Vec<_>, _>>()?;
    let (first, others) = lists.split_first().ok_or("no_list")?;
    let has = |list: &Vec<Offered>, of: &Offered| {
        list.iter().any(|o| (&o.text, o.range) == (&of.text, of.range))
    };
    let all: Vec<_> =
        first.iter().filter(|of| others.iter().all(|list| has(list, of))).cloned().collect();
    if all.is_empty() { Err("no_common") } else { Ok(all) }
}

/// What a text writes in front of the name (`spec/model.md` §8.17).
fn written(text: &SpellingText) -> Vec<u8> {
    let root = if text.rooted { "::" } else { "" };
    let parts = text.components.iter().flat_map(|part| [part.as_str(), "::"]);
    std::iter::once(root).chain(parts).collect::<String>().into_bytes()
}

/// A text of one place, as the rung that writes it.
#[derive(Clone, Debug)]
struct Text {
    rung: Rung,
    said: (Calibration, Proved),
    /// An image was asked for with it.
    proposed: bool,
}

/// What became of one place in one search.
#[derive(Debug, Default)]
struct Place {
    /// Each is given once.
    given: Vec<Text>,
    /// The texts after those, of the last image that had the place as it was. An offset
    /// in an image where a text stands says nothing of the bytes before the edits.
    left: VecDeque<Text>,
    /// Why nothing was given at the last look with the bytes of the plan there.
    fell_back: Option<&'static str>,
    /// Another place of the name had no text then, or this one had none and another had.
    partial: bool,
}

#[derive(Default)]
pub(super) struct FrontEnd {
    places: BTreeMap<Site, Place>,
    nowhere: BTreeSet<(Vec<u8>, u64)>,
    /// The steps that write these texts.
    pub steps: BTreeSet<Delta>,
    /// The texts that each image has, and the names that it refutes.
    images: BTreeMap<protocol::ImageId, BTreeSet<(Site, usize)>>,
    judged: BTreeMap<protocol::ImageId, BTreeSet<Site>>,
    /// The answers of the last image that asked at each place.
    asked: Said,
}

impl FrontEnd {
    /// Which of the texts given at a place stands there.
    fn stands(&self, ladder: Option<&Ladder>, at: &Site) -> Option<usize> {
        let chosen = ladder?.chosen();
        self.places.get(at)?.given.iter().position(|text| text.rung == *chosen)
    }

    fn standing<'a>(
        &self,
        ladder: impl Fn(&Site) -> Option<&'a Ladder>,
    ) -> BTreeSet<(Site, usize)> {
        let places = self.places.keys();
        places.filter_map(|at| Some((at.clone(), self.stands(ladder(at), at)?))).collect()
    }

    /// The places where such a text stands that `m` does not refute. The spellings of
    /// the group are not for them (`late`).
    pub fn holding(&self, m: &Measured) -> BTreeSet<Site> {
        let refuted = refuted(m);
        let standing = self.standing(|at| m.frame.sites.get(at)).into_iter().map(|(at, _)| at);
        standing.filter(|at| !refuted.contains(at)).collect()
    }

    pub fn projected(&mut self, image: protocol::ImageId, ladders: &Ladders) {
        let standing = self.standing(|at| ladders.sites.get(at));
        if !standing.is_empty() {
            self.images.insert(image, standing);
        }
    }

    pub fn judged(&mut self, image: protocol::ImageId, m: &Measured) {
        self.judged.insert(image, refuted(m));
        self.asked.at.extend(m.front_end.at.clone());
        self.asked.nowhere.extend(m.front_end.nowhere.clone());
    }

    /// The words of the last image that asked at a place for which `here` holds, or at
    /// `nowhere`. None if no image did.
    pub fn last_words(
        &self,
        here: impl Fn(&Site) -> bool,
        nowhere: Option<&(Vec<u8>, u64)>,
    ) -> BTreeSet<&'static str> {
        let at = self.asked.at.iter().filter(|(at, _)| here(at));
        let at = at.flat_map(|(at, answers)| self.words(Some(at), answers));
        let nowhere = nowhere.and_then(|place| self.asked.nowhere.get(place));
        at.chain(nowhere.into_iter().flat_map(|answers| self.words(None, answers))).collect()
    }

    /// The words of what the front end says at `at`, and why nothing came of a list.
    fn words(&self, at: Option<&Site>, answers: &Answers) -> BTreeSet<&'static str> {
        let given = at.and_then(|at| self.places.get(at)).is_some_and(|p| !p.given.is_empty());
        let word = |answer: &Answer| match answer {
            Answer::NotAsked(why) => why.word(),
            Answer::Refused(refusal) => refusal.word.word(),
            Answer::Failed(_) => "failed",
            Answer::Listed(_) if given => "candidates_refuted",
            Answer::Listed(_) => "no_usable_candidate",
        };
        answers.values().map(word).collect()
    }

    /// Adds this search to the counts of the run. `end` is its last image.
    pub fn count(&self, end: Option<&Measured>, uses: &mut spelling_query::Uses) {
        uses.no_site.extend(self.nowhere.iter().cloned());
        for (at, place) in &self.places {
            uses.sites.insert(at.clone());
            let last = end.and_then(|m| self.stands(m.frame.sites.get(at), at));
            let still = end.is_none_or(|m| refuted(m).contains(at));
            for (i, text) in place.given.iter().enumerate().filter(|(_, text)| text.proposed) {
                let one = (at.clone(), i);
                let refuted = |(image, texts): (_, &BTreeSet<_>)| {
                    texts.contains(&one)
                        && self.judged.get(image).is_some_and(|at| at.contains(&one.0))
                };
                if last == Some(i) && !still {
                    uses.accepted += 1;
                } else if self.images.iter().any(refuted) {
                    let (calibration, proved) = text.said;
                    *uses.refuted_by_calibration.entry(calibration.word()).or_default() += 1;
                    *uses.refuted_by_proved.entry(proved.word()).or_default() += 1;
                } else {
                    uses.unread += 1;
                }
            }
            match place.fell_back {
                Some(why) => uses.fell_back.insert(at.clone(), why),
                None => uses.fell_back.remove(at),
            };
            if place.partial {
                uses.partial_name.insert(at.clone());
            } else {
                uses.partial_name.remove(at);
            }
        }
    }
}

/// The names that an image refutes: the front end was asked at them, or the name is
/// where a judgment failed.
fn refuted(m: &Measured) -> BTreeSet<Site> {
    m.misnamed.iter().chain(m.front_end.at.keys()).cloned().collect()
}

impl Engine<'_, '_> {
    /// What the readers of `round` said of the names that `image` refutes.
    pub(super) fn said(&self, basis: &Basis<'_>, round: u64, image: &Overlay) -> Result<Said> {
        let mut out = Said::default();
        if !basis.args.spelling_query.uses() {
            return Ok(out);
        }
        let (survey, ladders) = (&self.p.survey, &self.p.ladders);
        let site = blame::spelling_site(survey, image, ladders, &self.movers);
        for reader in basis.selected {
            let Some(shard) = basis.verified(round, reader.id)? else { continue };
            // What the comparison of a macro's expansions accepts after all is not refuted.
            let failed = shard.spellings.as_ref().map(|section| &section.failed);
            let still = |index| {
                failed.is_none_or(|all| all.binary_search_by_key(&index, |f| f.index).is_ok())
            };
            let names = shard.spelling_answers.into_iter().flat_map(|answers| answers.names);
            for name in names.filter(|name| still(name.index)) {
                let place = if let Some(at) = site(name.index) {
                    out.at.entry(at).or_default()
                } else if let Some(at) = blame::spelled_before(image, name.index) {
                    out.nowhere.entry(at).or_default()
                } else {
                    continue;
                };
                place.insert((reader.id, name.index), name.answer);
            }
        }
        Ok(out)
    }

    /// The units of a trial that write a text at a name which its image refutes again.
    pub(super) fn refuted_texts(&self, m: &Measured, batch: &[Unit]) -> BTreeSet<protocol::UnitId> {
        let refuted = refuted(m);
        let again = |delta: &Delta| {
            self.front_end.steps.contains(delta)
                && self.steps.get(delta).is_some_and(|(at, _)| refuted.contains(at))
        };
        let units = batch.iter().filter(|unit| unit.deltas.iter().any(again));
        units.map(|unit| unit.deltas.clone()).collect()
    }

    /// The next text of the front end for each refuted name. A name whose places do not all
    /// have one gets none ([`whole_names`]). As for the other spellings of kept names, half
    /// of the judgments are for what goes on without.
    pub(super) fn next_of_front_end(
        &mut self,
        m: &Measured,
        ledger: &protocol::Ledger,
    ) -> Result<Texts> {
        if !self.basis.args.spelling_query.uses() {
            return Ok(Texts::default());
        }
        m.frame.restore(self.p);
        self.front_end.nowhere.extend(m.front_end.nowhere.keys().cloned());
        let mut names = Names::new();
        let mut refuted = refuted(m);
        refuted.retain(|at| !self.withheld.contains(at));
        for at in refuted {
            // A place where nothing was asked is looked at only while a text stands. It is
            // a place of its name all the same.
            let stands = self.front_end.stands(self.p.ladders.sites.get(&at), &at).is_some();
            let answers = m.front_end.at.get(&at);
            let looked_at = stands || answers.is_some();
            // Without an offer no reader says what the name is to bind.
            let Some((base, key)) = self.group(&at)? else {
                if let Site::Range(r) = &at
                    && looked_at
                {
                    self.front_end.nowhere.insert((r.path.clone(), r.lo));
                }
                continue;
            };
            let name = names.entry(key).or_default();
            if !looked_at {
                name.insert(at, VecDeque::new());
                continue;
            }
            let mut place = self.front_end.places.remove(&at).unwrap_or_default();
            let next = next_texts(&self.p.ladders, &m.image, answers, &at, &base, &mut place);
            let next = if self.late_is_over() { next.and(Err("judgments")) } else { next };
            if next.as_ref().err() == Some(&"not_at_base") {
                // Another spelling stands there since, because of the first reason.
                let first = place.fell_back.is_some() || place.partial;
                place.fell_back = place.fell_back.or((!first).then_some("not_at_base"));
            } else {
                place.fell_back = next.as_ref().err().copied();
                place.partial = false;
            }
            let ladders = &self.p.ladders;
            let steps = next.unwrap_or_default().into_iter();
            let steps = steps.map(|text| (step(ladders, &at, &text.rung), at.clone(), text.rung));
            name.insert(at.clone(), steps.filter(|(delta, ..)| ledger.available(delta)).collect());
            self.front_end.places.insert(at, place);
        }
        self.texts(m, names)
    }

    fn texts(&mut self, m: &Measured, mut names: Names) -> Result<Texts> {
        for (delta, at, rung) in names.values().flat_map(BTreeMap::values).flatten() {
            self.steps.insert(delta.clone(), (at.clone(), rung.clone()));
            self.front_end.steps.insert(delta.clone());
        }
        loop {
            self.without_texts(whole_names(&mut names));
            let wanted = names.values().flat_map(BTreeMap::values).cloned().collect();
            let (taken, left) = fit(wanted, |steps| {
                self.apply(&m.frame, steps.iter().map(|(delta, ..)| delta));
                Ok(self.prepare(None)?.err().map(|refused| refused.why))
            })?;
            for ((delta, at, rung), why) in left {
                self.given(&at, &rung, false);
                for steps in names.values_mut().filter_map(|places| places.get_mut(&at)) {
                    steps.retain(|(of, ..)| *of != delta);
                }
                self.unavailable.insert(delta, why);
            }
            // No image can hold any text of some place: its name has none.
            if names.values().all(|places| places.values().all(|steps| !steps.is_empty())) {
                return Ok(Texts { steps: taken, names: names.into_keys().collect() });
            }
        }
    }

    /// The units that write these texts, one for each place. If a refuted name has none,
    /// it takes the step that it has without the option in the same image, and all is one
    /// unit: an image with a part of it can have an error that is at no name, and then
    /// nothing would lead to the rest. None if `others` have a step, which go before those
    /// of kept names, or if no image can hold all of it.
    pub(super) fn propose_texts(
        &mut self,
        m: &Measured,
        texts: Texts,
        others: bool,
    ) -> Result<Vec<Unit>> {
        m.frame.restore(self.p);
        // The next image is not that of the last choice of the groups.
        self.read_trial();
        let beside = self.choices(m, &texts.names)?;
        let beside: Vec<_> = beside.into_iter().filter(|steps| !steps.is_empty()).collect();
        let alone = beside.is_empty();
        if !alone && others {
            return Ok(Vec::new());
        }
        let (taken, left) = self.fit_choices(m, &texts.steps, beside)?;
        if !left.is_empty() {
            self.without_texts(texts.steps.into_iter().map(|(_, at, _)| at));
            return Ok(Vec::new());
        }
        for (_, at, rung) in &texts.steps {
            self.given(at, rung, true);
        }
        let units = texts.steps.iter().map(|(delta, at, _)| m.unit(delta.clone(), at));
        if alone {
            return Ok(units.collect());
        }
        let mut whole = self.choice(m, taken);
        units.for_each(|unit| late::add(&mut whole, unit));
        self.late.beside = true;
        Ok(vec![whole])
    }

    /// Notes that these places get no text because of another one.
    fn without_texts(&mut self, places: impl IntoIterator<Item = Site>) {
        for at in places {
            self.front_end.places.entry(at).or_default().partial = true;
        }
    }

    /// Notes that a text was tried at its place: an image is asked for with it, or none can
    /// hold it.
    fn given(&mut self, at: &Site, rung: &Rung, proposed: bool) {
        if let Some(place) = self.front_end.places.get_mut(at) {
            let given = place.left.iter().find(|text| text.rung == *rung).cloned();
            place.given.extend(given.map(|text| Text { proposed, ..text }));
        }
    }
}

/// A text for each refuted place of some names.
#[derive(Default)]
pub(super) struct Texts {
    pub steps: Vec<Step>,
    names: BTreeSet<Digest>,
}

/// The texts that are left for the refuted places of each name. A name is the entity that
/// its places have to bind, as in the groups of the other spellings (`late`).
type Names = BTreeMap<Digest, BTreeMap<Site, VecDeque<Step>>>;

/// Leaves only the names that have a text at each place: a kept name is written by the
/// front end at all of its refuted places or at none, since an image with some of them
/// can have an error that is at no name, which nothing cures. The places of those that
/// had some.
fn whole_names(names: &mut Names) -> Vec<Site> {
    let mut partial = Vec::new();
    names.retain(|_, places| {
        let without = places.values().filter(|steps| steps.is_empty()).count();
        if 0 < without && without < places.len() {
            partial.extend(places.keys().cloned());
        }
        without == 0
    });
    partial
}

/// The texts that are left for a place, at most [`TRIES`] with those that it had.
fn next_texts(
    ladders: &Ladders,
    image: &Overlay,
    answers: Option<&Answers>,
    at: &Site,
    base: &[u8],
    place: &mut Place,
) -> std::result::Result<Vec<Text>, &'static str> {
    let l = ladders.sites.get(at).filter(|l| l.unit.is_none());
    let l = l.filter(|_| !ladders.dropped.contains_key(at)).ok_or("not_at_base")?;
    if *l.chosen() == Rung::Base {
        let texts = common(answers.ok_or("no_list")?)?.into_iter().map(|of| {
            let bytes = replaced(image, at, base, &of).ok_or("no_range")?;
            let rung = Rung::replace(vec![Piece::Literal(bytes)]);
            Ok(Text { rung, said: of.said, proposed: false })
        });
        place.left = texts.collect::<std::result::Result<_, &str>>()?;
    } else if place.given.iter().all(|text| text.rung != *l.chosen()) {
        return Err("not_at_base");
    }
    let given = &place.given;
    let same = Rung::replace(vec![Piece::Literal(base.to_vec())]);
    let new = |text: &Text| text.rung != same && given.iter().all(|one| one.rung != text.rung);
    place.left.retain(new);
    if place.left.is_empty() {
        return Err("no_common");
    }
    let more = TRIES.saturating_sub(given.len());
    if more == 0 { Err("tries") } else { Ok(place.left.iter().take(more).cloned().collect()) }
}

/// The bytes of a site with a text over its range, which `image` has as they were.
fn replaced(image: &Overlay, at: &Site, base: &[u8], of: &Offered) -> Option<Vec<u8>> {
    let Site::Range(site) = at else { return None };
    let kept = image.files.get(image.find(&site.path)?)?.kept_post_range(site.lo, site.hi)?;
    let (lo, hi) = of.range;
    if lo < kept.0 || hi > kept.1 {
        return None;
    }
    let within = |offset| {
        let before = blame::before(image, &site.path, offset);
        usize::try_from(before.checked_sub(site.lo)?).ok()
    };
    let (front, back) = (base.get(..within(lo)?)?, base.get(within(hi)?..)?);
    Some([front, &written(&of.text), back].concat())
}

#[cfg(test)]
mod tests;
