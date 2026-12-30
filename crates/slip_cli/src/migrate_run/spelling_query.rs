//! `migrate run --spelling-query ask` (WP-985, `spec/landed/migrate/WP-985.md`):
//! how often the front end was asked for the spellings of a refuted name, and
//! what it said, over every reader of every image that the run judged. Nothing
//! reads these counts. With `use` the judged control proposes what the lists have
//! (WP-987), and its counts are here too.

use std::collections::{BTreeMap, BTreeSet};

use slip_exec::store::Store;
use slip_model::json::Value;
use slip_model::spelling_answers::{
    Answer, Calibration, Decided, Glue, NotAsked, RefutedName, SpellingAnswers, Word,
};
use slip_model::{Digest, Observer, Phase, Shard};

use slip_reduce::ladder::Site;

use super::{json_obj, json_u64};
use crate::args::SpellingQuery;

/// The counts of one kind of image.
#[derive(Debug, Default)]
struct Counts {
    answered: u64,
    refused: BTreeMap<&'static str, u64>,
    /// Asked, with no answer: the query panicked.
    failed: u64,
    not_asked: BTreeMap<&'static str, u64>,
    calibration: BTreeMap<&'static str, u64>,
    /// Lists with a candidate that binds and does not glue to the text around it.
    binds: u64,
    /// Those of them whose first candidate is one.
    binds_first: u64,
    in_macro_argument: u64,
    selection_at_instantiation: u64,
}

impl Counts {
    fn add(&mut self, name: &RefutedName) {
        let list = match &name.answer {
            Answer::NotAsked(why) => {
                *self.not_asked.entry(why.word()).or_default() += 1;
                return;
            }
            Answer::Refused(refusal) => {
                *self.refused.entry(refusal.word.word()).or_default() += 1;
                return;
            }
            Answer::Failed(_) => {
                self.failed += 1;
                return;
            }
            Answer::Listed(list) => list,
        };
        self.answered += 1;
        *self.calibration.entry(list.site.calibration.word()).or_default() += 1;
        let mut binds =
            list.candidates.iter().map(|c| c.decided == Decided::Binds && c.glues != Glue::Yes);
        let first = binds.next().unwrap_or_default();
        self.binds += u64::from(first || binds.any(|binds| binds));
        self.binds_first += u64::from(first);
        self.in_macro_argument += u64::from(list.site.in_macro_argument);
        self.selection_at_instantiation += u64::from(list.site.selection_at_instantiation);
    }

    fn merge(&mut self, of: &Counts) {
        for (to, from) in [
            (&mut self.refused, &of.refused),
            (&mut self.not_asked, &of.not_asked),
            (&mut self.calibration, &of.calibration),
        ] {
            for (word, n) in from {
                *to.entry(word).or_default() += n;
            }
        }
        for (to, from) in [
            (&mut self.answered, of.answered),
            (&mut self.failed, of.failed),
            (&mut self.binds, of.binds),
            (&mut self.binds_first, of.binds_first),
            (&mut self.in_macro_argument, of.in_macro_argument),
            (&mut self.selection_at_instantiation, of.selection_at_instantiation),
        ] {
            *to += from;
        }
    }

    fn fields(&self) -> Vec<(&'static str, Value)> {
        let refused = self.refused.values().sum::<u64>();
        // A short list has all of its words, also those that no name has.
        let all = |words: Vec<&'static str>, of: &BTreeMap<&'static str, u64>| {
            let count = |word| (word, json_u64(of.get(word).copied().unwrap_or_default()));
            json_obj(words.into_iter().map(count).collect())
        };
        let words = self.refused.iter().map(|(word, n)| (*word, json_u64(*n))).collect();
        vec![
            ("asked", json_u64(self.answered + refused + self.failed)),
            ("answered", json_u64(self.answered)),
            ("refused", json_u64(refused)),
            ("refused_by_word", json_obj(words)),
            ("failed", json_u64(self.failed)),
            ("not_asked", all(NotAsked::ALL.iter().map(|w| w.word()).collect(), &self.not_asked)),
            (
                "calibration",
                all(Calibration::ALL.iter().map(|w| w.word()).collect(), &self.calibration),
            ),
            ("with_binding_candidate", json_u64(self.binds)),
            ("with_binding_candidate_first", json_u64(self.binds_first)),
            ("in_macro_argument", json_u64(self.in_macro_argument)),
            ("selection_at_instantiation", json_u64(self.selection_at_instantiation)),
        ]
    }
}

/// The counts of a run.
#[derive(Debug, Default)]
pub(super) struct Said {
    clean: Counts,
    diagnosed: Counts,
    /// Readers' images that were asked, and those of them with no answers: they
    /// gave no unit, or the check of a diagnosed one panicked.
    images: u64,
    images_failed: u64,
    /// Obligations of diagnosed images that no name answers
    /// (`SpellingAnswers::unanswered`).
    unanswered: u64,
    /// Names of section 26 that only the comparison of a macro's expansions
    /// refutes. It runs after the parse, so they are not asked.
    expansions: u64,
    /// What the judged control made of the lists (WP-987).
    pub uses: Uses,
}

/// The counts of `--spelling-query use`. A place or a text of two searches of one run
/// is one place, and two texts.
#[derive(Debug, Default)]
pub(super) struct Uses {
    /// The refuted names that the control looked at.
    pub sites: BTreeSet<Site>,
    /// Texts of an image that stand in the last one, which does not refute the name.
    pub accepted: u64,
    /// Those of an image that refutes the name again.
    pub refuted_by_calibration: BTreeMap<&'static str, u64>,
    pub refuted_by_proved: BTreeMap<&'static str, u64>,
    /// Any other one: another failure kept its image from being the last.
    pub unread: u64,
    /// Why a place was given no text at the last look.
    pub fell_back: BTreeMap<Site, &'static str>,
    /// Places of a name that got no text because one of them had none.
    pub partial_name: BTreeSet<Site>,
    /// Refuted names that no site with an offer has.
    pub no_site: BTreeSet<(Vec<u8>, u64)>,
    /// How many `spelling` items of the list have each word. One with two is counted for
    /// each, and one with none as `not_asked`.
    pub gaps_by_word: BTreeMap<String, u64>,
}

impl Uses {
    /// How many places had no text for this reason.
    pub fn fell_back(&self, why: &str) -> u64 {
        let places = match why {
            "no_site" => self.no_site.len(),
            "partial_name" => self.partial_name.len(),
            why => self.fell_back.values().filter(|of| **of == why).count(),
        };
        places as u64
    }

    fn json(&self) -> Value {
        let words = |of: &BTreeMap<&'static str, u64>| {
            json_obj(of.iter().map(|(word, n)| (*word, json_u64(*n))).collect())
        };
        let refuted = self.refuted_by_calibration.values().sum::<u64>();
        let reasons = [
            "no_list",
            "no_usable",
            "no_common",
            "no_range",
            "no_site",
            "not_at_base",
            "tries",
            "judgments",
            "partial_name",
        ];
        let gaps = self.gaps_by_word.iter().map(|(word, n)| (word.clone(), json_u64(*n)));
        json_obj(vec![
            ("sites", json_u64(self.sites.len() as u64)),
            ("proposed", json_u64(self.accepted + refuted + self.unread)),
            ("accepted", json_u64(self.accepted)),
            ("refuted", json_u64(refuted)),
            ("unread", json_u64(self.unread)),
            ("refuted_by_calibration", words(&self.refuted_by_calibration)),
            ("refuted_by_proved", words(&self.refuted_by_proved)),
            (
                "fell_back",
                json_obj(
                    reasons.into_iter().map(|why| (why, json_u64(self.fell_back(why)))).collect(),
                ),
            ),
            ("gaps_by_word", Value::Object(gaps.collect())),
        ])
    }
}

impl Said {
    /// Adds the answers of `readers` for the image that `round` judged. A reader
    /// without a shard, or whose shard has no answers, was not asked.
    pub fn add_round(&mut self, store: &Store, plan: &Digest, round: u64, readers: &[Observer]) {
        for reader in readers {
            let Ok(Some(bytes)) = store.read_shard(plan, Phase::Verify, round, &reader.id) else {
                continue;
            };
            if let Ok(shard) = Shard::from_bytes(&bytes)
                && let Some(answers) = &shard.spelling_answers
            {
                self.add(answers);
                let refuted = shard.spellings.iter().flat_map(|s| &s.failed);
                let unasked = refuted.filter(|failed| {
                    answers.names.binary_search_by_key(&failed.index, |n| n.index).is_err()
                });
                self.expansions += unasked.count() as u64;
            }
        }
    }

    fn add(&mut self, answers: &SpellingAnswers) {
        self.images += 1;
        self.images_failed += u64::from(!answers.failed.is_empty());
        self.unanswered += answers.unanswered;
        for name in &answers.names {
            let of = if name.diagnosed { &mut self.diagnosed } else { &mut self.clean };
            of.add(name);
        }
    }

    /// `spelling_query` of the summary: every count over all images, and then
    /// apart for the clean and the diagnosed ones. With `use` also what came of them.
    pub fn json(&self, with: SpellingQuery) -> Value {
        let mut all = Counts::default();
        all.merge(&self.clean);
        all.merge(&self.diagnosed);
        let mut fields = all.fields();
        fields.push(("in_a_clean_image", json_obj(self.clean.fields())));
        fields.push(("in_a_diagnosed_image", json_obj(self.diagnosed.fields())));
        fields.push(("images", json_u64(self.images)));
        fields.push(("images_failed", json_u64(self.images_failed)));
        fields.push(("unanswered_in_a_diagnosed_image", json_u64(self.unanswered)));
        fields.push(("refuted_by_macro_expansions", json_u64(self.expansions)));
        fields.extend(with.uses().then(|| ("use", self.uses.json())));
        json_obj(fields)
    }
}

#[cfg(test)]
mod tests;
