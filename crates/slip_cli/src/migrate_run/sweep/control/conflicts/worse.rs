//! WP-1110 and WP-1157 (`spec/landed/migrate/`). What the rounds of steps did that made readers
//! worse: those that the search kept, and the one on which it ended.
use super::*;

/// The field of the list, of the control's report and of the summary.
pub(in super::super) const GOT_WORSE: &str = "got_worse";
/// How many readers a round names, and how many steps of each.
const LISTED: usize = 50;
/// How many steps of a reader the text has.
const IN_WORDS: usize = 5;

/// A trial of several steps that made readers worse.
pub(in super::super) struct Round {
    /// The number of its judgment, if the search went on from its image. None for the round
    /// that ended the search on the image before it.
    kept: Option<u64>,
    worse: BTreeSet<Digest>,
    gained: usize,
    /// How many steps it has.
    of: usize,
    /// What they write, in the order of their places.
    steps: BTreeMap<Site, Rung>,
}

/// All of them in one search.
pub(in super::super) struct Worse {
    /// In the order of the search.
    pub kept: Vec<Round>,
    /// The one of [`protocol::Stop::ReadersWorse`].
    pub last: Option<Round>,
}

impl Round {
    pub fn of(
        trial: &protocol::Trial,
        steps: &BTreeMap<Delta, (Site, Rung)>,
        kept: Option<u64>,
    ) -> Self {
        let written = trial.units.iter().flatten().filter_map(|delta| steps.get(delta));
        Self {
            kept,
            worse: trial.regressed.iter().copied().map(Digest).collect(),
            gained: trial.improved.len(),
            of: trial.units.len(),
            steps: written.cloned().collect(),
        }
    }

    /// The last trial of a search that ends with [`protocol::Stop::ReadersWorse`].
    pub fn last<I>(
        result: &protocol::Outcome<I, Measured>,
        steps: &BTreeMap<Delta, (Site, Rung)>,
    ) -> Option<Self> {
        if result.forward_stop != protocol::Stop::ReadersWorse.as_str() {
            return None;
        }
        Some(Self::of(result.generations.last()?.trials.last()?, steps, None))
    }

    /// For the log of the run.
    pub fn note(&self) -> String {
        let (worse, gained, of) = (self.worse.len(), self.gained, self.of);
        let then = match self.kept {
            Some(number) => format!("goes on from the image of judgment {number}"),
            None => "ends on the image before".into(),
        };
        format!("readers worse: {worse}, gained {gained}, round of {of} steps, {then}")
    }

    fn counts(&self) -> Vec<(&'static str, Value)> {
        vec![
            ("gained", json_u64(self.gained as u64)),
            ("readers", json_u64(self.worse.len() as u64)),
            ("steps_of_round", json_u64(self.of as u64)),
        ]
    }
}

impl Judged<'_> {
    /// The field of these rounds, if there is one. `held` are the readers that the image of the
    /// list is refused for. A kept round names those of its worse readers that are among them and
    /// that no later kept round made worse again.
    pub fn got_worse(&self, rounds: &Worse, held: &protocol::Readers) -> Option<(String, Value)> {
        if rounds.kept.is_empty() && rounds.last.is_none() {
            return None;
        }
        let mut texts = Texts { basis: self.basis, image: self.image.0, read: BTreeMap::new() };
        let mut left: BTreeSet<_> = held.iter().copied().map(Digest).collect();
        let mut kept = Vec::new();
        for round in rounds.kept.iter().rev() {
            let still: BTreeSet<_> = round.worse.intersection(&left).copied().collect();
            left.retain(|id| !still.contains(id));
            let mut fields = vec![("judgment", round.kept.map_or(Value::Null, json_u64))];
            fields.extend(round.counts());
            fields.push(("still_refused", json_u64(still.len() as u64)));
            fields.push(("each", self.each(round, &still, &mut texts)));
            kept.push(json_obj(fields));
        }
        kept.reverse();
        let mut fields = vec![("kept", Value::Bool(rounds.last.is_none()))];
        if let Some(round) = &rounds.last {
            fields.extend(round.counts());
            fields.push(("each", self.each(round, &round.worse, &mut texts)));
        }
        if !kept.is_empty() {
            fields.push(("rounds", Value::Array(kept)));
        }
        Some((GOT_WORSE.into(), json_obj(fields)))
    }

    /// These readers of `round` by name, each with the steps in what it read before the run. A
    /// step in no such file did not reach the reader.
    fn each(&self, round: &Round, readers: &BTreeSet<Digest>, texts: &mut Texts<'_>) -> Value {
        let mut readers: Vec<_> = readers.iter().map(|id| (self.main(id), *id)).collect();
        readers.sort();
        readers.truncate(LISTED);
        let mut each = Vec::new();
        for (main, id) in readers {
            let track = self.basis.tracks.iter().find(|track| track.observer == id);
            let read = |at: &Site| track.is_some_and(|t| t.inputs.contains(coordinates(at).0));
            let steps: Vec<_> = round.steps.iter().filter(|(at, _)| read(at)).collect();
            let listed = steps.iter().take(LISTED).map(|(at, rung)| {
                let (path, lo, ..) = coordinates(at);
                let at_step = self.at(path, lo);
                json_obj(vec![
                    ("place", place(Some(&at_step), None, &self.root, texts)),
                    ("spelling", Value::Str(written(at, texts.spelling(at, rung)))),
                ])
            });
            let listed = listed.collect();
            each.push(json_obj(vec![
                ("reader", Value::Str(main)),
                ("count", json_u64(steps.len() as u64)),
                ("steps", Value::Array(listed)),
            ]));
        }
        Value::Array(each)
    }
}

/// The text of a step. An insertion is without the blanks around it and its `;`.
fn written(at: &Site, text: Option<String>) -> String {
    let text = text.unwrap_or_else(|| "?".into());
    match at {
        Site::Range(_) => text,
        Site::Insert(_) => text.trim().trim_end_matches(';').into(),
    }
}

/// The field in words: for each round a line for it, and one for each reader that it names.
pub(super) fn lines(list: &Value) -> Vec<String> {
    let Some(of) = list.get(GOT_WORSE) else { return Vec::new() };
    let mut out = Vec::new();
    for round in of.get("rounds").and_then(Value::as_array).unwrap_or_default() {
        let end = format!(
            " at judgment {}; the search went on from its image, and {} of them are refused at the \
             end",
            word(round, "judgment"),
            word(round, "still_refused")
        );
        in_words(round, &end, &mut out);
    }
    if of.get("kept").and_then(Value::as_bool) == Some(false) {
        in_words(of, "; the list is of the image before it", &mut out);
    }
    out
}

fn in_words(of: &Value, end: &str, out: &mut Vec<String>) {
    out.push(format!(
        "got worse: {} reader(s), and {} gained, by a round of {} step(s){end}",
        word(of, "readers"),
        word(of, "gained"),
        word(of, "steps_of_round"),
    ));
    for reader in of.get("each").and_then(Value::as_array).unwrap_or_default() {
        let steps = reader.get("steps").and_then(Value::as_array).unwrap_or_default();
        let said = steps.iter().take(IN_WORDS).map(|step| {
            let at = step.get("place").map(at_text).unwrap_or_default();
            // A step can take back what an earlier one inserted.
            match word(step, "spelling").as_str() {
                "" => format!("{at} nothing"),
                text => format!("{at} `{text}`"),
            }
        });
        let mut said: Vec<_> = said.collect();
        let count = reader.get("count").and_then(Value::as_u64).unwrap_or_default();
        let more = count.saturating_sub(said.len() as u64);
        said.extend((more > 0).then(|| format!("and {more} more")));
        let steps = if said.is_empty() { String::new() } else { format!(": {}", said.join(", ")) };
        out.push(format!("  {}, {count} step(s) in what it read{steps}", word(reader, "reader")));
    }
}
