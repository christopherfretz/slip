//! The state of a transform's result and what each state permits
//! (`spec/edits.md` §8.5): the conclude step of the verify loop (§8.1).
//! Work package WP-070.
//!
//! Pure and part of the trusted base: [`permits`] is the one bit that
//! decides whether `--write` or `--patch` touches the subject. Every
//! function here is total and fails closed:
//!
//! - [`state`] decides nothing the run report did not: `not_verified` is
//!   the report's verdict, never a judgement of its own, and `verified`
//!   needs the report's `verified`. A report that does not describe the
//!   run of these facts (another plan or round, states that do not add up
//!   to the observers the verify phase selected) is read as no report:
//!   `incomplete`. So is a report of an accepted set that was not made
//!   over the set's own overlay (a tree report compared nothing the set
//!   changed, §8.1).
//! - [`permits`] reads its answer from the result again, and checks that
//!   the edit set it is given is the result's (by content id): a result
//!   whose fields contradict its state, or a set that is not its own,
//!   permits nothing.

use slip_model::edits::Severity;
use slip_model::editset::{EditSet, SetState};
use slip_model::result::{
    Category, FailedSpelling, Limit, LimitKind, Residue, RunReason, RunVerdict, Spellings, Stale,
    State, Tally, TokenSummary, Tokens, TransformResult, UnwitnessedPattern, Why,
};
use slip_model::{Overlay, formats};

use crate::run::Report;
use crate::run::acceptance::{Acceptance, Tier};
use crate::spelling::Outcome;

/// What conclude knows of a run (`spec/edits.md` §8.5).
#[derive(Clone, Copy, Debug)]
pub struct Facts<'a> {
    /// The run's edit set: its state, its refusals, its failures and
    /// reports, its unparsed observers.
    pub set: &'a EditSet,
    /// The observers the run selected (`unparsed` included).
    pub selected: u64,
    /// The verify phase's report; `None`: the phase did not run or did not
    /// finish.
    pub report: Option<&'a Report>,
    /// Exact allowances cover every selected map gap.
    pub allow_unparsed: bool,
    /// The scan step (§8.4): whether it ran, and what it found.
    pub scan: Scan<'a>,
}

/// The scan step of a run (`spec/edits.md` §8.4) as a value: whether it
/// ran is never read from an empty residue (WP-076's fix round, B1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scan<'a> {
    /// The request has no scan (a script's: §8.4 is a rename's).
    NotApplicable,
    /// The scan ran to its end: what it found.
    Done(&'a [Residue]),
    /// The request has a scan and it did not run, or did not finish (the
    /// run was interrupted): the run is concluded as one cut short.
    NotRun,
}

impl<'a> Scan<'a> {
    /// What the scan found; empty unless [`Scan::Done`].
    pub fn residue(self) -> &'a [Residue] {
        match self {
            Scan::Done(r) => r,
            Scan::NotApplicable | Scan::NotRun => &[],
        }
    }
}

/// `unparsed` as §8.2 counts it: the set's observers without an `ok` map
/// shard.
fn unparsed(set: &EditSet) -> u64 {
    set.unparsed.len() as u64
}

/// The `ok` shards with a failure: one record per joined failure, each
/// counting its observers. A shard has at most one failure (§4.6), so the
/// sum counts each shard once.
fn failed_runs(set: &EditSet) -> u64 {
    set.failures.iter().fold(0u64, |a, f| a.saturating_add(f.observers))
}

/// The joined reports of severity `error` (§6).
fn error_reports(set: &EditSet) -> u64 {
    set.reports.iter().filter(|r| r.report.severity == Severity::Error).count() as u64
}

/// The report, if it describes the run of these facts: the set is
/// accepted (a refused set has no verify phase, §8.1); the report is of
/// the overlay form, over an overlay of this set (`Overlay.edits` is the
/// set's content id: an accepted set is always verified through its
/// overlay, §8.1, and a tree report compared nothing the set changed); it
/// is of the set's plan and round. The compared states add up to
/// `selected − unparsed` and named gaps must match the set (§8.2, §8.5). A run
/// whose scan did not run ([`Scan::NotRun`]) did not finish: its report
/// is read as none, as a cancelled run's (row 3).
fn report_of<'a>(facts: &Facts<'a>) -> Option<&'a Report> {
    if facts.set.state == SetState::Refused || facts.scan == Scan::NotRun {
        return None;
    }
    let r = facts.report?;
    let o = r.overlay_given()?;
    if formats::content_id(&facts.set.to_bytes()).ok() != Some(o.edits) {
        return None;
    }
    let h = r.header();
    if h.plan != facts.set.plan || h.round != facts.set.round {
        return None;
    }
    if r.unparsed_count() > 0 && !r.map_gaps().eq(facts.set.unparsed.iter().copied()) {
        return None;
    }
    let parsed = facts.selected.checked_sub(unparsed(facts.set))?;
    let sum = r.states().iter().try_fold(0u64, |a, &n| a.checked_add(n))?;
    (sum.checked_sub(r.unparsed_count()) == Some(parsed)).then_some(r)
}

/// [`report_of`], and the report was made over `overlay` (present, as
/// `report_of` takes only a report of the overlay form). Its stale pairs
/// are one per `(rule, observer)`: `Report::add_at` refuses an observer
/// added twice.
fn usable<'a>(facts: &Facts<'a>, overlay: Option<&Overlay>) -> Option<&'a Report> {
    let r = report_of(facts)?;
    (r.overlay_given() == overlay).then_some(r)
}

fn tally_with(facts: &Facts<'_>, report: Option<&Report>) -> Tally {
    let mut s = report.map_or([0; 7], Report::states);
    // Named map failures already have their own tally bucket.
    s[5] -= report.map_or(0, Report::unparsed_count);
    let by_outcome = match report {
        Some(r) if state_with(facts, Some(r)) == State::VerifiedByOutcome => {
            r.acceptance().mismatch_by_outcome()
        }
        _ => 0,
    };
    Tally {
        selected: facts.selected,
        unparsed: unparsed(facts.set),
        failed_runs: failed_runs(facts.set),
        error_reports: error_reports(facts.set),
        verified: s[0],
        unchanged: s[1],
        mismatch: s[2],
        not_parsed: s[3],
        unverifiable: s[4],
        never_parsed: s[5],
        failed: s[6],
        by_outcome,
    }
}

/// §8.5's tally: the seven states from the report (`Report::states`),
/// `unparsed` as §8.2 counts it, `failed_runs` and `error_reports` from
/// the edit set; `by_outcome`, the `mismatch` observers accepted by
/// outcome, for a `VerifiedByOutcome` state only (WP-284). For a refused
/// set, and for a run without a report that describes it ([`state`]), 0
/// in every field but `selected`, `unparsed`, `failed_runs` and
/// `error_reports`.
pub fn tally(facts: &Facts<'_>) -> Tally {
    tally_with(facts, report_of(facts))
}

fn state_with(facts: &Facts<'_>, report: Option<&Report>) -> State {
    let set = facts.set;
    // Row 1.
    if set.state == SetState::Refused {
        return State::Refused;
    }
    // Rows 2 and 3: the report's verdict, or none. A `not_verified` run
    // accepted by outcome (`spec/verify.md` §7.4, WP-284) goes on to the
    // rows below, as a `verified` one does.
    let Some(report) = report else { return State::Incomplete };
    let by_outcome = match report.verdict() {
        RunVerdict::NotVerified if report.acceptance().run == Tier::ByOutcome => true,
        RunVerdict::NotVerified => return State::NotVerified,
        RunVerdict::Incomplete => return State::Incomplete,
        RunVerdict::Verified => false,
    };
    // An unparsed observer without `--allow-unparsed` bars a run accepted
    // by outcome too: it stays the verdict's `NotVerified`.
    if unparsed(set) != 0 && !facts.allow_unparsed {
        return if by_outcome { State::NotVerified } else { State::Incomplete };
    }
    // Rows 4 and 5. A run accepted by outcome is `VerifiedByOutcome`
    // whatever residue it has: `permits` reads the residue from the result
    // and the set, as for `VerifiedWithResidue`.
    if by_outcome {
        return State::VerifiedByOutcome;
    }
    let residue = facts.scan.residue().iter().any(|r| r.category != Category::Mention)
        || report.has_unwitnessed_patterns();
    if residue || set.has_refusals() || failed_runs(set) != 0 || error_reports(set) != 0 {
        return State::VerifiedWithResidue;
    }
    State::Verified
}

/// The first state of §8.5 that applies:
///
/// 1. `Refused`: the edit set is refused.
/// 2. `NotVerified`: the report's verdict (`Report::verdict`) is
///    `NotVerified`, and the run is not accepted by outcome
///    (`Report::acceptance`, `spec/verify.md` §7.4).
/// 3. `Incomplete`: it is `Incomplete`; or there is no report, or none
///    that describes this run (another plan or round, not over an overlay
///    of this set, or states that do not add up to `selected −
///    unparsed`), or the scan did not run ([`Scan::NotRun`]); or
///    `unparsed` is not 0 and the run was not given `--allow-unparsed`
///    (`NotVerified` for a run accepted by outcome: its verdict).
/// 4. `VerifiedByOutcome`: the verdict is `NotVerified` and the run is
///    accepted by outcome (WP-284), with or without residue.
/// 5. `VerifiedWithResidue`: the residue has an entry that is not a
///    mention; or the set has a refusal; or `failed_runs` or
///    `error_reports` is not 0.
/// 6. `Verified`.
pub fn state(facts: &Facts<'_>) -> State {
    state_with(facts, report_of(facts))
}

/// What conclude decides of a result (§8.5): the caller fills the ids,
/// `partial`, `allow_unparsed`, `residue` and `exempt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Concluded {
    pub state: State,
    /// The report's verdict; `None` without a report that describes the
    /// run.
    pub verdict: Option<RunVerdict>,
    pub tally: Tally,
    /// The stale pairs, sorted by `(rule, observer)`.
    pub agreement: Vec<Stale>,
    pub unused: Vec<u64>,
    pub spellings: Spellings,
    /// The report's dependent-token cover, in declared token order (§8.5).
    pub tokens: Tokens,
    /// Unwitnessed G-pat changed set sites (`pattern_unwitnessed` residue,
    /// `spec/verify.md` §9.3, `m4-trusted-base-gaps.md` §3.3; WP-189).
    pub unwitnessed_patterns: Vec<UnwitnessedPattern>,
    /// The run-wide reasons of the report's acceptance (§7.4, WP-284) for
    /// a `VerifiedByOutcome` state (version 5 stores them), else empty.
    pub run_reasons: Vec<RunReason>,
    /// The report's limits (§9.3, WP-290), whatever the state, sorted by
    /// `(kind, observer)` (version 6 stores them).
    pub limits: Vec<Limit>,
}

/// The report's limits in the result's form and order (§8.5, WP-290).
fn limits(r: &Report) -> Vec<Limit> {
    let mut v: Vec<Limit> = r
        .limits()
        .into_iter()
        .map(|l| match l {
            crate::run::acceptance::Limit::OpenConfiguration { observer, pending, .. } => {
                Limit { kind: LimitKind::OpenConfiguration, observer, pending }
            }
        })
        .collect();
    v.sort_by_key(|l| (l.kind, l.observer));
    v
}

/// The report's stale pairs in the result's order, `(rule, observer)`.
fn agreement(r: &Report) -> Vec<Stale> {
    let mut v = r.stale().to_vec();
    v.sort_by_key(|s| (s.rule, s.observer));
    v
}

/// Preserve every observer count from the cover, including for a run
/// that did not verify. The offering form has no outcome-only entries or
/// failed token rows. A failing row leaves the holder changed instead.
fn tokens(r: &Report) -> Tokens {
    let tokens = r
        .token_cover()
        .into_iter()
        .map(|c| TokenSummary {
            token: c.token,
            read: c.read,
            vouched: c.vouched,
            covered: c.covered,
            not_instantiated: c.not_instantiated.len() as u64,
            outcome_only: 0,
            reason: String::new(),
        })
        .collect();
    Tokens { tokens, failed: Vec::new() }
}

/// The spellings of a result (`spec/verify.md` §10.3) from the fold's
/// outcomes.
fn spellings(r: &Report) -> Spellings {
    let outcomes = r.spellings();
    let mut passed = 0u64;
    let mut failed = Vec::new();
    for (i, o) in (0u64..).zip(outcomes) {
        match o {
            Outcome::Passed { .. } => passed += 1,
            Outcome::Unseen => failed.push(unseen(i)),
            Outcome::DenotesOther { observers, first, found, name } => {
                let Some((observer, _)) = r.first_at(*first) else {
                    unreachable!("the report records the first observer of every failure")
                };
                failed.push(FailedSpelling {
                    obligation: i,
                    why: Why::DenotesOther,
                    observers: *observers,
                    first: Some(*observer),
                    found: *found,
                    name: name.clone(),
                });
            }
        }
    }
    Spellings { obligations: outcomes.len() as u64, passed, failed }
}

fn unseen(i: u64) -> FailedSpelling {
    FailedSpelling {
        obligation: i,
        why: Why::Unseen,
        observers: 0,
        first: None,
        found: None,
        name: String::new(),
    }
}

/// The `state`, `verdict`, `tally`, `agreement`, `unused`, `spellings` and `tokens`
/// of a result: copied from the report and decided by
/// [`state`].
/// `overlay` is the run's overlay (`None` for a refused set, or when apply
/// made none).
///
/// A report that does not describe the run (as for [`state`]), or that was
/// not made over `overlay` (for an accepted set `overlay` must be given),
/// is read as no report: `Incomplete`, no
/// verdict, no state counted, no stale pair or unused rule, and every
/// obligation of `overlay` `unseen` (none checked it). For a refused set:
/// `Refused`, and the spellings of no obligation.
pub fn conclude(facts: &Facts<'_>, overlay: Option<&Overlay>) -> Concluded {
    let report = usable(facts, overlay);
    let state = state_with(facts, report);
    let tally = tally_with(facts, report);
    if let Some(r) = report {
        let run_reasons = if state == State::VerifiedByOutcome {
            let Acceptance { reasons, .. } = r.acceptance();
            reasons
        } else {
            Vec::new()
        };
        return Concluded {
            state,
            verdict: Some(r.verdict()),
            tally,
            agreement: agreement(r),
            unused: r.unused(),
            spellings: spellings(r),
            tokens: tokens(r),
            unwitnessed_patterns: r.unwitnessed_patterns(),
            run_reasons,
            limits: limits(r),
        };
    }
    let refused = facts.set.state == SetState::Refused;
    let spellings = match overlay {
        Some(o) if !refused => {
            let n = o.obligation_count() as u64;
            Spellings { obligations: n, passed: 0, failed: (0..n).map(unseen).collect() }
        }
        _ => Spellings::default(),
    };
    Concluded {
        state,
        verdict: None,
        tally,
        agreement: Vec::new(),
        unused: Vec::new(),
        spellings,
        tokens: Tokens::default(),
        unwitnessed_patterns: Vec::new(),
        run_reasons: Vec::new(),
        limits: Vec::new(),
    }
}

/// What the person running the command permits beyond `verified`
/// (`spec/edits.md` §8.5): `--allow-residue`, `--allow-errors`,
/// `--allow-partial`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Allow {
    pub residue: bool,
    pub errors: bool,
    pub partial: bool,
}

/// Whether `--write` or `--patch` may act on a result (§8.5). `set` is the
/// result's edit set: which reasons a `verified_with_residue` has is read
/// from it and from the result.
///
/// - `Verified`: yes. `VerifiedWithResidue`: when every reason present is
///   allowed: a residue entry that is not a label (a mention, or a token
///   `not_instantiated` alone, `Residue::is_label`, WP-294), or a refusal in
///   the set, needs `allow.residue`; `failed_runs` or `error_reports` not 0
///   needs `allow.errors`. `VerifiedByOutcome` (WP-284): as
///   `VerifiedWithResidue`, with or without a reason. Every other state:
///   no. A `partial` result: only with `allow.partial`.
///
/// And no, whatever the state, unless the result is consistent with it:
/// the result and the set validate; the set is accepted and is the
/// result's (`result.edits` is its content id, and the result's plan,
/// round and transform are the set's); there is no stale pair and no
/// failed obligation; `unparsed` is 0 unless the run was given
/// `--allow-unparsed`; the tally's `unparsed`, `failed_runs` and
/// `error_reports` are the set's; and a `Verified` result has no reason,
/// a `VerifiedWithResidue` at least one. A `Verified` or
/// `VerifiedWithResidue` result's verdict is `verified`, no observer is
/// in a state other than `verified` or `unchanged`, and one is. A
/// `VerifiedByOutcome` result's verdict is `not_verified`, it has no run
/// reason, every `mismatch` observer is accepted by outcome
/// (`mismatch == by_outcome`), no other observer is in a state other
/// than `verified` or `unchanged`, and one observer is accepted.
pub fn permits(result: &TransformResult, set: &EditSet, allow: Allow) -> bool {
    if !matches!(
        result.state,
        State::Verified | State::VerifiedWithResidue | State::VerifiedByOutcome
    ) {
        return false;
    }
    if result.partial && !allow.partial {
        return false;
    }
    if result.validate().is_err() || set.validate().is_err() || set.state != SetState::Accepted {
        return false;
    }
    if formats::content_id(&set.to_bytes()).ok() != Some(result.edits)
        || result.plan != set.plan
        || result.round != set.round
        || result.transform != set.transform
    {
        return false;
    }
    let t = &result.tally;
    let by_outcome = result.state == State::VerifiedByOutcome;
    let tier = if by_outcome {
        result.verdict == Some(RunVerdict::NotVerified)
            && result.run_reasons.is_empty()
            && t.mismatch == t.by_outcome
    } else {
        result.verdict == Some(RunVerdict::Verified) && t.mismatch == 0 && t.by_outcome == 0
    };
    let verified = tier
        && result.agreement.is_empty()
        && result.spellings.failed.is_empty()
        && t.not_parsed == 0
        && t.unverifiable == 0
        && t.never_parsed == 0
        && t.failed == 0
        && (t.verified != 0 || t.unchanged != 0 || t.by_outcome != 0)
        && result.unverified_by_unparsed.is_empty()
        && (t.unparsed == 0 || result.allow_unparsed)
        && t.unparsed == unparsed(set)
        && (result.unparsed_observers.is_empty()
            || result
                .unparsed_observers
                .iter()
                .map(|r| r.observer)
                .eq(set.unparsed.iter().copied()))
        && t.failed_runs == failed_runs(set)
        && t.error_reports == error_reports(set);
    if !verified {
        return false;
    }
    let residue = result.residue.iter().any(|r| !r.is_label())
        || !result.unwitnessed_patterns.is_empty()
        || set.has_refusals();
    // A `not_instantiated` token (WP-294): a reason for the state, listed,
    // and not one `--allow-residue` is asked for.
    let labelled = result.residue.iter().any(|r| r.category != Category::Mention);
    let errors = t.failed_runs != 0 || t.error_reports != 0;
    match result.state {
        State::Verified => !residue && !labelled && !errors,
        State::VerifiedWithResidue => {
            (residue || labelled || errors)
                && (!residue || allow.residue)
                && (!errors || allow.errors)
        }
        State::VerifiedByOutcome => (!residue || allow.residue) && (!errors || allow.errors),
        State::NotVerified | State::Incomplete | State::Refused => false,
    }
}
