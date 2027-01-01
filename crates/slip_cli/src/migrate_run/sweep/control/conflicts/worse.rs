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
    /// What it writes at each place. The two places of one directive are one step.
    steps: BTreeMap<Site, Form>,
}

impl Round {
    pub fn last<I>(
        result: &protocol::Outcome<I, Measured>,
        steps: &BTreeMap<Delta, (Site, Rung)>,
        table: &Physical,
    ) -> Option<Self> {
        if result.forward_stop != protocol::Stop::ReadersWorse.as_str() {
            return None;
        }
        let trial = result.generations.last()?.trials.last()?;
        let written = trial.units.iter().flatten().filter_map(|delta| steps.get(delta));
        let written: BTreeMap<_, _> = written.map(|(at, rung)| (at, rung)).collect();
        let second = |at: &Site| proposals::companion(table, at);
        let seconds: BTreeSet<_> = written.keys().filter_map(|at| second(at)).collect();
        // A companion that the round leaves as it is stands in the image that the search ended on.
        let frame = result.control.as_ref().map(|c| &c.judgment.evidence.frame);
        let form = |at: &Site, rung: &Rung| {
            let more = second(at).and_then(|at| {
                let stands = || frame?.sites.get(&at).map(Ladder::chosen);
                written.get(&at).copied().or_else(stands).cloned()
            });
            (rung.clone(), more.filter(|rung| *rung != Rung::Base))
        };
        let steps = written.iter().filter(|(at, _)| !seconds.contains(**at));
        Some(Self {
            kept: trial.declined.is_none(),
            worse: trial.regressed.iter().copied().map(Digest).collect(),
            gained: trial.improved.len(),
            steps: steps.map(|(at, rung)| ((*at).clone(), form(at, rung))).collect(),
        })
    }

    /// For the log of the run.
    pub fn note(&self) -> String {
        format!(
            "readers worse: {}, gained {}, round of {} steps, ends on {}",
            self.worse.len(),
            self.gained,
            self.steps.len(),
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
            let listed = steps.iter().take(LISTED).map(|(at, form)| {
                let (path, lo, ..) = coordinates(at);
                let at_step = self.at(path, lo);
                json_obj(vec![
                    ("place", place(Some(&at_step), None, &self.root, &mut texts)),
                    ("spelling", Value::Str(texts.form(at, form))),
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
            ("steps_of_round", json_u64(round.steps.len() as u64)),
            ("each", Value::Array(each)),
        ]);
        (GOT_WORSE.into(), field)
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
            format!("{at} `{}`", word(step, "spelling"))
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
