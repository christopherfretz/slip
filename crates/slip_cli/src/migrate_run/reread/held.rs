//! WP-1048, `spec/landed/migrate/WP-1048.md`: what the readers answered is held, and
//! the questions of several images are asked at once.
//!
//! An answer depends on the reader, the bytes that it reads, the movement and the
//! sites, and on nothing else of an image: a reader reads the files as they were
//! before the edits. So these four are the key.
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::rc::Rc;

use slip_model::hash::tagged_digest;
use slip_model::migrate::MigrateRule;
use slip_model::wire::Encoder;
use slip_model::{Digest, Observer, Phase, Shard};
use slip_refactor::relocate::requalify::recheck::DefinitionSite;

use super::super::judge::Basis;
use super::super::judge_sites::Wanted;
use super::{Answer, Part, Read, decode_read, encode_keys, encode_sites, inputs_id, run};
use crate::commands::{Failure, Result};

/// How many movements are held beside those of the largest call.
const MOVEMENTS: usize = 8;

/// What one image asks: the units that move in it, and the readers with their sites.
pub(in super::super) struct Question<'a> {
    pub live: BTreeSet<Digest>,
    pub wanted: Wanted<'a>,
}

/// One reader's part of a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    reader: Digest,
    /// Of what its map read. Without a map nothing is held of it.
    inputs: Option<Digest>,
    movement: Digest,
    sites: Digest,
}

/// The answers to one question, by reader.
pub(in super::super) struct Answered(BTreeMap<Digest, std::result::Result<Rc<[u8]>, String>>);

impl Answered {
    pub fn of(&self, observer: &Observer, sites: &BTreeSet<DefinitionSite>) -> Result<Read> {
        let bytes = self.0[&observer.id].as_ref().map_err(|why| Failure::Input(why.clone()))?;
        decode_read(bytes, sites).map_err(|e| Failure::Input(format!("a held answer: {e}")))
    }
}

/// What the map of each reader read ([`inputs_id`]), if it said.
type MapInputs = BTreeMap<Digest, Option<Digest>>;

/// The answers of the movements that were asked for last.
#[derive(Default)]
pub(in super::super) struct Held {
    /// The plan and the round of `inputs`.
    map: Option<(Digest, u64)>,
    inputs: MapInputs,
    answers: BTreeMap<Key, Rc<[u8]>>,
    /// Each different answer once.
    bodies: BTreeSet<Rc<[u8]>>,
    /// The movements of `answers`. What was asked for last is last.
    movements: Vec<Digest>,
    /// The most movements that one call asked for.
    largest: usize,
}

type Reads = Vec<std::result::Result<Answer, String>>;

fn keys_id(keys: &BTreeSet<Digest>) -> Digest {
    let mut e = Encoder::new();
    encode_keys(&mut e, keys);
    tagged_digest("slip.reread.movement.v1", e.as_bytes())
}

impl Held {
    /// The parts of `question` in the order of its readers. `inputs` has each reader's.
    fn keys(inputs: &MapInputs, question: &Question<'_>) -> Vec<Key> {
        let movement = keys_id(&question.live);
        let key = |(observer, sites): &(&Observer, BTreeSet<DefinitionSite>)| Key {
            reader: observer.id,
            inputs: inputs.get(&observer.id).copied().flatten(),
            movement,
            sites: tagged_digest("slip.reread.sites.v1", &encode_sites(sites)),
        };
        question.wanted.asked.iter().map(key).collect()
    }

    /// Looks up what the map read for each reader of `questions`.
    fn know(&mut self, basis: &Basis<'_>, questions: &[Question<'_>]) {
        let map = (basis.plan_id, basis.round);
        if self.map != Some(map) {
            self.map = Some(map);
            self.inputs.clear();
        }
        for (observer, _) in questions.iter().flat_map(|q| &q.wanted.asked) {
            self.inputs.entry(observer.id).or_insert_with(|| {
                // A shard that cannot be read is for the reader to say.
                let bytes = basis.store.read_shard(&map.0, Phase::Map, map.1, &observer.id);
                let shard = Shard::from_bytes(&bytes.ok()??).ok()?;
                shard.inputs.as_deref().map(inputs_id)
            });
        }
    }

    /// Whether `question` needs no reader.
    pub fn has(&mut self, basis: &Basis<'_>, question: &Question<'_>) -> bool {
        self.know(basis, std::slice::from_ref(question));
        Self::keys(&self.inputs, question).iter().all(|key| self.answers.contains_key(key))
    }

    /// The answers to each question. `read` gets the movements and every reader with
    /// a part that is not held, once and in the order of `selected`, and gives what
    /// each of them answers. It is not called if there is none.
    fn ask<'o>(
        &mut self,
        selected: &'o [Observer],
        inputs: &MapInputs,
        questions: &[Question<'_>],
        read: impl FnOnce(Vec<BTreeSet<Digest>>, &[(&'o Observer, Vec<Part>)]) -> Result<Reads>,
    ) -> Result<Vec<Answered>> {
        let keys: Vec<_> = questions.iter().map(|q| Self::keys(inputs, q)).collect();
        let mut movements = Vec::new();
        let mut numbers = BTreeMap::new();
        let mut found = BTreeMap::new();
        let mut open = BTreeMap::<_, Vec<(Key, Part)>>::new();
        let mut seen = BTreeSet::new();
        for (question, keys) in questions.iter().zip(&keys) {
            for (key, (_, sites)) in keys.iter().zip(&question.wanted.asked) {
                if !seen.insert(*key) {
                    continue;
                }
                if let Some(answer) = self.answers.get(key) {
                    found.insert(*key, Ok(Rc::clone(answer)));
                    continue;
                }
                let number = *numbers.entry(key.movement).or_insert_with(|| {
                    movements.push(question.live.clone());
                    movements.len() - 1
                });
                open.entry(key.reader).or_default().push((*key, (number, sites.clone())));
            }
        }
        if !open.is_empty() {
            let (mut asked, mut wanted) = (Vec::new(), Vec::new());
            for observer in selected {
                let Some(parts) = open.remove(&observer.id) else { continue };
                let (keys, parts): (Vec<_>, Vec<_>) = parts.into_iter().unzip();
                asked.push((observer, parts));
                wanted.push(keys);
            }
            for (keys, answer) in wanted.into_iter().zip(read(movements, &asked)?) {
                match answer {
                    Err(why) => found.extend(keys.into_iter().map(|key| (key, Err(why.clone())))),
                    Ok(Answer { inputs, parts }) => {
                        for (key, part) in keys.into_iter().zip(parts) {
                            let part = self.share(part);
                            // It answers for the bytes that were read, and no others.
                            if inputs.is_some() && inputs == key.inputs {
                                self.answers.insert(key, Rc::clone(&part));
                            }
                            found.insert(key, Ok(part));
                        }
                    }
                }
            }
        }
        #[cfg(test)]
        if super::fault::loses_held() {
            self.answers.clear();
        }
        let used: BTreeSet<_> = keys.iter().flatten().map(|key| key.movement).collect();
        self.forget(&used);
        let answered = keys.into_iter().map(|keys| {
            Answered(keys.into_iter().map(|key| (key.reader, found[&key].clone())).collect())
        });
        Ok(answered.collect())
    }

    fn share(&mut self, answer: Vec<u8>) -> Rc<[u8]> {
        if let Some(same) = self.bodies.get(answer.as_slice()) {
            return Rc::clone(same);
        }
        let new: Rc<[u8]> = answer.into();
        self.bodies.insert(Rc::clone(&new));
        new
    }

    /// Drops the movements that were not asked for the longest.
    fn forget(&mut self, used: &BTreeSet<Digest>) {
        self.largest = self.largest.max(used.len());
        self.movements.retain(|movement| !used.contains(movement));
        self.movements.extend(used);
        let over = self.movements.len().saturating_sub(self.largest + MOVEMENTS);
        let gone: BTreeSet<_> = self.movements.drain(..over).collect();
        if !gone.is_empty() {
            self.answers.retain(|key, _| !gone.contains(&key.movement));
        }
        self.bodies.retain(|body| Rc::strong_count(body) > 1);
    }
}

/// The answers to each question, in the order of `questions`. Every reader that has
/// to read again for some of them does so once, all in one run of the pool.
pub(in super::super) fn ask(
    basis: &Basis<'_>,
    rule: &MigrateRule,
    held: &mut Held,
    questions: &[Question<'_>],
    err: &mut dyn Write,
) -> Result<Vec<Answered>> {
    let begin = |readers: usize| {
        let of = "definition sets, re-read";
        slip_exec::progress::next(of);
        slip_exec::progress::begin(&format!("{of} #"), readers, "readers");
        slip_exec::progress::note(|| {
            let affected: usize = questions.iter().map(|q| q.wanted.affected).sum();
            let sites: usize = questions.iter().map(|q| q.wanted.sites()).sum();
            let images = match questions.len() {
                1 => String::new(),
                n => format!(" in {n} images"),
            };
            format!(
                "for units that stay{images}: {affected} readers affected, {sites} sites to look up"
            )
        });
    };
    if questions.iter().all(|q| q.wanted.asked.is_empty()) {
        begin(0);
    }
    held.know(basis, questions);
    let inputs = std::mem::take(&mut held.inputs);
    let answered = held.ask(basis.selected, &inputs, questions, |movements, asked| {
        begin(asked.len());
        let answers = run(basis, rule, movements, asked, err)?;
        Ok(asked.iter().map(|(observer, parts)| answers.of(observer, parts, err)).collect())
    });
    held.inputs = inputs;
    answered
}

#[cfg(test)]
mod tests;
