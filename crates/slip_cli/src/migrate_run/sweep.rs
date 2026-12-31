//! WP-489. Reuse a map for spelling choices only while the same units move.
//! No ordinary retry or publication pin feeds back into planning. One refusal
//! does: a mover with an opening that is not written beside one that is stays
//! (`unwritten`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write;
use std::sync::Arc;

use slip_apply::{Blobs as _, Files as _, LineCounts};
use slip_exec::store::{Object, Store};
use slip_model::declared::Declared;
use slip_model::edits::{Reason, Stance};
use slip_model::editset::{Cause, EditSet, SetState};
use slip_model::json::Value;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile};
use slip_model::transform::Transform;
use slip_model::{Digest, Plan, Shard, Status};
use slip_reduce::fold::{FoldOutput, Physical};
use slip_reduce::ladder::{Base, Ladder, Ladders, Proposals, Range, Rung, Site};
use slip_refactor::relocate::harness::STRINGIZED_SPLIT_NOTE;
use slip_refactor::relocate::requalify::recheck::Failure as RecheckFailure;
use slip_refactor::relocate::requalify::{ContestTally, SiteProposal};
use slip_verify::run::migration::{MigrationReport, MigrationTier, SiteAnswer};

mod census;
pub(super) mod control;
mod directives;
mod evidence;
mod gate;
mod holds;
pub(super) use holds::{Causes, UNWRITTEN_NAME};
mod image;
pub(super) mod ledger;
mod transition;
pub(super) mod unwritten;
mod withdraw;
use image::Built;
use transition::{Batch, Impact, Source, Transition};
use unwritten::Unwritten;

use super::blame;
use super::judge::{Basis, Counts, Driver, Pass, Winner};
use super::judge_sites::{self, Offers};
use super::readings::{Clash, Readings};
use super::repairs::{Context, Trials};
use super::{
    commands, head_obligations, json_obj, json_u64, kept_spellings, map_to_json, publication,
};
use crate::args::RunArgs;
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::transform::reduce::{Reduced, reduce_round_with_ladders};
use crate::transform::store::{DiskFiles, StoreBlobs};

/// The subjects of the names of a file, by range.
type Names = BTreeMap<(u64, u64), BTreeSet<Digest>>;

#[derive(Default)]
pub(super) struct Sweep {
    proposals: Proposals,
    /// The comparison points of the names, by file and range, until [`Sweep::join_names`].
    names: BTreeMap<Vec<u8>, Names>,
    readers: BTreeMap<Vec<u8>, Digest>,
    bodies: BTreeMap<Range, Digest>,
    tokens: BTreeMap<Vec<u8>, BTreeMap<u64, u64>>,
    writes: Vec<slip_reduce::ladder::Proposal>,
    replacements: BTreeSet<(Site, Range)>,
    definitions: Vec<Value>,
    survey: blame::Survey,
    declarations: census::Declarators,
    stringized: BTreeSet<Site>,
    refusals: unwritten::Refusals,
    /// What each reader's uses want at the places of macros.
    pub readings: Readings,
}

pub(super) fn site(path: &[u8], lo: u64, hi: u64) -> Site {
    Site::Range(Range { path: path.to_vec(), lo, hi })
}

impl Sweep {
    pub fn new(mut survey: blame::Survey) -> Self {
        survey.stringized.clear();
        survey.refused_names.clear();
        Self { survey, ..Self::default() }
    }

    /// The run compares what each reader does before and after (WP-1055).
    pub fn judge_by_outcome(&mut self) {
        self.proposals.judge_by_outcome();
    }

    /// The survey, for another plan.
    pub fn into_survey(self) -> blame::Survey {
        self.survey
    }

    pub fn turn_aliases(&mut self, plan: &FoldOutput) -> Result<()> {
        self.survey.turn_aliases(plan)
    }

    pub fn old_spellings(&mut self, table: &mut Physical, enabled: bool) {
        if enabled {
            self.survey.old_components = std::mem::take(&mut table.old_components);
        } else {
            table.old_names.clear();
        }
    }

    /// The names that one reader's plan refused, by place (WP-898).
    pub fn refused_names(
        &mut self,
        raw: &[u8],
    ) -> std::result::Result<(), slip_model::wire::Error> {
        self.survey.add_refused_names(raw)
    }

    pub fn observe(&mut self, shard: &Shard, sites: &[SiteProposal]) {
        for file in shard.inputs.iter().flatten() {
            self.readers.entry(file.path.clone()).or_insert(shard.observer);
        }
        self.proposals.add_shard(shard, 0);
        self.refusals.observe(shard);
        if let Some(edits) = &shard.edits {
            for c in &edits.claims {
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
    }

    fn observe_name(&mut self, s: &SiteProposal) {
        // Kiln's exact retained binding takes precedence over a broader
        // lookup set. Other overloads are not subjects of this keep.
        let subjects = if let Some(key) = s.retained_spelling {
            self.survey.unit(key).into_iter().collect::<Vec<_>>()
        } else {
            s.concerns().filter_map(|key| self.survey.unit(key)).collect()
        };
        if !self.names.contains_key(&s.path) {
            self.names.insert(s.path.clone(), BTreeMap::new());
        }
        let names = self.names.get_mut(&s.path).expect("just held");
        names.entry((s.lo.into(), s.hi.into())).or_default().extend(subjects);
    }

    fn join_names(&mut self) {
        for (path, names) in std::mem::take(&mut self.names) {
            for ((lo, hi), subjects) in names {
                let subjects: Vec<_> = subjects.into_iter().collect();
                self.proposals.observe(site(&path, lo, hi), &subjects, Reason::None);
            }
        }
    }

    /// The units that a write of a macro body moves: [`Sweep::bodies`] adds the site.
    pub fn body_subjects(table: &Physical, stays: impl Fn(&Digest) -> bool) -> BTreeSet<Digest> {
        let bodies = table.bodies.sites.values();
        let written = bodies.filter(|body| body.refusal(&stays).is_none());
        written.flat_map(|body| &body.subjects).copied().collect()
    }

    pub fn bodies(
        &mut self,
        table: &Physical,
        to: &[u8],
        stays: impl Fn(&Digest) -> bool,
    ) -> Result<()> {
        use slip_model::migrate::body::Delivery;
        use slip_reduce::ladder::{Piece, Proposal, Rung};
        self.join_names();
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
            let reason = body.refusal(&stays);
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
        self.join_names();
        offers.propose(&mut self.proposals);
        self.survey.calls = offers.calls();
        self.proposals.reserve_definitions(&self.tokens);
        self.proposals.join_qualifiers();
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
        // Such a place keeps its text. The rest of the image is judged without it.
        let clashes = self.readings.clashes();
        for at in clashes.keys() {
            self.proposals.withhold(at);
        }
        let names_first = offers.names_first();
        let mut ladders = self.proposals.reduce(|at, _| Base {
            rank: if names_first.contains(at) { 0 } else { u32::MAX },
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
            declarations: self.declarations,
            ladders,
            definitions: self.definitions,
            survey: self.survey,
            stringized: self.stringized,
            refusals: self.refusals,
            contested,
            clashes,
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
    run: &RunArgs,
    ladders: &Ladders,
    withheld: &BTreeSet<Digest>,
) -> Result<Reduced> {
    commands::with_reduce_threads(run, selection.len(), |threads| {
        reduce_round_with_ladders(
            store, plan_id, plan, round, selection, request, threads, ladders, withheld,
        )
    })
    .map_err(crate::transform::failure)
}

/// A pin changes the planner's input. Only the survey and the audit trail
/// survive that change, together with the last-choice reset obligation.
pub(super) enum Outcome {
    Replan(Box<Replan>),
    Done(Box<ResultOfPass>),
    /// WP-950: the last plan that only looked past a collision. The report of the
    /// run is that of the plan before them.
    LookedPast(Box<control::LookPast>),
}

/// What is written together or not at all, with the text of each site.
type Written = BTreeMap<Site, Rung>;

/// What a new plan keeps back.
pub(super) enum Pins {
    /// These too: the site ladders only ever keep back more.
    Add(BTreeSet<Digest>),
    /// These and no others: all that the ledger of the judged engine has.
    Exactly(BTreeSet<Digest>),
}

impl Pins {
    /// All that stays in the new plan, if `adopted` stays in this one.
    pub fn over(&self, adopted: &BTreeSet<Digest>) -> BTreeSet<Digest> {
        match self {
            Self::Add(more) => more | adopted,
            Self::Exactly(all) => all.clone(),
        }
    }
}

pub(super) struct Replan {
    pub survey: blame::Survey,
    pub pins: Pins,
    pub trace: Trace,
    /// WP-950: the end of this plan, if what is planned next only looks past it.
    pub end: Option<Box<ResultOfPass>>,
}

#[derive(Clone, Default)]
pub(super) struct Trace {
    pub ledger: ledger::Ledger,
    judges: u64,
    counts: Counts,
    refutations: Vec<super::issues::Issue>,
    replans: Vec<Value>,
    repairs: Vec<Value>,
    terminal_resets: BTreeMap<Site, Rung>,
    /// WP-919: the writes that the judged control took back, each a site alone
    /// or an atomic group with all its sites.
    kept_written: BTreeSet<Written>,
    /// Each hold of the judged control with its origin. What that keeps back is
    /// what these say.
    run: holds::RunLedger,
    /// WP-950: what stays only to see what a collision hides, and the list.
    past: control::LookPast,
    /// The units that the judged control kept back, for its report.
    stays: Vec<Value>,
    /// The readers for whose first error a unit stayed.
    erred: BTreeSet<Digest>,
    /// The readers that were refused for what is emitted, and what stayed for
    /// what the refusals name.
    unconfirmed: BTreeMap<Digest, control::Narrow>,
    /// The spellings of kept names that failed in the judged control.
    late: control::Failed,
    /// The units that were to stay, had the fold not refused that plan.
    refused_stay: Option<Value>,
    /// The movers that stay since their opening was not written, for each plan.
    unwritten: Vec<Value>,
    unwritten_off: bool,
    /// The openings that they stay for, where only a line of the steps file may keep
    /// a mover back. With one of them nothing is published.
    gaps: unwritten::Gaps,
    /// The openings that kept a mover back in a plan before.
    refused_before: BTreeSet<(Vec<u8>, u64)>,
    /// Why each of them stays, and what each unit that stays with them is tied to,
    /// for the ladder loop. The judged control has its holds for that.
    pub causes: BTreeMap<Digest, String>,
    pub follows: BTreeMap<Digest, Option<Digest>>,
    blame: Vec<Value>,
    evidence: Vec<Value>,
    history: BTreeMap<Site, Vec<(u64, usize, &'static str)>>,
    steps: u64,
    explain: String,
}

pub(super) struct ResultOfPass {
    pub trials: Trials,
    pub judges: u64,
    pub withdrawal_bound: u64,
    pub ladders: Ladders,
    pub(super) census: census::Census,
    pub winner: Option<Winner>,
    pub created: BTreeSet<Digest>,
    pub aliases: BTreeSet<[Digest; 2]>,
    pub created_units: BTreeSet<(Digest, Digest)>,
    /// The keys of the published image which its base spelled otherwise.
    pub renamed: BTreeSet<(Digest, Digest)>,
    pub stop: String,
    pub pins: BTreeSet<Digest>,
    pub counts: Counts,
    pub report: Value,
    pub explain: String,
    pub gate: Option<publication::Verdict>,
    pub refutations: Vec<super::issues::Issue>,
    pub frozen: Vec<slip_reduce::fold::FrozenObserver>,
    pub withdrawn: BTreeSet<Digest>,
    pub withdrawal_start: Option<u64>,
    pub held: BTreeMap<Digest, Hold>,
}

/// A confirmed slot answers only the corresponding binding. A kept
/// spelling or missing parse can still block the whole image (WP-250).
pub(super) fn publishable(
    checked: &MigrationReport,
    verdict: &publication::Verdict,
    slots: usize,
    observers: usize,
) -> bool {
    verdict.accepts() && whole(checked, verdict, slots, observers, |_| false)
}

/// The same but for what verify finds against single readers. `open` says of a slot whether
/// its answer decides nothing.
fn whole(
    checked: &MigrationReport,
    verdict: &publication::Verdict,
    slots: usize,
    observers: usize,
    open: impl Fn(usize) -> bool,
) -> bool {
    use slip_verify::run::migration::MigrationReason;
    let answered = |(n, a): (usize, &SiteAnswer)| match a {
        SiteAnswer::Confirmed => true,
        SiteAnswer::Refuted | SiteAnswer::Unobserved => open(n),
        SiteAnswer::Blinded => false,
    };
    checked.sites.len() == slots
        && checked.sites.iter().enumerate().all(answered)
        && verdict.whole()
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
    rungs: BTreeSet<(Site, usize)>,
    units: BTreeSet<Digest>,
    rejected: BTreeSet<Digest>,
    retried: BTreeSet<Digest>,
}

impl Progress {
    // A stopped parse gets a fresh attempt even without a choice. Repeating
    // the same incomplete evidence does not reset the progress bound.
    fn retry_stopped(&mut self, stopped: &BTreeSet<Digest>) -> bool {
        let before = self.retried.len();
        self.retried.extend(stopped);
        self.retried.len() != before
    }

    fn observe(
        &mut self,
        ladders: &Ladders,
        blame: &blame::Round,
        verdict: &publication::Verdict,
    ) -> bool {
        let before = (self.rungs.len(), self.units.len());
        self.rungs.extend(blame.failures.keys().map(|s| (s.clone(), ladders.sites[s].number())));
        self.units.extend(blame.units.keys().copied());
        // A cut-short reader must get a retry, but the same missing
        // evidence on an unchanged image cannot spend the entire budget.
        let stopped = self.retry_stopped(&blame.no_verdict);
        let cleared = self
            .rejected
            .iter()
            .any(|id| !verdict.rejected.contains_key(id) && !blame.no_verdict.contains(id));
        self.rejected = verdict.rejected.keys().copied().collect();
        stopped || cleared || before != (self.rungs.len(), self.units.len())
    }
}

#[derive(Default)]
pub(super) struct Projection {
    splits: BTreeMap<Site, BTreeSet<blame::directives::Split>>,
    paired: BTreeSet<Site>,
    nominations: BTreeMap<Site, BTreeSet<directives::Choice>>,
    guards: BTreeMap<Site, (Digest, String)>,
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
    withdrawal: withdraw::Withdrawal,
    stringized: BTreeSet<Site>,
    refusals: unwritten::Refusals,
    refused: unwritten::Movers,
    contested: BTreeSet<Site>,
    /// The places of macros where two readings want different text.
    pub clashes: BTreeMap<Site, Clash>,
    evidence: Vec<Value>,
    checked_slots: BTreeMap<Site, SiteAnswer>,
    /// The readers of a place that the last comparison did not ask, because
    /// no edit reaches them.
    base_readers: BTreeMap<Site, BTreeSet<Digest>>,
    history: BTreeMap<Site, Vec<(u64, usize, &'static str)>>,
    pins: BTreeSet<Digest>,
    // Pin-caused holds are needed before the next comparison.
    held: BTreeMap<Digest, Hold>,
    steps: u64,
    last_round: u64,
    explain: String,
}

/// A subject left at base by the winning selection, with the site
/// and, for a shared write, the pin which actually reset it.
#[derive(Clone, Debug)]
pub(super) struct Hold {
    site: Site,
    pin: Option<Digest>,
    reason: &'static str,
}

impl Hold {
    fn shared(site: &Site, pin: Digest) -> Self {
        Self { site: site.clone(), pin: Some(pin), reason: "shared_write" }
    }
}

pub(super) fn shared_writes(held: &BTreeMap<Digest, Hold>) -> impl Iterator<Item = Digest> {
    held.iter().filter_map(|(&key, h)| h.pin.map(|_| key))
}

pub(super) fn coordinates(at: &Site) -> (&[u8], u64, u64, Value) {
    match at {
        Site::Range(r) => (&r.path, r.lo, r.hi, Value::Null),
        Site::Insert(i) => (&i.path, i.at, i.at, Value::Str(format!("{:?}/{}", i.side, i.rank))),
    }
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

/// Nothing is proposed beside the original text, and that is what stands there. A
/// kept name with late rungs is such a place until a judgment leads to one.
/// Writes `doc`, the text of a report without places, with `rows` as its places. Tens of
/// thousands of rows are never there at once (WP-1050).
fn write_with_sites(
    out: &mut dyn Write,
    doc: &str,
    rows: impl Iterator<Item = Value>,
) -> std::io::Result<std::result::Result<(), slip_model::json::WriteError>> {
    // No text of the report can be this line: a string has no line break.
    const NONE: &str = "\n    \"sites\": []";
    let (before, after) = doc.split_once(NONE).expect("a report with its places left out");
    let (list, level) = (&NONE[..NONE.len() - 1], 3);
    write!(out, "{before}{list}")?;
    let mut row = String::new();
    let mut any = false;
    for value in rows {
        row.clear();
        if any {
            row.push(',');
        }
        any = true;
        if let Err(e) = slip_model::json::write_pretty_element(&mut row, &value, level) {
            return Ok(Err(e));
        }
        out.write_all(row.as_bytes())?;
    }
    let end = if any { "\n    ]" } else { "]" };
    write!(out, "{end}{after}").map(Ok)
}

fn unedited(l: &Ladder) -> bool {
    l.rungs().len() == 1 && l.number() == 0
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
        blame: &mut blame::Round,
    ) {
        use crate::verify_diagnostics::Kind;
        let mut points = Proposals::default();
        // WP-465 carries ladder diagnostics in the evidence bound to this
        // comparison, separately from the ordinary publication locations.
        let sites = verdict
            .rejected
            .keys()
            .filter_map(|id| evidence.get(id).map(|u| (*id, u)))
            .flat_map(|(id, u)| u.diagnostics.iter().enumerate().map(move |(n, d)| ((id, n), d)))
            .flat_map(|(origin, d)| d.sites.iter().map(move |point| (origin, point)));
        for (origin, point) in sites {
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
            let key = *keys.first().unwrap();
            blame.tags.entry(origin).or_default().insert((key, at.clone()));
            if !self.ladders.sites.contains_key(&at) {
                points.observe(at, &[key], Reason::None);
            }
        }
        self.ladders.sites.extend(points.reduce(|_, _| Base { rank: u32::MAX, start: true }).sites);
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
        let mut changed = false;
        let mut repairs = BTreeSet::new();
        for (at, &why) in failures {
            let number = self.ladders.sites[at].number();
            self.history.entry(at.clone()).or_default().push((round, number, why));
            if self.step_nomination(at, number, limit, context) {
                changed = true;
                continue;
            }
            let l = &self.ladders.sites[at];
            if l.unit.is_some() || number == 0 {
                repairs.insert(at);
            } else if limit {
                self.trace.terminal_resets.insert(at.clone(), l.chosen().clone());
                self.ladders.undo(at);
                changed = true;
            } else {
                changed |= self.ladders.advance(at);
            }
        }
        let mut adopted = BTreeMap::new();
        let mut units = BTreeMap::new();
        for at in repairs {
            let target = self.body_repair(at, round, failures);
            if self.trials.exhausted.contains(&target) {
                continue;
            }
            let l = &self.ladders.sites[at];
            let unit = l.unit;
            let number = l.number();
            let members = l
                .unit
                .map_or_else(|| std::slice::from_ref(at), |id| self.ladders.units[&id].as_slice());
            let subjects: BTreeSet<_> = members
                .iter()
                .flat_map(|m| self.ladders.sites[m].subjects.intersection(movers).copied())
                .collect();
            let direct = subjects.clone();
            let (keys, kind, element) = if let Some(cx) = context {
                let before = self.trials.records.len();
                let choice = self.trials.choose(
                    cx,
                    &mut self.ladders,
                    &target,
                    at == &target && number == 0 && failures[at] != "repair",
                    subjects,
                    movers,
                    &self.pins,
                    round,
                );
                changed |= choice.trial;
                let element = self.trials.records.get(before).map(|record| {
                    self.trace.ledger.audit.propose(
                        round,
                        &Source::Site(at.clone()),
                        choice.kind,
                        &choice.direct,
                        &choice.keys,
                        record,
                        cx.table,
                        &self.ladders,
                    )
                });
                if super::repairs::is_import(choice.kind) {
                    continue;
                }
                (choice.keys, choice.kind, element)
            } else {
                (subjects, "hard_pin", None)
            };
            self.impacts.push(Impact { source: Source::Site(target), kind, keys: keys.clone() });
            changed |= number != 0;
            let cause = PinCause { at, round, rung: number, kind, reason: failures[at] };
            if let Some(id) = unit {
                units.entry(id).or_insert(cause);
            }
            for key in keys {
                let added = self.pins.insert(key);
                if added || (kind != "wrap" && self.trials.pending.remove(&key).is_some()) {
                    adopted.insert(key, cause);
                    self.record_adoption(key, cause, element, direct.contains(&key));
                    changed |= added;
                }
            }
            self.ladders.undo(at);
        }
        if !self.pins.is_empty() {
            self.undo_pinned(round, &adopted, units, context, movers);
        }
        self.steps += u64::from(changed);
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
            classes.push(if unedited(l) { "unedited" } else { "proposed" });
        }
        classes
    }

    fn class_json(&self, at: &Site) -> Value {
        Value::Array(self.classes(at).into_iter().map(|c| Value::Str(c.into())).collect())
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
        self.held.retain(|key, _| !self.pins.contains(key));
        self.close_writes(&BTreeMap::new(), table, movers, identities);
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
        if !live.contains(&key) || self.pins.contains(&key) {
            return false;
        }
        let direct = BTreeSet::from([key]);
        let keys = table.close([key]).intersection(live).copied().collect();
        self.trace.ledger.audit.propose(
            round,
            &Source::Unit(key),
            "definition_recheck",
            &direct,
            &keys,
            &Value::Null,
            table,
            &self.ladders,
        );
        self.pin_related(&BTreeMap::from([(key, "definition_recheck")]), round);
        self.hold_ties(table, live, round);
        true
    }

    /// At the ceiling the terminal image must still undo an independently
    /// refuted write. Match the entire proposed write in the new map, never
    /// a rung number, and never undo a newly formed atomic group this way.
    pub fn resume(&mut self, trace: Trace) {
        self.trace = trace;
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
        let kept = self.trace.kept_written.iter().filter(|write| self.writes(write));
        for at in kept.filter_map(|write| write.keys().next()).cloned().collect::<Vec<_>>() {
            self.ladders.undo(&at);
        }
    }

    /// What is written together with `at`, or its text alone.
    fn write_of(&self, at: &Site) -> Written {
        let group = self.ladders.sites.get(at).and_then(|l| self.ladders.units.get(&l.unit?));
        let sites = group.map_or(std::slice::from_ref(at), Vec::as_slice);
        let text = |at: &Site| Some((at.clone(), self.ladders.sites.get(at)?.chosen().clone()));
        sites.iter().filter_map(text).collect()
    }

    /// Whether this plan has the same write: the same sites, of a group no more
    /// and no fewer, and the same texts.
    fn writes(&self, write: &Written) -> bool {
        write.keys().next().is_some_and(|at| self.write_of(at) == *write)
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

    /// Ask for a new plan that keeps back `pins`. This one is known by its map
    /// round, its basis and its last judgment.
    fn plan_again(
        mut self,
        (map_round, basis_id, round): (u64, Digest, u64),
        counts: Counts,
        judges: u64,
        pins: Pins,
    ) -> Outcome {
        self.replan(map_round, basis_id, round);
        self.trace.counts = counts;
        self.trace.judges = judges;
        self.trace.blame = self.blame;
        self.trace.steps = self.steps;
        self.trace.explain = self.explain;
        self.trace.evidence = self.evidence;
        self.trace.history = self.history;
        self.trace.repairs = self.trials.records;
        let (survey, trace) = (self.survey, self.trace);
        Outcome::Replan(Box::new(Replan { survey, pins, trace, end: None }))
    }

    fn undo_pinned<'a>(
        &mut self,
        round: u64,
        adopted: &BTreeMap<Digest, PinCause<'a>>,
        mut units: BTreeMap<Digest, PinCause<'a>>,
        context: Option<Context<'_>>,
        movers: &BTreeSet<Digest>,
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
        // Close shared writes while their active rungs still identify
        // the movers they would strand. Keep the original causes above.
        if let Some(cx) = context {
            self.hold_ties(cx.table, movers, round);
        }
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
            if self.ladders.sites[s].number() != 0 {
                let members = self.ladders.sites[s].unit.map(|id| &self.ladders.units[&id]);
                for site in members.into_iter().flatten().chain(std::iter::once(s)) {
                    for &subject in self.ladders.sites[site].subjects.intersection(movers) {
                        if !self.pins.contains(&subject) {
                            self.held.entry(subject).or_insert_with(|| Hold::shared(site, *key));
                        }
                    }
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

    // A selected reference can name a declaration that stayed behind.
    // Check the reduced writes against the recorded physical openings,
    // including a refused opening with no proposal of its own.
    pub(super) fn unchanged_declarations(
        table: &Physical,
        set: &EditSet,
    ) -> BTreeMap<Digest, Site> {
        let mut unchanged = BTreeMap::new();
        for opening in Self::openings(table, set).0 {
            for &key in &opening.units {
                unchanged.entry(key).or_insert_with(|| opening.at());
            }
        }
        unchanged
    }

    /// The openings that these edits leave as they are, and the units with an
    /// opening that they write. A unit can be in both.
    fn openings<'t>(table: &'t Physical, set: &EditSet) -> (Vec<Unwritten<'t>>, BTreeSet<Digest>) {
        let path = |file: u64| set.files[file as usize].path.as_slice();
        let written: BTreeSet<_> = set
            .edits
            .iter()
            .map(|e| (path(e.file), e.lo, e.hi))
            .chain(set.insertions.edits.iter().map(|e| (path(e.file), e.at, e.at)))
            .collect();
        // A macro can supply the opening from a different file. Only a
        // surviving definition edit writes the openings it actually delivers.
        let mut delivered = BTreeSet::new();
        for (range, body) in &table.bodies.sites {
            if body.reason.is_some()
                || !written.contains(&(range.path.as_slice(), range.lo, range.hi))
            {
                continue;
            }
            for row in &body.observations {
                if let slip_model::migrate::body::Delivery::Opening(keys) = &row.delivery {
                    for &key in keys {
                        delivered.insert((row.invocation.as_slice(), row.offset, key));
                    }
                }
            }
        }
        let (mut unchanged, mut moved) = (Vec::new(), BTreeSet::new());
        for (file, roots) in &table.roots {
            for root in roots {
                if root.sites.iter().any(|&(lo, hi)| written.contains(&(file.as_slice(), lo, hi))) {
                    moved.extend(&root.units);
                    continue;
                }
                let (written, units): (BTreeSet<_>, _) = root
                    .units
                    .iter()
                    .partition(|&&key| delivered.contains(&(file.as_slice(), root.open, key)));
                moved.extend(written);
                unchanged.push(Unwritten { file, root, units });
            }
        }
        (unchanged, moved)
    }

    fn release_selected(&mut self, selected: &BTreeSet<Digest>) {
        self.held.retain(|key, _| !selected.contains(key));
    }

    // Release a shared reset only if the new selection also moves the
    // declaration. Preserve its original cause otherwise. Ordinary base
    // holds belong to this image only and never seed the repair loop.
    fn base_only(
        &mut self,
        movers: &BTreeSet<Digest>,
        unchanged: &BTreeMap<Digest, Site>,
        table: &Physical,
    ) -> BTreeMap<Digest, Hold> {
        let selected: BTreeSet<_> = self
            .ladders
            .sites
            .values()
            .filter(|l| l.number() != 0)
            .flat_map(|l| l.subjects.iter().copied())
            .filter(|k| !unchanged.contains_key(k))
            .collect();
        self.release_selected(&selected);
        let mut held = self.held.clone();
        held.retain(|key, _| {
            movers.contains(key)
                && !self.pins.contains(key)
                && !self.withdrawal.entities.contains(key)
        });
        for (at, l) in &self.ladders.sites {
            if l.number() != 0 {
                continue;
            }
            for &key in l.subjects.intersection(movers) {
                if selected.contains(&key)
                    || self.pins.contains(&key)
                    || self.withdrawal.entities.contains(&key)
                {
                    continue;
                }
                // A plain kept reference can sort before the refusal
                // on its declaration. Prefer the reason at that declaration
                // and keep its location with it. A shared reset already
                // records the write and the responsible pin.
                if let Some(first) = held.get(&key)
                    && (first.reason != "base"
                        || l.reasons.is_empty()
                        || !self.declarations.contains(table, key, at))
                {
                    continue;
                }
                let reason = l.reasons.first().map_or("base", |r| r.name());
                held.insert(key, Hold { site: at.clone(), pin: None, reason });
            }
        }
        for (&key, at) in unchanged {
            if movers.contains(&key)
                && !self.pins.contains(&key)
                && !self.withdrawal.entities.contains(&key)
            {
                held.entry(key).or_insert_with(|| Hold {
                    site: at.clone(),
                    pin: None,
                    reason: "base",
                });
            }
        }
        held
    }

    fn report(&self, passes: u64, terminal: Option<u64>, held: &BTreeMap<Digest, Hold>) -> Value {
        let sites = Value::Array(self.site_rows().collect());
        self.report_with(passes, terminal, held, sites)
    }

    /// The rows of [`Self::report`], one for each place.
    fn site_rows(&self) -> impl Iterator<Item = Value> {
        self.ladders.sites.iter().map(|(at, l)| {
            let (path, lo, hi, slot) = coordinates(at);
            let answer = self.checked_slots.get(at).map_or("reader", |a| match a {
                SiteAnswer::Confirmed => "confirmed",
                SiteAnswer::Blinded => "blinded",
                SiteAnswer::Refuted => "refuted",
                SiteAnswer::Unobserved => "unobserved",
            });
            let records = self
                .history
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
                .collect();
            json_obj(vec![
                ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
                ("lo", json_u64(lo)),
                ("hi", json_u64(hi)),
                ("slot", slot),
                (
                    "classes",
                    Value::Array(
                        self.classes(at).into_iter().map(|c| Value::Str(c.into())).collect(),
                    ),
                ),
                ("candidates", json_u64((l.rungs().len() - 1) as u64)),
                ("rung", json_u64(l.number() as u64)),
                ("comparison", Value::Str(answer.to_owned())),
                (
                    "base_readers",
                    Value::Array(
                        [&self.withdrawal.retired, &self.base_readers]
                            .into_iter()
                            .filter_map(|readers| readers.get(at))
                            .flatten()
                            .collect::<BTreeSet<_>>()
                            .into_iter()
                            .map(|id| Value::Str(id.to_string()))
                            .collect(),
                    ),
                ),
                ("refutations", Value::Array(records)),
            ])
        })
    }

    fn report_with(
        &self,
        passes: u64,
        terminal: Option<u64>,
        held: &BTreeMap<Digest, Hold>,
        sites: Value,
    ) -> Value {
        let mut counts = BTreeMap::new();
        let mut no_candidate = BTreeMap::new();
        let mut hard = BTreeMap::new();
        for (at, l) in &self.ladders.sites {
            let classes = self.classes(at);
            if unedited(l) {
                for &class in &classes {
                    *no_candidate.entry(class.to_owned()).or_default() += 1;
                    if self.trials.hard.contains(at) {
                        *hard.entry(class.to_owned()).or_default() += 1;
                    }
                }
            }
            for c in classes {
                *counts.entry(c.to_owned()).or_default() += 1;
            }
        }
        let guards = self.live_guards();
        json_obj(vec![
            ("ledger", self.trace.ledger.report()),
            ("elements", self.trace.ledger.audit.json()),
            ("guard_count", json_u64(guards.len() as u64)),
            ("guards", Value::Array(guards)),
            ("judge_rounds", json_u64(passes)),
            ("terminal_verify_round", terminal.map_or(Value::Null, json_u64)),
            ("pins", Value::Array(self.evidence.clone())),
            (
                "pending_pins",
                Value::Array(self.trials.pending.values().map(|(row, _)| row.clone()).collect()),
            ),
            ("repairs", Value::Array(self.trials.records.clone())),
            ("blame", Value::Array(self.blame.clone())),
            (
                "shared_writes",
                Value::Array(shared_writes(held).map(|k| Value::Str(k.to_string())).collect()),
            ),
            ("withdrawal", self.withdrawal.json()),
            ("step_back_rounds", json_u64(self.steps)),
            ("replans", Value::Array(self.trace.replans.clone())),
            ("unwritten_openings", self.trace.unwritten()),
            ("counts", map_to_json(&counts)),
            ("no_candidate_by_class", map_to_json(&no_candidate)),
            ("hard_pin_no_candidate_by_class", map_to_json(&hard)),
            ("sites", sites),
            ("macro_definitions", Value::Array(self.definitions.clone())),
        ])
    }

    // Commit after the decisions for this comparison and before any
    // further map or judge work. A killed writer leaves earlier files intact.
    fn flush(
        &self,
        basis: &Basis<'_>,
        round: u64,
        counts: &Counts,
        terminal: Option<u64>,
    ) -> Result<()> {
        let Some(dir) = &basis.args.rounds_dir else { return Ok(()) };
        let report = self.report_with(
            counts.passes.len() as u64,
            terminal,
            &self.held,
            Value::Array(vec![]),
        );
        let doc = json_obj(vec![
            ("map_round", json_u64(basis.round)),
            ("verify_round", json_u64(round)),
            ("site_ladders", report),
        ]);
        let path = dir.join(format!("site-ladders-{round}.json"));
        let failed = |e| Failure::Input(format!("site ladders {round}: {e}"));
        let text = slip_model::json::write_pretty(&doc).map_err(failed)?;
        super::write_file_atomic_by(&path, |file| {
            Ok(write_with_sites(file, &text, self.site_rows())?.map_err(failed))
        })
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn run(
        mut self,
        basis: &Basis<'_>,
        first_id: Digest,
        offers: &mut Offers,
        plan: &FoldOutput,
        context: Context<'_>,
        declare: impl Fn(&BTreeSet<Digest>, &BTreeSet<Digest>) -> Result<Declared>,
        driver: &mut Driver,
        basis_id: Digest,
        err: &mut dyn Write,
    ) -> Result<Outcome> {
        if basis.args.judged_control {
            let ids = (first_id, basis_id);
            return control::run(self, basis, ids, offers, plan, context, &declare, driver, err);
        }
        let movers: BTreeSet<_> = plan.mover_units.iter().copied().collect();
        let mut previous_stays = BTreeSet::new();
        let mut counts = std::mem::take(&mut self.trace.counts);
        counts.joined = self.ladders.sites.len() as u64;
        // A terminal check does not spend a pass. Its subsequent withdrawals
        // must still reduce again, even if this map had no choosing pass.
        let mut initial = Some(first_id);
        let mut winner = None;
        let mut winning_holds = BTreeMap::new();
        let mut gate: Option<publication::Verdict> = None;
        let mut refutations = std::mem::take(&mut self.trace.refutations);
        let mut stop = "verify_rejected";
        let mut judges = self.trace.judges;
        let complete = unplanned(basis).is_empty() && complete_map(basis, driver, err)?;
        if complete && self.keep_unwritten(basis, first_id, (context.table, &plan.stay_why))? {
            self.trace.refutations = refutations;
            let pins = Pins::Add(self.pins.clone());
            return Ok(self.plan_again((basis.round, basis_id, 0), counts, judges, pins));
        }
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
            let pass = counts.passes.len() as u64;
            let recheck = self.withdrawal.active();
            let choosing = pass < budget && !recheck;
            // Only settled pins survive a map. Never judge a projection
            // whose shared opening has already been reset by another pin:
            // the new plan must also recompute its dependent spellings.
            let settled = self.pins.iter().any(|k| !self.trials.pending.contains_key(k));
            if !recheck && settled {
                let round = gate.as_ref().expect("only a judgment can add pins").verify_round;
                for (key, _) in std::mem::take(&mut self.trials.pending) {
                    self.pins.remove(&key);
                }
                self.trace.ledger.audit.remove_unjudged();
                self.trace.refutations = refutations;
                let pins = Pins::Add(self.pins.clone());
                return Ok(self.plan_again((basis.round, basis_id, round), counts, judges, pins));
            }
            if !complete {
                break;
            }
            let (id, set, unchanged) = match self.edits(basis, initial.take())? {
                Ok(edits) => edits,
                Err(why) => {
                    stop = why.stop;
                    break;
                }
            };
            let unmoved = Self::unchanged_declarations(context.table, &set);
            let holds = self.base_only(&movers, &unmoved, context.table);
            let stays = self
                .pins
                .union(&self.withdrawal.entities)
                .copied()
                .chain(holds.keys().copied())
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
                let held = &mut driver.rereads;
                let moving = BTreeSet::clone(&live);
                let rechecked = offers.recheck_definitions(
                    basis,
                    context.rule,
                    held,
                    moving,
                    &affected,
                    err,
                )?;
                let round = gate.as_ref().map(|v| v.verify_round);
                if let Some(failure) = rechecked.failure()
                    && self.repair_recheck(failure, context.table, &live, round)
                {
                    // Keep the previous successful baseline. The next
                    // attempt rechecks all readers of the cumulative delta.
                    continue;
                }
                offers.adopt(rechecked);
                previous_stays.clone_from(applied);
            }
            let built = self.build(basis, offers, (id, &set, unchanged), applied, &declare)?;
            let built = built.map_err(|refused| Failure::Input(refused.why))?;
            let Built { overlay_id, overlay, lines, sites, choices, declared, declared_id } = built;
            let image = Image::overlay(overlay_id, Arc::clone(&overlay));
            let round = if recheck {
                let round = driver.take_gate_round()?;
                self.withdrawal.rechecks.push(round);
                round
            } else if pass == budget {
                let round = driver.take_gate_round()?;
                terminal = Some(round);
                round
            } else {
                driver.take_ladder_round(basis.store)?
            };
            let mut evidence = crate::verify_diagnostics::Evidence::new();
            judges += 1;
            // A later pass edits the banked input. Its pending groups
            // already include any shifts made by the preceding passes.
            let (report, checked, verdict, cpu) = basis.compare(
                (&mut *driver, round),
                (overlay_id, &image, &movers.difference(applied).copied().collect()),
                (&declared, declared_id),
                (&sites, |id| self.survey.pending(id)),
                Some(&mut evidence),
                err,
            )?;
            pending = Some(round);
            let slots: Vec<_> = choices.iter().map(judge_sites::Site::physical).collect();
            let compared = gate::Compared {
                round,
                overlay: &overlay,
                report: &report,
                checked: &checked,
                evidence: &evidence,
                slots: &slots,
                sites: &sites,
            };
            let read = self.judge(basis, context, &movers, &compared, verdict);
            driver.record(overlay_id, read.publishes(), &read.verdict.held_back_by);
            let clean = read.clean();
            let gate::Judged { verdict, mut blame, refuted, base_readers, undo, stop: cut, .. } =
                read;
            let live = movers.difference(applied).copied().collect();
            if let Some(why) = cut {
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
                if !verdict.missing.is_empty() {
                    self.summarize(self.evidence.len(), self.trials.records.len());
                    if choosing {
                        record(&mut counts, &checked, round, cpu, overlay_id, &blame);
                    }
                    gate = Some(verdict);
                }
                stop = why;
                break;
            }
            self.observe_judgment(
                basis.round,
                context.table,
                &plan.pins.pins,
                &live,
                &checked,
                &verdict,
                &base_readers,
                &mut blame,
                overlay_id,
            );
            self.blame.push(blame.json(round, &overlay_id, &checked, &report));
            refutations.append(&mut blame.refutations);
            if choosing && !undo.is_empty() && blame.issue_stop().is_none() {
                for at in undo {
                    self.history.entry(at.clone()).or_default().push((
                        round,
                        self.ladders.sites[&at].number(),
                        "directive_pair",
                    ));
                    self.ladders.undo(&at);
                }
                self.steps += 1;
                gate = Some(verdict);
                if choosing {
                    record(&mut counts, &checked, round, cpu, overlay_id, &blame);
                }
                self.summarize(self.evidence.len(), self.trials.records.len());
                continue;
            }
            let fresh = progress.observe(&self.ladders, &blame, &verdict);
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
                self.placement = evidence;
                self.summarize(self.evidence.len(), self.trials.records.len());
                basis.publish(&set, id)?;
                winning_holds = holds;
                winner = Some(Winner {
                    set_id: id,
                    set,
                    final_image: Some((overlay_id, overlay, lines)),
                });
                stop = if unchanged { "base_verified" } else { "refusal_free" };
                break;
            }
            // A failed trial is a new refutation even when the judge
            // attributes it to the same original spelling. A terminal
            // verification never changes the image or adopts more pins.
            if let Some(mut batch) = replay {
                batch.limit = pass + 1 >= budget;
                transition.apply(&mut self, &batch, round, context, &movers);
                // Even undoing the final hard pin changes the image.
                continue;
            }
            // Terminal checks and withdrawal rechecks never grant a new choice.
            if choosing {
                blame.place_tag_repairs();
            }
            let withdrew = choosing
                && self.trials.rejected_trials(
                    &mut self.ladders,
                    &mut blame.failures,
                    &mut self.pins,
                );
            if choosing && (fresh || withdrew) {
                let batch = Batch {
                    failures: blame.failures.clone(),
                    units: blame.units.clone(),
                    limit: pass + 1 >= budget,
                    evidence_round: Some(round),
                };
                let changed = transition.apply(&mut self, &batch, round, context, &movers);
                if blame.retry(changed || withdrew) {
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
                && self.discard_unobserved(pass + 1 >= budget)
            {
                continue;
            }
            // The default publication gate may freeze a reader. A subset
            // never inherits the old verdict, even in unshared files.
            if !self.withdraw(basis.tracks, decision, context.table, &movers, basis.round, refuted)
            {
                if decision.issues.iter().any(super::issues::Issue::ownership) {
                    stop = "unresolved_ownership";
                } else if !checked.failed_spellings.is_empty() {
                    stop = "unresolved_spelling";
                } else if !decision.issues.is_empty() {
                    stop = "unresolved_split";
                }
                break;
            }
        }
        if let Some(round) = pending {
            self.flush(basis, round, &counts, terminal)?;
        }
        let held = match stop {
            "refusal_free" => winning_holds,
            "base_verified" => std::mem::take(&mut self.held),
            _ => BTreeMap::new(),
        };
        // WP-463 permits a terminal confirmation, then each withdrawal
        // removes a write, holds a mover or retires a site/reader pair.
        // Repairs can add sites during choosing. Withdrawal changes rungs
        // and readings only, so the final inventory includes those sites.
        let sites = self.ladders.sites.len() as u64;
        let withdrawal_bound = 1u64
            .saturating_add(sites)
            .saturating_add(movers.len() as u64)
            .saturating_add(offers.offered_readings());
        debug_assert!(
            self.withdrawal.rechecks.len() as u64 + u64::from(terminal.is_some())
                <= withdrawal_bound
        );
        debug_assert!(judges <= budget.saturating_add(withdrawal_bound));
        Ok(Outcome::Done(Box::new(self.finish(
            winner,
            stop,
            counts,
            terminal,
            (gate, refutations),
            context.table,
            &movers.iter().chain(&plan.stayer_units).copied().collect(),
            held,
            judges,
            withdrawal_bound,
        ))))
    }

    #[allow(clippy::too_many_arguments)]
    fn finish(
        mut self,
        winner: Option<Winner>,
        stop: &str,
        counts: Counts,
        terminal: Option<u64>,
        (gate, refutations): (Option<publication::Verdict>, Vec<super::issues::Issue>),
        table: &Physical,
        owned: &BTreeSet<Digest>,
        held: BTreeMap<Digest, Hold>,
        judges: u64,
        withdrawal_bound: u64,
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
        // An abandoned attempt still reports its shared resets alongside
        // its pins. It contributes no holds to the published census.
        let observed = if winner.is_some() { &held } else { &self.held };
        let mut report = self.report(counts.passes.len() as u64, terminal, observed);
        let image =
            winner.as_ref().and_then(|w| w.final_image.as_ref()).map(|(_, o, _)| o.as_ref());
        let mut census = census::Census::measure(table, &self.declarations, &self.ladders, image);
        if let (Some(w), Some(image)) = (&winner, image) {
            census.account_wraps(&self.trials, &w.set, image);
        }
        census.applied.retain(|k| owned.contains(k));
        #[cfg(test)]
        super::passes::driver::unplaced(&mut self.placement);
        if winner.is_some() && stop != "base_verified" {
            census.reconcile(&self.placement, owned, &self.ladders, &self.history);
        }
        census.refused = self.refused;
        census.report(&mut report);
        let aliases = winner.as_ref().map(|w| self.trials.live_aliases(&w.set)).unwrap_or_default();
        if let Value::Object(fields) = &mut report {
            fields.push(("aliases".into(), Value::Array(aliases.values().cloned().collect())));
        }
        #[cfg(test)]
        if std::env::var_os("WP495_DROP_APPLIED").is_some() {
            census.applied.pop_first().expect("the census probe needs an applied mover");
        }
        ResultOfPass {
            census,
            judges,
            withdrawal_bound,
            aliases: aliases.into_keys().collect(),
            created_units: self.placement.created,
            renamed: self.placement.renamed,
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
            held,
            frozen: self.withdrawal.frozen(),
            explain: self.explain,
            refutations,
            gate,
        }
    }

    // The blame pass matched physical sites. A diagnostic between
    // sites can also refute an active wrap inside its opening.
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
        // The blame index already matched the pending post range to
        // the edited site. Also charge an enclosing trial at that point.
        for issue in &verdict.issues {
            if let super::issues::Source::Pending { file, lo, .. } = issue.source {
                points.entry(file).or_default().insert(lo);
            }
        }
        self.trials.attribute_openings(overlay, &points, failures);
    }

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
            if self.exhausted_units.contains(&target) {
                continue;
            }
            let keys: BTreeSet<_> =
                context.table.close([target]).intersection(movers).copied().collect();
            let skipped = ["wrap", "forwarder", "co_location"]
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

/// The readers without a plan. Their edits and readings are not known.
fn unplanned(basis: &Basis<'_>) -> BTreeSet<Digest> {
    let failed = basis.tracks.iter().filter(|t| t.final_map_failure().is_some());
    failed.map(|t| t.observer).collect()
}

/// Every reader has a survey or is listed without one (WP-992), and each one with a
/// plan has a pre-image to compare with.
fn complete_map(basis: &Basis<'_>, driver: &mut Driver, err: &mut dyn Write) -> Result<bool> {
    Ok(basis.selected.len() == basis.plan.observers.len()
        && basis
            .tracks
            .iter()
            .all(|t| t.round0_status == Status::Ok || basis.refused_surveys.contains(&t.observer))
        && basis.pre_image_gaps(driver, err)?.is_subset(&unplanned(basis)))
}

fn record(
    counts: &mut Counts,
    checked: &MigrationReport,
    round: u64,
    cpu: u64,
    id: Digest,
    blame: &blame::Round,
) {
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
// Consume the provisional fold so only a checked partition can reach
// the round record and final report.
pub(super) fn record_sides(
    mut fold: FoldOutput,
    result: &ResultOfPass,
    pinned_by: &mut BTreeMap<Digest, BTreeSet<String>>,
    err: &mut dyn Write,
) -> std::result::Result<FoldOutput, u8> {
    let pins = &result.pins;
    let withdrawn = &result.withdrawn;
    let cascade: BTreeSet<_> = result
        .frozen
        .iter()
        .filter(|reader| reader.failure.cause == publication::WITHDRAWAL_CASCADE)
        .flat_map(|reader| reader.units.keys().copied())
        .collect();
    let identity = result.stop == "base_verified";
    let applied = result.census.published(result.winner.is_some(), &result.stop);
    let owned: BTreeSet<_> = fold.mover_units.iter().chain(&fold.stayer_units).copied().collect();
    // Report the judged partition independently of the reconciled image audit.
    let reported: BTreeSet<_> = owned
        .iter()
        .filter(|key| {
            result.winner.is_some() && !identity && !result.census.held.contains_key(*key)
        })
        .copied()
        .collect();
    let label = |key: &Digest| {
        fold.physical.as_ref().and_then(|t| t.label(key)).unwrap_or_default().to_owned()
    };
    for &key in &fold.mover_units {
        let pinned = pins.contains(&key);
        let frozen = withdrawn.contains(&key);
        let cause = result.held.get(&key);
        let held = result.census.held.get(&key);
        let mut at = cause.map(|h| &h.site);
        // A refused opening is why the unit has its old text, and where.
        let mut base = || {
            let Some((why, opening)) = result.census.refused.get(&key) else { return "base" };
            at = Some(opening);
            why.as_str()
        };
        if reported.contains(&key) {
            continue;
        }
        if pinned {
            pinned_by.entry(key).or_default().insert("judge".into());
        }
        fold.stayer_units.push(key);
        fold.stay_why.push(slip_reduce::fold::StayWhy {
            key,
            name: label(&key),
            rule: if frozen {
                Some(slip_model::migrate::StayReason::S8Frozen)
            } else {
                pinned.then_some(slip_model::migrate::StayReason::S6Pin)
            },
            arm: if let Some(h) = cause {
                // Refine only the label. Preserve the recorded hold and its provenance.
                if h.reason == "base" && h.pin.is_none() && !pinned {
                    let found = result.census.findings.contains_key(&key);
                    if found { "rung_zero" } else { base() }
                } else {
                    h.reason
                }
            } else if pinned {
                "pin"
            } else if cascade.contains(&key) {
                publication::WITHDRAWAL_CASCADE
            } else if frozen {
                publication::FROZEN_CAUSE
            } else if result.winner.is_none() {
                "abandoned"
            } else if identity {
                base()
            } else {
                held.expect("unselected declaration")
            }
            .into(),
            via: cause.and_then(|h| h.pin).map(|pin| (pin, label(&pin))).into_iter().collect(),
            via_count: u64::from(cause.is_some_and(|h| h.pin.is_some())),
            at: at.map(|site| {
                let (path, lo, _, _) = coordinates(site);
                (path.to_vec(), lo)
            }),
        });
    }
    fold.stayer_units.retain(|key| !reported.contains(key));
    fold.stayer_units.sort_unstable();
    fold.stay_why.retain(|w| !reported.contains(&w.key));
    fold.stay_why.sort_unstable_by_key(|w| w.key);
    fold.mover_units = reported.into_iter().collect();
    if let Some(table) = &fold.physical {
        fold.adl_reach_lost = table.reach_lost(&|key| fold.mover_units.binary_search(key).is_err());
    }
    census::check(&fold.mover_units, applied, &fold.stayer_units, &owned).map_err(|problem| {
        let _ = writeln!(err, "slip: {problem}");
        slip_exec::progress::failed(|| problem);
        crate::status::INTERNAL
    })?;
    Ok(fold)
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

    /// WP-1056 §2: the names wait to be joined, and a body definition is tied to a root name
    /// by the subjects of that name. So they are there when the bodies are read.
    #[test]
    fn wp1056_a_definition_is_one_unit_with_the_name_observed_before_it() {
        let [subject, other] = [1, 2].map(|n| Digest([n; 32]));
        let row = retained_name(subject, other);
        let name = Range { path: row.path.clone(), lo: row.lo.into(), hi: row.hi.into() };
        let definition = Range { path: row.path.clone(), lo: 10, hi: 16 };
        let mut table = Physical::default();
        table.root_names.insert(name.clone());
        let mut body = slip_reduce::fold::Body::default();
        body.subjects.insert(subject);
        table.bodies.sites.insert(definition.clone(), body);
        let mut pass = Sweep::default();
        pass.readers.insert(row.path.clone(), other);
        pass.observe_name(&row);
        pass.bodies(&table, b"acme", |_| false).unwrap();
        let ladders = pass.finish(&Offers::default(), &ContestTally::default()).ladders;
        let [name, definition] = [name, definition].map(Site::Range);
        let unit = ladders.sites[&definition].unit.expect("the definition is in no unit");
        assert_eq!(ladders.sites[&name].unit, Some(unit));
        assert_eq!(ladders.units[&unit], [name, definition]);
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
            assert!(p.step(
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
            retained_spelling: Some(selected),
            declaration: None,
            specialization: vec![],
            found: vec![(Some(selected), Side::S), (Some(other), Side::M)],
            entities: vec![(Some(selected), Side::S), (Some(other), Side::M)],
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

    /// `using legacy::A; void A::f() {}`: lookup of the second A sees the
    /// using-declaration. The class is what a refutation there can hold.
    #[test]
    fn wp557_refuted_name_holds_its_class_not_the_using_declaration() {
        use slip_refactor::relocate::requalify::Side;
        let [class, shadow] = [1, 2].map(|n| Digest([n; 32]));
        let at = site(b"/x.h", 1, 2);
        let mut row = retained_name(class, shadow);
        row.retained_spelling = None;
        row.found = vec![(Some(shadow), Side::Out)];
        row.entities = vec![(Some(class), Side::M)];
        // A declarator and a use alike.
        for declaration in [Some(class), None] {
            row.declaration = declaration;
            let mut pass = Sweep::default();
            pass.observe_name(&row);
            let projection = pass.finish(&Offers::default(), &ContestTally::default());
            assert_eq!(*projection.ladders.sites[&at].subjects, BTreeSet::from([class]));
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
                *projection.ladders.sites[&at].subjects,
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
            let held = projection.base_only(&movers, &BTreeMap::new(), &Physical::default());
            projection.report(3, Some(4), &held)
        };
        assert_eq!(
            run([(&a, first_key), (&b, second_key), (&c, first_key)]),
            run([(&c, first_key), (&b, second_key), (&a, first_key)])
        );
    }
}

#[cfg(test)]
mod physical_tests {
    mod aliases;
    mod holds;
    mod rollback;
    mod roots;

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
    fn wp471_shared_forwarder_withdraws_for_both_requests() {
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
        let mut rejected = BTreeMap::from([(inserts[0].clone(), "diagnostic")]);
        assert!(p.trials.rejected_trials(&mut p.ladders, &mut rejected, &mut p.pins));
        assert!(rejected.keys().eq(failures.keys()));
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
        assert!(p.step(&again, 3, false, &movers, Some(context)));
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
        transition.apply(&mut p, &batch, 1, cx, &movers);
        let repair = &p.trials.records[0];
        let skipped = repair.get("skipped").unwrap().as_array().unwrap();
        assert_eq!(skipped.len(), 3);
        for (row, kind) in skipped.iter().zip(["wrap", "forwarder", "co_location"]) {
            assert_eq!(row.get("kind").unwrap().as_str(), Some(kind));
            assert!(!row.get("reason").unwrap().as_str().unwrap().is_empty());
        }
        let report = p.report(1, None, &p.held);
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

    /// WP-1050. The file of a judgment is the text of the whole report, and each place is
    /// in the file before the row of the next one is made.
    #[test]
    fn wp1050_the_places_of_a_judgment_are_written_one_by_one() {
        use std::cell::Cell;
        struct Counted<'a>(Vec<u8>, &'a Cell<usize>);
        impl Write for Counted<'_> {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.extend(bytes);
                self.1.set(self.0.len());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut p = plan(Reason::SpellRejected);
        p.definitions.push(Value::Str("\n    \"sites\": []".into()));
        let at = site(FILE, 42, 43);
        p.history.entry(at.clone()).or_default().push((3, 1, "binding"));
        p.base_readers.insert(at, BTreeSet::from([OTHER]));
        for places in [p.ladders.sites.len(), 1, 0] {
            while p.ladders.sites.len() > places {
                p.ladders.sites.pop_last();
            }
            let text = |sites| {
                let report = p.report_with(1, None, &p.held, Value::Array(sites));
                let report = json_obj(vec![("map_round", json_u64(1)), ("site_ladders", report)]);
                slip_model::json::write_pretty(&report).unwrap()
            };
            let (written, before) = (Cell::new(0), Cell::new(0));
            let rows =
                p.site_rows().inspect(|_| assert!(written.get() > before.replace(written.get())));
            let mut file = Counted(vec![], &written);
            write_with_sites(&mut file, &text(vec![]), rows).unwrap().unwrap();
            assert_eq!(String::from_utf8(file.0).unwrap(), text(p.site_rows().collect()));
        }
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
            assert!(p.step(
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

    fn check_reference_hold(
        reference: &Site,
        later: Option<(Site, Reason)>,
        reason: &str,
        expected: &Site,
    ) {
        use slip_reduce::fold::DeclarationRoot;
        let movers = BTreeSet::from([MOVING]);
        let mut table = Physical::default();
        table.roots.insert(
            b"/t.h".to_vec(),
            vec![DeclarationRoot {
                open: 10,
                end: 60,
                sites: BTreeSet::from([(20, 26)]),
                units: movers.clone(),
            }],
        );
        let mut pass = Sweep::default();
        pass.proposals.observe(reference.clone(), &[MOVING], Reason::None);
        if let Some((at, refusal)) = later {
            pass.proposals.observe(at, &[MOVING], refusal);
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let held = p.base_only(&movers, &BTreeMap::new(), &table);
        assert_eq!(held[&MOVING].reason, reason);
        assert_eq!(&held[&MOVING].site, expected);
        assert_eq!(held[&MOVING].pin, None);
        p.held.insert(MOVING, Hold::shared(reference, OTHER));
        let held = p.base_only(&movers, &BTreeMap::new(), &table);
        assert_eq!(held[&MOVING].reason, "shared_write");
        assert_eq!(&held[&MOVING].site, reference);
        assert_eq!(held[&MOVING].pin, Some(OTHER));
    }

    #[test]
    fn wp489_only_a_declaration_refusal_can_replace_a_generic_base_hold() {
        let reference = site(b"/a.cpp", 10, 16);
        let opening = site(b"/t.h", 10, 19);
        for (at, reason, expected) in [
            (None, "base", &reference),
            (Some(site(b"/b.cpp", 10, 19)), "base", &reference),
            (Some(site(b"/t.h", 30, 39)), "base", &reference),
            (Some(opening.clone()), "stay_not_honoured", &opening),
        ] {
            let later = at.map(|site| (site, Reason::StayNotHonoured));
            check_reference_hold(&reference, later, reason, expected);
        }
    }

    #[test]
    fn wp489_a_reasonless_opening_keeps_the_plain_reference_hold() {
        let reference = site(b"/a.cpp", 10, 16);
        let opening = site(b"/t.h", 10, 19);
        check_reference_hold(&reference, Some((opening, Reason::None)), "base", &reference);
    }

    #[test]
    fn wp489_an_insertion_at_the_opening_keeps_the_plain_reference_hold() {
        use slip_model::edits::Side;
        use slip_reduce::ladder::Insertion;
        let reference = site(b"/a.cpp", 10, 16);
        let slot =
            Site::Insert(Insertion { path: b"/t.h".to_vec(), at: 10, side: Side::Before, rank: 1 });
        check_reference_hold(&reference, Some((slot, Reason::StayNotHonoured)), "base", &reference);
    }

    #[test]
    fn wp496_pin_reset_attributes_the_other_member_of_an_atomic_unit() {
        let sites = [site(FILE, 10, 16), site(FILE, 120, 126)];
        let movers = BTreeSet::from([MOVING, OTHER]);
        for (pin, sibling, at) in [(MOVING, OTHER, &sites[1]), (OTHER, MOVING, &sites[0])] {
            let mut offers = Proposals::default();
            for (place, key) in sites.iter().zip([MOVING, OTHER]) {
                offers.add(Proposal {
                    site: place.clone(),
                    rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                    subjects: vec![key],
                    unit: vec![],
                });
            }
            offers.tie(&sites);
            let mut p = Projection {
                ladders: offers.reduce(|_, _| Base { rank: u32::MAX, start: false }),
                ..Projection::default()
            };
            assert!(p.base_only(&movers, &BTreeMap::new(), &Physical::default()).is_empty());
            p.pins.insert(pin);
            p.undo_pinned(1, &BTreeMap::new(), BTreeMap::new(), None, &movers);
            let held = p.base_only(&movers, &BTreeMap::new(), &Physical::default());
            assert_eq!(held.len(), 1);
            assert_eq!(&held[&sibling].site, at);
            assert_eq!(held[&sibling].reason, "shared_write");
            assert_eq!(held[&sibling].pin, Some(pin));
        }
    }

    #[test]
    fn wp496_reselected_shared_write_releases_the_unpinned_member() {
        let movers = BTreeSet::from([MOVING, OTHER]);
        let opening = site(FILE, 10, 16);
        let mut offers = Proposals::default();
        offers.add(Proposal {
            site: opening.clone(),
            rungs: vec![
                (0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())])),
                (2, Rung::replace(vec![Piece::Literal(b"acme_v2".to_vec())])),
            ],
            subjects: vec![MOVING, OTHER],
            unit: vec![],
        });
        // A second observation stays at base throughout. It cannot
        // outweigh the opening when the opening is written again.
        offers.observe(site(FILE, 120, 126), &[OTHER], Reason::None);
        let mut p = Projection {
            ladders: offers.reduce(|_, _| Base { rank: 1, start: false }),
            ..Projection::default()
        };
        assert!(p.base_only(&movers, &BTreeMap::new(), &Physical::default()).is_empty());
        p.pins.insert(MOVING);
        p.undo_pinned(1, &BTreeMap::new(), BTreeMap::new(), None, &movers);
        assert_eq!(
            p.base_only(&movers, &BTreeMap::new(), &Physical::default())[&OTHER].pin,
            Some(MOVING)
        );
        // A fresh selection can propose the write again. The earlier
        // reset remains in the trace but no longer holds the neighbour.
        assert!(p.ladders.advance(&opening));
        assert_eq!(p.ladders.sites[&opening].number(), 2);
        assert!(p.base_only(&movers, &BTreeMap::new(), &Physical::default()).is_empty());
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
                assert!(p.step(&failed, 1, false, &movers, cx));
                assert_eq!(p.pins, BTreeSet::from([MOVING]));
            }
            assert_eq!(p.ladders.sites[&opening].number(), 1);
            let failed = BTreeMap::from([(site(FILE, 60, 61), "binding")]);
            assert!(p.step(&failed, 2, false, &movers, cx));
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
            assert!(p.step(&failed, 1, false, &movers, cx));
            assert_eq!(p.trials.pending.len(), 1);
            if independent {
                // A second refutation holds the same key on its own merits.
                p.ladders.sites.get_mut(&site(FILE, 60, 61)).unwrap().subjects =
                    BTreeSet::from([MOVING]).into();
                let other = BTreeMap::from([(site(FILE, 60, 61), "binding")]);
                p.step(&other, 2, false, &movers, cx);
            }
            assert!(p.trials.rejected_trials(&mut p.ladders, &mut failed, &mut p.pins));
            assert!(p.trials.pending.is_empty());
            assert_eq!(p.pins.contains(&MOVING), independent);
            if independent {
                assert_eq!(p.evidence[0].get("reason").unwrap().as_str(), Some("binding"));
            } else {
                assert!(p.step(&failed, 3, false, &movers, cx));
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
        assert!(p.step(&failures, 1, false, &movers, context));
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
        assert!(p.step(&rejected, 2, false, &movers, context));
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
    fn wp465_stopped_reader_retries_once_without_a_new_choice() {
        let mut progress = Progress::default();
        let reader = Digest([1; 32]);
        assert!(progress.retry_stopped(&BTreeSet::from([reader])));
        assert!(!progress.retry_stopped(&BTreeSet::from([reader])));
        assert!(!progress.retry_stopped(&BTreeSet::new()));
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

    #[test]
    fn wp465_tag_diagnostics_requires_matching_post_buffer_and_subject_or_caret() {
        use crate::verify_diagnostics::{
            Diagnostic, Diagnostics as Evidence, Kind, Site as DiagSite, UnitEvidence,
        };
        use slip_model::FileRef;
        use slip_model::hash::content_digest;
        use slip_model::overlay::{Content, OverlayFile};

        const READER: Digest = Digest([9; 32]);
        let post_bytes = vec![b'x'; 100];
        let post_digest = content_digest(&post_bytes);
        let other_digest = content_digest(b"different buffer");
        let overlay = Overlay {
            edits: READER,
            files: vec![OverlayFile {
                path: FILE.to_vec(),
                pre: Content { size: post_bytes.len() as u64, content: post_digest },
                post: Content { size: post_bytes.len() as u64, content: post_digest },
                spans: vec![],
            }],
            spellings: vec![],
            spelling_roles: vec![],
            heads: vec![],
            residue: vec![],
        };
        let mut table = Physical::default();
        table.tags.insert(FILE.to_vec(), BTreeMap::from([((42, 43), BTreeSet::from([MOVING]))]));
        let mut verdict = publication::Verdict::default();
        verdict.rejected.insert(READER, publication::Rejection::default());
        let tag_site = site(FILE, 42, 43);

        for (label, kind, size, digest, expected) in [
            ("caret-match", Kind::Caret, 100, post_digest, true),
            ("subject-match", Kind::Subject, 100, post_digest, true),
            ("caret-wrong-size", Kind::Caret, 99, post_digest, false),
            ("caret-wrong-digest", Kind::Caret, 100, other_digest, false),
            ("declaration", Kind::Declaration, 100, post_digest, false),
            ("note", Kind::Note, 100, post_digest, false),
            ("frame", Kind::Frame, 100, post_digest, false),
            ("range", Kind::Range, 100, post_digest, false),
        ] {
            let mut p = Sweep::default().finish(&Offers::default(), &ContestTally::default());
            let mut blame = blame::Round::default();
            let evidence = Evidence::from([(
                READER,
                UnitEvidence {
                    openings: BTreeMap::new(),
                    declared: Vec::new(),
                    cut_short: false,
                    diagnostics: vec![Diagnostic {
                        id: String::new(),
                        message: "tag collision".into(),
                        sites: vec![DiagSite {
                            file: FileRef { path: FILE.to_vec(), size, content: digest },
                            lo: 42,
                            hi: 43,
                            kind,
                        }],
                    }],
                },
            )]);
            p.tag_diagnostics(&table, &verdict, &overlay, &evidence, &mut blame);
            assert_eq!(blame.tags.contains_key(&(READER, 0)), expected, "{label}: blame.tags");
            assert_eq!(p.ladders.sites.contains_key(&tag_site), expected, "{label}: ladders.sites");
        }
    }
}
