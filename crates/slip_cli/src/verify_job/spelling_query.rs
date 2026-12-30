//! What the front end says of the names that a migration's image refutes
//! (WP-985, `spec/landed/migrate/WP-985.md`): it is asked while the parse is
//! alive, and its answers go to the shard as they are. They change neither the
//! verdict nor its records.

use slip_digest::Input;
use slip_digest::spelling::{Refuted, Spelling, WalkInputs, check_and_ask};
use slip_kiln::diagnostics::{Kind, UnitEvidence};
use slip_kiln::spelling_query::panicked;
use slip_kiln::{ParseOptions, Unit};
use slip_model::Status;
use slip_model::formats::clip_message;
use slip_model::spelling_answers::{Answer, NotAsked, RefutedName, SpellingAnswers};
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::{Loaded, Observer, candidate_requirements};

/// What the query needs of the parse, beside what the overlay needs.
pub(super) fn recording(asked: bool, options: &mut ParseOptions<'_>) {
    options.spelling_query |= asked;
    options.pp_record |= asked;
    options.decl_extents_only |= asked;
}

/// The answers of one parse of the image.
#[derive(Default)]
pub(super) struct Answers {
    names: Vec<RefutedName>,
    /// The obligations of a diagnosed image that no recorded name answers, by
    /// index: the file and the bytes of each.
    unanswered: Vec<(u64, Vec<u8>, u32, u32)>,
    failed: String,
}

impl Answers {
    /// `refuted` of a check whose obligations have the numbers `indices`.
    pub fn of(refuted: Vec<Refuted>, indices: &[u64], diagnosed: bool) -> Self {
        let name = |of: Refuted| RefutedName {
            index: indices[of.at],
            found: of.found,
            name: of.found_name,
            diagnosed,
            answer: of.answer,
        };
        Self { names: refuted.into_iter().map(name).collect(), ..Self::default() }
    }

    /// Those of a unit with errors. The spelling check does not run on one
    /// otherwise, and what it says here is used for nothing but this.
    pub fn of_diagnosed(
        unit: &Unit<'_>,
        input: &Input<'_>,
        walk: &WalkInputs<'_>,
        (loaded, observer, ranges): (&Loaded<'_>, &Observer, bool),
    ) -> Self {
        let ask = || {
            let (obligations, mut indices) = loaded.obligations(unit.inputs())?;
            let (heads, head_indices) = loaded.heads(unit.inputs())?;
            let requirements = candidate_requirements(loaded.overlay(), observer.id, &indices)?;
            let (said, _, refuted) =
                check_and_ask(unit, input, walk, &obligations, &heads, &requirements, ranges);
            let unanswered = said.iter().zip(&obligations).zip(&indices);
            let unanswered = unanswered
                .filter(|((said, _), _)| matches!(said, Spelling::NotSeen))
                .map(|((_, ob), index)| (*index, ob.file.clone(), ob.lo, ob.hi))
                .collect();
            indices.extend(head_indices);
            Ok(Self { unanswered, ..Self::of(refuted, &indices, true) })
        };
        let asked = catch_unwind(AssertUnwindSafe(ask));
        let asked: Result<Self, String> = asked.unwrap_or_else(|why| Err(panicked(&*why)));
        asked.unwrap_or_else(Self::failed)
    }

    /// No answers, and why.
    pub fn failed(failed: String) -> Self {
        Self { failed, ..Self::default() }
    }

    /// The section of a shard with `status`, whose parse is over. `errors` are
    /// those of the image: a place of one that no recorded name answers is a
    /// refuted name without a row.
    pub fn section(
        asked: Option<Self>,
        status: Status,
        errors: Option<&UnitEvidence>,
    ) -> Option<SpellingAnswers> {
        if !matches!(status, Status::Ok | Status::Diagnosed) {
            return None;
        }
        let gone = || format!("the image is {} and gave no unit", status.name());
        let of = asked.unwrap_or_else(|| Self::failed(gone()));
        let (mut names, mut unanswered) = (of.names, 0);
        for (index, file, lo, hi) in of.unanswered {
            if errors.is_some_and(|of| has_error(of, &file, lo, hi)) {
                names.push(RefutedName {
                    index,
                    found: None,
                    name: String::new(),
                    diagnosed: true,
                    answer: Answer::NotAsked(NotAsked::NoRow),
                });
            } else {
                unanswered += 1;
            }
        }
        names.sort_by_key(|name| name.index);
        // No text of the front end may make the shard one that no reader takes.
        for name in &mut names {
            name.name = clip_message(&name.name).to_owned();
        }
        let failed = clip_message(&of.failed).to_owned();
        Some(SpellingAnswers { failed, unanswered, names })
    }
}

/// Whether the front end reports an error at a byte of `lo..hi` in `file`.
fn has_error(errors: &UnitEvidence, file: &[u8], lo: u32, hi: u32) -> bool {
    errors.diagnostics.iter().flat_map(|error| &error.sites).any(|site| {
        matches!(site.kind, Kind::Subject | Kind::Caret)
            && site.file.path == file
            && (lo..hi).contains(&site.lo)
    })
}

#[cfg(test)]
mod tests;
