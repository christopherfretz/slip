//! `migrate run --spelling-query ask` (WP-985, `spec/landed/migrate/WP-985.md`):
//! how often the front end was asked for the spellings of a refuted name, and
//! what it said, over every reader of every image that the run judged. Nothing
//! reads these counts, and nothing in the run reads the answers.

use std::collections::BTreeMap;

use slip_exec::store::Store;
use slip_model::json::Value;
use slip_model::spelling_answers::{
    Answer, Calibration, Decided, Glue, NotAsked, RefutedName, SpellingAnswers, Word,
};
use slip_model::{Digest, Observer, Phase, Shard};

use super::{json_obj, json_u64};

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
    /// apart for the clean and the diagnosed ones.
    pub fn json(&self) -> Value {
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
        json_obj(fields)
    }
}

#[cfg(test)]
mod tests;
