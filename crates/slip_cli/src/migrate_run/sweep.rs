//! WP-489. Reuse a map for spelling choices only while the same units move.
//! No ordinary refusal, retry or publication pin feeds back into planning.

use std::collections::{BTreeMap, BTreeSet};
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
use slip_reduce::ladder::{Base, Ladders, Proposals, Range, Rung, Site};
use slip_refactor::relocate::harness::STRINGIZED_SPLIT_NOTE;
use slip_refactor::relocate::requalify::recheck::Failure as RecheckFailure;
use slip_refactor::relocate::requalify::{ContestTally, SiteProposal};
use slip_verify::run::migration::{MigrationReport, MigrationTier, SiteAnswer};

mod census;
mod withdraw;

use super::blame;
use super::judge::{Basis, Counts, Driver, Pass, Winner};
use super::judge_sites::{self, Offers};
use super::repairs::{Context, Trials};
use super::{
    commands, head_obligations, json_obj, json_u64, kept_spellings, map_to_json, publication,
};
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::transform::reduce::{JudgeClaims, Reduced, reduce_round_with_claims};
use crate::transform::store::{DiskFiles, StoreBlobs};

#[derive(Default)]
pub(super) struct Sweep {
    proposals: Proposals,
    survey: blame::Survey,
    declarations: census::Declarators,
    stringized: BTreeSet<Site>,
}

pub(super) fn site(path: &[u8], lo: u64, hi: u64) -> Site {
    Site::Range(Range { path: path.to_vec(), lo, hi })
}

impl Sweep {
    pub fn new(survey: blame::Survey) -> Self {
        Self { survey, ..Self::default() }
    }

    pub fn observe(&mut self, shard: &Shard, sites: &[SiteProposal]) -> Result<()> {
        self.proposals.add_shard(shard, 0).map_err(Failure::Input)?;
        if let Some(edits) = &shard.edits {
            for c in &edits.claims {
                if c.notes.iter().any(|n| n.starts_with(b"stringized ")) {
                    self.stringized.insert(site(&edits.files[c.file as usize].path, c.lo, c.hi));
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
            let subjects: Vec<_> = s
                .found
                .iter()
                .filter_map(|(key, _)| key.and_then(|k| self.survey.unit(k)))
                .collect();
            self.proposals.observe(
                site(&s.path, s.lo.into(), s.hi.into()),
                &subjects,
                Reason::None,
            );
        }
        Ok(())
    }

    pub fn finish(mut self, offers: &Offers, tally: &ContestTally) -> Projection {
        offers.propose(&mut self.proposals);
        let ladders = self.proposals.reduce(|at, reasons| Base {
            rank: u32::MAX,
            // The bridge-free migration pass ranks the original last.
            // A declined independent name starts there. Writable
            // atomic units always start on their first writes.
            start: self.stringized.contains(at) || !reasons.is_empty(),
        });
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

#[derive(Default)]
pub(super) struct Trace {
    counts: Counts,
    replans: Vec<Value>,
    repairs: Vec<Value>,
    terminal_resets: BTreeMap<Site, Rung>,
    blame: Vec<Value>,
    evidence: Vec<Value>,
    history: BTreeMap<Site, Vec<(u64, usize, &'static str)>>,
    steps: u64,
    explain: String,
}

pub(super) struct ResultOfPass {
    census: census::Census,
    pub winner: Option<Winner>,
    pub created: BTreeSet<Digest>,
    pub stop: String,
    pub pins: BTreeSet<Digest>,
    pub counts: Counts,
    pub report: Value,
    pub explain: String,
    pub gate: Option<publication::Verdict>,
    pub frozen: Vec<slip_reduce::fold::FrozenObserver>,
    pub withdrawn: BTreeSet<Digest>,
    pub shared_writes: BTreeSet<Digest>,
}

/// A confirmed slot answers only the corresponding binding. A kept
/// spelling or missing parse can still block the whole image (WP-250).
fn publishable(
    checked: &MigrationReport,
    verdict: &publication::Verdict,
    slots: usize,
    observers: usize,
) -> bool {
    use slip_verify::run::migration::MigrationReason;
    checked.sites.len() == slots
        && checked.sites.iter().all(|a| *a == SiteAnswer::Confirmed)
        && verdict.rejected.is_empty()
        && checked.observers.len() == observers
        && checked.observers.iter().all(|o| {
            !o.reasons.contains(&MigrationReason::Coverage)
                && !o.reasons.contains(&MigrationReason::Spelling)
                && (o.tier == MigrationTier::Unchanged
                    || checked.parsed_readers.contains(&o.observer))
        })
}

#[cfg(test)]
mod publication_tests;

/// Preserve verify's run-wide evidence separately from site and unit
/// refutations. In particular, a C-linkage stayer can be unfit even when
/// its spelling held and every reader parsed the intended image.
fn run_wide(checked: &MigrationReport, report: &slip_verify::run::Report) -> Value {
    if !checked.run_wide_failure {
        return Value::Null;
    }
    let reasons: BTreeSet<_> =
        checked.observers.iter().flat_map(|o| o.reasons.iter().map(|r| r.name())).collect();
    let kept = report
        .kept()
        .into_iter()
        .filter(|&(_, held, _, unfit)| held == 0 || unfit != 0)
        .map(|(key, held, via, unfit)| {
            json_obj(vec![
                ("key", Value::Str(key.to_string())),
                ("held", json_u64(held)),
                ("via", json_u64(via)),
                ("unfit", json_u64(unfit)),
            ])
        })
        .collect();
    json_obj(vec![
        ("reasons", Value::Array(reasons.into_iter().map(|s| Value::Str(s.into())).collect())),
        ("kept", Value::Array(kept)),
    ])
}

/// A different diagnostic for the same spelling is not a new choice.
/// Compare reader identities: one may clear while another starts failing.
#[derive(Default)]
struct Progress {
    retried: BTreeSet<Digest>,
    rungs: BTreeSet<(Site, usize)>,
    rejected: BTreeSet<Digest>,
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
        failures: &BTreeMap<Site, &'static str>,
        verdict: &publication::Verdict,
    ) -> bool {
        let before = self.rungs.len();
        self.rungs.extend(failures.keys().map(|s| (s.clone(), ladders.sites[s].number())));
        let cleared = self.rejected.iter().any(|id| !verdict.rejected.contains_key(id));
        self.rejected = verdict.rejected.keys().copied().collect();
        cleared || before != self.rungs.len()
    }
}

#[derive(Default)]
pub(super) struct Projection {
    trace: Trace,
    withdrawal: withdraw::Withdrawal,
    shared_writes: BTreeSet<Digest>,
    declarations: census::Declarators,
    pub ladders: Ladders,
    survey: blame::Survey,
    trials: Trials,
    stringized: BTreeSet<Site>,
    contested: BTreeSet<Site>,
    checked_slots: BTreeMap<Site, SiteAnswer>,
    pins: BTreeSet<Digest>,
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
    fn record(self, key: Digest) -> (Value, String) {
        let Self { at, round, rung, kind, reason } = self;
        let (path, lo, hi, slot) = coordinates(at);
        let path = String::from_utf8_lossy(path);
        let line = format!("adopted\t{key}\tjudge\t{round}\t{reason}\t{path}+{lo}..{hi}\t{kind}\n");
        let record = json_obj(vec![
            ("key", Value::Str(key.to_string())),
            ("repair", Value::Str(kind.into())),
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
        let (record, line) = cause.record(key);
        self.trace.evidence.push(record);
        self.trace.explain.push_str(&line);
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
    pub fn lookup_points(&mut self, table: &slip_reduce::fold::Physical) {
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

    // Materialize only refuted tag tokens. Opening writes have many
    // subjects, whereas a diagnostic on a kept name can identify just one.
    fn tag_diagnostics(
        &mut self,
        table: &slip_reduce::fold::Physical,
        verdict: &publication::Verdict,
        overlay: &Overlay,
    ) {
        let mut points = Proposals::default();
        for &(file, offset) in verdict.rejected.values().flat_map(|r| &r.points) {
            let Some(f) = overlay.files.get(file) else { continue };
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
            let l = &self.ladders.sites[at];
            let number = l.number();
            self.trace.history.entry(at.clone()).or_default().push((round, number, why));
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
            let (keys, kind) = if let Some(cx) = context {
                let choice = self.trials.choose(
                    cx,
                    &mut self.ladders,
                    at,
                    subjects,
                    movers,
                    &self.pins,
                    round,
                );
                changed |= choice.trial;
                if choice.kind == "forwarder" {
                    continue;
                }
                (choice.keys, choice.kind)
            } else {
                (subjects, "hard_pin")
            };
            changed |= number != 0;
            let cause = PinCause { at, round, rung: number, kind, reason: failures[at] };
            if let Some(id) = unit {
                units.entry(id).or_insert(cause);
            }
            for key in keys {
                let added = self.pins.insert(key);
                if added || (kind != "wrap" && self.trials.pending.remove(&key).is_some()) {
                    adopted.insert(key, cause);
                    if kind == "wrap" {
                        self.trials.pending.insert(key, cause.record(key));
                    } else {
                        self.record_pin(key, cause);
                    }
                    changed |= added;
                }
            }
            self.ladders.undo(at);
        }
        if !self.pins.is_empty() {
            self.undo_pinned(round, &adopted, units);
        }
        if let Some(cx) = context {
            self.hold_ties(cx.table, movers, round);
        }
        self.trace.steps += u64::from(changed);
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
        self.repair_units(&repairs, round);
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
        if !live.contains(&key)
            || !self.repair_units(&BTreeMap::from([(key, "definition_recheck")]), round)
        {
            return false;
        }
        self.hold_ties(table, live, round);
        true
    }

    /// At the ceiling the terminal image must still undo an independently
    /// refuted write. Match the entire proposed write in the new map, never
    /// a rung number, and never undo a newly formed atomic group this way.
    pub fn resume(&mut self, trace: Trace) {
        self.trace = trace;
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

    fn replan(&mut self, map_round: u64, basis_id: Digest, round: u64) {
        let mut counts = BTreeMap::new();
        for at in self.ladders.sites.keys() {
            for class in self.classes(at) {
                *counts.entry(class.to_owned()).or_default() += 1;
            }
        }
        self.trace.replans.push(json_obj(vec![
            ("map_round", json_u64(map_round)),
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

    fn report(&self, passes: u64, terminal: Option<u64>) -> Value {
        let mut counts = BTreeMap::new();
        let rows = self
            .ladders
            .sites
            .iter()
            .map(|(at, l)| {
                let (path, lo, hi, slot) = coordinates(at);
                let answer = self.checked_slots.get(at).map_or("reader", |a| match a {
                    SiteAnswer::Confirmed => "confirmed",
                    SiteAnswer::Blinded => "blinded",
                    SiteAnswer::Refuted => "refuted",
                    SiteAnswer::Unobserved => "unobserved",
                });
                let classes = self.classes(at);
                for c in &classes {
                    *counts.entry((*c).to_owned()).or_default() += 1;
                }
                let records = self
                    .trace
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
                        Value::Array(classes.into_iter().map(|c| Value::Str(c.into())).collect()),
                    ),
                    ("rung", json_u64(l.number() as u64)),
                    ("comparison", Value::Str(answer.to_owned())),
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
                    ("refutations", Value::Array(records)),
                ])
            })
            .collect();
        json_obj(vec![
            ("judge_rounds", json_u64(passes)),
            ("terminal_verify_round", terminal.map_or(Value::Null, json_u64)),
            ("pins", Value::Array(self.trace.evidence.clone())),
            ("blame", Value::Array(self.trace.blame.clone())),
            (
                "shared_writes",
                Value::Array(
                    self.shared_writes.iter().map(|k| Value::Str(k.to_string())).collect(),
                ),
            ),
            ("repairs", Value::Array(self.trials.records.clone())),
            ("withdrawal", self.withdrawal.json()),
            ("step_back_rounds", json_u64(self.trace.steps)),
            ("replans", Value::Array(self.trace.replans.clone())),
            ("counts", map_to_json(&counts)),
            ("sites", Value::Array(rows)),
        ])
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn run(
        mut self,
        basis: &Basis<'_>,
        first_id: Digest,
        offers: &mut Offers,
        movers: &[Digest],
        context: Context<'_>,
        declare: impl Fn(&BTreeSet<Digest>, &BTreeSet<Digest>) -> Result<Declared>,
        driver: &mut Driver,
        basis_id: Digest,
        err: &mut dyn Write,
    ) -> Result<Outcome> {
        let movers: BTreeSet<_> = movers.iter().copied().collect();
        let mut previous_stays = BTreeSet::new();
        let mut counts = std::mem::take(&mut self.trace.counts);
        counts.joined = self.ladders.sites.len() as u64;
        // A terminal check does not spend a pass. Its subsequent withdrawals
        // must still reduce again, even if this map had no choosing pass.
        let mut initial = Some(first_id);
        let mut winner = None;
        let mut gate: Option<publication::Verdict> = None;
        let mut stop = "verify_rejected";
        let complete = basis.selected.len() == basis.plan.observers.len()
            && basis
                .tracks
                .iter()
                .all(|t| t.round0_status == Status::Ok && t.final_map_failure().is_none())
            && basis.pre_image_gaps(driver, err)?.is_empty();
        let budget = basis.args.judge_rounds;
        let mut terminal = None;
        let mut progress = Progress::default();
        // The terminal reset gets a confirmation, never another choice.
        loop {
            let pass = counts.passes.len() as u64;
            let recheck = self.withdrawal.active();
            let choosing = pass < budget && !recheck;
            // During withdrawal no planner choice can be reintroduced.
            // Otherwise a new pin invalidates the entire map, even on the
            // last choice. The rebuilt image still needs its terminal check.
            if !recheck && self.pins.iter().any(|k| !self.trials.pending.contains_key(k)) {
                let round = gate.as_ref().expect("only a judgment can add pins").verify_round;
                for (key, _) in std::mem::take(&mut self.trials.pending) {
                    self.pins.remove(&key);
                }
                self.trace.repairs = std::mem::take(&mut self.trials.records);
                self.replan(basis.round, basis_id, round);
                self.trace.counts = counts;
                return Ok(Outcome::Replan(Box::new(Replan {
                    survey: self.survey,
                    pins: self.pins,
                    trace: self.trace,
                })));
            }
            if !complete {
                break;
            }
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
                && !set.files.is_empty();
            if !unchanged
                && (set.state != SetState::Accepted
                    || !set.refusals.is_empty()
                    || !set.insertions.refusals.is_empty())
            {
                stop = "pass_abandoned";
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
                    &DiskFiles,
                    &all_kept,
                    &heads,
                    &mut |_, bytes| blobs.put(bytes).map(|_| ()),
                )
                .map_err(|e| Failure::Input(format!("site ladder apply: {e:?}")))?
            };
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
            let declared = declare(applied, &created)?;
            let declared_id =
                basis.store.publish_declared(&declared.to_bytes()).map_err(problem)?;
            let round = if recheck {
                let round = driver.take_gate_round()?;
                self.withdrawal.rechecks.push(round);
                round
            } else if pass == budget {
                let round = driver.take_gate_round()?;
                terminal = Some(round);
                round
            } else {
                driver.take_round()?
            };
            let mut evidence = crate::verify_diagnostics::Evidence::new();
            let (report, checked, cpu) = basis.compare(
                round,
                (overlay_id, &image),
                (&declared, declared_id),
                &sites,
                Some(&mut evidence),
                err,
            )?;
            let verdict = publication::verdict_of(&report, &checked, round, BTreeSet::new());
            self.tag_diagnostics(context.table, &verdict, &overlay);
            let mut base_readers = report.migration_base_readers();
            withdraw::retain_original_base_readers(&mut base_readers, basis.tracks, &overlay);
            if self.withdrawal.retired.values().any(|readers| !readers.is_subset(&base_readers)) {
                stop = "pass_abandoned";
                break;
            }
            let mut blame = blame::Round::default();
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
                    );
                }
            }
            blame.attribute(
                &self.survey,
                &overlay,
                &self.ladders,
                &movers,
                &verdict,
                &report,
                &evidence,
            );
            let mut points = BTreeMap::<usize, BTreeSet<u64>>::new();
            for &(file, offset) in verdict.rejected.values().flat_map(|r| &r.points) {
                points.entry(file).or_default().insert(offset);
            }
            self.trials.attribute_openings(&overlay, &points, &mut blame.failures);
            // WP-250 gates publication on definite reader rejections. A
            // run-wide verdict (e.g. an unfit kept C-linkage key) is
            // separate evidence. It cannot refute a site or trigger a pin.
            let clean = blame.can_accept()
                && publishable(&checked, &verdict, choices.len(), basis.plan.observers.len());
            self.trace.blame.push(blame.json(round, &overlay_id, run_wide(&checked, &report)));
            let fresh = progress.observe(&self.ladders, &blame.failures, &verdict);
            let decision = gate.insert(verdict);
            if choosing {
                record(&mut counts, &checked, round, cpu, overlay_id, &blame);
            }
            if clean {
                basis.publish(&set, id)?;
                winner = Some(Winner {
                    set_id: id,
                    set,
                    final_image: Some((overlay_id, overlay, lines)),
                    sites: choices.into_keys().collect(),
                    rejected: None,
                });
                stop = if unchanged { "base_verified" } else { "refusal_free" };
                break;
            }
            let withdrew = choosing
                && self.trials.rejected_trials(
                    &mut self.ladders,
                    &mut blame.failures,
                    &mut self.pins,
                );
            let unit_change = choosing && self.repair_units(&blame.units, round);
            if choosing && (fresh || unit_change || withdrew) {
                let changed =
                    self.step(&blame.failures, round, pass + 1 >= budget, &movers, Some(context));
                self.trace.steps += u64::from(unit_change && !changed);
                if changed || unit_change || withdrew {
                    continue;
                }
            } else {
                for (at, &why) in &blame.failures {
                    let number = self.ladders.sites[at].number();
                    self.trace.history.entry(at.clone()).or_default().push((round, number, why));
                }
            }
            if choosing && progress.retry_stopped(&blame.no_verdict) {
                continue;
            }
            // A subset never inherits the old verdict, even in unshared files.
            if !self.withdraw(basis.tracks, decision, context.table, &movers, basis.round, refuted)
            {
                break;
            }
        }
        Ok(Outcome::Done(Box::new(self.finish(
            winner,
            stop,
            counts,
            terminal,
            gate,
            context.table,
            &movers,
        ))))
    }

    fn finish(
        mut self,
        winner: Option<Winner>,
        stop: &str,
        counts: Counts,
        terminal: Option<u64>,
        gate: Option<publication::Verdict>,
        table: &Physical,
        movers: &BTreeSet<Digest>,
    ) -> ResultOfPass {
        if winner.is_none() {
            // No speculative write is the pass result after abandonment.
            // A failed last comparison describes the attempted image only.
            self.ladders.reset_all();
            self.settle_reset(gate.as_ref().map_or(0, |v| v.verify_round), "abandoned", stop);
        }
        for (_, (record, line)) in std::mem::take(&mut self.trials.pending) {
            self.trace.evidence.push(record);
            self.trace.explain.push_str(&line);
        }
        let report = self.report(counts.passes.len() as u64, terminal);
        let image =
            winner.as_ref().and_then(|w| w.final_image.as_ref()).map(|(_, o, _)| o.as_ref());
        let mut census = census::Census::measure(table, &self.declarations, &self.ladders, image);
        census.applied.retain(|k| movers.contains(k));
        ResultOfPass {
            census,
            created: winner.as_ref().map(|w| self.trials.created(&w.set)).unwrap_or_default(),
            winner,
            stop: stop.into(),
            counts,
            report,
            pins: self.pins,
            shared_writes: self.shared_writes,
            withdrawn: std::mem::take(&mut self.withdrawal.entities),
            frozen: self.withdrawal.frozen(),
            explain: self.trace.explain,
            gate,
        }
    }

    // A finding that names only a declaration refutes its move once.
    // Never manufacture a separate refutation for each use of the key.
    fn repair_units(&mut self, units: &BTreeMap<Digest, &'static str>, round: u64) -> bool {
        let mut changed = false;
        for (&key, &reason) in units {
            if self.pins.insert(key) {
                changed = true;
                let _ =
                    writeln!(self.trace.explain, "adopted\t{key}\tjudge\t{round}\t{reason}\tunit");
                self.trace.evidence.push(json_obj(vec![
                    ("key", Value::Str(key.to_string())),
                    ("verify_round", json_u64(round)),
                    ("reason", Value::Str(reason.into())),
                    ("unit", Value::Bool(true)),
                ]));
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
fn original(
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
    let identity = result.stop == "base_verified";
    let moved = result.winner.is_some() && !identity;
    let owned = fold.mover_units.iter().chain(&fold.stayer_units).copied().collect();
    for &key in &fold.mover_units {
        let pinned = pins.contains(&key);
        let frozen = withdrawn.contains(&key);
        let held = result.census.held.get(&key);
        if moved && !pinned && !frozen && !result.shared_writes.contains(&key) && held.is_none() {
            continue;
        }
        if pinned {
            pinned_by.entry(key).or_default().insert("judge".into());
        }
        fold.stayer_units.push(key);
        fold.stay_why.push(slip_reduce::fold::StayWhy {
            key,
            name: String::new(),
            rule: if frozen {
                Some(slip_model::migrate::StayReason::S8Frozen)
            } else {
                pinned.then_some(slip_model::migrate::StayReason::S6Pin)
            },
            arm: if pinned {
                "pin"
            } else if frozen {
                "verify_rejected"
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
    fold.stayer_units.sort_unstable();
    fold.stay_why.sort_unstable_by_key(|w| w.key);
    fold.mover_units.retain(|key| {
        moved
            && !pins.contains(key)
            && !withdrawn.contains(key)
            && !result.shared_writes.contains(key)
            && !result.census.held.contains_key(key)
    });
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
        assert_eq!(p.trace.evidence.len(), 2);
        assert_eq!(
            p.trace.evidence[0].get("reason"),
            Some(&Value::Str("definition_recheck".into()))
        );
        assert_eq!(p.trace.evidence[1].get("reason"), Some(&Value::Str("same_side".into())));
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
    fn wp463_declined_and_stringized_starts_apply_only_to_independent_sites() {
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
        let projection = pass.finish(&Offers::default(), &ContestTally::default());
        assert_eq!(projection.ladders.sites[&member].number(), 1);
        assert_eq!(projection.ladders.sites[&other].number(), 1);
        assert_eq!(projection.ladders.sites[&independent].number(), 0);
        assert_eq!(projection.ladders.sites[&declined].number(), 0);
        assert!(projection.pins.is_empty());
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
            assert_eq!(projection.trace.evidence.len(), 1);
            projection.report(3, Some(4))
        };
        assert_eq!(
            run([(&a, first_key), (&b, second_key), (&c, first_key)]),
            run([(&c, first_key), (&b, second_key), (&a, first_key)])
        );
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
        assert_eq!(projection.trace.steps, 1);
        assert_eq!(projection.ladders.sites[&good].number(), 1);
        for at in [bad.clone(), left, right.clone()] {
            assert_eq!(projection.ladders.sites[&at].number(), 0);
        }
        assert_eq!(projection.trace.history[&bad], [(2, 1, "diagnostic")]);
        assert_eq!(projection.trace.history[&right], [(2, 1, "binding")]);
        assert_eq!(projection.trace.history.len(), 2);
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
        let mut failures = BTreeMap::new();
        let verdict = publication::Verdict::default();
        failures.insert(at.clone(), "binding");
        for n in 1..=10 {
            assert_eq!(p.ladders.sites[&at].number(), n);
            assert!(seen.observe(&p.ladders, &failures, &verdict));
            assert!(!seen.observe(&p.ladders, &failures, &verdict));
            assert!(p.ladders.advance(&at));
        }
        assert_eq!(p.ladders.sites[&at].number(), 0);
        assert!(seen.observe(&p.ladders, &failures, &verdict));
        failures.insert(at, "diagnostic");
        assert!(!seen.observe(&p.ladders, &failures, &verdict));
    }
}

#[cfg(test)]
mod physical_tests {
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
        assert_eq!(p.trace.steps, 0);
        assert_eq!(p.trials.records.len(), 1);
        assert_eq!(p.trials.records[0].get("kind").unwrap().as_str(), Some("no_subject"));
        assert!(p.pins.is_empty() && p.trace.evidence.is_empty());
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
                    BTreeSet::from([MOVING]);
                let other = BTreeMap::from([(site(FILE, 60, 61), "binding")]);
                p.step(&other, 2, false, &movers, cx);
            }
            assert!(p.trials.rejected_trials(&mut p.ladders, &mut failed, &mut p.pins));
            assert!(p.trials.pending.is_empty());
            assert_eq!(p.pins.contains(&MOVING), independent);
            if independent {
                assert_eq!(p.trace.evidence[0].get("reason").unwrap().as_str(), Some("binding"));
            } else {
                assert!(p.step(&failed, 3, false, &movers, cx));
                assert_eq!(
                    p.trace.evidence[0].get("repair").unwrap().as_str(),
                    Some("co_location")
                );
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
        assert!(p.pins.is_empty() && p.trace.evidence.is_empty() && p.trace.explain.is_empty());
        assert_eq!(p.ladders.sites[&opening].number(), 1);
        assert!(p.ladders.sites.iter().all(|(at, l)| !p.trials.preserves(at, &MOVING)
            && (!matches!(at, Site::Insert(_)) || l.number() == 0)));
        assert!(p.step(&rejected, 2, false, &movers, context));
        assert_eq!(p.pins, BTreeSet::from([MOVING]));
        assert_eq!(p.trace.evidence.len(), 1);
        assert_eq!(p.trace.evidence[0].get("repair").unwrap().as_str(), Some("hard_pin"));
        assert_eq!(p.ladders.sites[&opening].number(), 0);
        assert_eq!(p.ladders.sites[&site(FILE, 120, 126)].number(), 1);
    }
}
