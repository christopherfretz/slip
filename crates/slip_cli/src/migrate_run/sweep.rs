//! Reuse a map for spelling choices until a settled pin changes the plan.
//! No ordinary refusal, retry or publication pin feeds back into planning.

// Measurement only. Keep text trials and the ordinary publication gate.
fn measuring_without_pins() -> bool {
    std::env::var_os("SLIP_TEST_NO_PINS").as_deref() == Some(std::ffi::OsStr::new("1"))
}

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write;
use std::sync::Arc;

use slip_apply::{Blobs as _, Files as _, LineCounts};
use slip_exec::store::{Object, Store};
use slip_model::declared::Declared;
use slip_model::edits::Reason;
use slip_model::editset::{Cause, EditSet, SetState};
use slip_model::json::Value;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile};
use slip_model::transform::Transform;
use slip_model::{Digest, Plan, Shard, Status};
use slip_reduce::fold::Physical;
use slip_reduce::ladder::Rung;
use slip_reduce::ladder::{Base, Ladders, Proposals, Range, Site};
use slip_refactor::relocate::harness::STRINGIZED_SPLIT_NOTE;
use slip_refactor::relocate::requalify::recheck::Failure as RecheckFailure;
use slip_refactor::relocate::requalify::{ContestTally, SiteProposal};
use slip_verify::run::migration::{MigrationReport, MigrationTier, SiteAnswer};

pub(super) mod anchors;
mod baseline;
mod body_trials;
mod census;
mod cursor;
mod directives;
mod end_state;
mod evidence;
pub(super) mod ledger;
mod restore;
mod transition;
mod widen;
mod withdraw;
use transition::{Batch, Impact, Source, Transition};

use super::blame;
use super::judge::{Basis, Counts, Driver, Pass, Winner};
use super::judge_sites::{self, Offers};
use super::repairs::{AliasCuts, Choice, Context, HardPin, Selection, Trials};
use super::{
    commands, head_obligations, json_obj, json_u64, kept_spellings, map_to_json, publication,
};
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::transform::reduce::{JudgeClaims, Reduced, reduce_round_with_claims};
use crate::transform::store::{DiskFiles, StoreBlobs};

#[derive(Default)]
pub(super) struct Sweep {
    macro_trials: body_trials::Trials,
    declarations: census::Declarators,
    proposals: Proposals,
    readers: BTreeMap<Vec<u8>, Digest>,
    bodies: BTreeMap<Range, Digest>,
    tokens: BTreeMap<Vec<u8>, BTreeMap<u64, u64>>,
    writes: Vec<slip_reduce::ladder::Proposal>,
    replacements: BTreeSet<(Site, Range)>,
    definitions: Vec<Value>,
    survey: blame::Survey,
    stringized: BTreeSet<Site>,
}

pub(super) fn site(path: &[u8], lo: u64, hi: u64) -> Site {
    Site::Range(Range { path: path.to_vec(), lo, hi })
}

impl Sweep {
    pub fn new(mut survey: blame::Survey) -> Self {
        survey.stringized.clear();
        Self { survey, ..Self::default() }
    }

    pub fn old_spellings(
        &mut self,
        table: &mut Physical,
        enabled: bool,
        ownership: &slip_model::transform::Ownership,
    ) {
        // An owned file may also have refused spellings (e.g. a paste).
        // They can request an alias directly, but cannot seed a prediction.
        table.old_readers.retain(|path, _| enabled && !ownership.is_owned(path));
        if enabled {
            self.survey.old_components = std::mem::take(&mut table.old_components);
        } else {
            table.aliases_disabled = true;
        }
    }

    pub fn observe(&mut self, shard: &Shard, sites: &[SiteProposal]) -> Result<()> {
        for file in shard.inputs.iter().flatten() {
            self.readers.entry(file.path.clone()).or_insert(shard.observer);
        }
        self.proposals
            .add_shard_with(shard, 0, |claim, write| self.macro_trials.stage(claim, write))
            .map_err(Failure::Input)?;
        if let Some(edits) = &shard.edits {
            for c in &edits.claims {
                if c.tiers & slip_model::edits::tiers::T2 != 0 {
                    let path = &edits.files[c.file as usize].path;
                    let at = site(path, c.lo, c.hi);
                    self.macro_trials.observe(&at, shard.observer, c);
                    if c.notes.iter().any(|n| n == b"admit_body_trial") {
                        self.proposals.observe(at, &c.subjects, Reason::SpellRejected);
                    }
                }

                if c.notes.iter().any(|n| n.starts_with(b"stringized ")) {
                    let path = &edits.files[c.file as usize].path;
                    let at = site(path, c.lo, c.hi);
                    if let Some(m) = &c.macro_site {
                        self.survey
                            .stringized
                            .entry((path.clone(), m.name_start))
                            .or_default()
                            .insert(at.clone());
                    }
                    // A spelling refusal precedes the landing join. Keep
                    // both causes visible in the no-candidate tally.
                    if c.notes.iter().any(|n| n == b"cause uses_disagree") {
                        self.proposals.observe(at.clone(), &[], Reason::UsesDisagree);
                    }
                    self.stringized.insert(at);
                }
            }
            for row in &edits.reports {
                if row.message == STRINGIZED_SPLIT_NOTE
                    && let Some(p) = row.place
                {
                    self.stringized.insert(site(&edits.files[p.file as usize].path, p.lo, p.hi));
                }
            }
        }
        // Unedited names are compared by the same whole-reader judge.
        // Keep comparison coordinates even when the planner emitted no
        // spelling at all. Never interpret a proposal string as C++.
        for s in sites {
            self.declarations.observe(s);
            self.observe_name(s);
        }
        Ok(())
    }

    fn observe_name(&mut self, s: &SiteProposal) {
        // Kiln's exact retained binding takes precedence over a broader
        // lookup set. Other overloads are not subjects of this keep.
        let subjects = if let Some(key) = s.retained_spelling {
            self.survey.unit(key).into_iter().collect::<Vec<_>>()
        } else {
            s.found.iter().filter_map(|(key, _)| key.and_then(|k| self.survey.unit(k))).collect()
        };
        self.proposals.observe(site(&s.path, s.lo.into(), s.hi.into()), &subjects, Reason::None);
    }

    pub fn bodies(
        &mut self,
        table: &Physical,
        to: &[u8],
        stays: impl Fn(&Digest) -> bool,
    ) -> Result<()> {
        use slip_model::migrate::body::Delivery;
        use slip_reduce::ladder::{Piece, Proposal, Rung};
        let text = |v: &[u8]| Value::Str(String::from_utf8_lossy(v).into_owned());
        let mut by_primary = BTreeMap::<Digest, Vec<Site>>::new();
        for (range, body) in &table.bodies.sites {
            let declared = body
                .observations
                .iter()
                .any(|row| matches!(&row.delivery, Delivery::Opening(_) | Delivery::Declarator(_)));
            if declared {
                self.tokens.entry(range.path.clone()).or_default().insert(range.lo, range.hi);
            }
            let mut reason = body.reason.as_deref();
            if reason.is_none() && body.subjects.iter().any(&stays) {
                reason = Some("physical_stay");
            }
            let at = Site::Range(range.clone());
            let mut invocations = vec![];
            // An eligible definition made stationary by a pin still
            // supplies a comparison point. In particular, the fresh map
            // can have no other claim from which to recover the input
            // file for the identity overlay. The same holds for a run
            // started with that pin. Never offer another body write.
            if reason.is_none() || (declared && body.reason.is_none()) {
                let owner = self
                    .readers
                    .get(&range.path)
                    .ok_or_else(|| Failure::Input("missing body definition reader".into()))?;
                self.bodies.insert(range.clone(), *owner);
                self.proposals.observe(at.clone(), &[], Reason::None);
            }
            if reason.is_none() {
                for key in body.subjects.difference(&body.owned_entities) {
                    by_primary.entry(*key).or_default().push(at.clone());
                }
                self.writes.push(Proposal {
                    site: at.clone(),
                    rungs: vec![(0, Rung::replace(vec![Piece::Literal(to.to_vec())]))],
                    subjects: body.subjects.iter().copied().collect(),
                    unit: vec![at.clone()],
                });
            }
            for row in &body.observations {
                if row.invocation.is_empty() {
                    continue;
                }
                if reason.is_none()
                    && let Delivery::Opening(keys) | Delivery::Declarator(keys) = &row.delivery
                {
                    self.survey
                        .deliveries
                        .entry(at.clone())
                        .or_default()
                        .extend(keys.iter().map(|&key| (row.invocation.clone(), row.offset, key)));
                    let (lo, hi) = row.replacement;
                    self.replacements
                        .insert((at.clone(), Range { path: range.path.clone(), lo, hi }));
                    let locations = self.survey.body_locations.entry(at.clone()).or_default();
                    locations.insert((
                        row.invocation.clone(),
                        row.offset,
                        row.offset.saturating_add(1),
                    ));
                    locations
                        .extend(row.names.iter().map(|&(lo, hi)| (range.path.clone(), lo, hi)));
                }
                invocations.push(json_obj(vec![
                    ("path", text(&row.invocation)),
                    ("line", json_u64(row.line)),
                    ("column", json_u64(row.column)),
                    ("disagrees", Value::Bool(body.disagreement.as_ref() == Some(row))),
                    ("read_only", Value::Bool(table.bodies.read_only.contains(&row.invocation))),
                ]));
            }
            self.definitions.push(json_obj(vec![
                ("name", Value::Str(body.name.clone())),
                ("path", text(&range.path)),
                ("lo", json_u64(range.lo)),
                ("hi", json_u64(range.hi)),
                (
                    "replacement_lo",
                    json_u64(body.observations.first().map_or(range.lo, |r| r.replacement.0)),
                ),
                (
                    "replacement_hi",
                    json_u64(body.observations.first().map_or(range.hi, |r| r.replacement.1)),
                ),
                ("reason", Value::Str(reason.unwrap_or("proposed").into())),
                ("invocations", Value::Array(invocations)),
                ("owned_invocations", json_u64(body.owned_invocations.len() as u64)),
                ("owned_entities", json_u64(body.owned_entities.len() as u64)),
                (
                    "subjects",
                    Value::Array(body.subjects.iter().map(|k| Value::Str(k.to_string())).collect()),
                ),
            ]));
        }
        self.proposals.join_primaries(&table.root_names, &by_primary);
        Ok(())
    }

    pub fn finish(mut self, offers: &Offers, tally: &ContestTally) -> Projection {
        let body_skips = self.macro_trials.finish(&mut self.proposals);
        offers.propose(&mut self.proposals);
        self.proposals.reserve_definitions(&self.tokens);
        for write in self.writes {
            self.proposals.add(write);
        }
        for (at, extent) in self.replacements {
            let comparisons = self.proposals.join_body(&at, &extent);
            self.survey
                .body_locations
                .entry(at)
                .or_default()
                .extend(comparisons.into_iter().map(|r| (r.path, r.lo, r.hi)));
        }
        let mut ladders = self.proposals.reduce(|_, _| Base {
            rank: u32::MAX,
            // The bridge-free migration pass ranks the original last.
            // The whole-image comparison checks stringized copies too.
            start: false,
        });
        ladders.bodies = self.bodies;
        let contested = ladders
            .sites
            .keys()
            .filter(|at| match at {
                Site::Range(r) => u32::try_from(r.lo)
                    .ok()
                    .zip(u32::try_from(r.hi).ok())
                    .is_some_and(|(lo, hi)| tally.is_contested_at(&r.path, lo, hi)),
                Site::Insert(_) => false,
            })
            .cloned()
            .collect();
        Projection {
            body_skips,
            ladders,
            declarations: self.declarations,
            definitions: self.definitions,
            survey: self.survey,
            stringized: self.stringized,
            contested,
            ..Projection::default()
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn project(
    store: &Store,
    plan_id: Digest,
    plan: &Plan,
    round: u64,
    selection: &[usize],
    request: (Digest, &Transform),
    threads: usize,
    ladders: &Ladders,
) -> Result<Reduced> {
    reduce_round_with_claims(
        store,
        plan_id,
        plan,
        round,
        selection,
        request,
        threads,
        None,
        Some(&JudgeClaims {
            alternatives: &BTreeMap::new(),
            preview: false,
            ladders: Some(ladders),
        }),
        None,
    )
    .map_err(crate::transform::failure)
}

/// A pin changes the planner's input. Only the survey and the audit trail
/// survive that change, together with the last-choice reset obligation.
pub(super) enum Outcome {
    Replan(Box<Replan>),
    Done(Box<ResultOfPass>),
}

pub(super) struct Replan {
    pub survey: blame::Survey,
    pub pins: BTreeSet<Digest>,
    pub trace: Trace,
}

#[derive(Clone)]
struct Predecessor {
    rung: Rung,
    round: u64,
    parents: evidence::birth::Parents,
}

#[derive(Default)]
pub(super) struct Trace {
    differences: evidence::difference::History,
    // Latest exhausted requests which could not enter the ledger. This
    // evidence never makes a repair eligible or spends its retry.
    unserved: BTreeMap<Site, Value>,
    context: BTreeMap<Site, evidence::birth::Parents>,
    rechecking_context: bool,
    scheduled_without_context: u64,
    required: BTreeMap<Site, evidence::birth::Parents>,
    predecessors: BTreeMap<Site, Vec<Predecessor>>,
    pub ledger: ledger::Ledger,
    cursor: cursor::Memory,
    widening: widen::Widening,
    decisions: evidence::Decisions,
    isolation: Option<Box<evidence::isolation::Isolation>>,
    replacement: Option<BTreeSet<Digest>>,
    saved: Option<Box<baseline::Saved>>,
    terminal: Option<u64>,
    end: end_state::EndState,
    counts: Counts,
    refutations: Vec<super::issues::Issue>,
    judges: u64,
    reused: u64,
    replans: Vec<Value>,
    repairs: Vec<Value>,
    terminal_resets: BTreeMap<Site, Rung>,
    budget_open: Vec<Value>,
    blame: Vec<Value>,
    evidence: Vec<Value>,
    history: BTreeMap<Site, Vec<(u64, usize, &'static str)>>,
    steps: u64,
    explain: String,
}

enum Admission {
    Reschedule,
    Isolating,
    Judged,
}

struct Scheduled<'a> {
    map: u64,
    tracks: &'a [super::UnitTrack],
    files: &'a [OverlayFile],
    context: Context<'a>,
    pins: &'a BTreeSet<Digest>,
    planned: &'a [Digest],
    live: &'a BTreeSet<Digest>,
    checked: &'a MigrationReport,
    verdict: &'a publication::Verdict,
    base_readers: &'a BTreeSet<Digest>,
    overlay: Digest,
    report: &'a slip_verify::run::Report,
    pass: u64,
    choosing: bool,
    budget: bool,
}

pub(super) struct ResultOfPass {
    pub(super) census: census::Census,
    pub shared_writes: BTreeSet<Digest>,
    pub trials: Trials,
    pub judges: u64,
    pub withdrawal_bound: u64,
    pub ladders: Ladders,
    pub winner: Option<Winner>,
    pub created: BTreeSet<Digest>,
    pub created_units: BTreeSet<(Digest, Digest)>,
    pub anchors: BTreeMap<Site, anchors::Anchor>,
    pub stop: String,
    pub pins: BTreeSet<Digest>,
    pub counts: Counts,
    pub report: Value,
    pub routed_report: String,
    pub explain: String,
    pub gate: Option<publication::Verdict>,
    pub refutations: Vec<super::issues::Issue>,
    pub frozen: Vec<slip_reduce::fold::FrozenObserver>,
    pub withdrawn: BTreeSet<Digest>,
    pub withdrawal_start: Option<u64>,
}

/// A confirmed slot answers only the corresponding binding. A kept
/// spelling or missing parse can still block the whole image (WP-250).
pub(super) fn publishable(
    checked: &MigrationReport,
    verdict: &publication::Verdict,
    slots: usize,
    observers: usize,
) -> bool {
    use slip_verify::run::migration::MigrationReason;
    checked.sites.len() == slots
        && checked.sites.iter().all(|a| *a == SiteAnswer::Confirmed)
        && verdict.accepts()
        && checked.observers.len() == observers
        && checked.observers.iter().all(|o| {
            !o.reasons.contains(&MigrationReason::Coverage)
                && !o.reasons.contains(&MigrationReason::Spelling)
                && (!o.reasons.contains(&MigrationReason::Ownership) || !verdict.carried.is_empty())
                && (o.tier == MigrationTier::Unchanged
                    || checked.parsed_readers.contains(&o.observer))
        })
}

#[cfg(test)]
mod publication_tests;

/// A different diagnostic for the same spelling is not a new choice.
/// Compare reader identities: one may clear while another starts failing.
#[derive(Default)]
struct Progress {
    rungs: BTreeSet<(Site, usize, ledger::Quality)>,
    units: BTreeSet<(Digest, ledger::Quality)>,
    rejected: BTreeSet<Digest>,
    retried: BTreeSet<Digest>,
}

impl Progress {
    fn observe(
        &mut self,
        ladders: &Ladders,
        blame: &blame::Round,
        verdict: &publication::Verdict,
    ) -> bool {
        let before = (self.rungs.len(), self.units.len(), self.retried.len());
        // A provisional retry can turn a follow into direct evidence
        // without changing either the site or its rung.
        let quality =
            |s: Option<&blame::Signals>| s.map_or(ledger::Quality::Follow, blame::Signals::quality);
        self.rungs.extend(
            blame
                .failures
                .keys()
                .map(|s| (s.clone(), ladders.sites[s].number(), quality(blame.sites.get(s)))),
        );
        self.units.extend(blame.units.keys().map(|k| (*k, quality(blame.declarations.get(k)))));
        // A cut-short reader must get a retry, but the same missing
        // evidence on an unchanged image cannot spend the entire budget.
        self.retried.extend(&blame.no_verdict);
        let cleared = self
            .rejected
            .iter()
            .any(|id| !verdict.rejected.contains_key(id) && !blame.no_verdict.contains(id));
        self.rejected = verdict.rejected.keys().copied().collect();
        cleared || before != (self.rungs.len(), self.units.len(), self.retried.len())
    }
}

#[derive(Default)]
pub(super) struct Projection {
    body_skips: Vec<Value>,
    restored: bool,
    splits: BTreeMap<Site, BTreeSet<blame::directives::Split>>,
    paired: BTreeSet<Site>,
    missing_view: BTreeMap<Site, Site>,
    directive_skips: BTreeMap<Site, BTreeSet<Digest>>,
    nomination_votes: BTreeMap<Site, BTreeSet<Digest>>,
    nominations: BTreeMap<Site, BTreeSet<directives::Choice>>,
    guards: BTreeMap<Site, (Digest, String)>,
    shared_writes: BTreeSet<Digest>,
    placement: crate::verify_diagnostics::Evidence,
    declarations: census::Declarators,
    pub trace: Trace,
    pub ladders: Ladders,
    definitions: Vec<Value>,
    survey: blame::Survey,
    blame: Vec<Value>,
    trials: Trials,
    impacts: Vec<Impact>,
    exhausted_units: BTreeSet<Digest>,
    waiting_for_pins: bool,
    deferred_units: BTreeMap<Digest, (u64, &'static str)>,
    deferred_sites: BTreeMap<Site, DeferredSite>,
    withdrawal: withdraw::Withdrawal,
    stringized: BTreeSet<Site>,
    contested: BTreeSet<Site>,
    evidence: Vec<Value>,
    checked_slots: BTreeMap<Site, SiteAnswer>,
    history: BTreeMap<Site, Vec<(u64, usize, &'static str)>>,
    pins: BTreeSet<Digest>,
    steps: u64,
    last_round: u64,
    explain: String,
}

pub(super) fn coordinates(at: &Site) -> (&[u8], u64, u64, Value) {
    match at {
        Site::Range(r) => (&r.path, r.lo, r.hi, Value::Null),
        Site::Insert(i) => (&i.path, i.at, i.at, Value::Str(format!("{:?}/{}", i.side, i.rank))),
    }
}

#[derive(Default)]
struct Adoptions<'a> {
    pins: Vec<StagedPin<'a>>,
    keys: BTreeMap<Digest, PinCause<'a>>,
    units: BTreeMap<Digest, PinCause<'a>>,
}

struct DeferredSite {
    target: Site,
    rung: usize,
    reason: String,
    evidence: u64,
    pin: HardPin,
}

struct StagedPin<'a> {
    target: Site,
    cause: PinCause<'a>,
    pin: HardPin,
    request: Option<u64>,
}

#[derive(Clone, Copy)]
struct PinCause<'a> {
    at: &'a Site,
    round: u64,
    rung: usize,
    kind: &'a str,
    reason: &'a str,
}

impl PinCause<'_> {
    fn record(self, key: Digest, classes: Value) -> (Value, String) {
        let Self { at, round, rung, kind, reason } = self;
        let (path, lo, hi, slot) = coordinates(at);
        let path = String::from_utf8_lossy(path);
        let line = format!("adopted\t{key}\tjudge\t{round}\t{reason}\t{path}+{lo}..{hi}\t{kind}\n");
        let record = json_obj(vec![
            ("key", Value::Str(key.to_string())),
            ("repair", Value::Str(kind.into())),
            ("classes", classes),
            ("verify_round", json_u64(round)),
            ("rung", json_u64(rung as u64)),
            ("reason", Value::Str(reason.to_owned())),
            ("path", Value::Str(path.into_owned())),
            ("lo", json_u64(lo)),
            ("hi", json_u64(hi)),
            ("slot", slot),
        ]);
        (record, line)
    }
}

impl Projection {
    fn record_pin(&mut self, key: Digest, cause: PinCause<'_>) {
        let (mut record, line) = cause.record(key, self.class_json(cause.at));
        self.trace.ledger.audit.settled(key, &mut record);
        self.evidence.push(record);
        self.explain.push_str(&line);
    }

    fn record_adoption(
        &mut self,
        key: Digest,
        cause: PinCause<'_>,
        element: Option<usize>,
        direct: bool,
    ) {
        // The identity closure is part of the same atomic repair.
        // Only direct subjects own the diagnostic.
        let round = cause.round;
        let (mut record, line) = if cause.kind == "hard_pin" && !direct {
            (
                json_obj(vec![
                    ("key", Value::Str(key.to_string())),
                    ("verify_round", json_u64(round)),
                    ("reason", Value::Str("same_side".into())),
                    ("unit", Value::Bool(true)),
                ]),
                format!("adopted\t{key}\tjudge\t{round}\tsame_side\tunit\n"),
            )
        } else {
            cause.record(key, self.class_json(cause.at))
        };
        if let Some(id) = element {
            self.trace.ledger.audit.pin(id, key, &mut record);
        }
        if cause.kind == "wrap" {
            self.trials.pending.insert(key, (record, line));
        } else {
            self.evidence.push(record);
            self.explain.push_str(&line);
        }
    }

    // A withdrawal or abandoned pass resets the opening itself, without
    // choosing a new repair at a refuted site.
    fn settle_reset(&mut self, round: u64, kind: &str, reason: &str) -> usize {
        let (removed, settled) = self.trials.settle_openings(&mut self.ladders);
        for (key, at) in settled {
            self.record_pin(key, PinCause { at: &at, round, rung: 0, kind, reason });
        }
        removed
    }
}

impl Projection {
    // Some implicit and dependent calls have a recorded point and no
    // spelling proposal. Compare that byte, without inventing a token.
    pub fn lookup_points(&mut self, table: &Physical) {
        let mut points = Proposals::default();
        for (path, rows) in &table.lookups {
            for &offset in rows.keys() {
                let comparison = site(path, offset, offset.saturating_add(1));
                let covered = self.ladders.sites.range(comparison.clone()..).next().is_some_and(
                    |(s, _)| matches!(s, Site::Range(r) if r.path == *path && r.lo == offset),
                );
                if !covered {
                    points.observe(comparison, &[], Reason::None);
                }
            }
        }
        self.ladders.sites.extend(points.reduce(|_, _| Base { rank: u32::MAX, start: true }).sites);
    }

    // Keep the exact failing site in the judge evidence. Record the same
    // failure on each live definition whose entire unit it withdraws.
    fn body_repair(
        &mut self,
        at: &Site,
        round: u64,
        failures: &BTreeMap<Site, &'static str>,
    ) -> Site {
        let Some(id) = self.ladders.sites[at].unit else { return at.clone() };
        let mut target = None;
        for member in &self.ladders.units[&id] {
            if let Site::Range(r) = member
                && self.ladders.bodies.contains_key(r)
            {
                target.get_or_insert(member);
                let rung = self.ladders.sites[member].number();
                if rung != 0 && !failures.contains_key(member) {
                    let history = self.history.entry(member.clone()).or_default();
                    if history.last().is_none_or(|event| event.0 != round) {
                        history.push((round, rung, failures[at]));
                    }
                }
            }
        }
        target.unwrap_or(at).clone()
    }

    // A write with no observable binding cannot be published. If
    // nothing else needs a retry, discard that proposal alone. Never
    // treat a missing answer as evidence against a unit or base site.
    fn discard_unobserved(&mut self, limit: bool) -> bool {
        let mut skipped = Vec::new();
        for (at, answer) in &self.checked_slots {
            let l = &self.ladders.sites[at];
            if *answer != SiteAnswer::Unobserved || l.number() == 0 || l.unit.is_some() {
                continue;
            }
            skipped.push(blame::location(at));
            if limit {
                self.trace.terminal_resets.insert(at.clone(), l.chosen().clone());
                self.ladders.undo(at);
            } else {
                self.ladders.advance(at);
            }
        }
        if skipped.is_empty() {
            return false;
        }
        if let Some(Value::Object(row)) = self.blame.last_mut() {
            row.push(("unobserved_writes".into(), Value::Array(skipped)));
        }
        self.steps += 1;
        true
    }

    // Materialize only refuted tag tokens. Opening writes have many
    // subjects, whereas a diagnostic on a kept name can identify just one.
    fn tag_diagnostics(
        &mut self,
        table: &Physical,
        verdict: &publication::Verdict,
        overlay: &Overlay,
        evidence: &crate::verify_diagnostics::Diagnostics,
    ) {
        use crate::verify_diagnostics::Kind;
        let mut points = Proposals::default();
        // WP-465 carries ladder diagnostics in the evidence bound to this
        // comparison, separately from the ordinary publication locations.
        let sites = verdict
            .rejected
            .keys()
            .filter_map(|id| evidence.get(id))
            .flat_map(|u| &u.diagnostics)
            .flat_map(|d| &d.sites);
        for point in sites {
            if !matches!(point.kind, Kind::Subject | Kind::Caret) {
                continue;
            }
            let Some(i) = overlay.find(&point.file.path) else { continue };
            let f = &overlay.files[i];
            if f.post.size != point.file.size || f.post.content != point.file.content {
                continue;
            }
            let offset = u64::from(point.lo);
            let Some(tags) = table.tags.get(&f.path) else { continue };
            let n = f.spans.partition_point(|s| s.post_hi <= offset);
            let Some(before) = (if n == 0 {
                Some(offset)
            } else {
                let prev = &f.spans[n - 1];
                prev.pre_hi.checked_add(offset - prev.post_hi)
            }) else {
                continue;
            };
            let Some((&(lo, hi), keys)) = tags.range(..=(before, u64::MAX)).next_back() else {
                continue;
            };
            if keys.len() != 1
                || !f.kept_post_range(lo, hi).is_some_and(|(a, b)| (a..b).contains(&offset))
            {
                continue;
            }
            let at = site(&f.path, lo, hi);
            if !self.ladders.sites.contains_key(&at) {
                points.observe(at, &[*keys.first().unwrap()], Reason::None);
            }
        }
        self.ladders.sites.extend(points.reduce(|_, _| Base { rank: u32::MAX, start: true }).sites);
    }

    fn repair_subjects(&self, at: &Site, movers: &BTreeSet<Digest>) -> BTreeSet<Digest> {
        let members = self.ladders.sites[at]
            .unit
            .map_or_else(|| std::slice::from_ref(at), |id| self.ladders.units[&id].as_slice());
        members
            .iter()
            .flat_map(|m| self.ladders.sites[m].subjects.iter())
            .chain(self.trace.ledger.audit.rejected_placement(at).into_iter().flatten())
            .filter(|k| movers.contains(*k))
            .copied()
            .collect()
    }

    fn step_sites(
        &mut self,
        failures: &BTreeMap<Site, &'static str>,
        round: u64,
        limit: bool,
        context: Option<Context<'_>>,
    ) -> (bool, BTreeSet<Site>) {
        let mut changed = false;
        let mut repairs = BTreeSet::new();
        for (at, &why) in failures {
            if !self.trace.ledger.audit.eligible(round, &Source::Site(at.clone()), &self.ladders) {
                continue;
            }
            if let Some(anchor) = self.trials.anchors.get(at) {
                let origin = anchor.origin.clone();
                self.ladders.undo(at);
                repairs.insert(origin);
                changed = true;
                continue;
            }
            let number = self.ladders.sites[at].number();
            let parents = self.trace.ledger.audit.parents(
                at,
                &self.ladders,
                self.trace.ledger.audit.replay.unwrap_or(round),
            );
            let prior = (!parents.is_empty()).then(|| self.ladders.sites[at].chosen().clone());
            self.history.entry(at.clone()).or_default().push((round, number, why));
            if self.step_nomination(at, number, limit, context, round) {
                if let Some(prior) = prior {
                    self.trace.record_step(at, prior, round, parents);
                }
                changed = true;
                continue;
            }
            let l = &self.ladders.sites[at];
            if l.unit.is_some() || number == 0 || self.trials.requests.contains_key(at) {
                repairs.insert(at.clone());
            } else if limit {
                self.trace.terminal_resets.insert(at.clone(), l.chosen().clone());
                self.ladders.undo(at);
                changed = true;
            } else {
                let original = l.chosen().clone();
                if !self.ladders.advance(at) {
                    continue;
                }
                self.trace.ledger.audit.stepping.entry(at.clone()).or_insert(original);
                changed = true;
                if let Some(prior) = prior {
                    self.trace.record_step(at, prior, round, parents);
                }
            }
        }
        (changed, repairs)
    }

    fn alias_cuts(
        &self,
        repairs: &BTreeSet<Site>,
        failures: &BTreeMap<Site, &'static str>,
        movers: &BTreeSet<Digest>,
        context: Option<Context<'_>>,
    ) -> AliasCuts {
        let mut cuts = AliasCuts::default();
        if repairs.len() > 1
            && let Some(cx) = context
        {
            let stays = |k: &Digest| !movers.contains(k) || self.pins.contains(k);
            for at in repairs {
                if self.ladders.sites[at].number() == 0
                    && failures.get(at) != Some(&"repair")
                    && (!self.trials.exhausted.contains(at)
                        || self.trace.ledger.audit.can_reopen(at))
                {
                    cuts.offer(cx, &self.ladders, at, &self.repair_subjects(at, movers), &stays);
                }
            }
        }
        cuts
    }

    fn record_choice(
        &mut self,
        at: &Site,
        round: u64,
        request: Option<u64>,
        before: usize,
        choice: &Choice,
        table: &Physical,
    ) -> Option<usize> {
        let record = self.trials.records.get(before)?;
        let audit = &mut self.trace.ledger.audit;
        let replay = audit.replay;
        if let Some(req) = request {
            audit.replay = Some(req);
        }
        let id = audit.propose_write(
            round,
            &Source::Site(at.clone()),
            choice.kind,
            &choice.direct,
            &choice.keys,
            record,
            table,
            &self.ladders,
            choice.introduction.as_ref(),
            None,
            self.trials.wrap_slots(at).into_iter().filter(|_| choice.kind == "wrap").collect(),
        );
        audit.replay = replay;
        Some(id)
    }

    // The chooser installs text to check available space. A duplicate
    // that cannot be adopted must leave neither slots nor declarations.
    fn keep_choice(&mut self, id: Option<usize>, target: &Site, choice: &Choice) -> bool {
        if choice.kind == "no_subject" || id.is_none_or(|i| self.trace.ledger.audit.adoptable(i)) {
            return true;
        }
        let slots = if choice.kind == "wrap" {
            self.trials.wrap_slots(target)
        } else {
            choice.introduction.iter().cloned().collect()
        };
        if !slots.is_empty() {
            for slot in &slots {
                self.ladders.undo(slot);
            }
            self.trials.park(&slots, &mut self.pins);
            self.trace.cursor.spend(target, choice.kind);
        }
        false
    }

    fn restore_attempts(&mut self, target: &Site, replay: bool) {
        self.trace.cursor.apply_spent(target, &mut self.trials);
        if !replay {
            self.trace.ledger.audit.reopen(target, &mut self.trials);
        }
    }

    fn adopt<'a>(
        &mut self,
        target: Site,
        cause: PinCause<'a>,
        choice: Choice,
        element: Option<usize>,
        adopted: &mut Adoptions<'a>,
    ) -> bool {
        let cause = PinCause { kind: choice.kind, ..cause };
        let at = cause.at;
        let keys = choice.keys;
        self.impacts.push(Impact {
            source: Source::Site(target),
            kind: choice.kind,
            keys: keys.clone(),
        });
        let mut changed = cause.rung != 0;
        if let Some(id) = self.ladders.sites[at].unit {
            adopted.units.entry(id).or_insert(cause);
        }
        for key in keys {
            let added = self.pins.insert(key);
            if added || (choice.kind != "wrap" && self.trials.pending.remove(&key).is_some()) {
                adopted.keys.insert(key, cause);
                self.record_adoption(key, cause, element, choice.direct.contains(&key));
                changed |= added;
            }
        }
        self.ladders.undo(at);
        changed
    }

    fn commit_pins(
        &mut self,
        cx: Context<'_>,
        movers: &BTreeSet<Digest>,
        adopted: &mut Adoptions<'_>,
    ) -> bool {
        if adopted.pins.is_empty() {
            return false;
        }
        if self.defer_pins() {
            for StagedPin { target, cause, pin, request } in std::mem::take(&mut adopted.pins) {
                let reason = if measuring_without_pins() {
                    "measurement_without_pins"
                } else {
                    "soft_repairs_pending"
                };
                self.trace.unserved(cause.at, cause.round, reason, pin.skipped.clone());
                self.deferred_sites.insert(
                    cause.at.clone(),
                    DeferredSite {
                        target,
                        rung: cause.rung,
                        reason: cause.reason.to_owned(),
                        pin,
                        evidence: request.or(self.trace.ledger.audit.replay).unwrap_or(cause.round),
                    },
                );
            }
            return false;
        }
        let mut changed = false;
        for StagedPin { target, cause, pin, request } in std::mem::take(&mut adopted.pins) {
            let before = self.trials.records.len();
            self.trace.unserved.remove(cause.at);
            let choice =
                self.trials.commit_pin(&target, cause.round, pin, (cx.table, movers, &self.pins));
            let element =
                self.record_choice(cause.at, cause.round, request, before, &choice, cx.table);
            if self.keep_choice(element, &target, &choice) {
                changed |= self.adopt(target, cause, choice, element, adopted);
            }
        }
        changed
    }

    // Collect first, then change all cursors together. An independent
    // step-back does not touch the stay set. Only a refutation (never
    // missing coverage) can trigger a hard repair.
    fn step(
        &mut self,
        failures: &BTreeMap<Site, &'static str>,
        round: u64,
        limit: bool,
        movers: &BTreeSet<Digest>,
        context: Option<Context<'_>>,
    ) -> bool {
        if !limit && let Some(cx) = context {
            self.remember_pairs(cx, movers, round);
        }
        let (mut changed, mut repairs) = self.step_sites(failures, round, limit, context);
        if !limit && let Some(cx) = context {
            changed |= self.routed_pairs(&mut repairs, round, cx, movers);
        }
        let delayed = std::mem::take(&mut self.deferred_sites);
        let mut adopted = Adoptions::default();
        if let Some(cx) = context {
            adopted.pins = self.resume_sites(&delayed, failures, &repairs, round, cx, movers);
        }
        let mut diagnosed = BTreeSet::new();
        let cuts = self.alias_cuts(&repairs, failures, movers, context);
        for at in &repairs {
            let target = self.body_repair(at, round, failures);
            let exhausted = self.trials.exhausted.contains(&target);
            if exhausted && (context.is_none() || !self.trace.ledger.audit.can_reopen(&target)) {
                continue;
            }
            let l = &self.ladders.sites[at];
            let number = l.number();
            let subjects = self
                .trials
                .requests
                .get(at)
                .map_or_else(|| self.repair_subjects(at, movers), |req| req.pin_subjects(movers));
            let cause = PinCause {
                at,
                round,
                rung: number,
                kind: "hard_pin",
                reason: failures.get(at).copied().unwrap_or("namespace_anchor"),
            };
            let (choice, element) = if let Some(cx) = context {
                let before = self.trials.records.len();
                let request = self.trials.requests.get(at).map(|req| req.round);
                let allow_pin = !exhausted
                    && !self.trace.cursor.provisional.contains(at)
                    && self.can_pin(at, cx.table, movers)
                    && self.failed_base(at, round, request);
                let replay = self.trace.isolated_write(at);
                self.restore_attempts(&target, replay.is_some());
                let choice = match self.trials.choose(
                    cx,
                    &mut self.ladders,
                    &target,
                    &cuts,
                    at == &target && number == 0 && failures.get(at) != Some(&"repair"),
                    subjects,
                    movers,
                    &self.pins,
                    round,
                    allow_pin,
                    replay,
                ) {
                    Selection::Ready(choice) => {
                        self.trace.unserved.remove(at);
                        choice
                    }
                    Selection::Deferred(skipped) => {
                        self.trace.unserved(at, round, "pin_not_eligible", skipped);
                        continue;
                    }
                    Selection::HardPin(pin) => {
                        adopted.pins.push(StagedPin { target, cause, pin, request });
                        continue;
                    }
                };
                let element = if replay.is_none() {
                    self.record_choice(at, round, request, before, &choice, cx.table)
                } else {
                    None
                };
                if !self.keep_choice(element, &target, &choice) {
                    continue;
                }
                changed |= choice.trial;
                if choice.kind == "old_spelling_alias" {
                    diagnosed.insert(at);
                }
                if matches!(choice.kind, "forwarder" | "old_spelling_alias") {
                    continue;
                }
                (choice, element)
            } else {
                (Choice::pin(subjects), None)
            };
            changed |= self.adopt(target, cause, choice, element, &mut adopted);
        }
        if let Some(cx) = context {
            changed |= self.commit_pins(cx, movers, &mut adopted);
        }
        if !self.pins.is_empty() {
            self.undo_pinned(round, &adopted.keys, adopted.units);
        }
        if let Some(cx) = context {
            self.hold_ties(cx.table, movers, round);
            if !diagnosed.is_empty() {
                self.widen_aliases(cx, movers, round, failures, diagnosed);
            }
        }
        self.steps += u64::from(changed);
        changed
    }

    // A declaration-identity constraint survives a fresh plan. Sharing the
    // current map's write only forces a reset in this projection. Keep the
    // sets disjoint even if a later judgment pins a previously reset key.
    fn hold_ties(&mut self, table: &Physical, movers: &BTreeSet<Digest>, round: u64) {
        if self.pins.is_empty() {
            return;
        }
        let identities = table
            .close(self.pins.iter().filter(|key| !self.trials.pending.contains_key(key)).copied());
        let repairs = identities
            .intersection(movers)
            .filter(|k| !self.withdrawal.entities.contains(k))
            .map(|&k| (k, "same_side"))
            .collect();
        self.pin_related(&repairs, round);
        self.shared_writes.retain(|key| !self.pins.contains(key));
        let (reset, _, _) = self.close_writes(&BTreeMap::new(), table, movers, identities);
        self.shared_writes.extend(reset);
    }

    // Complete a previous step-back before issuing another judgment.
    // Each retry strictly reduces the live set, even at the round limit.
    fn repair_recheck(
        &mut self,
        failure: RecheckFailure,
        table: &Physical,
        live: &BTreeSet<Digest>,
        round: Option<u64>,
    ) -> bool {
        let (RecheckFailure::Unit(key), Some(round)) = (failure, round) else { return false };
        if !live.contains(&key) || self.pins.contains(&key) || self.defer_pins() {
            return false;
        }
        let direct = BTreeSet::from([key]);
        let keys = table.close([key]).intersection(live).copied().collect();
        let id = self.trace.ledger.audit.propose(
            round,
            &Source::Unit(key),
            "definition_recheck",
            &direct,
            &keys,
            &Value::Null,
            table,
            &self.ladders,
        );
        if !self.trace.ledger.audit.adoptable(id) {
            return false;
        }
        self.pin_related(&BTreeMap::from([(key, "definition_recheck")]), round);
        self.hold_ties(table, live, round);
        true
    }

    /// At the ceiling the terminal image must still undo an independently
    /// refuted write. Match the entire proposed write in the new map, never
    /// a rung number, and never undo a newly formed atomic group this way.
    pub fn resume(&mut self, trace: Trace) {
        self.trace = trace;
        // An earlier trial's transient reader set is not part of this map.
        self.trace.context.clone_from(&self.trace.required);
        self.blame = std::mem::take(&mut self.trace.blame);
        self.history = std::mem::take(&mut self.trace.history);
        self.explain = std::mem::take(&mut self.trace.explain);
        self.evidence = std::mem::take(&mut self.trace.evidence);
        self.steps = self.trace.steps;
        self.trials.records = std::mem::take(&mut self.trace.repairs);
        for (at, rejected) in &self.trace.terminal_resets {
            if self
                .ladders
                .sites
                .get(at)
                .is_some_and(|l| l.unit.is_none() && l.chosen() == rejected)
            {
                self.ladders.undo(at);
            }
        }
    }

    fn pin_related(&mut self, units: &BTreeMap<Digest, &'static str>, round: u64) -> bool {
        let mut changed = false;
        for (&key, &reason) in units {
            if self.pins.insert(key) {
                changed = true;
                let _ = writeln!(self.explain, "adopted\t{key}\tjudge\t{round}\t{reason}\tunit");
                self.evidence.push(json_obj(vec![
                    ("key", Value::Str(key.to_string())),
                    ("verify_round", json_u64(round)),
                    ("reason", Value::Str(reason.into())),
                    ("unit", Value::Bool(true)),
                ]));
                self.trace.ledger.audit.related(key, self.evidence.last_mut().unwrap());
            }
        }
        changed
    }

    fn classes(&self, at: &Site) -> Vec<&'static str> {
        let l = &self.ladders.sites[at];
        let mut classes: Vec<_> = l.reasons.iter().copied().map(Reason::name).collect();
        if self.contested.contains(at) {
            classes.push("contested");
        }
        if self.stringized.contains(at) {
            classes.push("stringized");
        }
        if self.ladders.dropped.contains_key(at) {
            classes.push("crossing");
        }
        if self.ladders.unwritable.contains_key(at) {
            classes.push("unwritable");
        }
        if classes.is_empty() {
            classes.push(if l.rungs().len() == 1 { "unedited" } else { "proposed" });
        }
        classes
    }

    fn class_json(&self, at: &Site) -> Value {
        Value::Array(self.classes(at).into_iter().map(|c| Value::Str(c.into())).collect())
    }

    fn replan(&mut self, map_round: u64, basis_id: Digest, round: u64) {
        let mut counts = BTreeMap::new();
        for at in self.ladders.sites.keys() {
            for class in self.classes(at) {
                *counts.entry(class.to_owned()).or_default() += 1;
            }
        }
        self.trace.replans.push(json_obj(vec![
            ("map_round", json_u64(map_round)),
            (
                "ledger_would_skip",
                json_u64(self.trace.ledger.would_skip.get(&map_round).copied().unwrap_or(0)),
            ),
            ("basis_id", Value::Str(basis_id.to_string())),
            ("verify_round", json_u64(round)),
            ("counts", map_to_json(&counts)),
            ("pins", Value::Array(self.pins.iter().map(|k| Value::Str(k.to_string())).collect())),
        ]));
    }

    fn undo_pinned<'a>(
        &mut self,
        round: u64,
        adopted: &BTreeMap<Digest, PinCause<'a>>,
        mut units: BTreeMap<Digest, PinCause<'a>>,
    ) {
        let affected: Vec<_> = self
            .ladders
            .sites
            .iter()
            .filter(|(_, l)| l.number() != 0)
            .filter_map(|(s, l)| {
                let key =
                    l.subjects.intersection(&self.pins).find(|k| !self.trials.preserves(s, k))?;
                Some((s.clone(), *key))
            })
            .collect();
        // A pin can undo an opening through a sibling in its atomic
        // unit. Credit the first repair that returned it to base.
        let mut restored = BTreeMap::new();
        for (s, key) in &affected {
            if let Some(&cause) = adopted.get(key) {
                if let Some(id) = self.ladders.sites[s].unit {
                    units.entry(id).or_insert(cause);
                } else if !self.trials.pending.is_empty() {
                    restored.insert(s, cause);
                }
            }
            self.ladders.undo(s);
        }
        let (_, settled) = self.trials.settle_openings(&mut self.ladders);
        for (key, at) in settled {
            let cause = self.ladders.sites[&at]
                .unit
                .and_then(|id| units.get(&id))
                .or_else(|| restored.get(&at))
                .copied()
                .unwrap_or(PinCause {
                    at: &at,
                    round,
                    rung: 0,
                    kind: "step_back",
                    reason: "opening",
                });
            self.record_pin(key, cause);
        }
    }

    // Keep prior adoptions in per-pass blame. The top-level list is
    // the current map plus any settled local choices, one row per key.
    fn active_evidence(&self) -> Value {
        let active = self.trace.ledger.previous.as_ref().map(|b| &b.pins);
        let mut seen = BTreeSet::new();
        let mut rows: Vec<_> = self
            .evidence
            .iter()
            .rev()
            .filter(|row| {
                let Some(key) = row.get("key").and_then(Value::as_str).and_then(Digest::from_hex)
                else {
                    return true;
                };
                self.trace.replacement.as_ref().map_or_else(
                    || active.is_none_or(|set| set.contains(&key)) || self.pins.contains(&key),
                    |target| target.contains(&key),
                ) && seen.insert(key)
            })
            .cloned()
            .collect();
        rows.reverse();
        Value::Array(rows)
    }

    fn comparison_label(&self, at: &Site) -> &'static str {
        self.checked_slots.get(at).map_or("reader", |a| match a {
            SiteAnswer::Confirmed => "confirmed",
            SiteAnswer::Blinded => "blinded",
            SiteAnswer::Refuted => "refuted",
            SiteAnswer::Unobserved => "unobserved",
        })
    }

    fn refutations_at(&self, at: &Site) -> Value {
        Value::Array(
            self.history
                .get(at)
                .into_iter()
                .flatten()
                .map(|(round, rung, why)| {
                    json_obj(vec![
                        ("verify_round", json_u64(*round)),
                        ("rung", json_u64(*rung as u64)),
                        ("reason", Value::Str((*why).into())),
                    ])
                })
                .collect(),
        )
    }

    fn report(&self, passes: u64, terminal: Option<u64>) -> Value {
        let mut counts = BTreeMap::new();
        let mut no_candidate = BTreeMap::new();
        let mut unoffered = 0;
        let mut hard = BTreeMap::new();
        let rows = self
            .ladders
            .sites
            .iter()
            .map(|(at, l)| {
                let (path, lo, hi, slot) = coordinates(at);
                let answer = self.comparison_label(at);
                let classes = self.classes(at);
                if l.rungs().len() == 1 {
                    // Count the physical site once even when several
                    // readers or refusal reasons contributed to it.
                    unoffered += u64::from(!l.reasons.is_empty());
                    for &class in &classes {
                        *no_candidate.entry(class.to_owned()).or_default() += 1;
                        if self.trials.hard.contains(at) {
                            *hard.entry(class.to_owned()).or_default() += 1;
                        }
                    }
                }
                for c in &classes {
                    *counts.entry((*c).to_owned()).or_default() += 1;
                }
                json_obj(vec![
                    ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
                    ("lo", json_u64(lo)),
                    ("hi", json_u64(hi)),
                    ("slot", slot),
                    (
                        "classes",
                        Value::Array(classes.into_iter().map(|c| Value::Str(c.into())).collect()),
                    ),
                    ("candidates", json_u64((l.rungs().len() - 1) as u64)),
                    ("rung", json_u64(l.number() as u64)),
                    ("comparison", Value::Str(answer.to_owned())),
                    (
                        "birth_context",
                        self.trace
                            .required
                            .get(at)
                            .map_or_else(|| Value::Array(vec![]), evidence::birth::ids),
                    ),
                    (
                        "base_readers",
                        Value::Array(
                            self.withdrawal
                                .retired
                                .get(at)
                                .into_iter()
                                .flatten()
                                .map(|id| Value::Str(id.to_string()))
                                .collect(),
                        ),
                    ),
                    ("refutations", self.refutations_at(at)),
                ])
            })
            .collect();
        let guards = self.live_guards();
        let mut fields = vec![
            ("ledger", self.trace.ledger.report()),
            ("ledger_skips", self.skipped_sites()),
            ("unserved_site_count", json_u64(self.trace.unserved.len() as u64)),
            ("unserved_sites", Value::Array(self.trace.unserved.values().cloned().collect())),
            ("pins_reverted", json_u64(self.trace.decisions.removed as u64)),
            ("terminal_baseline", self.trace.terminal.map_or(Value::Null, json_u64)),
            ("elements", self.trace.ledger.audit.json()),
            ("spent_repairs", self.trace.ledger.audit.spent()),
            ("provisional_advances", self.trace.ledger.audit.advances()),
            ("unrepaired", self.trace.ledger.audit.unrepaired()),
            ("guard_count", json_u64(guards.len() as u64)),
            ("guards", Value::Array(guards)),
            ("directive_skips", self.skipped_directives()),
            ("judge_rounds", json_u64(passes)),
            ("terminal_verify_round", terminal.map_or(Value::Null, json_u64)),
            ("pins", self.active_evidence()),
            (
                "pending_pins",
                Value::Array(self.trials.pending.values().map(|(row, _)| row.clone()).collect()),
            ),
            ("scheduled_without_context", json_u64(self.trace.scheduled_without_context)),
            ("blame", self.trace.widening.report(self.blame.clone())),
            ("repairs", Value::Array(self.trials.records.clone())),
            ("withdrawal", self.withdrawal.json(&self.trace.ledger.audit.dependencies)),
            ("shared_writes", evidence::keys(&self.shared_writes)),
            ("replans", Value::Array(self.trace.replans.clone())),
            ("step_back_rounds", json_u64(self.steps)),
            ("counts", map_to_json(&counts)),
            ("unoffered", json_u64(unoffered)),
            ("no_candidate_by_class", map_to_json(&no_candidate)),
            ("hard_pin_no_candidate_by_class", map_to_json(&hard)),
            ("sites", Value::Array(rows)),
            ("macro_definitions", Value::Array(self.definitions.clone())),
        ];
        fields.extend(self.trace.budget_report());
        if let Some(schedule) =
            self.trace.decisions.schedule(passes + self.trace.reused, self.trace.terminal.is_some())
        {
            fields.push(("pin_schedule", schedule));
        }
        json_obj(fields)
    }

    // Route every completed comparison through the same decision before
    // recording a single vote. A scheduler defect consumes a comparison
    // but cannot supply a control, refutation or publication verdict.
    fn scheduled_comparison(&mut self, c: &Scheduled<'_>, blame: &mut blame::Round) -> Admission {
        let round = c.verdict.verify_round;
        self.capture_birth(round, c.tracks, c.context.table, c.pins, blame);
        let recheck = std::mem::take(&mut self.trace.rechecking_context);
        if !blame.context_missing.is_empty() {
            self.trace.scheduled_without_context += 1;
            self.blame.push(blame.json(round, &c.overlay, c.checked, c.report));
            self.trace.rechecking_context = self.restore_context(&blame.absent_parents, recheck);
            return Admission::Reschedule;
        }
        self.last_round = round;
        self.observe_judgment(
            c.map,
            c.context.table,
            c.planned,
            c.live,
            c.checked,
            c.verdict,
            c.base_readers,
            blame,
            c.overlay,
        );
        self.trace.decisions.pass = c.pass;
        if c.choosing && !c.budget && !blame.failures.is_empty() {
            self.trace.budget_open = self.open_votes(c, blame);
        }
        if c.choosing
            && self.isolate(blame, c.pins, c.context, c.live, (c.tracks, c.files), c.budget)
        {
            Admission::Isolating
        } else {
            Admission::Judged
        }
    }

    // Commit after the decisions for this comparison and before any
    // further map or judge work. A killed writer leaves earlier files intact.
    fn flush(
        &mut self,
        basis: &Basis<'_>,
        round: u64,
        counts: &Counts,
        terminal: Option<u64>,
    ) -> Result<()> {
        let Some(dir) = &basis.args.rounds_dir else { return Ok(()) };
        let mut doc = json_obj(vec![
            ("map_round", json_u64(basis.round)),
            ("verify_round", json_u64(round)),
            ("site_ladders", self.report(counts.passes.len() as u64, terminal)),
        ]);
        if let (Value::Object(fields), Some(difference)) =
            (&mut doc, self.trace.differences.latest.take())
        {
            fields.push(("input_changes".into(), difference));
        }
        let text = slip_model::json::write_pretty(&doc)
            .map_err(|e| Failure::Input(format!("site ladders {round}: {e}")))?;
        super::write_file_atomic(&dir.join(format!("site-ladders-{round}.json")), text.as_bytes())
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn run(
        mut self,
        basis: &Basis<'_>,
        first_id: Digest,
        offers: &mut Offers,
        plan: &slip_reduce::fold::FoldOutput,
        context: Context<'_>,
        declare: impl Fn(&BTreeSet<Digest>, &BTreeSet<Digest>) -> Result<Declared>,
        driver: &mut Driver,
        basis_id: Digest,
        err: &mut dyn Write,
    ) -> Result<Outcome> {
        let movers: BTreeSet<_> = plan.mover_units.iter().copied().collect();
        let mut previous_stays = BTreeSet::new();
        let mut counts = std::mem::take(&mut self.trace.counts);
        counts.joined = self.ladders.sites.len() as u64;
        // A terminal check does not spend a pass. Its subsequent withdrawals
        // must still reduce again, even if this map had no choosing pass.
        let mut initial = Some(first_id);
        let mut winner = None;
        let mut gate: Option<publication::Verdict> = None;
        let mut stop = "verify_rejected";
        let mut judges = self.trace.judges;
        let mut refutations = std::mem::take(&mut self.trace.refutations);
        let complete = basis.selected.len() == basis.plan.observers.len()
            && basis
                .tracks
                .iter()
                .all(|t| t.round0_status == Status::Ok && t.final_map_failure().is_none())
            && basis.pre_image_gaps(driver, err)?.is_empty();
        let map_pins: BTreeSet<_> = plan.pins.pins.iter().copied().collect();
        let budget = basis.args.judge_rounds;
        let mut terminal = None;
        let mut progress = Progress::default();
        let mut transition = Transition::default();
        let mut pending = None;
        // The terminal reset gets a confirmation, never another choice.
        loop {
            if let Some(round) = pending.take() {
                self.flush(basis, round, &counts, terminal)?;
            }
            if self.trace.end.checks.is_some_and(|left| left == 0 || self.trace.terminal.is_none())
            {
                break;
            }
            if self.trace.replacement.is_none()
                && self.skip_unavailable(&map_pins, context.table, &movers)
            {
                initial = None;
            }
            if self.trace.replacement.is_none() && std::mem::take(&mut self.restored) {
                self.carry_accepted(context.table, &movers, &map_pins);
                initial = None;
            }
            if self.trace.replacement.is_none() && self.withdraw_orphans(&map_pins) {
                initial = None;
            }
            let pass = counts.passes.len() as u64;
            let recheck = self.withdrawal.active();
            let choosing = pass < budget && !recheck && self.trace.terminal.is_none();
            // Only settled pins survive a map. Never judge a projection
            // whose shared opening has already been reset by another pin:
            // the new plan must also recompute its dependent spellings.
            let settled = self.pins.iter().any(|k| !self.trials.pending.contains_key(k));
            if !recheck
                && (self.trace.replacement.is_some() || (settled && self.trace.terminal.is_none()))
            {
                let round = self
                    .trace
                    .ledger
                    .previous
                    .as_ref()
                    .expect("only a judgment can add pins")
                    .verify_round;
                for (key, _) in std::mem::take(&mut self.trials.pending) {
                    self.pins.remove(&key);
                }
                let target = self
                    .trace
                    .replacement
                    .take()
                    .unwrap_or_else(|| map_pins.union(&self.pins).copied().collect());
                self.remember_writes();
                self.trace.ledger.audit.remove_unjudged();
                self.pins = target.difference(&map_pins).copied().collect();
                self.replan(basis.round, basis_id, round);
                self.trace.counts = counts;
                self.trace.blame = self.blame;
                self.trace.steps = self.steps;
                self.trace.explain = self.explain;
                self.trace.evidence = self.evidence;
                self.trace.history = self.history;
                self.trace.repairs = self.trials.records;
                self.trace.judges = judges;
                self.trace.refutations = refutations;
                return Ok(Outcome::Replan(Box::new(Replan {
                    survey: self.survey,
                    pins: target,
                    trace: self.trace,
                })));
            }
            if !complete {
                break;
            }
            self.trials.share_anchors(&mut self.ladders);
            let (id, set) = if let Some(first_id) = initial.take() {
                (first_id, basis.ordinary.clone())
            } else {
                let (id, set, _) = project(
                    basis.store,
                    basis.plan_id,
                    basis.plan,
                    basis.round,
                    basis.selection,
                    basis.request,
                    basis.args.run.jobs.unwrap_or(1).max(1),
                    &self.ladders,
                )?;
                (id, set)
            };
            let unchanged = set.state == SetState::Refused
                && set.refusals.len() == 1
                && set.refusals[0].cause == Cause::NoEdit
                && set.insertions.refusals.is_empty()
                && (!set.files.is_empty() || basis.pass.is_some_and(|p| p.bank.is_some()));
            if !unchanged
                && (set.state != SetState::Accepted
                    || !set.refusals.is_empty()
                    || !set.insertions.refusals.is_empty())
            {
                stop = "pass_abandoned";
                break;
            }
            if unchanged && basis.pass.is_some_and(|p| p.bank.is_some()) {
                stop = "no_advance";
                break;
            }
            let stays = self
                .pins
                .union(&self.withdrawal.entities)
                .chain(&self.shared_writes)
                .copied()
                .collect();
            let applied = if unchanged { &movers } else { &stays };
            if applied != &previous_stays {
                let delta: BTreeSet<_> =
                    applied.symmetric_difference(&previous_stays).copied().collect();
                let affected = basis
                    .tracks
                    .iter()
                    .filter(|t| {
                        t.inputs.iter().any(|path| {
                            context.table.declarations.get(path).is_some_and(|keys| {
                                keys.iter().any(|row| !row.keys.is_disjoint(&delta))
                            })
                        })
                    })
                    .map(|t| t.observer)
                    .collect();
                let live = movers.difference(applied).copied().collect();
                if let Some(failure) =
                    offers.recheck_definitions(basis, context.rule, &live, &affected)?
                {
                    let round = gate.as_ref().map(|v| v.verify_round);
                    if self.repair_recheck(failure, context.table, &live, round) {
                        // Keep the previous successful baseline. The next
                        // attempt rechecks all readers of the cumulative delta.
                        continue;
                    }
                    stop = "pass_abandoned";
                    break;
                }
                previous_stays.clone_from(applied);
            }
            let actions = offers.sweep_actions(&self.ladders);
            let mut choices = offers.sweep_choices(&actions);
            choices.retain(|site, choice| {
                let Some(retired) = self.withdrawal.retired.get(&site.physical()) else {
                    return true;
                };
                let before = choice.joined.readings.len();
                choice.joined.readings.retain(|id, _| !retired.contains(id));
                before == 0 || !choice.joined.readings.is_empty()
            });
            let mut kept = kept_spellings(&set, basis.retained.clone())?;
            kept.retain(|(place, _)| set.kept.binary_search(place).is_ok());
            let mut all_kept = kept.clone();
            judge_sites::kept_spellings(&set, &choices, &mut all_kept);
            let heads = head_obligations(&set, basis.heads)?;
            let blobs = StoreBlobs(basis.store);
            let (mut overlay, lines) = if unchanged {
                (original(&set, id, &all_kept, &blobs)?, LineCounts::default())
            } else {
                slip_apply::build_counted(
                    &set,
                    id,
                    basis.pass.map_or(&DiskFiles as &dyn slip_apply::Files, |p| p),
                    &all_kept,
                    &heads,
                    &mut |_, bytes| blobs.put(bytes).map(|_| ()),
                )
                .map_err(|e| Failure::Input(format!("site ladder apply: {e:?}")))?
            };
            if let Some(bank) = basis.pass.and_then(|p| p.bank) {
                super::passes::include_base(&mut overlay, &bank.overlay);
            }
            let mut sites = judge_sites::bind(&set, &mut overlay, &choices, &kept);
            // Keep a retired reader in scope when a shared slot still has
            // other trials. The judge must check its input identity afresh.
            for (at, candidate) in choices.keys().zip(&mut sites) {
                if let Some(retired) = self.withdrawal.retired.get(&at.physical())
                    && let Some(readers) = &mut candidate.readers
                {
                    for &id in retired {
                        readers
                            .insert(id, slip_verify::run::migration::CandidateReading::BaseInputs);
                    }
                }
            }
            overlay.validate().map_err(Failure::Input)?;
            let problem = |e| commands::store_failure(basis.store.root(), &e);
            let overlay_id = basis
                .store
                .publish_object(Object::Overlay, &overlay.to_bytes())
                .map_err(problem)?;
            let overlay = Arc::new(overlay);
            let image = Image::overlay(overlay_id, Arc::clone(&overlay));
            // EDTS NoEdit is an identity image. The judge and the emitted
            // declaration must agree that *all* keys stayed, including any
            // sharing the opening undone for a different, pinned subject.
            let created = self.trials.created(&set);
            let mut round =
                if choosing { driver.take_round()? } else { driver.take_gate_round()? };
            let declared = declare(applied, &created)?;
            let mut declared_id =
                basis.store.publish_declared(&declared.to_bytes()).map_err(problem)?;
            let cached = choosing
                .then(|| {
                    self.restore(&restore::Input {
                        basis,
                        overlay_id,
                        declared_id,
                        sites: &sites,
                        created: &created,
                        set: &set,
                    })
                })
                .flatten();
            let source = cached.as_ref().map(|saved| saved.source);
            let (report, checked, evidence, cpu) = if let Some(saved) = cached {
                self.trace.reused += 1;
                self.trials.read_imports(basis.store, &set, &overlay, &saved.evidence.imports);
                (saved.report, saved.checked, saved.evidence, 0)
            } else {
                let mut cpu = 0;
                let mut first = Some(declared);
                let comparison =
                    driver.compare_imports(overlay_id, round, created, |round, created| {
                        // A missing shadow on a repeat cannot survive from the first comparison.
                        let mut evidence = crate::verify_diagnostics::Evidence::new();
                        if basis.args.rounds_dir.is_some() {
                            evidence.inputs = Some(Arc::default());
                        }
                        let declared = if let Some(initial) = first.take() {
                            initial
                        } else {
                            let updated = declare(applied, created)?;
                            declared_id = basis
                                .store
                                .publish_declared(&updated.to_bytes())
                                .map_err(problem)?;
                            updated
                        };
                        judges += 1;
                        let (report, checked, cost) = basis.compare(
                            round,
                            (overlay_id, &image),
                            (&declared, declared_id),
                            &sites,
                            Some(&mut evidence),
                            err,
                        )?;
                        cpu += cost;
                        self.trials.read_imports(basis.store, &set, &overlay, &evidence.imports);
                        Ok(((report, checked, evidence), self.trials.created(&set)))
                    })?;
                match comparison {
                    std::ops::ControlFlow::Continue((last, (report, checked, evidence))) => {
                        round = last;
                        (report, checked, evidence, cpu)
                    }
                    std::ops::ControlFlow::Break(reason) => {
                        gate = None;
                        stop = reason;
                        break;
                    }
                }
            };
            if !choosing {
                self.trace.end.observe(&overlay, &self.withdrawal);
            }
            if recheck {
                self.withdrawal.rechecks.push(round);
            } else if !choosing {
                terminal = Some(round);
            }
            let created = self.trials.created(&set);
            let input = restore::Input {
                basis,
                overlay_id,
                declared_id,
                sites: &sites,
                created: &created,
                set: &set,
            };
            pending = Some(round);
            let mut verdict =
                publication::verdict_of(&report, &checked, &overlay, round, BTreeSet::new());
            self.differences(basis.selected, &verdict, &overlay, &set, &report, &evidence);
            let mut blame = blame::Round::default();
            let live = movers.difference(applied).copied().collect();
            if !verdict.missing.is_empty() {
                // A lost reader cannot refute an edit or confirm a retired
                // reader's base image. Record this attempt without making
                // any choice from the partial comparison.
                self.last_round = round;
                self.checked_slots.clear();
                self.observe_judgment(
                    basis.round,
                    context.table,
                    &plan.pins.pins,
                    &live,
                    &checked,
                    &verdict,
                    &BTreeSet::new(),
                    &mut blame,
                    overlay_id,
                );
                self.blame.push(blame.json(round, &overlay_id, &checked, &report));
                self.summarize(self.evidence.len(), self.trials.records.len());
                if choosing {
                    record(&mut counts, &checked, round, cpu, overlay_id, &blame);
                }
                gate = Some(verdict);
                stop = "incomplete_verification";
                break;
            }
            super::pending::classify_with(
                basis.store,
                |id| self.survey.pending_sites.get(&id).copied().flatten(),
                &report,
                &overlay,
                &mut verdict,
            )?;
            let mut base_readers = report.migration_base_readers();
            withdraw::retain_original_base_readers(&mut base_readers, basis.tracks, &overlay);
            if self.withdrawal.retired.values().any(|readers| !readers.is_subset(&base_readers)) {
                self.checked_slots.clear();
                self.observe_judgment(
                    basis.round,
                    context.table,
                    &plan.pins.pins,
                    &live,
                    &checked,
                    &verdict,
                    &BTreeSet::new(),
                    &mut blame,
                    overlay_id,
                );
                self.blame.push(blame.json(round, &overlay_id, &checked, &report));
                stop = "pass_abandoned";
                break;
            }
            self.tag_diagnostics(context.table, &verdict, &overlay, &evidence.diagnosed);
            self.directive_diagnostics(context, &verdict, &overlay, &evidence.diagnosed);
            let mut refuted = withdraw::Refuted::default();
            self.checked_slots.clear();
            let bindings = report.migration_refuted_bindings();
            for ((at, candidate), answer) in choices.keys().zip(&sites).zip(&checked.sites) {
                self.checked_slots.insert(at.physical(), *answer);
                if *answer == SiteAnswer::Refuted {
                    blame.binding(at.physical(), self.ladders.sites[&at.physical()].number() != 0);
                    refuted.observe(
                        &at.physical(),
                        candidate,
                        &bindings,
                        &base_readers,
                        &self.ladders,
                        &mut blame.sites.entry(at.physical()).or_default().helped,
                    );
                }
            }
            blame.failed_bindings = bindings;
            self.survey.alias_slots = self.trials.alias_slots();
            blame.attribute(
                &self.survey,
                &overlay,
                &self.ladders,
                &movers,
                &verdict,
                &report,
                &evidence,
            );
            // Incomplete parses already have their own votes. An otherwise
            // publishable comparison must also account for every applied
            // import. A missing group refutes the insertion that needs it.
            let ready = publishable(&checked, &verdict, choices.len(), basis.plan.observers.len());
            if ready && blame.can_accept() {
                for slot in self.trials.missing_imports(&set) {
                    blame.missing_import(slot);
                }
            }
            self.trials.charge_created(&self.ladders, &mut blame);
            for (slot, ids) in std::mem::take(&mut self.nomination_votes) {
                blame.repair_vote(&slot, &ids);
            }
            if !self.paired.is_empty() {
                blame.original_routes(
                    &self.survey,
                    &overlay,
                    context.table,
                    &self.paired,
                    &evidence.diagnosed,
                );
            }
            self.trace.ledger.audit.charge_directives(&self.ladders, &mut blame);
            self.trace.ledger.audit.charge_placements(
                context.table,
                &self.ladders,
                &mut blame,
                round,
            );
            self.splits = std::mem::take(&mut blame.splits);
            let undo = blame.rejected_pairs(
                if self.trace.isolation.is_some() {
                    self.paired.clear();
                    BTreeSet::new()
                } else {
                    std::mem::take(&mut self.paired)
                },
                basis.tracks,
                &verdict,
                &self.ladders,
                self.trace.ledger.previous.as_ref().map(|j| &j.rejected),
            );
            self.attribute(&verdict, &overlay, &evidence.diagnosed, &mut blame.failures);
            // A rejected spelling steps first. On exhaustion, keep the
            // split entity together in the fresh plan. Missing readings
            // and unkeyed stale counts never constitute a diagnosis.
            for key in self.declarations.split_diagnostics(
                context.table,
                &overlay,
                &self.ladders,
                &blame.failures,
            ) {
                blame.units.entry(key).or_insert("diagnostic");
            }
            // Ownership and unconditional spellings have independent
            // evidence even when every candidate reader agrees. An unfit
            // C-linkage keep still does not identify a broken choice.
            let clean = ready && blame.can_accept();
            blame.reused_from = source;
            // A reused control does not consume a judgment. While isolating,
            // leave one comparison for the selected image and one for a
            // withdrawal. Neither image inherits its predecessor's verdict.
            let remaining = budget.saturating_sub(pass + u64::from(source.is_none()));
            let more = remaining != 0;
            let comparison = Scheduled {
                map: basis.round,
                tracks: basis.tracks,
                files: &overlay.files,
                context,
                pins: &map_pins,
                planned: &plan.pins.pins,
                live: &live,
                checked: &checked,
                verdict: &verdict,
                base_readers: &base_readers,
                overlay: overlay_id,
                report: &report,
                pass: pass + self.trace.reused + u64::from(source.is_none()),
                choosing,
                budget: remaining > end_state::RESERVE,
            };
            match self.scheduled_comparison(&comparison, &mut blame) {
                Admission::Reschedule => {
                    if self.trace.end.checks.is_some() {
                        gate = None;
                        break;
                    }
                    if self.trace.end.entered && !comparison.budget {
                        self.trace.end.checks = Some(remaining);
                        self.finish_reservation(&map_pins, false);
                    }
                    if choosing {
                        record(&mut counts, &checked, round, cpu, overlay_id, &blame);
                    }
                    continue;
                }
                Admission::Isolating => {
                    self.trace.end.entered = true;
                    self.trace.remember_control(round, plan, &evidence);
                    if !comparison.budget {
                        self.trace.end.checks = Some(remaining);
                    }
                    self.blame.push(blame.json(round, &overlay_id, &checked, &report));
                    refutations.append(&mut blame.refutations);
                    record(&mut counts, &checked, round, cpu, overlay_id, &blame);
                    self.retain_control(
                        &input,
                        round,
                        source.unwrap_or(round),
                        report,
                        checked,
                        evidence,
                    );
                    gate = Some(verdict);
                    transition = Transition::default();
                    progress = Progress::default();
                    continue;
                }
                Admission::Judged => {}
            }
            if choosing {
                let kept = self.trace.ledger.audit.kept_writes();
                self.trace.replacement = self.trace.ledger.audit.decide(
                    &mut self.trace.decisions,
                    &map_pins,
                    &blame,
                    &self.ladders,
                );
                if kept && self.trace.replacement.is_none() && self.trace.ledger.complete {
                    self.trace.ledger.audit.control_inputs(basis.tracks, &overlay.files);
                }
                self.save_best(&map_pins, &blame, context.table, &live);
                self.trace.remember_control(round, plan, &evidence);
            }
            self.retain_accepted(context.table, &live);
            self.blame.push(blame.json(round, &overlay_id, &checked, &report));
            refutations.append(&mut blame.refutations);
            if self.decide_withdrawal() {
                gate = Some(verdict);
                continue;
            }
            if !clean && !self.can_widen(overlay_id, &overlay, &report) {
                gate = Some(verdict);
                break;
            }
            if choosing && blame.issue_stop().is_none() && !clean {
                if (self.trace.end.entered || measuring_without_pins()) && remaining <= end_state::RESERVE {
                    self.trace.end.checks = Some(remaining);
                    self.trace.replacement = None;
                    self.select_best(&map_pins);
                    record(&mut counts, &checked, round, cpu, overlay_id, &blame);
                    gate = Some(verdict);
                    continue;
                }
                if !more && self.trace.saved.is_some() {
                    self.trace.replacement = None;
                    self.select_at_limit(&map_pins, context.table);
                    record(&mut counts, &checked, round, cpu, overlay_id, &blame);
                    gate = Some(verdict);
                    continue;
                }
                if self.trace.replacement.is_some() {
                    self.step_before_replan(&mut blame, round, context, &live);
                    record(&mut counts, &checked, round, cpu, overlay_id, &blame);
                    gate = Some(verdict);
                    continue;
                }
            }
            if choosing && !undo.is_empty() && blame.issue_stop().is_none() {
                let mut pins = BTreeMap::new();
                for at in undo {
                    self.trace.ledger.audit.retry_requesters(&at, &mut progress);
                    self.history.entry(at.clone()).or_default().push((
                        round,
                        self.ladders.sites[&at].number(),
                        "directive_pair",
                    ));
                    self.ladders.undo(&at);
                    let origin = match &at {
                        Site::Insert(_) => self.missing_view.remove(&at),
                        Site::Range(_) => Some(at),
                    };
                    if let Some(origin) = origin
                        && !self.after_nomination(&origin, context, round)
                    {
                        pins.insert(origin, "directive_pair");
                    }
                }
                if !pins.is_empty() {
                    self.step(&pins, round, false, &movers, Some(context));
                }
                self.steps += 1;
                gate = Some(verdict);
                if choosing {
                    record(&mut counts, &checked, round, cpu, overlay_id, &blame);
                }
                self.summarize(self.evidence.len(), self.trials.records.len());
                continue;
            }
            let waiting = std::mem::take(&mut self.waiting_for_pins);
            let fresh = progress.observe(&self.ladders, &blame, &verdict) || waiting;
            let replay = transition.compare(&mut self, &blame.failures, context.table, choosing);
            let decision = gate.insert(verdict);
            if choosing {
                record(&mut counts, &checked, round, cpu, overlay_id, &blame);
            }
            if let Some(reason) = blame.issue_stop() {
                stop = reason;
                break;
            }
            if clean {
                // A bank reads sidecars at the worker round, not the checkpoint.
                if let Some(source) = source {
                    decision.verify_round = source;
                }
                self.placement = evidence;
                self.summarize(self.evidence.len(), self.trials.records.len());
                basis.publish(&set, id)?;
                winner = Some(Winner {
                    carried: None,
                    set_id: id,
                    set,
                    final_image: Some((overlay_id, overlay, lines)),
                    sites: choices.into_keys().collect(),
                    rejected: None,
                });
                stop = if unchanged { "base_verified" } else { "refusal_free" };
                break;
            }
            if self.trace.end.checks == Some(0) {
                // A failed last comparison cannot authorize another reset.
                break;
            }
            // A failed trial is a new refutation even when the judge
            // attributes it to the same original spelling. A terminal
            // verification never changes the image or adopts more pins.
            if let Some(mut batch) = replay {
                batch.limit = false;
                transition.apply(&mut self, &batch, round, context, &movers);
                // Even undoing the final hard pin changes the image.
                continue;
            }
            let withdrew = choosing
                && self.trials.rejected_trials(
                    &mut self.ladders,
                    &mut blame.failures,
                    &mut self.pins,
                );
            // Rejection just removed the wrap. Read the original site's
            // evidence in the restored context, not under the failed cut.
            let restored;
            let context_live = if withdrew {
                restored = movers
                    .difference(&self.pins)
                    .filter(|key| {
                        !self.shared_writes.contains(key) && !self.withdrawal.entities.contains(key)
                    })
                    .copied()
                    .collect();
                &restored
            } else {
                &live
            };
            let retry = choosing && self.prepare_retries(&mut blame, context.table, context_live);
            if choosing && (fresh || withdrew || retry) {
                let batch = Batch {
                    failures: blame.failures.clone(),
                    units: blame.units.clone(),
                    limit: false,
                    evidence_round: Some(round),
                };
                let changed = transition.apply(&mut self, &batch, round, context, &movers);
                self.steps += u64::from(withdrew && !changed);
                if blame.retry(changed || withdrew || retry) {
                    continue;
                }
            } else {
                self.summarize(self.evidence.len(), self.trials.records.len());
                for (at, &why) in &blame.failures {
                    let number = self.ladders.sites[at].number();
                    self.history.entry(at.clone()).or_default().push((round, number, why));
                }
            }
            if choosing
                && blame.no_verdict.is_empty()
                && blame.failures.is_empty()
                && blame.units.is_empty()
                && self.discard_unobserved(false)
            {
                continue;
            }
            if choosing && blame.no_verdict.is_empty() {
                if let Some(target) =
                    self.trace.ledger.audit.next_batch(&mut self.trace.decisions, &map_pins)
                {
                    self.trace.replacement = Some(target);
                    continue;
                }
                if self.select_best(&map_pins) {
                    if measuring_without_pins() {
                        self.trace.end.checks = Some(remaining.min(end_state::RESERVE));
                    }
                    continue;
                }
            }
            // The default publication gate may freeze a reader. A subset
            // never inherits the old verdict, even in unshared files.
            if !self.propose_withdrawal(
                basis.tracks,
                decision,
                context.table,
                &movers,
                basis.round,
                refuted,
            ) {
                if decision.issues.iter().any(super::issues::Issue::ownership) {
                    stop = "unresolved_ownership";
                } else if !checked.failed_spellings.is_empty() {
                    stop = "unresolved_spelling";
                }
                break;
            }
        }
        if let Some(round) = pending {
            self.flush(basis, round, &counts, terminal)?;
        }
        if stop == "verify_rejected"
            && !self.trace.end.entered
            && winner.is_none()
            && counts.passes.len() as u64 >= budget
            && gate.as_ref().is_some_and(|v| !v.rejected.is_empty() && v.missing.is_empty())
        {
            stop = end_state::NO_RESERVE;
        }
        // WP-463 permits a terminal confirmation, then each withdrawal
        // removes a write, holds a mover or retires a site/reader pair.
        // Repairs can add sites during choosing. Withdrawal changes rungs
        // and readings only, so the final inventory includes those sites.
        let sites = self.ladders.sites.len() as u64;
        // Each rejected trial and its restoration cost two judgments.
        // A retry adds a new edited file, whose write is gone on success.
        // At most one final restoration can end without a retry.
        let extra = if self.trace.ledger.restored_withdrawal {
            sites.saturating_add(1).saturating_mul(2)
        } else {
            0
        };
        let withdrawal_bound = 1u64
            .saturating_add(extra)
            .saturating_add(sites)
            .saturating_add(movers.len() as u64)
            .saturating_add(sites.saturating_mul(basis.plan.observers.len() as u64));
        debug_assert!(
            self.withdrawal.rechecks.len() as u64 + u64::from(terminal.is_some())
                <= withdrawal_bound
        );
        // One additional comparison per changed advertisement, including replans.
        let bound = budget.saturating_add(withdrawal_bound);
        debug_assert!(judges <= bound.saturating_add(driver.import_rechecks.len() as u64));
        Ok(Outcome::Done(Box::new(self.finish(
            winner,
            stop,
            counts,
            terminal,
            gate,
            context.table,
            &movers.iter().chain(&plan.stayer_units).copied().collect(),
            judges,
            withdrawal_bound,
            refutations,
        ))))
    }

    fn attribute(
        &self,
        verdict: &publication::Verdict,
        overlay: &Overlay,
        evidence: &crate::verify_diagnostics::Diagnostics,
        failures: &mut BTreeMap<Site, &'static str>,
    ) {
        let mut points = BTreeMap::<usize, BTreeSet<u64>>::new();
        for &(file, offset) in verdict.rejected.values().flat_map(|r| &r.points) {
            points.entry(file).or_default().insert(offset);
        }
        // A trial is judged against this image. A point from an earlier
        // image cannot implicate this opening, even at the same offset.
        for point in verdict
            .rejected
            .keys()
            .filter_map(|id| evidence.get(id))
            .flat_map(|u| &u.diagnostics)
            .flat_map(|d| &d.sites)
            .filter(|p| matches!(p.kind, crate::verify_diagnostics::Kind::Caret))
        {
            let Some(i) = overlay.find(&point.file.path) else { continue };
            let post = &overlay.files[i].post;
            if post.content == point.file.content && post.size == point.file.size {
                points.entry(i).or_default().insert(u64::from(point.lo));
            }
        }
        self.trials.attribute_openings(overlay, &points, failures);
    }

    #[allow(clippy::too_many_arguments)]
    fn finish(
        mut self,
        winner: Option<Winner>,
        stop: &str,
        counts: Counts,
        terminal: Option<u64>,
        gate: Option<publication::Verdict>,
        table: &Physical,
        owned: &BTreeSet<Digest>,
        judges: u64,
        withdrawal_bound: u64,
        refutations: Vec<super::issues::Issue>,
    ) -> ResultOfPass {
        if winner.is_none() {
            // No speculative write is the pass result after abandonment.
            // A failed last comparison describes the attempted image only.
            self.ladders.reset_all();
            self.settle_reset(gate.as_ref().map_or(0, |v| v.verify_round), "abandoned", stop);
        }
        for (_, (record, line)) in std::mem::take(&mut self.trials.pending) {
            self.evidence.push(record);
            self.explain.push_str(&line);
        }
        let mut report = self.report(counts.passes.len() as u64, terminal);
        let image =
            winner.as_ref().and_then(|w| w.final_image.as_ref()).map(|(_, o, _)| o.as_ref());
        let mut census = census::Census::measure(table, &self.declarations, &self.ladders, image);
        if let (Some(w), Some(image)) = (&winner, image) {
            census.account_wraps(&self.trials, &w.set, image);
        }
        census.applied.retain(|k| owned.contains(k));
        if winner.is_some() && stop != "base_verified" {
            census.reconcile(&self.placement, owned, &self.ladders, &self.history);
        }
        census.report(&mut report);
        self.trace.end.report(
            &mut report,
            stop,
            gate.as_ref(),
            winner.as_ref().map(|_| census.applied.len()),
            owned.len(),
        );
        let anchors: BTreeMap<_, _> =
            winner.as_ref().into_iter().flat_map(|w| self.trials.live_anchors(&w.set)).collect();
        if let Value::Object(fields) = &mut report {
            fields.push((
                "namespace_anchor_residue".into(),
                Value::Array(anchors.iter().map(|(slot, anchor)| anchor.json(slot)).collect()),
            ));
        }
        ResultOfPass {
            routed_report: self.trace.ledger.audit.routed_report(),
            census,
            shared_writes: self.shared_writes,
            judges,
            withdrawal_bound,
            anchors,
            created_units: self.placement.created,
            created: winner.as_ref().map(|w| self.trials.created(&w.set)).unwrap_or_default(),
            trials: self.trials,
            winner,
            stop: stop.into(),
            counts,
            report,
            ladders: self.ladders,
            pins: self.pins,
            withdrawn: std::mem::take(&mut self.withdrawal.entities),
            withdrawal_start: self.withdrawal.start,
            frozen: self.withdrawal.frozen(),
            explain: self.explain,
            refutations,
            gate,
        }
    }

    // A finding that names only a declaration refutes its move once.
    // Never manufacture a separate refutation for each use of the key.
    fn repair_units(
        &mut self,
        units: &BTreeMap<Digest, &'static str>,
        round: u64,
        context: Context<'_>,
        movers: &BTreeSet<Digest>,
    ) -> bool {
        let mut changed = false;
        // A declaration diagnostic can name an invocation argument
        // rather than the namespace token. Preserve that unit attribution
        // and record the rung it withdraws from the shared definition.
        if !units.is_empty() {
            for range in self.ladders.bodies.keys() {
                let at = Site::Range(range.clone());
                let l = &self.ladders.sites[&at];
                if l.number() != 0
                    && let Some(&why) = l.subjects.iter().find_map(|k| units.get(k))
                {
                    self.history.entry(at).or_default().push((round, l.number(), why));
                }
            }
        }
        for (&target, &reason) in units {
            if self.exhausted_units.contains(&target)
                || !self.trace.ledger.audit.eligible(round, &Source::Unit(target), &self.ladders)
            {
                continue;
            }
            let keys: BTreeSet<_> =
                context.table.close([target]).intersection(movers).copied().collect();
            let skipped = super::repairs::REPAIR_ORDER
                .into_iter()
                .map(|kind| {
                    json_obj(vec![
                        ("kind", Value::Str(kind.into())),
                        ("reason", Value::Str("unit_without_site".into())),
                    ])
                })
                .collect();
            self.trials.records.push(json_obj(vec![
                ("kind", Value::Str("hard_pin".into())),
                ("verify_round", json_u64(round)),
                ("target", Value::Str(target.to_string())),
                ("keys", Value::Array(keys.iter().map(|k| Value::Str(k.to_string())).collect())),
                ("skipped", Value::Array(skipped)),
                ("created", Value::Array(vec![])),
                ("text", Value::Str(String::new())),
            ]));
            let id = self.trace.ledger.audit.propose(
                round,
                &Source::Unit(target),
                "hard_pin",
                &BTreeSet::from([target]),
                &keys,
                self.trials.records.last().unwrap(),
                context.table,
                &self.ladders,
            );
            if !self.trace.ledger.audit.adoptable(id) {
                continue;
            }
            self.impacts.push(Impact {
                source: Source::Unit(target),
                kind: "hard_pin",
                keys: keys.clone(),
            });
            for key in keys {
                let added = self.pins.insert(key);
                if added || self.trials.pending.remove(&key).is_some() {
                    changed |= added;
                    let _ =
                        writeln!(self.explain, "adopted\t{key}\tjudge\t{round}\t{reason}\tunit");
                    self.evidence.push(json_obj(vec![
                        ("key", Value::Str(key.to_string())),
                        ("verify_round", json_u64(round)),
                        ("reason", Value::Str(reason.into())),
                        ("unit", Value::Bool(true)),
                        ("repair", Value::Str("hard_pin".into())),
                        ("classes", Value::Array(vec![Value::Str("unit".into())])),
                        ("target", Value::Str(target.to_string())),
                    ]));
                    self.trace.ledger.audit.pin(id, key, self.evidence.last_mut().unwrap());
                }
            }
        }
        changed
    }
}

fn record(
    counts: &mut Counts,
    checked: &MigrationReport,
    round: u64,
    cpu: u64,
    id: Digest,
    blame: &blame::Round,
) {
    if blame.reused_from.is_some() {
        return;
    }
    let failures = &blame.failures;
    let n = |a| checked.sites.iter().filter(|s| **s == a).count() as u64;
    let mut classes = BTreeMap::new();
    for &why in failures.values() {
        *classes.entry(why.to_owned()).or_default() += 1;
    }
    let pass = Pass {
        verify_round: round,
        verify_cpu_ns: cpu,
        overlay: id,
        preview: false,
        classes,
        plan: 0,
        post: n(SiteAnswer::Confirmed),
        refuted: failures.len() as u64,
        unobserved: n(SiteAnswer::Unobserved),
        blinded: n(SiteAnswer::Blinded),
        unattributed: blame.unattributed.clone(),
    };
    counts.post = pass.post;
    counts.refuted += pass.refuted;
    counts.blinded += pass.blinded;
    counts.unobserved += pass.unobserved;
    counts.unattributed.clone_from(&pass.unattributed);
    counts.passes.push(pass);
}

// EDTS represents no writes with the NoEdit sentinel. Judge an actual
// identity overlay in that case, checking every re-read against the base.
pub(super) fn original(
    set: &EditSet,
    id: Digest,
    kept: &[(slip_model::edits::Place, Digest)],
    blobs: &StoreBlobs<'_>,
) -> Result<Overlay> {
    let mut files = Vec::new();
    for file in &set.files {
        let bytes = DiskFiles.read(&file.path).map_err(|e| Failure::Input(e.to_string()))?;
        if bytes.len() as u64 != file.size
            || slip_model::hash::content_digest(&bytes) != file.content
        {
            return Err(Failure::Input("migration base changed during judge".into()));
        }
        blobs.put(&bytes).map_err(|e| Failure::Input(e.to_string()))?;
        let pre = Content { size: file.size, content: file.content };
        files.push(OverlayFile { path: file.path.clone(), pre, post: pre, spans: vec![] });
    }
    let mut spellings: Vec<_> = kept
        .iter()
        .map(|(p, key)| Obligation { file: p.file, lo: p.lo, hi: p.hi, key: *key })
        .collect();
    spellings.sort_unstable();
    spellings.dedup();
    Ok(Overlay {
        edits: id,
        files,
        spellings,
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    })
}

// Only the display inventories change. The checked, published plan basis
// remains immutable. On abandonment the banked image is the original tree.
pub(super) fn record_sides(
    fold: &mut slip_reduce::fold::FoldOutput,
    result: &ResultOfPass,
    pinned_by: &mut BTreeMap<Digest, BTreeSet<String>>,
) -> std::result::Result<(), String> {
    let pins = &result.pins;
    let withdrawn = &result.withdrawn;
    let cascade: BTreeSet<_> = result
        .frozen
        .iter()
        .filter(|reader| reader.failure.cause == publication::WITHDRAWAL_CASCADE)
        .flat_map(|reader| reader.units.keys().copied())
        .collect();
    let identity = result.stop == "base_verified";
    let moved = result.winner.is_some() && !identity;
    let owned = fold.mover_units.iter().chain(&fold.stayer_units).copied().collect();
    for &key in &fold.mover_units {
        let pinned = pins.contains(&key);
        let frozen = withdrawn.contains(&key);
        let held = result.census.held.get(&key);
        if moved && result.census.applied.contains(&key) {
            continue;
        }
        if pinned {
            pinned_by.entry(key).or_default().insert("judge".into());
        }
        fold.stayer_units.push(key);
        fold.stay_why.push(slip_reduce::fold::StayWhy {
            key,
            name: fold.physical.as_ref().and_then(|t| t.label(&key)).unwrap_or_default().to_owned(),
            rule: if frozen {
                Some(slip_model::migrate::StayReason::S8Frozen)
            } else {
                pinned.then_some(slip_model::migrate::StayReason::S6Pin)
            },
            arm: if pinned {
                "pin"
            } else if cascade.contains(&key) {
                publication::WITHDRAWAL_CASCADE
            } else if frozen {
                publication::FROZEN_CAUSE
            } else if result.shared_writes.contains(&key) {
                "shared_write"
            } else if result.winner.is_none() {
                "abandoned"
            } else if identity {
                "base"
            } else {
                held.expect("unselected declaration")
            }
            .into(),
            via: Vec::new(),
            via_count: 0,
            at: None,
        });
    }
    fold.stayer_units.retain(|key| !result.census.applied.contains(key));
    fold.stayer_units.sort_unstable();
    fold.stay_why.retain(|w| !result.census.applied.contains(&w.key));
    fold.stay_why.sort_unstable_by_key(|w| w.key);
    fold.mover_units = result.census.applied.iter().copied().collect();
    if let Some(table) = &fold.physical {
        fold.adl_reach_lost = table.reach_lost(&|key| fold.mover_units.binary_search(key).is_err());
    }
    census::check(&fold.mover_units, &result.census.applied, &fold.stayer_units, &owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_reduce::ladder::{Piece, Proposal, Rung};

    #[test]
    fn wp465_recheck_requires_a_new_live_unit_and_a_preceding_judgment() {
        let mut pass = Sweep::default();
        let [subject, tied, spare, inactive, withdrawn] = [1, 2, 3, 4, 5].map(|i| Digest([i; 32]));
        let at = site(b"/part.h", 1, 2);
        let independent = site(b"/part.h", 3, 4);
        let keep = site(b"/other.h", 1, 2);
        for (s, subjects) in
            [(&at, vec![tied]), (&independent, vec![subject, spare]), (&keep, vec![spare])]
        {
            pass.proposals.add(Proposal {
                site: s.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
                subjects,
                unit: vec![],
            });
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let live = BTreeSet::from([subject, tied, spare]);
        let mut table = Physical::default();
        table.tie(subject, inactive);
        table.tie(inactive, tied);
        table.tie(tied, withdrawn);
        p.withdrawal.entities.insert(withdrawn);
        let error = RecheckFailure::Unit(subject);
        assert!(!p.repair_recheck(RecheckFailure::Unavailable, &table, &live, Some(1)));
        assert!(!p.repair_recheck(error, &table, &live, None));
        assert!(!p.repair_recheck(RecheckFailure::Unit(inactive), &table, &live, Some(1)));
        assert!(p.pins.is_empty());
        assert!(p.repair_recheck(error, &table, &live, Some(1)));
        assert_eq!(p.pins, BTreeSet::from([subject, tied]));
        assert_eq!(p.ladders.sites[&at].number(), 0);
        assert_eq!(p.ladders.sites[&independent].number(), 0);
        assert_eq!(p.ladders.sites[&keep].number(), 1);
        assert!(!p.repair_recheck(error, &table, &live, Some(1)));
        assert_eq!(p.evidence.len(), 2);
        assert_eq!(p.evidence[0].get("reason"), Some(&Value::Str("definition_recheck".into())));
        assert_eq!(p.evidence[1].get("reason"), Some(&Value::Str("same_side".into())));
        assert_eq!(p.evidence[0].get("direct"), Some(&Value::Bool(true)));
        assert_eq!(p.evidence[1].get("direct"), Some(&Value::Bool(false)));
        assert_eq!(p.evidence[1].get("via"), Some(&Value::Str(inactive.to_string())));
        assert_eq!(p.evidence[1].get("edge"), Some(&Value::Str("other".into())));
        assert_eq!(p.evidence[1].get("element"), p.evidence[0].get("element"));
    }

    #[test]
    fn wp489_terminal_reset_matches_the_independent_write_in_the_new_map() {
        let [same, changed, grouped, sibling, vanished] =
            [1, 3, 5, 7, 9].map(|lo| site(b"/test", lo, lo + 1));
        let write = |text: &[u8]| Rung::replace(vec![Piece::Literal(text.to_vec())]);
        let mut pass = Sweep::default();
        pass.proposals.tie([&grouped, &sibling]);
        for at in [&same, &changed, &grouped, &sibling] {
            let spelling = if at == &changed { write(b"::acme") } else { write(b"acme") };
            pass.proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(0, spelling)],
                subjects: vec![],
                unit: vec![],
            });
        }
        let mut fresh = pass.finish(&Offers::default(), &ContestTally::default());
        let terminal_resets = [&same, &changed, &grouped, &vanished]
            .into_iter()
            .map(|at| (at.clone(), write(b"acme")))
            .collect();
        fresh.resume(Trace { terminal_resets, ..Trace::default() });
        let sites = &fresh.ladders.sites;
        assert_eq!(sites[&same].number(), 0);
        assert_eq!(sites[&changed].chosen(), &write(b"::acme"));
        assert_eq!(sites[&grouped].number(), 1);
        assert_eq!(sites[&sibling].number(), 1);
        assert!(!sites.contains_key(&vanished));
    }

    #[test]
    fn wp468_one_claim_and_one_shared_step() {
        let first = Digest([1; 32]);
        let second = Digest([2; 32]);
        let mut table = Physical::default();
        let range = Range { path: b"/src/h".to_vec(), lo: 13, hi: 19 };
        let at = Site::Range(range.clone());
        let mut body = slip_reduce::fold::Body::default();
        body.subjects.extend([first, second]);
        table.bodies.sites.insert(range.clone(), body);
        let mut pass = Sweep::default();
        let wider = site(&range.path, 13, 30);
        pass.tokens.entry(range.path.clone()).or_default().insert(range.lo, range.hi);
        pass.proposals.add(Proposal {
            site: wider.clone(),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"other".to_vec())]))],
            subjects: vec![],
            unit: vec![],
        });
        pass.proposals.observe(wider.clone(), &[], Reason::MacroBody);
        pass.readers.insert(range.path.clone(), first);
        pass.bodies(&table, b"acme", |_| false).unwrap();
        let mut projection = pass.finish(&Offers::default(), &ContestTally::default());
        // Without observations the only known extent is the token itself.
        let row = &projection.definitions[0];
        assert_eq!(row.get("replacement_lo"), Some(&json_u64(range.lo)));
        assert_eq!(row.get("replacement_hi"), Some(&json_u64(range.hi)));
        let claims: Vec<_> =
            [first, second].into_iter().flat_map(|id| projection.ladders.body_claims(id)).collect();
        assert_eq!(claims, vec![&range]);
        assert_eq!(projection.ladders.sites[&wider].number(), 0);
        assert!(projection.ladders.sites[&wider].reasons.is_empty());
        assert_eq!(projection.ladders.sites[&at].rungs().len(), 2);
        assert_eq!(
            projection.ladders.sites[&at].chosen(),
            &Rung::replace(vec![Piece::Literal(b"acme".to_vec())])
        );
        let failed = BTreeMap::from([(at.clone(), "diagnostic")]);
        let movers = BTreeSet::from([first, second]);
        assert!(projection.step(&failed, 7, false, &movers, None));
        assert_eq!(projection.ladders.sites[&at].number(), 0);
        assert_eq!(projection.pins, movers);
        assert_eq!(projection.history[&at], vec![(7, 1, "diagnostic")]);
        for blocked in [false, true] {
            let mut pass = Sweep::default();
            let b = table.bodies.sites.get_mut(&range).unwrap();
            b.reason = blocked.then(|| "pasted".into());
            let stayers = if blocked { vec![] } else { vec![second] };
            pass.bodies(&table, b"acme", |k| stayers.contains(k)).unwrap();
            assert!(pass.bodies.is_empty());
        }
    }

    #[test]
    fn wp468_shared_definitions_keep_one_failure_per_live_round() {
        let mut pass = Sweep::default();
        let path = b"/defs.h";
        let opening = site(path, 2, 8);
        let first = site(path, 22, 28);
        let second = site(path, 45, 51);
        for at in [&opening, &first, &second] {
            pass.proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                subjects: vec![],
                unit: vec![],
            });
        }
        pass.proposals.tie([&opening, &first, &second]);
        for at in [&first, &second] {
            let Site::Range(range) = at else { unreachable!() };
            pass.bodies.insert(range.clone(), Digest([4; 32]));
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let mut failures =
            BTreeMap::from([(opening.clone(), "diagnostic"), (second.clone(), "lookup")]);
        // The direct failure on the second definition gets its own reason in step.
        for at in [&opening, &second] {
            assert_eq!(p.body_repair(at, 7, &failures), first);
        }
        assert_eq!(p.history[&first], [(7, 1, "diagnostic")]);
        assert!(!p.history.contains_key(&second));
        failures.remove(&second);
        assert_eq!(p.body_repair(&opening, 8, &failures), first);
        assert_eq!(p.history[&first], [(7, 1, "diagnostic"), (8, 1, "diagnostic")]);
        assert_eq!(p.history[&second], [(8, 1, "diagnostic")]);
        p.ladders.undo(&opening);
        let before = p.history.clone();
        p.body_repair(&opening, 9, &failures);
        assert_eq!(p.history, before);

        // An ordinary unit has no definition to select.
        p.ladders.bodies.clear();
        assert_eq!(p.body_repair(&second, 10, &failures), second);
        assert_eq!(p.history, before);
    }

    #[test]
    fn wp468_primary_and_body_writes_rollback_together() {
        check_body_rollback(None);
    }

    #[test]
    fn wp468_member_refutation_repairs_at_the_definition_with_context() {
        let rule = slip_model::migrate::MigrateRule::parse("legacy", "acme").unwrap();
        check_body_rollback(Some(&rule));
    }

    fn check_body_rollback(rule: Option<&slip_model::migrate::MigrateRule>) {
        use slip_model::migrate::body::{BodyUse, Delivery};
        let primary = Digest([3; 32]);
        let member = Digest([4; 32]);
        let path = b"/defs.h";
        let root = Range { path: path.to_vec(), lo: 2, hi: 8 };
        let definition = Range { path: path.to_vec(), lo: 22, hi: 28 };
        let at = Site::Range(definition.clone());
        let opening = Site::Range(root.clone());
        let name = site(path, 34, 40);
        let qualifier = site(path, 45, 51);
        let outside = site(path, 60, 66);
        let owned_root = Range { path: path.to_vec(), lo: 70, hi: 76 };
        for refuted in [&opening, &qualifier, &at] {
            let mut pass = Sweep::default();
            for target in [&opening, &qualifier, &outside] {
                pass.proposals.add(Proposal {
                    site: target.clone(),
                    rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                    subjects: vec![primary],
                    unit: vec![],
                });
            }
            pass.proposals.observe(name.clone(), &[primary], Reason::MacroBody);
            let mut table = Physical::default();
            // A separate root mentioning the owned specialization is not its primary.
            table.root_names.extend([
                root.clone(),
                owned_root.clone(),
                Range { path: path.to_vec(), lo: 80, hi: 86 }, // no proposal
            ]);
            pass.proposals.observe(Site::Range(owned_root.clone()), &[member], Reason::None);
            let mut body = slip_reduce::fold::Body::default();
            body.subjects.extend([primary, member]);
            body.owned_entities.insert(member);
            body.observations.insert(BodyUse {
                lo: definition.lo,
                hi: definition.hi,
                replacement: (15, 60),
                name: "DECL".into(),
                invocation: b"/use.cpp".to_vec(),
                offset: 80,
                line: 3,
                column: 1,
                names: BTreeSet::new(),
                delivery: if refuted == &qualifier {
                    Delivery::Declarator(BTreeSet::from([member]))
                } else {
                    Delivery::Opening(BTreeSet::from([member]))
                },
            });
            table.bodies.sites.insert(definition.clone(), body);
            pass.readers.insert(path.to_vec(), member);
            pass.bodies(&table, b"acme", |_| false).unwrap();
            let mut p = pass.finish(&Offers::default(), &ContestTally::default());
            let id = p.ladders.sites[&at].unit.unwrap();
            assert_eq!(p.ladders.units[&id], [opening.clone(), at.clone(), qualifier.clone()]);
            assert!(p.ladders.sites[&outside].unit.is_none());
            assert_eq!(p.body_repair(&outside, 7, &BTreeMap::new()), outside);
            assert!(p.ladders.sites[&Site::Range(owned_root.clone())].unit.is_none());
            assert!(p.ladders.sites[&name].reasons.is_empty());
            assert_eq!(
                p.survey.body_locations[&at],
                BTreeSet::from([(path.to_vec(), 34, 40), (b"/use.cpp".to_vec(), 80, 81),])
            );
            let [row] = p.definitions.as_slice() else { panic!("expected one definition") };
            assert_eq!(row.get("replacement_lo"), Some(&json_u64(15)));
            assert_eq!(row.get("replacement_hi"), Some(&json_u64(60)));
            let movers = BTreeSet::from([primary, member]);
            assert!(p.judged_step(
                &BTreeMap::from([(refuted.clone(), "diagnostic")]),
                8,
                false,
                &movers,
                rule.map(|rule| Context { table: &table, rule })
            ));
            if rule.is_some() {
                // Repair the definition even when the opening or qualifier
                // failed. The evidence still points at the actual failure.
                let [record] = p.trials.records.as_slice() else { panic!("expected one repair") };
                assert_eq!(record.get("kind").and_then(Value::as_str), Some("macro_body"));
                assert_eq!(record.get("lo"), Some(&json_u64(definition.lo)));
                assert_eq!(record.get("hi"), Some(&json_u64(definition.hi)));
                assert_eq!(record.get("path").and_then(Value::as_str), Some("/defs.h"));
                assert_eq!(p.evidence.len(), movers.len());
                for evidence in &p.evidence {
                    assert_eq!(evidence.get("repair").and_then(Value::as_str), Some("macro_body"));
                    assert_eq!(evidence.get("lo"), Some(&json_u64(coordinates(refuted).1)));
                }
            }
            assert_eq!(p.history[&at], [(8, 1, "diagnostic")]);
            assert_eq!(p.pins, movers);
            assert!(p.ladders.units[&id].iter().all(|m| p.ladders.sites[m].number() == 0));
        }
    }

    #[test]
    fn wp509_declined_and_stringized_writes_start_first_and_units_withdraw_together() {
        let mut pass = Sweep::default();
        let member = site(b"/x.h", 1, 2);
        let other = site(b"/x.h", 3, 4);
        let independent = site(b"/x.h", 5, 6);
        let declined = site(b"/x.h", 7, 8);
        pass.proposals.tie([&member, &other]);
        for at in [&member, &other, &independent, &declined] {
            pass.proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                subjects: vec![Digest([1; 32])],
                unit: vec![],
            });
        }
        pass.proposals.observe(member.clone(), &[], Reason::SpellRejected);
        pass.proposals.observe(declined.clone(), &[], Reason::SpellRejected);
        pass.stringized.extend([other.clone(), independent.clone()]);
        let mut projection = pass.finish(&Offers::default(), &ContestTally::default());
        assert_eq!(projection.ladders.sites[&member].number(), 1);
        assert_eq!(projection.ladders.sites[&other].number(), 1);
        assert_eq!(projection.ladders.sites[&independent].number(), 1);
        assert_eq!(projection.ladders.sites[&declined].number(), 1);
        projection.ladders.undo(&other);
        assert_eq!(projection.ladders.sites[&member].number(), 0);
        assert_eq!(projection.ladders.sites[&other].number(), 0);
        assert_eq!(projection.ladders.sites[&independent].number(), 1);
        assert!(projection.pins.is_empty());
    }

    fn retained_name(selected: Digest, other: Digest) -> SiteProposal {
        use slip_refactor::relocate::requalify::Side;
        SiteProposal {
            path: b"/x.h".to_vec(),
            lo: 1,
            hi: 2,
            proposal: "keep".into(),
            declaration: None,
            retained_spelling: Some(selected),
            found: vec![(Some(selected), Side::S), (Some(other), Side::M)],
            found_breaks_h: false,
            found_refused: false,
            demanded: vec![Side::S],
            head: None,
        }
    }

    #[test]
    fn wp465_refuted_retained_binding_does_not_pin_other_overloads() {
        let selected = Digest([1; 32]);
        let other = Digest([2; 32]);
        let unit = Digest([3; 32]);
        let at = site(b"/x.h", 1, 2);
        let failures = BTreeMap::from([(at.clone(), "diagnostic")]);
        let row = retained_name(selected, other);
        // A retained stayer cannot repair a refutation by pinning a moving
        // overload. Also exercise a moving unit and conflicting unit facts.
        for (units, movers, expected) in [
            (vec![(selected, unit)], vec![other], vec![]),
            (vec![(selected, unit)], vec![selected, unit, other], vec![unit]),
            (vec![(selected, unit), (selected, other)], vec![selected, unit, other], vec![]),
        ] {
            let mut pass = Sweep::new(blame::Survey::with_units(&units));
            pass.observe_name(&row);
            let mut projection = pass.finish(&Offers::default(), &ContestTally::default());
            assert_eq!(projection.ladders.sites[&at].number(), 0);
            let changed = projection.step(&failures, 1, false, &movers.into_iter().collect(), None);
            assert_eq!(changed, !expected.is_empty());
            assert_eq!(projection.evidence.len(), expected.len());
            assert_eq!(projection.pins, expected.into_iter().collect());
        }
    }

    #[test]
    fn wp465_retained_binding_narrows_only_its_own_observer() {
        use crate::worker::{decode_site_proposals, encode_site_proposals};
        use slip_refactor::relocate::requalify::Side;
        let [first, second, sibling, a, b, claim] = [1, 2, 3, 4, 5, 6].map(|n| Digest([n; 32]));
        let at = site(b"/x.h", 1, 2);
        let mut lookup = retained_name(a, b);
        lookup.retained_spelling = None;
        lookup.found = vec![(Some(a), Side::M), (Some(b), Side::M)];
        lookup.demanded = vec![Side::M];
        let mut rows = [retained_name(first, sibling), retained_name(second, sibling), lookup];
        for _ in 0..2 {
            let mut pass = Sweep::default();
            pass.proposals.observe(at.clone(), &[claim], Reason::SpellRejected);
            for row in &rows {
                let bytes = encode_site_proposals(std::slice::from_ref(row), &[]);
                let (decoded, _) = decode_site_proposals(&bytes).unwrap();
                pass.observe_name(&decoded[0]);
            }
            let projection = pass.finish(&Offers::default(), &ContestTally::default());
            assert_eq!(
                projection.ladders.sites[&at].subjects,
                BTreeSet::from([first, second, a, b, claim])
            );
            rows.reverse();
        }
    }

    #[test]
    fn wp463_i3_only_a_refuted_base_repairs_an_independent_subject() {
        let a = site(b"/first.h", 1, 2);
        let b = site(b"/first.h", 4, 5);
        let c = site(b"/second.h", 1, 2);
        let first_key = Digest([1; 32]);
        let second_key = Digest([2; 32]);
        let movers = BTreeSet::from([first_key, second_key]);
        let run = |order: [(&Site, Digest); 3]| {
            let mut pass = Sweep::default();
            for (at, key) in order {
                pass.proposals.add(Proposal {
                    site: at.clone(),
                    rungs: [b"acme".as_slice(), b"::acme"]
                        .into_iter()
                        .map(|text| (0, Rung::replace(vec![Piece::Literal(text.into())])))
                        .collect(),
                    subjects: vec![key],
                    unit: vec![],
                });
            }
            let mut projection = pass.finish(&Offers::default(), &ContestTally::default());
            let failed = BTreeMap::from([(a.clone(), "binding"), (b.clone(), "diagnostic")]);
            assert!(projection.step(&failed, 1, false, &movers, None));
            for at in [&a, &b] {
                assert_eq!(projection.ladders.sites[at].number(), 2);
            }
            assert!(projection.pins.is_empty());
            let failed = BTreeMap::from([(a.clone(), "binding")]);
            assert!(projection.step(&failed, 2, false, &movers, None));
            assert_eq!(projection.ladders.sites[&a].number(), 0);
            assert_eq!(projection.ladders.sites[&c].number(), 1);
            assert!(projection.pins.is_empty());
            // A new judge sweep refutes the original bytes. Only now is
            // the other write on first_key withdrawn. The change on second_key survives.
            assert!(projection.step(&failed, 3, true, &movers, None));
            assert_eq!(projection.pins, BTreeSet::from([first_key]));
            assert_eq!(projection.ladders.sites[&c].number(), 0);
            assert_eq!(projection.ladders.sites[&b].number(), 2);
            assert!(!projection.step(&failed, 4, true, &movers, None));
            assert_eq!(projection.evidence.len(), 1);
            projection.report(3, Some(4))
        };
        assert_eq!(
            run([(&a, first_key), (&b, second_key), (&c, first_key)]),
            run([(&c, first_key), (&b, second_key), (&a, first_key)])
        );
    }
}

#[cfg(test)]
mod physical_tests {
    pub(super) mod aliases;
    mod rollback;
    mod wraps;

    use super::*;
    use slip_model::migrate::{HoldClass, HoldRoute, HoldRow, MigrateRule, RouteKind, UnitRef};
    use slip_reduce::fold::{Physical, Written};
    use slip_reduce::ladder::{Piece, Proposal, Rung};

    const FILE: &[u8] = b"/src/n.cpp";
    const MOVING: Digest = Digest([1; 32]);
    const OTHER: Digest = Digest([2; 32]);
    const HELD: Digest = Digest([3; 32]);

    fn plan(reason: Reason) -> Projection {
        let mut pass = Sweep::default();
        for (lo, key) in [(10, MOVING), (120, OTHER)] {
            pass.proposals.add(Proposal {
                site: site(FILE, lo, lo + 6),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                subjects: vec![key],
                unit: vec![],
            });
        }
        pass.proposals.observe(site(FILE, 42, 43), &[MOVING], reason);
        pass.finish(&Offers::default(), &ContestTally::default())
    }

    pub(super) fn wrap_and_forwarder() -> (Projection, Physical, Site, BTreeSet<Digest>) {
        (
            plan(Reason::None),
            repairs_at_origin(),
            site(FILE, 42, 43),
            BTreeSet::from([MOVING, OTHER]),
        )
    }

    fn repairs_at_origin() -> Physical {
        use slip_model::designator::{Designator, DesignatorHow, ScopeSeg};
        use slip_model::keys::Name;
        let mut table = Physical::default();
        for (key, word) in [(MOVING, b"call".as_slice()), (HELD, b"f".as_slice())] {
            table.names.insert(
                key,
                (
                    vec![b"legacy".to_vec()],
                    Designator {
                        scope: vec![ScopeSeg::named(b"legacy".to_vec(), false)],
                        name: Name::Identifier(word.to_vec()),
                        spelling: word.to_vec(),
                        how: DesignatorHow::Declared,
                    },
                ),
            );
        }
        table.declarations.insert(
            FILE.to_vec(),
            vec![
                Written {
                    lo: 2,
                    hi: 6,
                    keys: BTreeSet::from([HELD]),
                    root_name: None,
                    root_close: Some((8, 9)),
                },
                Written {
                    lo: 25,
                    hi: 51,
                    keys: BTreeSet::from([MOVING]),
                    root_name: Some((10, 16)),
                    root_close: Some((90, 91)),
                },
            ],
        );
        table.anchors.insert(FILE.to_vec(), BTreeMap::from([((25, 51), Some((28, 50)))]));
        let row = |offset| HoldRow {
            class: HoldClass::HDep,
            site: offset,
            holder: Some(UnitRef::Keyed(MOVING)),
            routes: vec![HoldRoute { found: UnitRef::Keyed(HELD), kind: RouteKind::OrdNs }],
        };
        table
            .lookups
            .insert(FILE.to_vec(), BTreeMap::from([(42, vec![row(42)]), (123, vec![row(123)])]));
        table
    }

    #[test]
    fn wp517_spent_forwarder_is_skipped_only_for_the_same_request_and_context() {
        let mut table = repairs_at_origin();
        table.anchors.clear();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let cx = Context { table: &table, rule: &rule };
        let at = site(FILE, 42, 43);
        let live = BTreeSet::from([MOVING, OTHER]);
        for same in [true, false] {
            let mut p = plan(Reason::None);
            let failures = BTreeMap::from([(at.clone(), "diagnostic")]);
            p.judge_failures(&failures, 2, &live, &table);
            let empty = BTreeSet::new();
            let choice = |live: &BTreeSet<Digest>| {
                ledger::Identities::new(&p.ladders, &table, live).choice(
                    &p.ladders,
                    &at,
                    &Rung::Base,
                )
            };
            Projection::remember_base(&mut p.trace.cursor, &at, &choice(&live));
            p.trace.cursor.spend(&at, "forwarder");
            Projection::remember_base(
                &mut p.trace.cursor,
                &at,
                &choice(if same { &live } else { &empty }),
            );
            p.step(&failures, 2, false, &live, Some(cx));
            assert_eq!(
                p.trials.records[0].get("kind").unwrap().as_str() == Some("forwarder"),
                !same
            );
        }
    }

    #[test]
    fn wp517_shared_forwarder_withdraws_for_both_but_only_the_creator_gets_the_vote() {
        let mut table = repairs_at_origin();
        table.anchors.clear();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let cx = Context { table: &table, rule: &rule };
        let mut p = plan(Reason::None);
        let other = site(FILE, 120, 126);
        p.ladders.undo(&other);
        let failures = BTreeMap::from([(site(FILE, 42, 43), "diagnostic"), (other, "diagnostic")]);
        assert!(p.step(&failures, 1, false, &BTreeSet::from([MOVING, OTHER]), Some(cx)));
        let inserts: Vec<_> =
            p.ladders.sites.keys().filter(|at| matches!(at, Site::Insert(_))).collect();
        assert_eq!(inserts.len(), 1);
        assert!(p.pins.is_empty());
        let slot = inserts[0].clone();
        let mut rejected = BTreeMap::from([(slot.clone(), "diagnostic")]);
        for (first, written) in [(false, true), (true, false), (true, true)] {
            let mut row = blame::Round::default();
            row.sites.entry(slot.clone()).or_default().first = Some(first);
            if written {
                row.written.insert(slot.clone());
            }
            p.trials.charge_created(&p.ladders, &mut row);
            assert_eq!(row.failures.contains_key(&site(FILE, 42, 43)), first && written);
            assert!(!row.failures.contains_key(&site(FILE, 120, 126)));
        }
        assert!(p.trials.rejected_trials(&mut p.ladders, &mut rejected, &mut p.pins));
        assert_eq!(p.ladders.sites[&slot].number(), 0);
        assert_eq!(rejected.keys().cloned().collect::<Vec<_>>(), [site(FILE, 42, 43)]);
    }

    #[test]
    fn wp471_only_split_families_at_the_refuted_site_can_supply_a_tie() {
        let mut table = repairs_at_origin();
        let stays = |key: &Digest| *key == HELD;
        let site =
            |table: &Physical| table.smallest_tie(FILE, 80, 86, &BTreeSet::from([MOVING]), &stays);
        assert_eq!(site(&table), None);
        table.names.insert(HELD, table.names[&MOVING].clone());
        assert_eq!(site(&table), Some(vec![MOVING]));
        table.names.get_mut(&HELD).unwrap().0.push(b"other".to_vec());
        assert_eq!(site(&table), None);
    }

    #[test]
    fn wp471_newly_refuted_lookup_undoes_wrap_and_tries_one_named_import() {
        let table = repairs_at_origin();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let context = Context { table: &table, rule: &rule };
        let mut p = plan(Reason::SpellRejected);
        let origin = site(FILE, 42, 43);
        let victim = site(FILE, 120, 126);
        let movers = BTreeSet::from([MOVING, OTHER]);
        let mut transition = Transition::default();
        let batch = Batch {
            failures: BTreeMap::from([(origin.clone(), "diagnostic")]),
            evidence_round: Some(1),
            ..Batch::default()
        };
        p.checked_slots.insert(victim.clone(), SiteAnswer::Confirmed);
        p.blame.push(json_obj(vec![]));
        assert!(transition.compare(&mut p, &batch.failures, &table, true).is_none());
        assert!(transition.apply(&mut p, &batch, 1, context, &movers));
        assert_eq!(p.pins, BTreeSet::from([MOVING]));
        assert_eq!(p.trials.records[0].get("kind").unwrap().as_str(), Some("wrap"));
        // The two sites have different subjects. Only the recorded
        // holder at 123 connects the refutation to the pin.
        p.last_round = 2;
        p.checked_slots.insert(victim.clone(), SiteAnswer::Refuted);
        p.blame.push(json_obj(vec![]));
        let failures = BTreeMap::from([(victim.clone(), "binding")]);
        let replay = transition.compare(&mut p, &failures, &table, true).unwrap();
        assert!(!replay.failures.contains_key(&victim));
        assert!(transition.apply(&mut p, &replay, 2, context, &movers));
        assert!(p.pins.is_empty() && p.evidence.is_empty());
        assert_eq!(p.ladders.sites[&victim].number(), 1);
        assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 1);
        let pass = &p.blame[1];
        for name in ["sites_newly_refuted", "implicated_pins", "undone_repairs"] {
            assert_eq!(pass.get(name), Some(&json_u64(1)));
        }
        let repair = &p.trials.records[0];
        assert_eq!(repair.get("kind").unwrap().as_str(), Some("forwarder"));
        assert_eq!(repair.get("evidence_round"), Some(&json_u64(1)));
        assert_eq!(p.history[&victim], [(2, 1, "binding")]);
        assert_eq!(p.history[&origin], [(1, 0, "diagnostic")]);
        assert_eq!(
            repair.get("text").unwrap().as_str(),
            Some(" namespace acme { using ::legacy::f; } ")
        );
        assert_eq!(repair.get("created").unwrap().as_array().unwrap().len(), 2);
        // Refuting the proposed import falls through to the smallest tie.
        let mut again = BTreeMap::from([(origin.clone(), "diagnostic")]);
        assert!(p.trials.rejected_trials(&mut p.ladders, &mut again, &mut p.pins));
        assert!(p.judged_step(&again, 3, false, &movers, Some(context)));
        assert_eq!(p.trials.records[1].get("kind").unwrap().as_str(), Some("co_location"));
        assert_eq!(p.pins, BTreeSet::from([MOVING]));
    }

    #[test]
    fn wp471_unobserved_never_pins_or_confirms_and_terminal_cannot_undo() {
        for (previous, choosing) in [
            (SiteAnswer::Unobserved, true),
            (SiteAnswer::Blinded, true),
            (SiteAnswer::Confirmed, false),
        ] {
            let table = Physical::default();
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            let cx = Context { table: &table, rule: &rule };
            let mut p = plan(Reason::SpellRejected);
            let victim = site(FILE, 10, 16);
            let origin = site(FILE, 42, 43);
            let mut transition = Transition::default();
            p.checked_slots.insert(victim.clone(), previous);
            let batch = Batch {
                failures: BTreeMap::from([(origin.clone(), "diagnostic")]),
                ..Batch::default()
            };
            transition.compare(&mut p, &batch.failures, &table, true);
            p.judge_failures(&batch.failures, 1, &BTreeSet::from([MOVING, OTHER]), &table);
            transition.apply(&mut p, &batch, 1, cx, &BTreeSet::from([MOVING, OTHER]));
            p.blame.push(json_obj(vec![]));
            let failures = BTreeMap::from([(victim, "binding")]);
            assert!(transition.compare(&mut p, &failures, &table, choosing).is_none());
            assert_eq!(p.pins, BTreeSet::from([MOVING]));
            assert_eq!(
                p.blame[0].get("sites_newly_refuted"),
                Some(&json_u64(u64::from(previous == SiteAnswer::Confirmed)))
            );
        }
        let mut p = plan(Reason::None);
        let at = site(FILE, 10, 16);
        p.checked_slots.insert(at.clone(), SiteAnswer::Unobserved);
        assert!(p.discard_unobserved(false));
        assert_eq!(p.ladders.sites[&at].number(), 0);
        assert!(!p.discard_unobserved(false));
        assert!(p.pins.is_empty() && p.history.is_empty());
    }

    #[test]
    fn wp471_hard_pin_is_last_and_a_discarded_pin_is_never_repeated() {
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let table = Physical::default();
        let cx = Context { table: &table, rule: &rule };
        let mut p = plan(Reason::SpellRejected);
        let victim = site(FILE, 10, 16);
        let at = site(FILE, 42, 43);
        let movers = BTreeSet::from([MOVING, OTHER]);
        let batch =
            Batch { failures: BTreeMap::from([(at.clone(), "binding")]), ..Batch::default() };
        let mut transition = Transition::default();
        p.checked_slots.insert(victim.clone(), SiteAnswer::Confirmed);
        transition.compare(&mut p, &batch.failures, &table, true);
        p.judge_failures(&batch.failures, 1, &movers, &table);
        transition.apply(&mut p, &batch, 1, cx, &movers);
        let repair = &p.trials.records[0];
        let skipped = repair.get("skipped").unwrap().as_array().unwrap();
        assert_eq!(skipped.len(), 4);
        for (row, kind) in
            skipped.iter().zip(["wrap", "forwarder", "old_spelling_alias", "co_location"])
        {
            assert_eq!(row.get("kind").unwrap().as_str(), Some(kind));
            assert!(!row.get("reason").unwrap().as_str().unwrap().is_empty());
        }
        let report = p.report(1, None);
        assert_eq!(
            report.get("hard_pin_no_candidate_by_class").unwrap().get("spell_rejected"),
            Some(&json_u64(1))
        );
        let failed = BTreeMap::from([(victim, "diagnostic")]);
        let replay = transition.compare(&mut p, &failed, &table, true).unwrap();
        assert!(!transition.apply(&mut p, &replay, 2, cx, &movers));
        assert!(!transition.apply(&mut p, &replay, 3, cx, &movers));
        assert!(p.pins.is_empty());
        assert!(p.trials.exhausted.contains(&at));
    }

    #[test]
    fn wp466_ordinary_and_adl_follow_only_the_broken_route_after_refutation() {
        for ordinary in [false, true] {
            let mut table = Physical::default();
            let row = HoldRow {
                class: if ordinary { HoldClass::HDep } else { HoldClass::HOp },
                site: 42,
                holder: ordinary.then_some(UnitRef::Keyed(MOVING)),
                routes: vec![HoldRoute {
                    found: UnitRef::Keyed(HELD),
                    kind: if ordinary {
                        RouteKind::OrdNs
                    } else {
                        RouteKind::AdlNs {
                            bringers: vec![UnitRef::Keyed(MOVING), UnitRef::Keyed(OTHER)],
                        }
                    },
                }],
            };
            table.lookups.insert(FILE.to_vec(), BTreeMap::from([(42, vec![row])]));
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            let mut p = plan(Reason::None);
            assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 1);
            assert!(p.pins.is_empty());
            let failures = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
            assert!(p.judged_step(
                &failures,
                1,
                false,
                &BTreeSet::from([MOVING, OTHER]),
                Some(Context { table: &table, rule: &rule })
            ));
            assert_eq!(p.pins, BTreeSet::from([MOVING]));
            assert_eq!(p.ladders.sites[&site(FILE, 10, 16)].number(), 0);
            assert_eq!(p.ladders.sites[&site(FILE, 120, 126)].number(), 1);
            assert!(
                matches!(&p.trials.records[0],Value::Object(fields) if fields.contains(&("kind".into(),Value::Str("co_location".into()))))
            );
        }
    }

    #[test]
    fn wp466_subjectless_comparison_is_listed_once_without_a_step() {
        let mut pass = Sweep::default();
        let at = site(FILE, 42, 43);
        pass.proposals.observe(at.clone(), &[], Reason::None);
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let table = Physical::default();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let failed = BTreeMap::from([(at, "binding")]);
        for round in 1..=3 {
            assert!(!p.step(
                &failed,
                round,
                false,
                &BTreeSet::from([MOVING]),
                Some(Context { table: &table, rule: &rule })
            ));
        }
        assert_eq!(p.steps, 0);
        assert_eq!(p.trials.records.len(), 1);
        assert_eq!(p.trials.records[0].get("kind").unwrap().as_str(), Some("no_subject"));
        assert!(p.pins.is_empty() && p.evidence.is_empty());
    }

    fn shared_opening() -> (Projection, Physical) {
        let mut table = Physical::default();
        table.declarations.insert(
            FILE.to_vec(),
            vec![Written {
                lo: 25,
                hi: 51,
                keys: BTreeSet::from([MOVING]),
                root_name: Some((10, 16)),
                root_close: Some((90, 91)),
            }],
        );
        table.anchors.insert(FILE.to_vec(), BTreeMap::from([((25, 51), Some((28, 50)))]));
        let mut pass = Sweep::default();
        for (lo, subjects) in [(10, vec![MOVING, OTHER]), (120, vec![OTHER])] {
            pass.proposals.add(Proposal {
                site: site(FILE, lo, lo + 6),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                subjects,
                unit: vec![],
            });
        }
        pass.proposals.observe(site(FILE, 42, 43), &[MOVING], Reason::TagDeclares);
        pass.proposals.observe(site(FILE, 60, 61), &[OTHER], Reason::None);
        (pass.finish(&Offers::default(), &ContestTally::default()), table)
    }

    #[test]
    fn wp466_wrap_protects_only_the_wrapped_member() {
        for wrap in [false, true] {
            let (mut p, table) = shared_opening();
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            let cx = Some(Context { table: &table, rule: &rule });
            let movers = BTreeSet::from([MOVING, OTHER]);
            let opening = site(FILE, 10, 16);
            if wrap {
                let failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
                assert!(p.judged_step(&failed, 1, false, &movers, cx));
                assert_eq!(p.pins, BTreeSet::from([MOVING]));
            }
            assert_eq!(p.ladders.sites[&opening].number(), 1);
            let failed = BTreeMap::from([(site(FILE, 60, 61), "binding")]);
            assert!(p.judged_step(&failed, 2, false, &movers, cx));
            assert!(p.pins.contains(&OTHER));
            assert_eq!(p.ladders.sites[&site(FILE, 120, 126)].number(), 0);
            assert_eq!(p.ladders.sites[&opening].number(), 0, "wrap {wrap}");
            assert!(
                p.ladders
                    .sites
                    .iter()
                    .all(|(s, l)| !matches!(s, Site::Insert(_)) || l.number() == 0)
            );
        }
    }

    #[test]
    fn wp466_wrap_withdrawal_reopens_the_route_but_keeps_independent_pins() {
        for independent in [false, true] {
            let (mut p, mut table) = shared_opening();
            table.lookups.entry(FILE.to_vec()).or_default().insert(
                42,
                vec![HoldRow {
                    class: HoldClass::HDep,
                    site: 42,
                    holder: Some(UnitRef::Keyed(MOVING)),
                    routes: vec![HoldRoute { found: UnitRef::Keyed(HELD), kind: RouteKind::OrdNs }],
                }],
            );
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            let cx = Some(Context { table: &table, rule: &rule });
            let movers = BTreeSet::from([MOVING, OTHER]);
            let mut failed = BTreeMap::from([(site(FILE, 42, 43), "diagnostic")]);
            assert!(p.judged_step(&failed, 1, false, &movers, cx));
            assert_eq!(p.trials.pending.len(), 1);
            if independent {
                // A second refutation holds the same key on its own merits.
                p.ladders.sites.get_mut(&site(FILE, 60, 61)).unwrap().subjects =
                    BTreeSet::from([MOVING]);
                let other = BTreeMap::from([(site(FILE, 60, 61), "binding")]);
                p.judged_step(&other, 2, false, &movers, cx);
            }
            assert!(p.trials.rejected_trials(&mut p.ladders, &mut failed, &mut p.pins));
            assert!(p.trials.pending.is_empty());
            assert_eq!(p.pins.contains(&MOVING), independent);
            if independent {
                assert_eq!(p.evidence[0].get("reason").unwrap().as_str(), Some("binding"));
            } else {
                assert!(p.judged_step(&failed, 3, false, &movers, cx));
                assert_eq!(p.evidence[0].get("repair").unwrap().as_str(), Some("co_location"));
            }
        }
    }

    #[test]
    fn wp466_tag_wrap_beats_pin_and_failure_of_both_halves_withdraws_one_trial() {
        let (mut p, table) = shared_opening();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let context = Some(Context { table: &table, rule: &rule });

        let origin = site(FILE, 42, 43);
        let failures = BTreeMap::from([(origin.clone(), "diagnostic")]);
        let movers = BTreeSet::from([MOVING, OTHER]);
        assert!(p.judged_step(&failures, 1, false, &movers, context));
        let opening = site(FILE, 10, 16);
        assert_eq!(p.ladders.sites[&opening].number(), 1);
        let mut rejected: BTreeMap<_, _> = p
            .ladders
            .sites
            .iter()
            .filter(|(s, l)| matches!(s, Site::Insert(_)) && l.number() == 1)
            .map(|(s, _)| (s.clone(), "diagnostic"))
            .collect();
        assert_eq!(rejected.len(), 2);
        assert_eq!(p.ladders.units.len(), 1);
        assert!(p.trials.rejected_trials(&mut p.ladders, &mut rejected, &mut p.pins));
        assert_eq!(rejected, BTreeMap::from([(origin, "repair")]));
        assert!(p.pins.is_empty() && p.evidence.is_empty() && p.explain.is_empty());
        assert_eq!(p.ladders.sites[&opening].number(), 1);
        assert!(p.ladders.sites.iter().all(|(at, l)| !p.trials.preserves(at, &MOVING)
            && (!matches!(at, Site::Insert(_)) || l.number() == 0)));
        assert!(p.judged_step(&rejected, 2, false, &movers, context));
        assert_eq!(p.pins, BTreeSet::from([MOVING]));
        assert_eq!(p.evidence.len(), 1);
        assert_eq!(p.evidence[0].get("repair").unwrap().as_str(), Some("hard_pin"));
        assert_eq!(p.ladders.sites[&opening].number(), 0);
        assert_eq!(p.ladders.sites[&site(FILE, 120, 126)].number(), 1);
    }

    #[test]
    fn wp463_limit_resets_only_refuted_writes_and_a_refuted_unit_repairs_atomically() {
        let [bad, good, left, right] = [1, 3, 5, 7].map(|lo| site(b"/test", lo, lo + 1));
        let keys = [1, 2, 3, 4].map(|n| Digest([n; 32]));
        let mut pass = Sweep::default();
        pass.proposals.tie([&left, &right]);
        for (at, key) in [&bad, &good, &left, &right].into_iter().zip(keys) {
            pass.proposals.add(Proposal {
                site: at.clone(),
                rungs: [b"x".as_slice(), b"y"]
                    .into_iter()
                    .map(|t| (0, Rung::replace(vec![Piece::Literal(t.into())])))
                    .collect(),
                subjects: vec![key],
                unit: vec![],
            });
        }
        let mut projection = pass.finish(&Offers::default(), &ContestTally::default());
        let movers = BTreeSet::from(keys);
        assert!(!projection.step(&BTreeMap::new(), 1, false, &movers, None));
        assert!(projection.pins.is_empty());
        let failures = BTreeMap::from([(bad.clone(), "diagnostic"), (right.clone(), "binding")]);
        assert!(projection.step(&failures, 2, true, &movers, None));
        assert_eq!(projection.pins, BTreeSet::from([keys[2], keys[3]]));
        assert_eq!(projection.steps, 1);
        assert_eq!(projection.ladders.sites[&good].number(), 1);
        for at in [bad.clone(), left, right.clone()] {
            assert_eq!(projection.ladders.sites[&at].number(), 0);
        }
        assert_eq!(projection.history[&bad], [(2, 1, "diagnostic")]);
        assert_eq!(projection.history[&right], [(2, 1, "binding")]);
        assert_eq!(projection.history.len(), 2);
        projection.ladders.reset_all();
        assert!(projection.ladders.sites.values().all(|l| l.number() == 0));
    }
    #[test]
    fn wp463_progress_follows_each_refuted_rung_past_three_and_stops_on_repetition() {
        let at = site(b"/x.h", 1, 2);
        let mut pass = Sweep::default();
        pass.proposals.add(Proposal {
            site: at.clone(),
            rungs: (0_u8..10)
                .map(|n| (u32::from(n), Rung::replace(vec![Piece::Literal(vec![n])])))
                .collect(),
            subjects: vec![],
            unit: vec![],
        });
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let mut seen = Progress::default();
        let mut blame = blame::Round::default();
        let verdict = publication::Verdict::default();
        blame.binding(at.clone(), true);
        for n in 1..=10 {
            assert_eq!(p.ladders.sites[&at].number(), n);
            assert!(seen.observe(&p.ladders, &blame, &verdict));
            assert!(!seen.observe(&p.ladders, &blame, &verdict));
            assert!(p.ladders.advance(&at));
        }
        assert_eq!(p.ladders.sites[&at].number(), 0);
        assert!(seen.observe(&p.ladders, &blame, &verdict));
        blame.failures.insert(at, "diagnostic");
        assert!(!seen.observe(&p.ladders, &blame, &verdict));
    }

    #[test]
    fn wp463_progress_tracks_units_and_reader_identity_without_counting_a_cut_as_clear() {
        let (a, b) = (Digest([1; 32]), Digest([2; 32]));
        let mut progress = Progress::default();
        let mut blame = blame::Round::default();
        let mut verdict = publication::Verdict::default();
        let ladders = Ladders::default();
        verdict.rejected.insert(a, publication::Rejection::default());
        blame.units.insert(a, "finding");
        assert!(progress.observe(&ladders, &blame, &verdict));
        assert!(!progress.observe(&ladders, &blame, &verdict));
        verdict.rejected.clear();
        verdict.rejected.insert(b, publication::Rejection::default());
        assert!(progress.observe(&ladders, &blame, &verdict));
        assert!(!progress.observe(&ladders, &blame, &verdict));
        blame.no_verdict.insert(b);
        assert!(progress.observe(&ladders, &blame, &verdict));
        verdict.rejected.clear();
        assert!(!progress.observe(&ladders, &blame, &verdict));
        assert!(!blame.can_accept());
    }
}
