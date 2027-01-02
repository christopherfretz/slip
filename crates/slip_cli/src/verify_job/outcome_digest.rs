//! The front end's outcome digest of a migration's reader (WP-953): the source
//! under the name map of the plan that is judged, the image under none, and what
//! the front end says of the two. It changes neither the verdict nor its
//! records; the coordinator decides what it is asked for.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

use slip_digest::{ReadOnly, ReadOnlyFiles, map::with_input};
use slip_exec::store::Store;
use slip_exec::worker::Job;
use slip_kiln::{ParseOptions, Unit};
use slip_model::migrate::MigrateRule;
use slip_model::outcome_digest::OutcomeDigest;
use slip_model::{Counter, Phase, Shard, Status};
use slip_refactor::relocate::requalify::{NoMove, ReaderOutcome, with_judged_move};

use super::{Params, Side, first_difference, read_pre, show_path, source_options};

/// What the reason of a digest that panicked starts with.
pub(crate) const PANICKED: &str = "panicked: ";

/// The outcome of one parse, or why there is none.
type Outcome = Result<ReaderOutcome, NoMove>;

/// The two outcomes of a job that is asked for them. Each is taken where its
/// parse is alive, and is plain data after that.
pub(super) struct Sides<'a> {
    params: &'a Params,
    rule: &'a MigrateRule,
    /// The judge parses both sides with ladders.
    ladder: bool,
    dropped: Mutex<BTreeMap<String, u64>>,
    image: Mutex<Option<Outcome>>,
    source: Mutex<Option<Outcome>>,
}

fn put(at: &Mutex<Option<Outcome>>, outcome: Outcome) {
    *at.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
}

fn take(at: &Mutex<Option<Outcome>>) -> Option<Outcome> {
    at.lock().unwrap_or_else(PoisonError::into_inner).take()
}

impl<'a> Sides<'a> {
    /// `None` for a job that is not asked. Only the judge of a migration asks,
    /// and it says the rule.
    pub fn asked(params: &'a Params, ladder: bool) -> Option<Self> {
        let rule = params.moved.as_ref().filter(|_| params.outcome_digest)?;
        Some(Self {
            params,
            rule,
            ladder,
            dropped: Mutex::default(),
            image: Mutex::default(),
            source: Mutex::default(),
        })
    }

    /// The front end digests the pragmas in their order, which it records with
    /// the declaration extents. So both parses need them, or neither. The table of the
    /// literals that builtin macros made tells a place from a stringized text (WP-982).
    pub fn recording(asked: Option<&Self>, options: &mut ParseOptions<'_>) {
        options.decl_extents_only |= asked.is_some();
        options.builtin_literals |= asked.is_some();
    }

    /// The image's, from its last parse, with errors or without. It is the last
    /// that a callback asks of the parse ([`caught`]).
    pub fn take_image(asked: Option<&Self>, unit: &Unit<'_>) {
        let Some(sides) = asked else { return };
        let outcome = caught(|| ReaderOutcome::plain(unit));
        let live = |outcome: Option<_>| outcome.ok_or_else(|| "it has no live parse".to_owned());
        put(&sides.image, outcome.and_then(live).map_err(NoMove::from));
    }

    /// The source's, from the parse that a comparison needs anyway, and the last
    /// that is asked of it. A kept parse cannot give it, and leaves it to
    /// [`Self::record`].
    pub fn take_source(&self, unit: &Unit<'_>, subject: &dyn Fn(&[u8]) -> Vec<u8>) {
        let taken = with_input(unit, subject, |input| {
            let params = self.params;
            let files = ReadOnlyFiles::new(params.declared.files(), input.sm, input.subject_path);
            let files = ReadOnly::files(&files);
            let mut dropped = self.dropped.lock().unwrap_or_else(PoisonError::into_inner);
            dropped.clear();
            let kept = params.declared.kept();
            with_judged_move(unit, input, self.rule, kept, files, &mut dropped, |map| {
                caught(|| ReaderOutcome::moved(unit, map))
            })
        });
        let taken = taken.map_err(NoMove::from).and_then(|taken| taken);
        match taken.and_then(|taken| taken.map_err(NoMove::from)) {
            Ok(Some(outcome)) => put(&self.source, Ok(outcome)),
            Ok(None) => {}
            Err(why) => put(&self.source, Err(why)),
        }
    }

    /// What the front end says of the reader. It parses the source if no parse
    /// of this job gave its outcome. The parse of the image is over by then. With it is
    /// whether its `spelled_text` has no place in it ([`ReaderOutcome::tells_places`]).
    pub fn record(&self, store: &Store, job: &Job, image: &Shard) -> Option<(OutcomeDigest, bool)> {
        if image.outcome.status == Status::Failed {
            return None;
        }
        let status = image.outcome.status;
        let gone = || format!("the image is {} and gave no unit", status.name());
        let after = match take(&self.image).unwrap_or_else(|| Err(gone().into())) {
            // An outcome of a unit that is not used otherwise either.
            Ok(outcome) => match outcome.no_rows() {
                Some(why) => Err(why.into()),
                None if status != Status::Ok => Err(gone().into()),
                None => Ok(outcome),
            },
            other => other,
        };
        let after = match after {
            Ok(outcome) => outcome,
            Err(why) => return Some((unknown("image", why), false)),
        };
        let before = take(&self.source).unwrap_or_else(|| self.parse_source(store, job));
        Some(match before {
            Ok(before) => (before.compare(&after), before.tells_places(&after)),
            Err(why) => (unknown("source", why), false),
        })
    }

    /// Attach the measurement only after any fallback source parse.
    pub fn record_counts(self, shard: &mut Shard) {
        let dropped = self.dropped.into_inner().unwrap_or_else(PoisonError::into_inner);
        for (kind, value) in dropped {
            shard.counters.push(Counter {
                name: format!("map_entries_dropped_not_at_namespace_scope.{kind}"),
                value,
            });
        }
    }

    fn parse_source(&self, store: &Store, job: &Job) -> Outcome {
        let params = self.params;
        let pre = read_pre(store, job, params.pre)?.ok_or("no map shard")?;
        let entries: Vec<_> =
            pre.buffers.iter().map(|(path, bytes)| (path.as_slice(), Arc::clone(bytes))).collect();
        let mut options = source_options(Some(self), &params.declared, &[], self.ladder)?;
        options.overlay = &entries;
        let (shard, taken) = params.image.parse_unit(
            &job.observer,
            Side::Pre,
            Phase::Map,
            params.pre,
            options,
            None,
            |unit, subject| {
                if unit.errors() != 0 {
                    // It says so, and has no rows.
                    return ReaderOutcome::plain(unit).ok_or("no live parse".into());
                }
                self.take_source(unit, subject);
                take(&self.source).unwrap_or_else(|| Err("no live parse".into()))
            },
        )?;
        let status = shard.outcome.status.name();
        let outcome =
            taken.unwrap_or_else(|| Err(format!("it is {status} and gave no unit").into()))?;
        let [now, then] =
            [&shard, &pre.shard].map(|shard| shard.inputs.as_deref().unwrap_or_default());
        match first_difference(now, then) {
            Some(path) => Err(format!("{} changed since the map phase", show_path(path)).into()),
            None => Ok(outcome),
        }
    }
}

/// What `ask` gives, or the message of its panic. The front end does not promise
/// yet that a digest never panics on valid code, and one that does is a unit that
/// is not known. A panic can leave the parse half changed, so nothing may be asked
/// of it after this call.
fn caught<R>(ask: impl FnOnce() -> R) -> Result<R, String> {
    catch_unwind(AssertUnwindSafe(ask))
        .map_err(|payload| format!("{PANICKED}{}", super::super::payload_text(&*payload)))
}

/// The digest of a reader that has no outcome of a side.
fn unknown(side: &str, why: NoMove) -> OutcomeDigest {
    OutcomeDigest::refused(&of_side(side, why.why), why.declarations)
}

/// The same words of both sides for a panic, as one defect can be in both.
fn of_side(side: &str, why: String) -> String {
    if why.starts_with(PANICKED) { why } else { format!("{side}: {why}") }
}

#[cfg(test)]
mod tests;
