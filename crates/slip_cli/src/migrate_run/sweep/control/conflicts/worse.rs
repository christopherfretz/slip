//! WP-1110 (`spec/landed/migrate/WP-1110.md`). What the round of steps did on which the
//! search ended because it made readers worse.
use super::*;

/// The field of the list, of the control's report and of the summary.
pub(in super::super) const GOT_WORSE: &str = "got_worse";
/// How many readers it names, and how many steps of each.
const LISTED: usize = 50;
/// How many steps of a reader the text has.
const IN_WORDS: usize = 5;

/// The last trial of a search that ends with [`protocol::Stop::ReadersWorse`].
pub(in super::super) struct Round {
    /// The search ended on its image.
    kept: bool,
    worse: BTreeSet<Digest>,
    gained: usize,
    /// How many steps it has.
    of: usize,
    /// What they write, in the order of their places.
    steps: BTreeMap<Site, Rung>,
}

impl Round {
    pub fn last<I>(
        result: &protocol::Outcome<I, Measured>,
        steps: &BTreeMap<Delta, (Site, Rung)>,
    ) -> Option<Self> {
        if result.forward_stop != protocol::Stop::ReadersWorse.as_str() {
            return None;
        }
        let trial = result.generations.last()?.trials.last()?;
        let written = trial.units.iter().flatten().filter_map(|delta| steps.get(delta));
        Some(Self {
            kept: trial.declined.is_none(),
            worse: trial.regressed.iter().copied().map(Digest).collect(),
            gained: trial.improved.len(),
            of: trial.units.len(),
            steps: written.cloned().collect(),
        })
    }

    /// For the log of the run.
    pub fn note(&self) -> String {
        format!(
            "readers worse: {}, gained {}, round of {} steps, ends on {}",
            self.worse.len(),
            self.gained,
            self.of,
            if self.kept { "the round's image" } else { "the image before" }
        )
    }
}

impl Judged<'_> {
    /// The field of `round`: its worse readers by name, each with the steps in what it read
    /// before the run. A step in no such file did not reach the reader.
    pub fn got_worse(&self, round: &Round) -> (String, Value) {
        let mut texts = Texts { basis: self.basis, image: self.image.0, read: BTreeMap::new() };
        let mut readers: Vec<_> = round.worse.iter().map(|id| (self.main(id), *id)).collect();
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
                    ("place", place(Some(&at_step), None, &self.root, &mut texts)),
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
        let field = json_obj(vec![
            ("kept", Value::Bool(round.kept)),
            ("gained", json_u64(round.gained as u64)),
            ("readers", json_u64(round.worse.len() as u64)),
            ("steps_of_round", json_u64(round.of as u64)),
            ("each", Value::Array(each)),
        ]);
        (GOT_WORSE.into(), field)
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

/// The field in words: a line for it, and one for each reader that it names.
pub(super) fn lines(list: &Value) -> Vec<String> {
    let Some(of) = list.get(GOT_WORSE) else { return Vec::new() };
    let kept = of.get("kept").and_then(Value::as_bool) == Some(true);
    let mut out = vec![format!(
        "got worse: {} reader(s), and {} gained, by a round of {} step(s); the list is of {}",
        word(of, "readers"),
        word(of, "gained"),
        word(of, "steps_of_round"),
        if kept { "the round's image" } else { "the image before it" }
    )];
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
    out
}
