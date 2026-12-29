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
use slip_kiln::kiln::outcome::{
    Components as KilnComponents, OutcomeMap, RowKind as KilnKind, RowPair, RowState,
    RowVerdict as KilnVerdict, UnitOutcome, UnitVerdict as KilnUnit, compare,
};
use slip_kiln::{ParseOptions, Unit};
use slip_model::formats::clip_message;
use slip_model::migrate::MigrateRule;
use slip_model::outcome_digest::{
    Components, LISTED_MAX, OutcomeDigest, OutcomeRow, RowCounts, RowKind, RowVerdict, UnitVerdict,
};
use slip_model::{Phase, Shard, Status};
use slip_refactor::relocate::requalify::with_judged_move;

use super::{Params, Side, first_difference, pre_image_parse_options, read_pre, show_path};

/// What the reason of a digest that panicked starts with.
const PANICKED: &str = "panicked: ";

/// The class that the front end itself declares on some targets.
const VA_LIST: &str = "std::__va_list";

/// The outcome of one parse, or why there is none.
type Outcome = Result<UnitOutcome, String>;

/// The two outcomes of a job that is asked for them. Each is taken where its
/// parse is alive, and is plain data after that.
pub(super) struct Sides<'a> {
    params: &'a Params,
    rule: &'a MigrateRule,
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
    pub fn asked(params: &'a Params) -> Option<Self> {
        let rule = params.moved.as_ref().filter(|_| params.outcome_digest)?;
        Some(Self { params, rule, image: Mutex::default(), source: Mutex::default() })
    }

    /// The front end digests the pragmas in their order, which it records with
    /// the declaration extents. So both parses need them, or neither.
    pub fn recording(asked: Option<&Self>, options: &mut ParseOptions<'_>) {
        options.decl_extents_only |= asked.is_some();
    }

    /// The image's, from its last parse, with errors or without. It is the last
    /// that a callback asks of the parse ([`caught`]).
    pub fn take_image(asked: Option<&Self>, unit: &Unit<'_>) {
        let Some(sides) = asked else { return };
        let outcome = caught(|| unit.outcome(OutcomeMap::Identity));
        let live = |outcome: Option<_>| outcome.ok_or_else(|| "it has no live parse".to_owned());
        put(&sides.image, outcome.and_then(live));
    }

    /// The source's, from the parse that a comparison needs anyway, and the last
    /// that is asked of it. A kept parse cannot give it, and leaves it to
    /// [`Self::record`].
    pub fn take_source(&self, unit: &Unit<'_>, subject: &dyn Fn(&[u8]) -> Vec<u8>) {
        let taken = with_input(unit, subject, |input| {
            let params = self.params;
            let files = ReadOnlyFiles::new(params.declared.files(), input.sm, input.subject_path);
            let files = ReadOnly::files(&files);
            with_judged_move(input, self.rule, params.declared.kept(), files, |map| {
                caught(|| unit.outcome(OutcomeMap::Move(map)))
            })
        });
        match taken.and_then(|taken| taken).and_then(|taken| taken) {
            Ok(Some(outcome)) => put(&self.source, Ok(outcome)),
            Ok(None) => {}
            Err(why) => put(&self.source, Err(why)),
        }
    }

    /// What the front end says of the reader. It parses the source if no parse
    /// of this job gave its outcome. The parse of the image is over by then.
    pub fn record(self, store: &Store, job: &Job, image: &Shard) -> Option<OutcomeDigest> {
        if image.outcome.status == Status::Failed {
            return None;
        }
        let status = image.outcome.status;
        let gone = || format!("the image is {} and gave no unit", status.name());
        let after = match take(&self.image).unwrap_or_else(|| Err(gone())) {
            // An outcome of a unit that is not used otherwise either.
            Ok(outcome) if status != Status::Ok && outcome.unknown.is_none() => Err(gone()),
            other => other,
        };
        let after = match after {
            Ok(outcome) if outcome.unknown.is_none() => outcome,
            Ok(outcome) => return Some(told(&outcome, &outcome)),
            Err(why) => return Some(unknown(&of_side("image", why))),
        };
        let before = take(&self.source).unwrap_or_else(|| self.parse_source(store, job));
        Some(match before {
            Ok(before) => told(&before, &after),
            Err(why) => unknown(&of_side("source", why)),
        })
    }

    fn parse_source(&self, store: &Store, job: &Job) -> Outcome {
        let params = self.params;
        let pre = read_pre(store, job, params.pre)?.ok_or("no map shard")?;
        let entries: Vec<_> =
            pre.buffers.iter().map(|(path, bytes)| (path.as_slice(), Arc::clone(bytes))).collect();
        let mut options = pre_image_parse_options(&params.declared, &[]);
        options.overlay = &entries;
        Self::recording(Some(self), &mut options);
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
                    return unit.outcome(OutcomeMap::Identity).ok_or("no live parse".to_owned());
                }
                self.take_source(unit, subject);
                take(&self.source).unwrap_or_else(|| Err("no live parse".to_owned()))
            },
        )?;
        let status = shard.outcome.status.name();
        let outcome = taken.unwrap_or_else(|| Err(format!("it is {status} and gave no unit")))?;
        let [now, then] =
            [&shard, &pre.shard].map(|shard| shard.inputs.as_deref().unwrap_or_default());
        match first_difference(now, then) {
            Some(path) => Err(format!("{} changed since the map phase", show_path(path))),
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

/// The same words of both sides for a panic, as one defect can be in both.
fn of_side(side: &str, why: String) -> String {
    if why.starts_with(PANICKED) { why } else { format!("{side}: {why}") }
}

fn unknown(why: &str) -> OutcomeDigest {
    OutcomeDigest {
        unit: UnitVerdict::Unknown,
        reason: clip_message(why).to_owned(),
        live: RowCounts::default(),
        not_live: RowCounts::default(),
        reasons: Vec::new(),
        rows: Vec::new(),
    }
}

/// The front end's comparison of two outcomes, as the shard keeps it. The front
/// end gets more verdicts, kinds and components: what this version does not know
/// is `unknown`, in the front end's own words, and never equal.
#[allow(
    unreachable_patterns,
    clippy::match_wildcard_for_single_variants,
    reason = "a later front end has more variants"
)]
pub(crate) fn told(before: &UnitOutcome, after: &UnitOutcome) -> OutcomeDigest {
    let said = compare(before, after);
    let unit = match said.unit {
        KilnUnit::Equal => UnitVerdict::Equal,
        KilnUnit::EqualInCore => UnitVerdict::EqualInCore,
        KilnUnit::Different => UnitVerdict::Different,
        KilnUnit::Unknown(Some(why)) => return unknown(&why.to_string()),
        KilnUnit::Unknown(None) => UnitVerdict::Unknown,
        other => return unknown(&format!("the front end's verdict on the unit is {other:?}")),
    };
    if before.scheme != after.scheme || before.config != after.config {
        return unknown("the front end ran with other settings for the source than for the image");
    }
    let (mut live, mut not_live) = (RowCounts::default(), RowCounts::default());
    let mut reasons = BTreeMap::<String, u64>::new();
    // The list has an end, and a difference says more than what is not known.
    let (mut rows, mut later) = (Vec::new(), Vec::new());
    for pair in &said.rows {
        let Some(kind) = kind(pair.kind) else {
            return unknown(&format!("the front end has a row of the kind {:?}", pair.kind));
        };
        let (verdict, components, reason) = verdict(pair.verdict);
        if !pair.live {
            not_live.add(verdict);
            continue;
        }
        live.add(verdict);
        if verdict == RowVerdict::Unknown {
            // Each unit of some targets has this class, whatever its source says.
            let builtin = pair.before.and_then(|d| before.entity(d));
            let builtin = builtin.is_some_and(|entity| entity.name == VA_LIST);
            let apart = if builtin {
                format!("{reason}, `{VA_LIST}` of the target")
            } else {
                reason.clone()
            };
            *reasons.entry(clip_message(&apart).to_owned()).or_default() += 1;
        }
        let list = match verdict {
            RowVerdict::Equal => continue,
            RowVerdict::Unknown | RowVerdict::EqualInCore => &mut later,
            RowVerdict::Different | RowVerdict::Added | RowVerdict::Removed => &mut rows,
        };
        if list.len() < LISTED_MAX {
            list.push(row(pair, (kind, verdict, components, reason), before, after));
        }
    }
    rows.append(&mut later);
    rows.truncate(LISTED_MAX);
    // The unit is judged by its rows and by what it has beside them.
    let beside = match (before.unit, after.unit) {
        (RowState::Digest(b), RowState::Digest(a)) if b == a => String::new(),
        (RowState::Digest(_), RowState::Digest(_)) => {
            "the items of the unit that no row has are not equal".to_owned()
        }
        (RowState::Unknown(why), _) | (_, RowState::Unknown(why)) => {
            format!("the items of the unit that no row has: {why}")
        }
        states => format!("the items of the unit that no row has: {states:?}"),
    };
    let unit = no_nearer(unit, live, !beside.is_empty());
    OutcomeDigest {
        unit,
        reason: clip_message(&beside).to_owned(),
        live,
        not_live,
        reasons: reasons.into_iter().collect(),
        rows,
    }
}

/// The verdict on a unit, but not one that is nearer to equal than what is
/// against it. The front end gives none; a row that this version does not know is
/// `unknown` here and need not be there.
fn no_nearer(said: UnitVerdict, live: RowCounts, beside: bool) -> UnitVerdict {
    if live.different + live.added + live.removed > 0 {
        return UnitVerdict::Different;
    }
    match said {
        UnitVerdict::Equal | UnitVerdict::EqualInCore if live.unknown > 0 => UnitVerdict::Unknown,
        UnitVerdict::Equal if beside => UnitVerdict::Unknown,
        UnitVerdict::Equal if live.equal_in_core > 0 => UnitVerdict::EqualInCore,
        said => said,
    }
}

#[allow(unreachable_patterns, reason = "a later front end has more kinds")]
fn kind(of: KilnKind) -> Option<RowKind> {
    Some(match of {
        KilnKind::Function => RowKind::Function,
        KilnKind::Variable => RowKind::Variable,
        KilnKind::MemberInit => RowKind::MemberInitializer,
        KilnKind::Class => RowKind::Class,
        KilnKind::Enumeration => RowKind::Enumeration,
        KilnKind::Declared => RowKind::Declared,
        _ => return None,
    })
}

#[allow(
    unreachable_patterns,
    clippy::match_wildcard_for_single_variants,
    reason = "a later front end has more verdicts"
)]
fn verdict(of: KilnVerdict) -> (RowVerdict, Components, String) {
    let plain = |verdict| (verdict, Components::default(), String::new());
    let open =
        |why: &str| (RowVerdict::Unknown, Components::default(), clip_message(why).to_owned());
    match of {
        KilnVerdict::Equal => plain(RowVerdict::Equal),
        KilnVerdict::Different => plain(RowVerdict::Different),
        KilnVerdict::Added => plain(RowVerdict::Added),
        KilnVerdict::Removed => plain(RowVerdict::Removed),
        KilnVerdict::EqualInCore(KilnComponents { position, name_text, spelled_text, .. })
            if position || name_text || spelled_text =>
        {
            let components = Components { position, name_text, spelled_text };
            (RowVerdict::EqualInCore, components, String::new())
        }
        KilnVerdict::Unknown(why) => open(&why.to_string()),
        other => open(&format!("{other:?}")),
    }
}

fn row(
    pair: &RowPair,
    (kind, verdict, components, reason): (RowKind, RowVerdict, Components, String),
    before: &UnitOutcome,
    after: &UnitOutcome,
) -> OutcomeRow {
    let source = || before.entity(pair.before?);
    let entity = source().or_else(|| after.entity(pair.after?));
    let place = entity.and_then(|entity| entity.place.as_ref());
    OutcomeRow {
        kind,
        verdict,
        components,
        reason,
        name: entity.map_or_else(String::new, |entity| clip_message(&entity.name).to_owned()),
        file: place.map_or_else(Vec::new, |place| place.file.as_bytes().to_vec()),
        offset: place.map_or(0, |place| place.offset.into()),
        key: pair.key,
    }
}

#[cfg(test)]
pub(crate) mod tests;
