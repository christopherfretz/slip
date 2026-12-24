//! Verify evidence that was lost between a worker and the run. The run must
//! not read the gap as an answer: a refused reader without its diagnostics
//! looks like one that nothing can repair, and an accepted reader without
//! its placement rows looks like one that moved nothing.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

use slip_model::Digest;
use slip_model::json::Value;

use super::{Result, RoundSummary, UnitTrack, json_obj, json_u64, round_to_json, write_round_json};

/// The stop of a run that lost evidence, whatever it decided without it.
pub(super) const STOP: &str = "evidence_incomplete";

/// The verify rounds and readers whose evidence was lost, over a whole run.
/// No later round takes one back: what it left out may decide that round.
#[derive(Default)]
pub(super) struct Lost(BTreeSet<(u64, Digest)>);

impl Lost {
    pub(super) fn add(&mut self, verify_round: u64, readers: BTreeSet<Digest>) {
        self.0.extend(readers.into_iter().map(|reader| (verify_round, reader)));
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn rows<'a>(&'a self, tracks: &'a [UnitTrack]) -> impl Iterator<Item = (u64, Digest, String)> {
        self.0.iter().map(|&(round, reader)| {
            let main = tracks.iter().find(|t| t.observer == reader).map(|t| &t.main_path);
            let main = main.map_or_else(String::new, |p| String::from_utf8_lossy(p).into_owned());
            (round, reader, main)
        })
    }

    /// Replaces every figure of the summary that rests on the evidence, and
    /// names the readers. A null is not a zero.
    pub(super) fn withhold(&self, summary: &mut Value, tracks: &[UnitTrack]) {
        clear(summary, &["policy", "sides", "stayer_census", "adl_reach_lost"]);
        each(summary, "rounds", |round| clear(round, &ROUND));
        each(summary, "passes", |pass| clear(pass, &["movers_gained"]));
        let rows = self.rows(tracks).map(|(round, reader, main)| {
            json_obj(vec![
                ("verify_round", json_u64(round)),
                ("observer", Value::Str(reader.to_string())),
                ("main", Value::Str(main)),
            ])
        });
        let rows = rows.collect();
        if let Value::Object(fields) = summary {
            fields.push(("evidence_lost".into(), Value::Array(rows)));
        }
    }

    pub(super) fn report(&self, tracks: &[UnitTrack], err: &mut dyn Write) {
        for (round, reader, main) in self.rows(tracks) {
            let _ = writeln!(
                err,
                "slip: migrate run: internal error: {STOP}: the evidence of reader {reader} \
                 ({main}) in verify round {round} was lost; the figures of this run are not known"
            );
        }
    }
}

/// Writes the records of all rounds again, without the figures that
/// [`Lost::withhold`] takes out of the summary.
pub(super) fn withhold_rounds(dir: Option<&Path>, rounds: &[RoundSummary]) -> Result<()> {
    for round in rounds {
        let mut doc = round_to_json(round);
        clear(&mut doc, &ROUND);
        write_round_json(dir, round.round, &doc)?;
    }
    Ok(())
}

const ROUND: [&str; 3] = ["movers", "stayers", "attempted"];

fn each(doc: &mut Value, name: &str, change: impl FnMut(&mut Value)) {
    if let Value::Object(fields) = doc
        && let Some((_, Value::Array(rows))) = fields.iter_mut().find(|(k, _)| k == name)
    {
        rows.iter_mut().for_each(change);
    }
}

fn clear(doc: &mut Value, names: &[&str]) {
    if let Value::Object(fields) = doc {
        for (_, value) in fields.iter_mut().filter(|(k, _)| names.contains(&k.as_str())) {
            *value = Value::Null;
        }
    }
}
