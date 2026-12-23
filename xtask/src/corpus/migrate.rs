//! `cargo xtask corpus migrate` (`spec/harness.md` §6.6, `docs/wp/WP-272.md`):
//! end-to-end namespace migration run on a corpus, judging every selected TU on
//! the final image by both `clang -fsyntax-only` over the VFS overlay and
//! `slip verify`, writing the last-run JSON and appending to the convergence
//! history JSONL.
//!
//! ```text
//! cargo xtask corpus migrate <corpus> --from <ns> --to <ns>
//!         [--owned <path>]… [--readonly <path>]… [--rebuilt <path>]…
//!         [--only <substring>]… [--max-rounds <n>] [-j <n>]
//!         [--slip <path>] [--verify-timeout <seconds>] [--keep]
//! ```
//!
//! Strictly read-only on the corpus source tree (`src/`). Zero string
//! manipulation of C++. Every selected TU receives one outcome
//! (`spec/harness.md` §6.6). A `wrong` outcome always fails the run.
//! A `broken` observer fails a complete, partial or residue plan.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use slip_exec::jobserver::Pool;
use slip_exec::process::{ProcSampler, Sample, Sampler as _};
use slip_exec::store::{Access, Object, Store};
use slip_model::declared::Declared;
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::overlay::Overlay;
use slip_model::{Digest, Language, Observer, Phase, Plan, RunRecord};

use crate::corpus::accepted_sites::{self, AcceptedSites, VerifyShards};
use crate::corpus::asked::{self, KeptCounts, PolicyCounts, Sides, Witness, WitnessResult};
use crate::corpus::iteration::{
    self, AUDIT_SKIPPED, SurveyReuse, SurveySnapshot, VERIFY_SOURCE_TOOL_JUDGE,
};
use crate::corpus::{self, Corpus, Layout, judge, rename, rows};
use crate::slip_run;
use crate::transform::run::{Bounded, Finished, run_measured, run_sampled};

pub const USAGE: &str = "\
usage: cargo xtask corpus migrate <corpus> --from <ns> --to <ns>
               [--owned <path>]… [--readonly <path>]… [--rebuilt <path>]…
               [--unobserved <path>]… [--only <substring>]… [--max-rounds <n>]
               [--residue-budget <n>] [--site-ladders] [--no-old-spelling-aliases] [--judge-rounds <n>] [--passes <n>] [-j <n>] [--slip <path>]
               [--verify-timeout <seconds>] [--iteration] [--reuse-store <dir>] [--assert-flatten-i4] [--keep]";

/// Default maximum migration rounds (`docs/wp/WP-272.md` Scope 1). WP-295
/// (conv-plan-2 §2): 8, so that a run reaches its fixed point; a run that stops on
/// `max_rounds` is recorded `unfinished`, a measurement and not a result.
pub const DEFAULT_MAX_ROUNDS: u64 = 8;

/// Default `--only` list for `llvm` (`spec/harness.md` §6.6): `lib/Support` and
/// its link-closure dependency `lib/Demangle`, matching `[lib-support-slice]`.
pub const LLVM_DEFAULT_ONLY: [&str; 2] = ["llvm/lib/Support/", "llvm/lib/Demangle/"];

/// Default `--owned` list for `llvm` (`spec/harness.md` §6.6): the closed
/// header and source set of `[lib-support-slice]` (with `build` as `--rebuilt`
/// when present) so the run-level closure check sees no uncompiled owned sources.
pub const LLVM_DEFAULT_OWNED: [&str; 6] = [
    "src/llvm/include/llvm/ADT",
    "src/llvm/include/llvm/Config",
    "src/llvm/include/llvm/Demangle",
    "src/llvm/include/llvm/Support",
    "src/llvm/lib/Demangle",
    "src/llvm/lib/Support",
];

/// Default `--readonly` list for `llvm` (`spec/harness.md` §6.6): third-party
/// C subtrees under `lib/Support`.
pub const LLVM_DEFAULT_READONLY: [&str; 2] =
    ["src/llvm/lib/Support/BLAKE3", "src/llvm/lib/Support/rpmalloc"];

/// Default `--unobserved` list for `llvm` (`spec/harness.md` §6.6): owned
/// platform-gated subtrees under `lib/Support` (Windows `.inc`, non-host
/// BLAKE3/rpmalloc C files) outside the configurations this compile database
/// observes, matching `[lib-support-slice]`.
pub const LLVM_DEFAULT_UNOBSERVED: [&str; 3] = [
    "src/llvm/lib/Support/Windows",
    "src/llvm/lib/Support/BLAKE3",
    "src/llvm/lib/Support/rpmalloc",
];

/// Bound on one `clang -fsyntax-only` invocation, matching §6.5 check 4.
const CLANG_TIMEOUT: Duration = Duration::from_mins(2);
pub const DEFAULT_VERIFY_TIMEOUT: Duration = Duration::from_mins(15);

/// Maximum top causes recorded in each history JSONL line.
const TOP_CAUSES_LIMIT: usize = 10;

/// Parsed CLI options for `cargo xtask corpus migrate`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent corpus run options")]
pub struct Options {
    pub from: String,
    pub to: String,
    pub owned: Vec<PathBuf>,
    pub readonly: Vec<PathBuf>,
    pub rebuilt: Vec<PathBuf>,
    pub unobserved: Vec<PathBuf>,
    pub only: Vec<String>,
    /// The database is a whole target slice.
    pub closed_world: bool,
    /// Forward `--assert-flatten-i4` to `slip migrate run` (M4 I4 check).
    pub assert_flatten_i4: bool,
    pub max_rounds: u64,
    pub residue_budget: Option<u64>,
    pub site_ladders: bool,
    pub no_old_spelling_aliases: bool,
    pub passes: Option<u64>,
    pub judge_rounds: Option<u64>,
    pub jobs: Option<usize>,
    pub slip: Option<PathBuf>,
    pub verify_timeout: Duration,
    pub keep: bool,
    /// Whether a run that ends in an error keeps its work directory. The
    /// command's `--keep` sets both; a caller that needs the patch of a
    /// finished run sets only `keep`.
    pub keep_failed: bool,
    /// A policy file passed to `slip migrate run --policy` (`spec/migrate.md`
    /// §7); `corpus migrate` passes none.
    pub policy: Option<PathBuf>,
    /// The compilation database the run reads: the corpus's own, or a
    /// filtered copy written into the run's work directory.
    pub database: Database,
    /// Stop after the pin loop (`slip migrate run`): no judge runs, and every
    /// unit a judge would decide is `unjudged`.
    pub plan_only: bool,
    /// Iteration mode (`spec/harness.md` §6.6, WP-480): skip independent step
    /// 2b (`slip parse` + `slip verify`), label all outputs `audit=skipped`
    /// with `met=false`, and write no run-of-record result or history line.
    pub iteration: bool,
    /// Persistent migrate store directory (`spec/harness.md` §6.6, WP-480):
    /// kept across runs so `slip migrate run` reuses valid round-0 survey
    /// shards through its own keys. Step 2b still uses a clean store.
    pub reuse_store: Option<PathBuf>,
}

/// The compilation database a run reads (`spec/harness.md` §6.6.1).
#[derive(Clone, Default, PartialEq, Eq)]
pub enum Database {
    /// The corpus's `build/compile_commands.json`.
    #[default]
    Corpus,
    /// These bytes, written as `compile_commands.json` into the run's work
    /// directory and passed as `--db` (a registry target's closure,
    /// `targets::filter_database`).
    Filtered(Vec<u8>),
}

impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Database::Corpus => f.write_str("Corpus"),
            Database::Filtered(bytes) => write!(f, "Filtered({} bytes)", bytes.len()),
        }
    }
}

/// Environment inputs for [`run`] (injectable in tests).
#[derive(Debug, Clone, Default)]
pub struct Env {
    pub corpus_dir: Option<OsString>,
    pub target_dir: Option<OsString>,
    pub path: Option<OsString>,
    /// The test fixture may supply a cache for raw real-driver identity probes.
    pub probe_cache: Option<Arc<crate::ci::ProbeCache>>,
}

impl Env {
    pub(crate) fn from_process() -> Self {
        Self {
            corpus_dir: std::env::var_os("SLIP_CORPUS_DIR"),
            target_dir: std::env::var_os("CARGO_TARGET_DIR"),
            path: std::env::var_os("PATH"),
            probe_cache: None,
        }
    }

    /// Resolves `slip` using `--slip` if supplied, else builds it via Cargo
    /// under `self.target_dir` (`CARGO_TARGET_DIR`).
    pub(crate) fn find_slip(&self, repo: &Path, given: Option<&Path>) -> Result<PathBuf, String> {
        slip_run::find_slip(repo, given, self.target_dir.as_deref())
    }
}

#[cfg(test)]
#[test]
fn wp283_probe_cache_main_env_is_uncached() {
    assert!(Env::from_process().probe_cache.is_none());
}

/// Failure modes of [`run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Usage(String),
    Error(String),
}

/// Mutually exclusive per-TU outcome (`docs/wp/WP-272.md` Scope 2, `spec/harness.md` §6.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitOutcome {
    Wrong,
    Broken,
    Frozen,
    Verified,
    /// Verify's second tier (`spec/verify.md` §4 step 5, WP-342): every finding
    /// waived by R1 to R5, clang accepted. Counted apart from `Verified`, never
    /// summed with it.
    VerifiedByOutcome,
    Refused,
    VerifyRejected,
    ClangRejected,
    Unchanged,
    /// Unedited, and verify was not asked about it.
    UnchangedNotChecked,
    Indeterminate,
    /// The migration admitted residue observed by this unit.
    Unverified,
    /// A unit a judge would decide, in a `--plan-only` run (`spec/harness.md`
    /// §6.6.1): no judge ran. `corpus migrate` never has one.
    Unjudged,
}

impl UnitOutcome {
    pub const fn name(self) -> &'static str {
        match self {
            UnitOutcome::Wrong => "wrong",
            UnitOutcome::Broken => "broken",
            UnitOutcome::Frozen => "frozen",
            UnitOutcome::Verified => "verified",
            UnitOutcome::VerifiedByOutcome => "verified_by_outcome",
            UnitOutcome::Refused => "refused",
            UnitOutcome::VerifyRejected => "verify_rejected",
            UnitOutcome::ClangRejected => "clang_rejected",
            UnitOutcome::Unchanged => "unchanged",
            UnitOutcome::UnchangedNotChecked => "unchanged_not_checked",
            UnitOutcome::Indeterminate => "indeterminate",
            UnitOutcome::Unverified => "unverified",
            UnitOutcome::Unjudged => "unjudged",
        }
    }
}

/// Exhaustive, mutually exclusive totals across all selected TUs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutcomeTotals {
    pub total: u64,
    pub wrong: u64,
    pub broken: u64,
    pub frozen: u64,
    pub verified: u64,
    pub verified_by_outcome: u64,
    pub refused: u64,
    pub verify_rejected: u64,
    pub clang_rejected: u64,
    pub unchanged: u64,
    pub unchanged_not_checked: u64,
    /// The part of `unchanged` that verify could not check: not in [`Self::sum`].
    pub unchanged_ownership: u64,
    pub indeterminate: u64,
    pub unverified: u64,
    /// Only a `--plan-only` run has any; written only when not zero.
    pub unjudged: u64,
}

impl OutcomeTotals {
    /// Sum of the outcome buckets. Always equals `total` when tallied by [`tally_outcomes`].
    pub const fn sum(&self) -> u64 {
        self.wrong
            + self.broken
            + self.frozen
            + self.verified
            + self.verified_by_outcome
            + self.refused
            + self.verify_rejected
            + self.clang_rejected
            + self.unchanged
            + self.unchanged_not_checked
            + self.indeterminate
            + self.unverified
            + self.unjudged
    }
}

/// Final classification of one selected TU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitResult {
    pub observer: String,
    pub main: String,
    pub outcome: UnitOutcome,
    pub cause: Option<String>,
}

/// Clang's judgement on one edited TU's final image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClangVerdict {
    Accepted,
    Rejected { detail: String },
}

/// Verify's judgement on one edited TU's final image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyVerdict {
    Accepted,
    /// The report lists the observer as `verified_by_outcome` (`spec/verify.md`
    /// §4 step 5): a `mismatch` whose findings the tier waives. `cause` is what
    /// the unit would carry as `Indeterminate`, where the tier does not apply.
    AcceptedByOutcome {
        cause: String,
    },
    Rejected {
        cause: String,
    },
    /// The comparison is clean, and all that is against the observer is a
    /// skipped group that could hide owned content (`agreement.ownership_pending`,
    /// `spec/verify.md` §9.3).
    OwnershipPending,
    /// The same over a `mismatch` with indeterminate findings only: neither
    /// part shows a difference. `cause` is the mismatch's.
    UndecidedPending {
        cause: String,
    },
    Indeterminate {
        cause: String,
    },
    UnverifiedResidue {
        independent: Option<IndependentVerify>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndependentVerify {
    state: String,
    message: String,
    findings: u64,
    indeterminate: u64,
}

impl VerifyVerdict {
    fn is_residue(&self) -> bool {
        matches!(self, Self::UnverifiedResidue { .. })
    }

    /// What the transcript says of an unedited unit with this verdict, and
    /// why, unless verify accepts it.
    fn not_accepted(&self) -> Option<(&'static str, &str)> {
        match self {
            Self::Accepted | Self::AcceptedByOutcome { .. } => None,
            Self::Rejected { cause } => Some(("rejected", cause)),
            Self::OwnershipPending => Some(("not checked", UNCHANGED_OWNERSHIP)),
            Self::UndecidedPending { cause } | Self::Indeterminate { cause } => {
                Some(("undecided", cause))
            }
            Self::UnverifiedResidue { .. } => Some(("unverified", "residue")),
        }
    }
}

/// Inputs to the pure per-TU classifier [`classify_unit`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitEvidence<'a> {
    pub edited: bool,
    pub final_map_failed: bool,
    pub frozen: bool,
    pub frozen_map_cause: Option<&'a str>,
    pub round0_status: &'a str,
    pub refusal_reasons: &'a [String],
    pub clang: Option<&'a ClangVerdict>,
    pub verify: Option<&'a VerifyVerdict>,
}

/// What pending ownership makes of a unit's verdict: a rejection where the
/// judges are due, and otherwise what verify said of the unit's own comparison.
fn pending_verdict(verify: &VerifyVerdict, needs_judges: bool) -> Option<VerifyVerdict> {
    match verify {
        VerifyVerdict::OwnershipPending | VerifyVerdict::UndecidedPending { .. }
            if needs_judges =>
        {
            Some(VerifyVerdict::Rejected { cause: OWNERSHIP_PENDING.to_owned() })
        }
        VerifyVerdict::UndecidedPending { cause } => {
            Some(VerifyVerdict::Indeterminate { cause: cause.clone() })
        }
        _ => None,
    }
}

/// Classifies one selected TU into exactly one outcome (`spec/harness.md` §6.6).
pub fn classify_unit(ev: &UnitEvidence<'_>) -> (UnitOutcome, Option<String>) {
    if ev.verify.is_some_and(VerifyVerdict::is_residue) {
        return (UnitOutcome::Unverified, Some("residue".to_owned()));
    }
    // `wrong` is counted over both tiers; a wrong in the outcome tier says so.
    match (ev.clang, ev.verify) {
        (Some(ClangVerdict::Rejected { detail }), Some(VerifyVerdict::Accepted)) => {
            return (UnitOutcome::Wrong, Some(clang_detail(detail)));
        }
        (
            Some(ClangVerdict::Rejected { detail }),
            Some(VerifyVerdict::AcceptedByOutcome { .. }),
        ) => {
            return (
                UnitOutcome::Wrong,
                Some(format!("{WRONG_BY_OUTCOME}{}", clang_detail(detail))),
            );
        }
        _ => {}
    }
    let needs_judges = needs_judges(ev.edited, ev.round0_status);
    let pending = ev.verify.and_then(|verify| pending_verdict(verify, needs_judges));
    let verify = pending.as_ref().or(ev.verify);
    if ev.final_map_failed || ev.frozen || ev.round0_status != "ok" {
        if let Some(ClangVerdict::Rejected { detail }) = ev.clang {
            return (UnitOutcome::Broken, Some(format!("clang:{}", clang_detail(detail))));
        }
        if let Some(VerifyVerdict::Rejected { cause }) = verify {
            return (UnitOutcome::Broken, Some(format!("verify:{cause}")));
        }
        if ev.frozen
            && (!needs_judges
                || matches!(
                    (ev.clang, verify),
                    (Some(ClangVerdict::Accepted), Some(VerifyVerdict::Accepted))
                ))
        {
            return (UnitOutcome::Frozen, ev.frozen_map_cause.map(str::to_owned));
        }
        if needs_judges {
            let cause = match (ev.clang, verify) {
                (_, None) => Some("verify_report"),
                (None, _) => Some("clang_report"),
                (
                    _,
                    Some(
                        VerifyVerdict::Indeterminate { cause }
                        | VerifyVerdict::AcceptedByOutcome { cause },
                    ),
                ) => Some(cause.as_str()),
                _ => None,
            };
            if let Some(cause) = cause {
                return (UnitOutcome::Indeterminate, Some(cause.to_owned()));
            }
        }
    }
    if ev.final_map_failed {
        return (UnitOutcome::Refused, Some("map_incomplete".to_owned()));
    }
    if !ev.edited {
        return classify_unedited(ev, verify);
    }

    match (ev.clang, verify) {
        (_, None) => (UnitOutcome::Indeterminate, Some("verify_report".to_owned())),
        (Some(ClangVerdict::Accepted), Some(VerifyVerdict::Accepted)) => {
            (UnitOutcome::Verified, None)
        }
        (Some(ClangVerdict::Accepted), Some(VerifyVerdict::AcceptedByOutcome { .. })) => {
            (UnitOutcome::VerifiedByOutcome, None)
        }
        (None, _) => (UnitOutcome::Indeterminate, Some("clang_report".to_owned())),
        (Some(_), _) if !ev.refusal_reasons.is_empty() => {
            (UnitOutcome::Refused, ev.refusal_reasons.first().cloned())
        }
        (Some(ClangVerdict::Rejected { detail }), _) => {
            (UnitOutcome::ClangRejected, Some(clang_detail(detail)))
        }
        (Some(ClangVerdict::Accepted), Some(VerifyVerdict::Rejected { cause })) => {
            (UnitOutcome::VerifyRejected, Some(cause.clone()))
        }
        (Some(ClangVerdict::Accepted), Some(VerifyVerdict::Indeterminate { cause })) => {
            (UnitOutcome::Indeterminate, Some(cause.clone()))
        }
        (
            _,
            Some(
                VerifyVerdict::UnverifiedResidue { .. }
                | VerifyVerdict::OwnershipPending
                | VerifyVerdict::UndecidedPending { .. },
            ),
        ) => {
            unreachable!("classified or replaced first")
        }
    }
}

/// A mapped unit that reads what it read before the migration. Verify can
/// still reject it for what the rest of the image does, and a refusal of an
/// earlier round does not explain that.
fn classify_unedited(
    ev: &UnitEvidence<'_>,
    verify: Option<&VerifyVerdict>,
) -> (UnitOutcome, Option<String>) {
    if let Some(VerifyVerdict::Rejected { cause }) = verify {
        return (UnitOutcome::VerifyRejected, Some(cause.clone()));
    }
    if let Some(reason) = ev.refusal_reasons.first() {
        return (UnitOutcome::Refused, Some(reason.clone()));
    }
    if ev.round0_status != "ok" {
        return (UnitOutcome::Refused, Some(format!("unparsed:{}", ev.round0_status)));
    }
    match verify {
        Some(VerifyVerdict::Indeterminate { cause }) => {
            (UnitOutcome::Indeterminate, Some(cause.clone()))
        }
        Some(VerifyVerdict::OwnershipPending) => {
            (UnitOutcome::Unchanged, Some(UNCHANGED_OWNERSHIP.to_owned()))
        }
        Some(_) => (UnitOutcome::Unchanged, None),
        None => (UnitOutcome::UnchangedNotChecked, None),
    }
}

/// How many `wrong` units verify accepted only by outcome: a part of
/// `wrong`, reported beside it (WP-342).
pub fn wrong_by_outcome(units: &[UnitResult]) -> u64 {
    units
        .iter()
        .filter(|u| u.outcome == UnitOutcome::Wrong)
        .filter(|u| u.cause.as_deref().is_some_and(|c| c.starts_with(WRONG_BY_OUTCOME)))
        .count() as u64
}

const OWNERSHIP_PENDING: &str = "ownership_pending";

/// The cause of an `unchanged` unit that verify could not check.
pub const UNCHANGED_OWNERSHIP: &str = "ownership";

/// The cause prefix of a `wrong` unit that verify accepted only by outcome.
pub const WRONG_BY_OUTCOME: &str = "verified_by_outcome:";

fn needs_judges(edited: bool, round0_status: &str) -> bool {
    edited || round0_status != "ok"
}

fn clang_detail(detail: &str) -> String {
    if detail.is_empty() { "clang_exit_1".to_owned() } else { detail.to_owned() }
}

/// Tallies mutually exclusive outcomes across `units` and asserts the partition
/// invariant (`totals.sum() == totals.total`).
pub fn tally_outcomes(units: &[UnitResult]) -> Result<OutcomeTotals, String> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut totals = OutcomeTotals::default();
    for u in units {
        if !seen.insert(u.observer.as_str()) {
            return Err(format!(
                "internal error: observer {} classified more than once",
                u.observer
            ));
        }
        totals.total += 1;
        match u.outcome {
            UnitOutcome::Wrong => totals.wrong += 1,
            UnitOutcome::Broken => totals.broken += 1,
            UnitOutcome::Frozen => totals.frozen += 1,
            UnitOutcome::Verified => totals.verified += 1,
            UnitOutcome::VerifiedByOutcome => totals.verified_by_outcome += 1,
            UnitOutcome::Refused => totals.refused += 1,
            UnitOutcome::VerifyRejected => totals.verify_rejected += 1,
            UnitOutcome::ClangRejected => totals.clang_rejected += 1,
            UnitOutcome::Unchanged => {
                totals.unchanged += 1;
                totals.unchanged_ownership +=
                    u64::from(u.cause.as_deref() == Some(UNCHANGED_OWNERSHIP));
            }
            UnitOutcome::UnchangedNotChecked => totals.unchanged_not_checked += 1,
            UnitOutcome::Indeterminate => totals.indeterminate += 1,
            UnitOutcome::Unverified => totals.unverified += 1,
            UnitOutcome::Unjudged => totals.unjudged += 1,
        }
    }
    if totals.sum() != totals.total {
        return Err(format!(
            "internal error: outcome counts sum to {}, expected {}",
            totals.sum(),
            totals.total
        ));
    }
    Ok(totals)
}

/// Parses arguments after `corpus migrate`.
#[allow(clippy::too_many_lines, reason = "flat flag parser for corpus migrate")]
pub fn parse_args(args: &[String]) -> Result<(String, Options), String> {
    let (corpus, rest) = match args {
        [c, rest @ ..] if !c.starts_with('-') => (c.clone(), rest),
        _ => return Err("missing corpus".to_owned()),
    };
    let mut from: Option<String> = None;
    let mut to: Option<String> = None;
    let mut owned: Vec<PathBuf> = Vec::new();
    let mut readonly: Vec<PathBuf> = Vec::new();
    let mut rebuilt: Vec<PathBuf> = Vec::new();
    let mut unobserved: Vec<PathBuf> = Vec::new();
    let mut only: Vec<String> = Vec::new();
    let mut max_rounds: Option<u64> = None;
    let mut residue_budget: Option<u64> = None;
    let mut site_ladders = false;
    let mut no_old_spelling_aliases = false;
    let mut passes = None;
    let mut judge_rounds = None;
    let mut jobs: Option<usize> = None;
    let mut slip: Option<PathBuf> = None;
    let mut verify_timeout: Option<Duration> = None;
    let mut iteration = false;
    let mut reuse_store: Option<PathBuf> = None;
    let mut keep = false;
    let mut assert_flatten_i4 = false;

    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        let bare_passes = it.as_slice().first().is_none_or(|v| v == "-j" || v.starts_with("--"));
        let mut value = || it.next().cloned().ok_or_else(|| format!("`{arg}` needs a value"));
        let twice = || format!("`{arg}` is given twice");
        match arg.as_str() {
            "--from" if from.is_none() => from = Some(value()?),
            "--to" if to.is_none() => to = Some(value()?),
            "--owned" => owned.push(PathBuf::from(value()?)),
            "--readonly" => readonly.push(PathBuf::from(value()?)),
            "--rebuilt" => rebuilt.push(PathBuf::from(value()?)),
            "--unobserved" => unobserved.push(PathBuf::from(value()?)),
            "--only" => only.push(value()?),
            "--max-rounds" if max_rounds.is_none() => {
                max_rounds = Some(parse_limit(arg, &value()?, 1)?);
            }
            "--site-ladders" if !site_ladders => site_ladders = true,
            "--no-old-spelling-aliases" if !no_old_spelling_aliases => {
                no_old_spelling_aliases = true;
            }
            "--passes" if passes.is_none() => {
                passes = Some(if bare_passes { 2 } else { parse_limit(arg, &value()?, 1)? });
            }
            "--judge-rounds" if judge_rounds.is_none() => {
                judge_rounds = Some(parse_limit(arg, &value()?, 0)?);
            }
            "--residue-budget" if residue_budget.is_none() => {
                residue_budget = Some(parse_limit(arg, &value()?, 0)?);
            }
            "-j" if jobs.is_none() => {
                let v = value()?;
                let n = v
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
                    .ok_or_else(|| format!("-j: `{v}` is not a positive integer"))?;
                jobs = Some(n);
            }
            "--slip" if slip.is_none() => slip = Some(PathBuf::from(value()?)),
            "--verify-timeout" if verify_timeout.is_none() => {
                let v = value()?;
                let n = v
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
                    .ok_or_else(|| format!("{arg}: `{v}` is not a positive 32-bit second count"))?;
                verify_timeout = Some(Duration::from_secs(u64::from(n)));
            }
            "--iteration" if !iteration => iteration = true,
            "--reuse-store" if reuse_store.is_none() => {
                let v = value()?;
                if v.is_empty() {
                    return Err("`--reuse-store` must not be empty".to_owned());
                }
                reuse_store = Some(PathBuf::from(v));
            }
            "--keep" if !keep => keep = true,
            "--assert-flatten-i4" if !assert_flatten_i4 => assert_flatten_i4 = true,
            "--site-ladders"
            | "--no-old-spelling-aliases"
            | "--passes"
            | "--judge-rounds"
            | "--from"
            | "--to"
            | "--max-rounds"
            | "--residue-budget"
            | "-j"
            | "--slip"
            | "--verify-timeout"
            | "--iteration"
            | "--reuse-store"
            | "--keep"
            | "--assert-flatten-i4" => {
                return Err(twice());
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }

    if no_old_spelling_aliases && !site_ladders {
        return Err("--no-old-spelling-aliases requires --site-ladders".into());
    }
    if passes.is_some() && !site_ladders {
        return Err("--passes requires --site-ladders".into());
    }
    check_judge_limit(site_ladders, judge_rounds)?;
    let (from, to) = namespaces(from, to)?;
    if corpus == "llvm" && only.is_empty() {
        only.extend(LLVM_DEFAULT_ONLY.iter().map(|s| (*s).to_owned()));
    }
    Ok((
        corpus,
        Options {
            from,
            to,
            owned,
            readonly,
            rebuilt,
            unobserved,
            only,
            max_rounds: max_rounds.unwrap_or(DEFAULT_MAX_ROUNDS),
            residue_budget,
            site_ladders,
            no_old_spelling_aliases,
            passes,
            judge_rounds,
            jobs,
            slip,
            verify_timeout: verify_timeout.unwrap_or(DEFAULT_VERIFY_TIMEOUT),
            keep,
            keep_failed: keep,
            policy: None,
            database: Database::Corpus,
            closed_world: false,
            assert_flatten_i4,
            plan_only: false,
            iteration,
            reuse_store,
        },
    ))
}

fn namespaces(from: Option<String>, to: Option<String>) -> Result<(String, String), String> {
    let from = from.ok_or_else(|| "missing `--from <ns>`".to_owned())?;
    let to = to.ok_or_else(|| "missing `--to <ns>`".to_owned())?;
    if from.is_empty() {
        return Err("`--from` must not be empty".to_owned());
    }
    if to.is_empty() {
        return Err("`--to` must not be empty".to_owned());
    }
    if from == to {
        return Err(format!("`--from` and `--to` must differ (`{from}`)"));
    }
    Ok((from, to))
}

pub(super) fn check_judge_limit(ladders: bool, rounds: Option<u64>) -> Result<(), String> {
    if ladders && rounds == Some(0) {
        return Err("--site-ladders requires a positive --judge-rounds".into());
    }
    Ok(())
}

pub(super) fn parse_limit(arg: &str, value: &str, min: u64) -> Result<u64, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|n| *n >= min && value.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| {
            let kind = if min == 0 { "non-negative" } else { "positive" };
            format!("{arg}: `{value}` is not a {kind} integer")
        })
}

/// Resolves owned, readonly, and rebuilt paths for `corpus` under `layout`.
///
/// Relative paths resolve under `<corpus>` (`layout.dir`), matching `corpus survey`.
/// For `llvm`, omitting `--owned` defaults to [`LLVM_DEFAULT_OWNED`] (and
/// omitting `--readonly` alongside it defaults to [`LLVM_DEFAULT_READONLY`]),
/// and omitting `--rebuilt` adds `<corpus>/build` iff it exists.
/// Resolved `(owned, readonly, rebuilt)` directory lists.
pub use crate::corpus::ResolvedOwnership;

pub fn resolve_ownership(
    corpus: &str,
    layout: &Layout,
    opts: &Options,
) -> Result<ResolvedOwnership, String> {
    let (default_owned, default_readonly): (corpus::DefaultOwned<'_>, &[&str]) = if corpus == "llvm"
    {
        (corpus::DefaultOwned::Paths(&LLVM_DEFAULT_OWNED), &LLVM_DEFAULT_READONLY)
    } else {
        (corpus::DefaultOwned::Paths(&[]), &[])
    };
    corpus::resolve_ownership(
        corpus,
        layout,
        &opts.owned,
        &opts.readonly,
        &opts.rebuilt,
        default_owned,
        default_readonly,
    )
}

/// Resolves `--unobserved` paths for `corpus` under `layout`.
///
/// For `llvm`, omitting both `--owned` and `--unobserved` defaults to
/// [`LLVM_DEFAULT_UNOBSERVED`], matching `[lib-support-slice]`.
pub fn resolve_unobserved(corpus: &str, layout: &Layout, opts: &Options) -> Vec<PathBuf> {
    let resolve = |p: &Path| {
        if p.is_absolute() { p.to_path_buf() } else { layout.dir.join(p) }
    };
    if opts.unobserved.is_empty() && opts.owned.is_empty() && corpus == "llvm" {
        LLVM_DEFAULT_UNOBSERVED.iter().map(|s| resolve(Path::new(s))).collect()
    } else {
        opts.unobserved.iter().map(|p| resolve(p)).collect()
    }
}

/// Sanitizes a namespace spelling for result filenames (`foo::bar` -> `foo_bar`).
pub fn ns_slug(ns: &str) -> String {
    ns.trim_start_matches("::").replace("::", "_")
}

/// Path of the last-run JSON (`bench/results/<corpus>.migrate.<from>-<to>.json`).
pub fn result_path(repo: &Path, corpus: &str, from: &str, to: &str) -> PathBuf {
    repo.join("bench").join("results").join(format!(
        "{corpus}.migrate.{}-{}.json",
        ns_slug(from),
        ns_slug(to)
    ))
}

/// Path of the tracked convergence history JSONL.
pub fn history_path(repo: &Path, corpus: &str) -> PathBuf {
    repo.join("bench").join("history").join(format!("{corpus}.migrate.history.jsonl"))
}

/// Entry point for `cargo xtask corpus migrate`.
pub fn main(repo: &Path, args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let env = Env::from_process();
    let mut stdout = std::io::stdout();
    match run(repo, args, &env, &mut stdout) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(Failure::Usage(e)) => {
            eprintln!("xtask corpus migrate: {e}\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Error(e)) => {
            eprintln!("xtask corpus migrate: {e}");
            ExitCode::from(2)
        }
    }
}

/// Runs `corpus migrate` with injectable `env` and `out`.
///
/// Returns the measured pass/fail verdict after recording the result and
/// history. Invalid or missing evidence for the run itself returns an error.
pub fn run(repo: &Path, args: &[String], env: &Env, out: &mut dyn Write) -> Result<bool, Failure> {
    let (name, opts) = parse_args(args).map_err(Failure::Usage)?;
    let record = Record::Curve;
    run_recorded(repo, &name, &opts, env, &record, out).map(|migrated| migrated.passed)
}

/// Where a run records itself. The curve (`corpus migrate`) writes its
/// last-run JSON and appends its history line; `corpus support-tests`
/// (WP-364) runs the same pipeline over a wider selection and writes its
/// own result file and no history line, so the curve's numbers stay its own.
/// A registry target (`corpus target run`, `spec/harness.md` §6.6.1) writes
/// its own result file and its own history file.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    /// [`result_path`] and [`history_path`].
    Curve,
    /// This result file only.
    ResultOnly(PathBuf),
    /// A registry target's files.
    Target(Box<TargetRecord>),
}

/// The files and the further fields of a registry target's run.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetRecord {
    /// The target's name: the first field of its result and of its history
    /// line, so the lines of two targets never mix unnoticed.
    pub name: String,
    pub result: PathBuf,
    /// The history file this run appends its line to.
    pub history: PathBuf,
    /// Further fields of the run's `selection` (the registry's `tests` and
    /// `excluded`), in the result and the history line.
    pub selection: Vec<(&'static str, Value)>,
    /// Further fields of the result file only (the closure).
    pub result_fields: Vec<(&'static str, Value)>,
    /// The registry's `moved` and `stayed` witnesses (§6.6.2).
    pub witnesses: Vec<Witness>,
    /// A run that ends without an error appends no history line: the
    /// caller appends the returned point once it has added to it (a target's
    /// tests, `spec/harness.md` §6.6.3). A run that ends in an error still
    /// appends its line.
    pub defer_history: bool,
}

/// What [`run_recorded`] leaves behind.
#[derive(Debug, Clone, PartialEq)]
pub struct Migrated {
    /// The measured verdict (`status` is not `error`).
    pub passed: bool,
    /// The result file written.
    pub result: PathBuf,
    /// With `--keep`: the run's work directory (it holds `final.patch`) and
    /// the directory it lies in, for [`slip_run::remove_tree`].
    pub kept: Option<(PathBuf, PathBuf)>,
    /// The run's history point, whether or not a history file got it.
    pub point: Value,
}

/// [`run`] with parsed options, recording as `record` says.
#[allow(clippy::too_many_lines)]
pub fn run_recorded(
    repo: &Path,
    name: &str,
    opts: &Options,
    env: &Env,
    record: &Record,
    out: &mut dyn Write,
) -> Result<Migrated, Failure> {
    let total_start = Instant::now();
    let e = Failure::Error;
    let corpora = rows::load(repo).map_err(e)?;
    let c = rows::find(&corpora, name).map_err(e)?;
    let root = corpus::corpus_root(repo, env.corpus_dir.as_deref()).map_err(e)?;
    let layout = Layout::new(&root, &c.name);
    if !layout.database().is_file() {
        return Err(Failure::Error(format!(
            "{} does not exist: run `cargo xtask corpus configure {}`",
            layout.database().display(),
            c.name
        )));
    }
    rename::check_database(&layout.database()).map_err(e)?;
    let (owned, readonly, rebuilt) = resolve_ownership(&c.name, &layout, opts).map_err(e)?;
    let unobserved = resolve_unobserved(&c.name, &layout, opts);
    let slip = env.find_slip(repo, opts.slip.as_deref()).map_err(e)?;
    let slip_bytes =
        fs::read(&slip).map_err(|err| Failure::Error(format!("{}: {err}", slip.display())))?;
    let slip_digest = content_digest(&slip_bytes).to_string();

    let run_tag = run_tag(&opts.from, &opts.to, std::process::id());
    let (work_dir, work_parent) =
        make_work_dir(repo, &layout, &c.name, &run_tag, env).map_err(e)?;
    let migrate_store_dir = match &opts.reuse_store {
        Some(dir) => {
            let store_dir = iteration::resolve_reuse_store(repo, dir);
            // Initialise or validate the store before placing any filtered
            // database inside it so `Store::open` never sees an uninitialised
            // non-empty directory.
            if let Err(err) = Store::open(&store_dir, Access::Shared) {
                let _ = slip_run::remove_tree(&work_parent, &work_dir);
                return Err(Failure::Error(format!(
                    "--reuse-store {}: {err}",
                    store_dir.display()
                )));
            }
            store_dir
        }
        None => work_dir.join("migrate-store"),
    };
    let sliced;
    let database =
        if opts.closed_world && !opts.only.is_empty() && opts.database == Database::Corpus {
            let db = fs::read(layout.database()).map_err(|err| e(err.to_string()))?;
            sliced = Database::Filtered(
                super::targets::filter_database_paths(&db, &opts.only).map_err(e)?,
            );
            &sliced
        } else {
            &opts.database
        };
    let database = match database {
        Database::Corpus => layout.database(),
        Database::Filtered(bytes) => {
            let path = if opts.reuse_store.is_some() {
                let dir = migrate_store_dir.join("filtered-dbs");
                if let Err(err) = fs::create_dir_all(&dir) {
                    let _ = slip_run::remove_tree(&work_parent, &work_dir);
                    return Err(Failure::Error(format!("cannot create {}: {err}", dir.display())));
                }
                dir.join(format!("{}.json", content_digest(bytes)))
            } else {
                work_dir.join("compile_commands.json")
            };
            let written =
                write_file_atomic(&path, bytes).and_then(|()| rename::check_database(&path));
            if let Err(err) = written {
                let _ = slip_run::remove_tree(&work_parent, &work_dir);
                return Err(Failure::Error(err));
            }
            path
        }
    };

    let mut selection =
        selection_json(repo, &layout, opts, &owned, &readonly, &rebuilt, &unobserved);
    let commit = git_head(repo);
    let kiln_pin = git_kiln_pin(repo);
    let (mut result, mut history, target) = match record {
        Record::Curve => (
            result_path(repo, &c.name, &opts.from, &opts.to),
            Some(history_path(repo, &c.name)),
            None,
        ),
        Record::ResultOnly(path) => (path.clone(), None, None),
        Record::Target(t) => {
            if let Value::Object(fields) = &mut selection {
                fields.extend(t.selection.iter().map(|(k, v)| ((*k).to_owned(), v.clone())));
            }
            (t.result.clone(), Some(t.history.clone()), Some(&**t))
        }
    };
    if opts.iteration {
        result = iteration::iteration_result_path(&result);
        history = None;
    }
    let exec_result = execute_run(
        repo,
        &result,
        target,
        &database,
        c,
        &layout,
        opts,
        &owned,
        &readonly,
        &rebuilt,
        &unobserved,
        &slip,
        &slip_digest,
        &selection,
        &commit,
        &kiln_pin,
        &work_dir,
        &migrate_store_dir,
        env,
        total_start,
        out,
    );

    // On SIGTERM/SIGINT, wait for the forwarding signal thread to exit with
    // 128 + sig without deleting the stopped run's store/rounds or appending a
    // bogus error row to the history file of record (WP-524).
    if slip_exec::signals::interrupted().is_some() {
        slip_exec::signals::exit_interrupted();
    }

    let keep = if exec_result.is_ok() { opts.keep } else { opts.keep_failed };
    let kept = if keep {
        say(out, &format!("kept {}", work_dir.display()));
        Some((work_dir, work_parent))
    } else {
        let _ = slip_run::remove_tree(&work_parent, &work_dir);
        None
    };

    let (passed, run_fields) = match exec_result {
        Ok(result) => result,
        Err(ExecuteFailure::UnlistedFiles(message)) => return Err(Failure::Error(message)),
        Err(ExecuteFailure::Run(message)) => {
            let mut point = vec![
                ("rounds", u64_val(0)),
                ("stop_reason", Value::Str("error".to_owned())),
                ("plan_state", Value::Null),
                ("clang_failed", u64_val(0)),
                ("s8_units", u64_val(0)),
                ("status", Value::Str("error".to_owned())),
                ("totals", totals_json(&OutcomeTotals::default())),
                ("top_causes", Value::Array(Vec::new())),
                ("peak_rss", u64_val(0)),
                ("peak_rss_max", u64_val(0)),
                ("peak_rss_sum", u64_val(0)),
                ("wall_ns", u64_val(elapsed_ns(total_start))),
            ];
            point.extend(judge_fields(opts, None));
            let point = history_fields(
                point,
                target.map(|t| t.name.as_str()),
                opts,
                selection,
                commit,
                kiln_pin,
                slip_digest,
            );
            if let Some(history) = &history {
                write_history(repo, history, &point, out)
                    .map_err(|history| Failure::Error(format!("{message}; {history}")))?;
            }
            return Err(Failure::Error(message));
        }
    };
    let point = history_fields(
        run_fields,
        target.map(|t| t.name.as_str()),
        opts,
        selection,
        commit,
        kiln_pin,
        slip_digest,
    );
    if let Some(history) = &history
        && !target.is_some_and(|t| t.defer_history)
    {
        write_history(repo, history, &point, out).map_err(Failure::Error)?;
    } else if opts.iteration && !target.is_some_and(|t| t.defer_history) {
        say(out, &format!("history skipped (audit={AUDIT_SKIPPED})"));
    }
    Ok(Migrated { passed, result, kept, point })
}

enum ExecuteFailure {
    UnlistedFiles(String),
    Run(String),
}

impl From<String> for ExecuteFailure {
    fn from(message: String) -> Self {
        Self::Run(message)
    }
}

fn selection_json(
    repo: &Path,
    layout: &Layout,
    opts: &Options,
    owned: &[PathBuf],
    readonly: &[PathBuf],
    rebuilt: &[PathBuf],
    unobserved: &[PathBuf],
) -> Value {
    let relative = |paths: &[PathBuf]| -> Value {
        Value::Array(
            paths
                .iter()
                .map(|path| Value::Str(rel_display(&path.display().to_string(), &layout.dir)))
                .collect(),
        )
    };
    let mut fields = vec![
        ("owned", relative(owned)),
        ("readonly", relative(readonly)),
        ("rebuilt", relative(rebuilt)),
        ("only", Value::Array(opts.only.iter().cloned().map(Value::Str).collect())),
        ("max_rounds", u64_val(opts.max_rounds)),
        ("closed_world", Value::Bool(opts.closed_world)),
    ];
    if !unobserved.is_empty() {
        fields.push(("unobserved", relative(unobserved)));
    }
    // Only a run that has them records them: the curve's selection is as
    // it was.
    if let Some(policy) = &opts.policy {
        fields.push(("policy", Value::Str(rel_display(&policy.display().to_string(), repo))));
    }
    if matches!(opts.database, Database::Filtered(_)) {
        fields.push(("database", Value::Str("filtered".to_owned())));
    }
    obj(fields)
}

// WP-463. Make both experiments and failed attempts distinguishable
// from default history. Missing evidence on an error is not a zero count.
fn judge_fields(opts: &Options, used: Option<u64>) -> Vec<(&'static str, Value)> {
    if !opts.site_ladders && opts.judge_rounds.is_none() {
        return Vec::new();
    }
    let mut fields = vec![
        ("site_ladders", Value::Bool(opts.site_ladders)),
        ("judge_rounds", used.map_or(Value::Null, u64_val)),
    ];
    if let Some(limit) = opts.passes.filter(|n| *n > 1) {
        fields.push(("passes_limit", u64_val(limit)));
    }
    if let Some(limit) = opts.judge_rounds {
        fields.push(("judge_rounds_limit", u64_val(limit)));
    }
    fields
}

fn judge_usage(opts: &Options, summary: &Value) -> Result<Option<u64>, String> {
    let marked = matches!(get_field(summary, "site_ladders"), Some(Value::Bool(true)));
    if marked != opts.site_ladders {
        return Err("migration summary disagrees with the requested --site-ladders setting".into());
    }
    let used = if marked {
        summary_number(summary, "judge_rounds")?
    } else if opts.judge_rounds == Some(0) {
        0
    } else if opts.judge_rounds.is_some() {
        summary_number(summary, "m4.rq.judge.passes")?
    } else {
        return Ok(None);
    };
    if used > opts.judge_rounds.unwrap_or(3).saturating_mul(opts.passes.unwrap_or(1)) {
        return Err("migration exceeded its judge round budget".into());
    }
    Ok(Some(used))
}

fn history_fields(
    run_fields: Vec<(&'static str, Value)>,
    target: Option<&str>,
    opts: &Options,
    selection: Value,
    commit: String,
    kiln_pin: String,
    slip_digest: String,
) -> Value {
    let mut fields = Vec::with_capacity(run_fields.len() + 10);
    if let Some(target) = target {
        fields.push(("target", Value::Str(target.to_owned())));
    }
    fields.extend(run_fields);
    if opts.plan_only {
        fields.push(("plan_only", Value::Bool(true)));
    }
    fields.extend([
        ("date", Value::Str(utc_iso8601_now())),
        ("closed_world", Value::Bool(opts.closed_world)),
        ("commit", Value::Str(commit)),
        ("kiln_pin", Value::Str(kiln_pin)),
        ("from", Value::Str(opts.from.clone())),
        ("to", Value::Str(opts.to.clone())),
        ("slip_digest", Value::Str(slip_digest)),
        ("selection", selection),
    ]);
    obj(fields)
}

fn write_history(
    repo: &Path,
    path: &Path,
    entry: &Value,
    out: &mut dyn Write,
) -> Result<(), String> {
    append_history_line(path, entry)?;
    say(out, &format!("history {}", path.strip_prefix(repo).unwrap_or(path).display()));
    Ok(())
}

type RunFields = Vec<(&'static str, Value)>;

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn execute_run(
    repo: &Path,
    res_path: &Path,
    target: Option<&TargetRecord>,
    database: &Path,
    c: &Corpus,
    layout: &Layout,
    opts: &Options,
    owned: &[PathBuf],
    readonly: &[PathBuf],
    rebuilt: &[PathBuf],
    unobserved: &[PathBuf],
    slip: &Path,
    slip_digest: &str,
    selection: &Value,
    commit: &str,
    kiln_pin: &str,
    work_dir: &Path,
    migrate_store_dir: &Path,
    env: &Env,
    total_start: Instant,
    out: &mut dyn Write,
) -> Result<(bool, RunFields), ExecuteFailure> {
    let verify_store_dir = work_dir.join("verify-store");
    let rounds_dir = work_dir.join("rounds");
    let patch_path = work_dir.join("final.patch");
    let vfs_path = work_dir.join("vfs.json");
    let decl_path = work_dir.join("declared.decl");
    let summary_path = work_dir.join("summary.json");
    let verify_report_path = work_dir.join("verify-report.json");
    let survey_snapshot = opts
        .reuse_store
        .is_some()
        .then(|| SurveySnapshot::capture(migrate_store_dir))
        .transpose()?;

    // ----- Step 1: run hidden harness-only `slip migrate run` (SLIP_HARNESS=1)
    let mut m_args: Vec<OsString> = vec![
        "migrate".into(),
        "run".into(),
        "--db".into(),
        database.into(),
        "--from".into(),
        (&opts.from).into(),
        "--to".into(),
        (&opts.to).into(),
        "--store".into(),
        migrate_store_dir.as_os_str().to_owned(),
        "--max-rounds".into(),
        opts.max_rounds.to_string().into(),
        "--patch".into(),
        patch_path.clone().into(),
        "--vfs".into(),
        vfs_path.clone().into(),
        "--declared".into(),
        decl_path.clone().into(),
        "--rounds-dir".into(),
        rounds_dir.clone().into(),
        "--summary".into(),
        summary_path.clone().into(),
        "--relative-to".into(),
        layout.src.clone().into(),
    ];
    if opts.closed_world {
        m_args.extend(["--closed-world".into(), "--placement-assumptions".into()]);
    }
    if opts.assert_flatten_i4 {
        m_args.push("--assert-flatten-i4".into());
    }
    for p in owned {
        m_args.extend(["--owned".into(), p.into()]);
    }
    for p in readonly {
        m_args.extend(["--readonly".into(), p.into()]);
    }
    for p in rebuilt {
        m_args.extend(["--rebuilt".into(), p.into()]);
    }
    for p in unobserved {
        m_args.extend(["--unobserved".into(), p.into()]);
    }
    for o in &opts.only {
        m_args.extend(["--only".into(), o.into()]);
    }
    if let Some(j) = opts.jobs {
        m_args.extend(["-j".into(), j.to_string().into()]);
    }
    if let Some(policy) = &opts.policy {
        m_args.extend(["--policy".into(), policy.into()]);
    }
    if opts.site_ladders {
        m_args.push("--site-ladders".into());
        if opts.no_old_spelling_aliases {
            m_args.push("--no-old-spelling-aliases".into());
        }
    }
    if let Some(n) = opts.passes {
        m_args.extend(["--passes".into(), n.to_string().into()]);
    }
    if let Some(n) = opts.judge_rounds {
        m_args.extend(["--judge-rounds".into(), n.to_string().into()]);
    }
    if let Some(budget) = opts.residue_budget {
        m_args.extend(["--residue-budget".into(), budget.to_string().into()]);
    }

    say(
        out,
        &format!(
            "step migrate: started ({} {} -> {}, max_rounds={})",
            c.name, opts.from, opts.to, opts.max_rounds
        ),
    );
    let mut m_cmd = Command::new(slip);
    m_cmd.args(&m_args).env("SLIP_HARNESS", "1").stdin(Stdio::null());
    // The refusal-chain census (`requal-chains.<round>`, `spec/harness.md` §6.6)
    // is on in corpus runs unless the caller set it.
    if std::env::var_os("SLIP_REQUAL_CENSUS").is_none() {
        m_cmd.env("SLIP_REQUAL_CENSUS", "1");
    }
    let m_out = slip_run::output_child(&mut m_cmd)
        .map_err(|e| format!("cannot run {}: {e}", slip.display()))?;
    let stderr = String::from_utf8_lossy(&m_out.stderr);
    if m_out.status.code() == Some(2)
        && stderr.starts_with("slip: migrate run: fold: unlisted_declaring_file:")
    {
        return Err(ExecuteFailure::UnlistedFiles(stderr.trim().to_owned()));
    }
    if !matches!(m_out.status.code(), Some(0 | 1)) {
        return Err(
            format!("`slip migrate run` failed ({}): {}", m_out.status, stderr.trim()).into()
        );
    }

    let summary_bytes = fs::read(&summary_path)
        .map_err(|e| format!("cannot read {}: {e}", summary_path.display()))?;
    let summary_val = json::parse(&summary_bytes)
        .map_err(|e| format!("{}: invalid JSON: {e}", summary_path.display()))?;
    let mut summary = parse_migrate_summary(&summary_val, opts.residue_budget.unwrap_or(0))?;
    // Older workers reported the attempted fold even with no overlay.
    // Both corpus commands request an actual patch.
    let published = summary.overlay_id.is_some()
        && !summary.changed_files.is_empty()
        && fs::metadata(&patch_path).is_ok_and(|m| m.is_file() && m.len() > 0);
    if !published {
        summary.withhold_moves()?;
    }
    let used = judge_usage(opts, &summary_val)?;
    let mut judge_label = used.map_or_else(String::new, |n| {
        format!(" site_ladders={} judge_rounds={n}", opts.site_ladders)
    });
    // Preserve historical records from binaries that predate WP-511.
    let mut aliases = vec![];
    if opts.site_ladders
        && (opts.no_old_spelling_aliases
            || get_field(&summary_val, "old_spelling_aliases").is_some()
            || get_field(&summary_val, "alias_count").is_some())
    {
        let enabled = summary_bool(&summary_val, "old_spelling_aliases")?;
        let count = summary_number(&summary_val, "alias_count")?;
        if enabled == opts.no_old_spelling_aliases || (!enabled && count != 0) {
            return Err("migration summary disagrees with old-spelling alias setting"
                .to_owned()
                .into());
        }
        aliases.push(("old_spelling_aliases", Value::Bool(enabled)));
        aliases.push(("alias_count", u64_val(count)));
        let _ = write!(judge_label, " old_spelling_aliases={enabled} alias_count={count}");
    }
    let fold_failed = summary.stop_reason == "fold_error";
    if !m_out.status.success() && !fold_failed {
        return Err(
            format!("`slip migrate run` failed ({}): {}", m_out.status, stderr.trim()).into()
        );
    }
    say(
        out,
        &format!(
            "step migrate: done ({} round(s), {}, plan {}, {} changed file(s), {} unit(s))",
            summary.rounds_run,
            summary.stop_reason,
            summary.plan_state,
            summary.changed_files.len(),
            summary.units.len()
        ),
    );
    if fold_failed {
        // WP-378: the fold error's cause, from the last round's record, else from
        // `slip`'s own diagnostic; corpus paths made relative.
        let detail = fold_error_detail(&summary.rounds_raw).unwrap_or_else(|| stderr.trim());
        let detail = strip_prefixes(detail, &corpus_prefixes(layout));
        say(out, &format!("step migrate: fold error: {detail}"));
    }

    // Load the plan from `migrate-store` so clang runs exact compile commands.
    let plan_id = Digest::from_hex(&summary.plan_id)
        .ok_or_else(|| format!("invalid plan digest in summary: {}", summary.plan_id))?;
    let plan = read_store_plan(migrate_store_dir, plan_id, "migrate")?;
    if plan.closed_world != opts.closed_world {
        return Err("the migration plan does not record the requested closed-world premise"
            .to_owned()
            .into());
    }
    let mut excluded_entries = excluded_entry_counts(&plan);

    let obs_by_id: BTreeMap<String, &Observer> =
        plan.observers.iter().map(|o| (o.id.to_string(), o)).collect();

    let selected: BTreeSet<_> =
        selected_observers(&plan, &opts.only).map(|obs| obs.id.to_string()).collect();
    let survey_reuse: Option<SurveyReuse> = match &survey_snapshot {
        Some(snap) => {
            let selected_digests: BTreeSet<Digest> =
                selected_observers(&plan, &opts.only).map(|obs| obs.id).collect();
            let counts = snap.measure(migrate_store_dir, plan_id, &selected_digests)?;
            say(
                out,
                &format!(
                    "step survey reuse: reused={} recomputed={}",
                    counts.reused, counts.recomputed
                ),
            );
            Some(counts)
        }
        None => None,
    };
    let summarized: BTreeSet<_> = summary.units.iter().map(|unit| unit.observer.clone()).collect();
    if summarized != selected || summarized.len() != summary.units.len() {
        return Err("migration summary units do not match the plan's selected observers"
            .to_owned()
            .into());
    }
    if selected.is_empty() {
        return Err("the run selects no unit, so it proves nothing".to_owned().into());
    }
    if !summary.residue.observers.is_subset(&selected) {
        return Err("migration summary residue observers are outside the plan selection"
            .to_owned()
            .into());
    }

    // What was asked against what was achieved (§6.6.2): the fold's policy report,
    // and each witness bound by `slip units --name` and looked up in the run's sides.
    let policy = asked::policy_counts(&summary_val)?;
    let mut witnesses: Option<Vec<WitnessResult>> = None;
    if let Some(t) = target
        && !t.witnesses.is_empty()
        && !fold_failed
    {
        let mut sides = Sides::from_summary(&summary_val)?.ok_or_else(|| {
            "the migration summary has no `sides` to check the witnesses against".to_owned()
        })?;
        if !published {
            sides.stayers.append(&mut sides.movers);
        }
        let mains: Vec<Vec<u8>> =
            selected_observers(&plan, &opts.only).map(|o| o.main.path.clone()).collect();
        let pool = Pool::from_env();
        let max_jobs = opts.jobs.unwrap_or_else(|| pool.jobs()).max(1);
        say(out, &format!("step witnesses: started ({} witness(es))", t.witnesses.len()));
        let bound = asked::bind_witnesses(
            slip,
            migrate_store_dir,
            &summary.plan_id,
            &mains,
            &t.witnesses,
            &pool.with_jobs(max_jobs),
            max_jobs,
            opts.verify_timeout,
        )?;
        let results = asked::check_witnesses(&bound, &sides)?;
        for r in results.iter().filter(|r| !r.ok()) {
            let sides: Vec<String> =
                r.wrong_side.iter().map(|(u, side)| format!("{} {side}", &u[..16])).collect();
            say(
                out,
                &format!(
                    "WITNESS FAILED: {} `{}`: {}",
                    r.witness.asked.name(),
                    r.witness.name,
                    sides.join(", ")
                ),
            );
        }
        let ok = results.iter().filter(|r| r.ok()).count();
        say(out, &format!("step witnesses: done ({ok} ok, {} failed)", results.len() - ok));
        witnesses = Some(results);
    }

    // `--plan-only` (`spec/harness.md` §6.6.1): no judge runs.
    let judged_units: Vec<&SummaryUnit> = summary
        .units
        .iter()
        .filter(|u| !opts.plan_only && needs_judges(u.edited, &u.round0_status))
        .collect();
    if summary.overlay_id.is_none() && judged_units.iter().any(|u| u.edited) {
        return Err("migration summary marks units edited without an overlay".to_owned().into());
    }

    // ----- Step 2a: clang judge (D1 `oracles::clang_command` + identity) -----
    let clang_start = Instant::now();
    let mut clang_verdicts = BTreeMap::new();
    let mut clang_rss = RssPeaks::default();
    if !judged_units.is_empty() {
        // Only the drivers of units being judged are resolved and identified
        // (`corpus::judge`, the rule `corpus rename --accept` follows too).
        let mut judged_obs = Vec::with_capacity(judged_units.len());
        for u in &judged_units {
            let obs = obs_by_id
                .get(&u.observer)
                .ok_or_else(|| format!("observer {} missing from plan", u.observer))?;
            let name = if matches!(obs.language, Language::C | Language::ObjC) {
                c.c_compiler.as_str()
            } else {
                c.cxx_compiler.as_str()
            };
            judged_obs.push((*u, *obs, name));
        }
        let drivers =
            judge::resolve_drivers(judged_obs.iter().map(|e| e.2), repo, env.path.as_deref())?;
        let jobs_list: Vec<ClangJob> = judged_obs
            .iter()
            .map(|(u, obs, name)| ClangJob {
                observer: u.observer.clone(),
                main: u.main_path.clone(),
                compiler: drivers[name].clone(),
                command: obs.command.clone(),
            })
            .collect();
        let judges: Vec<&Path> = drivers.values().map(PathBuf::as_path).collect();
        let clang_tmp = work_dir.join("clang-tmp");
        let identified = judge::identify_with_probe_cache(
            slip,
            &judges,
            env.path.as_deref(),
            &clang_tmp,
            "corpus migrate",
            env.probe_cache.as_deref(),
        );
        let identified = match identified {
            Ok(id) => id,
            Err(e) => {
                let _ = fs::remove_dir_all(&clang_tmp);
                return Err(e.into());
            }
        };
        let pool = Pool::from_env();
        let max_jobs = opts.jobs.unwrap_or_else(|| pool.jobs()).max(1);
        let pool = pool.with_jobs(max_jobs);
        say(
            out,
            &format!(
                "step clang: started ({} unit(s), at most {max_jobs} at once)",
                jobs_list.len()
            ),
        );
        let verdicts =
            run_clang_judge(&jobs_list, &identified, &vfs_path, &clang_tmp, &pool, max_jobs);
        let _ = fs::remove_dir_all(&clang_tmp);
        (clang_verdicts, clang_rss) = verdicts?;
        say(out, &format!("step clang: done ({} unit(s))", clang_verdicts.len()));
    }
    let clang_wall_ns = elapsed_ns(clang_start);

    // ----- Step 2b: verify judge (`slip verify` on pre-image vs overlay) -----
    let verify_start = Instant::now();
    let mut verify_verdicts: BTreeMap<String, VerifyVerdict> = BTreeMap::new();
    // Whether verify was asked about every unit, not only the judged ones.
    let mut asked_all = false;
    let mut direct: BTreeMap<String, String> = BTreeMap::new();
    let mut verify_rss = RssPeaks::default();
    let mut kept: Option<KeptCounts> = None;
    let mut verify_cause_totals: Option<VerifyCauses> = None;
    let mut verify_blame_totals: Option<VerifyBlame> = None;
    let has_residue = !summary.residue.sites.is_empty();
    let has_judge_sites = summary.certified_sites > 0;
    let needs_verify = (!judged_units.is_empty()
        || ((has_residue || has_judge_sites) && !opts.plan_only))
        && summary.overlay_id.is_some();
    if opts.iteration {
        if let (true, Some(ov_hex)) = (needs_verify, &summary.overlay_id) {
            let ov_id = Digest::from_hex(ov_hex)
                .ok_or_else(|| format!("invalid overlay digest: {ov_hex}"))?;
            let Some(verify_round) =
                iteration::tool_judge_verify_round(&summary.rounds_raw, ov_hex)
                    .map_err(ExecuteFailure::UnlistedFiles)?
            else {
                return Err(ExecuteFailure::UnlistedFiles(
                    "--iteration: the migration driver produced no tool judge verify results for \
                     the published overlay; run without --iteration"
                        .to_owned(),
                ));
            };
            let selected_obs: Vec<&Observer> = selected_observers(&plan, &opts.only).collect();
            let all_units: Vec<&SummaryUnit> = summary.units.iter().collect();
            let grade = || -> Result<_, String> {
                let report = iteration::read_tool_judge_report(
                    migrate_store_dir,
                    &plan,
                    plan_id,
                    ov_id,
                    &decl_path,
                    verify_round,
                    &selected_obs,
                )?;
                let (_, run) = iteration::tool_judge_run(migrate_store_dir, plan_id, verify_round)?;
                let shards = VerifyShards {
                    store: migrate_store_dir,
                    plan: plan_id,
                    round: verify_round,
                    last: accepted_sites::last_shards(&run),
                };
                let verdicts = parse_verify_verdicts(
                    &report,
                    &all_units,
                    plan_id,
                    verify_round,
                    ov_id,
                    &|observer| shards.accepted_sites(observer),
                )?;
                Ok((report, verdicts))
            };
            let (report, verdicts) = grade()
                .inspect_err(|_| say(out, &no_verdict_line(&all_units)))
                .map_err(ExecuteFailure::UnlistedFiles)?;
            verify_verdicts = verdicts;
            direct = direct_mismatches(&report)?;
            asked_all = true;
            kept = Some(asked::kept_counts(&report)?);
            verify_cause_totals = Some(verify_causes(&report)?);
            verify_blame_totals = Some(verify_blame(&report)?);
            if has_residue
                && summary
                    .residue
                    .observers
                    .iter()
                    .any(|id| !verify_verdicts.get(id).is_some_and(VerifyVerdict::is_residue))
            {
                return Err(
                    "--iteration: tool judge verify report does not account for the migration's \
                     residue observers"
                        .to_owned()
                        .into(),
                );
            }
            if !has_residue && verify_verdicts.values().any(VerifyVerdict::is_residue) {
                return Err(
                    "--iteration: tool judge verify reported residue without any admitted \
                     migration site"
                        .to_owned()
                        .into(),
                );
            }
            say(
                out,
                &format!(
                    "step verify: skipped (audit={AUDIT_SKIPPED}; verify_source={VERIFY_SOURCE_TOOL_JUDGE}, round {verify_round}, {} unit(s))",
                    verify_verdicts.len()
                ),
            );
        } else {
            say(out, &format!("step verify: skipped (audit={AUDIT_SKIPPED})"));
        }
    } else if needs_verify && let Some(ov_hex) = &summary.overlay_id {
        let ov_id =
            Digest::from_hex(ov_hex).ok_or_else(|| format!("invalid overlay digest: {ov_hex}"))?;
        // Post-image readers can be affected even if the pre-image did not
        // mark them edited. Verify the whole selection for an admitted site.
        asked_all = plan.closed_world || has_residue || has_judge_sites;
        let verify_units =
            if asked_all { summary.units.iter().collect::<Vec<_>>() } else { judged_units.clone() };
        say(out, &format!("step verify: started ({} unit(s))", verify_units.len()));

        // Run `slip parse` into a clean verify-store (RuleTable::empty pre-image).
        let mut parse_args: Vec<OsString> =
            vec!["parse".into(), "--store".into(), verify_store_dir.clone().into()];
        if plan.closed_world {
            let store = Store::open(migrate_store_dir, Access::Shared)
                .map_err(|err| format!("cannot open migration store: {err}"))?;
            parse_args.extend(["--plan".into(), store.plan_path(&plan_id).into_os_string()]);
        } else {
            parse_args.extend(["--db".into(), database.into()]);
        }
        for p in owned {
            parse_args.extend(["--owned".into(), p.into()]);
        }
        for p in readonly {
            parse_args.extend(["--readonly".into(), p.into()]);
        }
        for p in rebuilt {
            parse_args.extend(["--rebuilt".into(), p.into()]);
        }
        for o in &opts.only {
            parse_args.extend(["--only".into(), o.into()]);
        }
        if let Some(j) = opts.jobs {
            parse_args.extend(["-j".into(), j.to_string().into()]);
        }
        let mut parse_cmd = Command::new(slip);
        parse_cmd.args(&parse_args);
        let p_out = run_verify_child(parse_cmd, "parse", opts.verify_timeout)?;
        if !matches!(p_out.status.code(), Some(0 | 1)) {
            let stderr = String::from_utf8_lossy(&p_out.stderr);
            return Err(format!("`slip parse` failed ({}): {}", p_out.status, stderr.trim()).into());
        }
        let verify_plan = parse_judge_plan(&p_out.stdout)?;
        if plan.closed_world && verify_plan != plan_id {
            return Err("verify did not load the closed-world migration plan".to_owned().into());
        }
        let parsed_plan = read_store_plan(&verify_store_dir, verify_plan, "verify")?;
        excluded_entries = excluded_entry_counts(&parsed_plan);
        let parse_selected =
            selected_observers(&parsed_plan, &opts.only).map(|obs| obs.id).collect();
        verify_rss = judged_run(
            &p_out,
            "parse",
            Phase::Map,
            verify_plan,
            0,
            &verify_store_dir,
            &parse_selected,
        )?
        .rss;

        // Copy overlay + post-image blobs from migrate-store into verify-store.
        let overlay = copy_overlay_between_stores(migrate_store_dir, &verify_store_dir, ov_id)?;

        // Run `slip verify --declared <decl> --overlay <ov_id> --report <rep.json>`.
        let verify_selection = work_dir.join("verify-observers");
        let mut selection = String::new();
        for unit in &verify_units {
            selection.push_str(&unit.observer);
            selection.push('\n');
        }
        fs::write(&verify_selection, selection)
            .map_err(|e| format!("cannot write verify selection: {e}"))?;
        let verify_selected =
            verify_units.iter().map(|unit| obs_by_id[&unit.observer].id).collect();
        let decl_bytes =
            fs::read(&decl_path).map_err(|error| format!("cannot read migration DECL: {error}"))?;
        let (declared, decl_id) = Declared::from_bytes_with_id(&decl_bytes)
            .map_err(|error| format!("invalid migration DECL: {error}"))?;
        let mut v_args: Vec<OsString> = vec![
            "verify".into(),
            "--plan".into(),
            verify_plan.to_string().into(),
            "--store".into(),
            verify_store_dir.clone().into(),
            "--declared".into(),
            decl_path.clone().into(),
            "--overlay".into(),
            ov_id.to_string().into(),
            "--findings".into(),
            "100000".into(),
            "--locate".into(),
            "16".into(),
            "--report".into(),
            verify_report_path.clone().into(),
            "--harness-selection".into(),
            verify_selection.into(),
        ];
        if let Some(j) = opts.jobs {
            v_args.extend(["-j".into(), j.to_string().into()]);
        }
        for verify_round in 1..=2 {
            let mut verify_cmd = Command::new(slip);
            verify_cmd
                .args(&v_args)
                .arg("--round")
                .arg(verify_round.to_string())
                .env("SLIP_HARNESS", "1");
            if verify_round == 2 {
                verify_cmd.arg("--strict-patterns");
            }
            let v_out = run_verify_child(verify_cmd, "verify", opts.verify_timeout)?;
            if !matches!(v_out.status.code(), Some(0 | 1 | 4)) {
                let stderr = String::from_utf8_lossy(&v_out.stderr);
                return Err(
                    format!("`slip verify` failed ({}): {}", v_out.status, stderr.trim()).into()
                );
            }
            let checked_verify = judged_run(
                &v_out,
                "verify",
                Phase::Verify,
                verify_plan,
                verify_round,
                &verify_store_dir,
                &verify_selected,
            )?;
            verify_rss = verify_rss.across(checked_verify.rss);
            let shards = VerifyShards {
                store: &verify_store_dir,
                plan: verify_plan,
                round: verify_round,
                last: checked_verify.shards,
            };
            let grade = || -> Result<_, String> {
                let report_bytes = fs::read(&verify_report_path)
                    .map_err(|error| format!("cannot read slip verify report: {error}"))?;
                let report = json::parse(&report_bytes)
                    .map_err(|e| format!("malformed slip verify report: {e}"))?;
                check_report_scope(&report, &overlay, &declared)?;
                let verdicts = parse_verify_verdicts(
                    &report,
                    &verify_units,
                    verify_plan,
                    verify_round,
                    ov_id,
                    &|observer| shards.accepted_sites(observer),
                )?;
                check_verify_report_binding(
                    &report,
                    &checked_verify.reported_path,
                    decl_id,
                    parsed_plan.observers.len() as u64,
                )?;
                if verify_status(&report) != v_out.status.code() {
                    return Err("slip verify report disagrees with process status".to_owned());
                }
                Ok((report, verdicts))
            };
            let (report, verdicts) =
                grade().inspect_err(|_| say(out, &no_verdict_line(&verify_units)))?;
            verify_verdicts = verdicts;
            direct = direct_mismatches(&report)?;
            if verify_round == 1
                && has_judge_sites
                && plan.closed_world
                && verify_verdicts.values().any(|v| {
                    matches!(v, VerifyVerdict::Indeterminate { cause }
                        if cause.split(',').any(|r| r == "open_world_evidence_missing"))
                })
            {
                // Recompute independent evidence from the same image, without
                // carrying any claim from the failed closed-world premise.
                verify_verdicts.clear();
                continue;
            }
            kept = Some(asked::kept_counts(&report)?);
            verify_cause_totals = Some(verify_causes(&report)?);
            verify_blame_totals = Some(verify_blame(&report)?);
            break;
        }
        if has_residue
            && summary
                .residue
                .observers
                .iter()
                .any(|id| !verify_verdicts.get(id).is_some_and(VerifyVerdict::is_residue))
        {
            return Err(
                "slip verify report does not account for the migration's residue observers"
                    .to_owned()
                    .into(),
            );
        }
        if !has_residue && verify_verdicts.values().any(VerifyVerdict::is_residue) {
            return Err("slip verify reported residue without any admitted migration site"
                .to_owned()
                .into());
        }
        say(out, &format!("step verify: done ({} unit(s))", verify_verdicts.len()));
    }
    let verify_wall_ns = elapsed_ns(verify_start);

    // ----- Step 3: mutually exclusive per-TU classification ------------------
    let prefixes = corpus_prefixes(layout);
    let mut unit_results: Vec<UnitResult> = Vec::with_capacity(summary.units.len());
    // Units whose final image both judges decided (WP-295, conv-plan-2 §2: a report
    // says "wrong 0 of <judged> judged"): clang returned a verdict and verify accepted
    // or rejected. A verify-indeterminate unit is not judged.
    let mut judged = 0u64;
    // Units clang judged and verify accepted only by outcome (WP-342): counted
    // apart from `judged`, never summed with it; `wrong` is over both.
    let mut judged_by_outcome = 0u64;
    let mut clang_failed = 0u64;
    // A residue observer is unverified before either judge's grade is used.
    // The ordinary sound-plan checks still apply to all other observers.
    let sound_plan = matches!(summary.plan_state.as_str(), "complete" | "partial" | "residue");
    let summary_residue = VerifyVerdict::UnverifiedResidue { independent: None };
    // The report withholds every acceptance when the run as a whole failed.
    let withheld = VerifyVerdict::Indeterminate { cause: "verify_report".to_owned() };
    // The unedited units that verify did not accept, those it rejects by a
    // finding of its own first (WP-562).
    let mut unaccepted: Vec<(bool, String)> = Vec::new();
    for u in &summary.units {
        let verify = verify_verdicts.get(&u.observer).or_else(|| {
            if summary.residue.observers.contains(&u.observer) {
                Some(&summary_residue)
            } else {
                (asked_all && !needs_judges(u.edited, &u.round0_status)).then_some(&withheld)
            }
        });
        let ev = UnitEvidence {
            edited: u.edited,
            final_map_failed: u.final_map_failed,
            frozen: u.frozen,
            frozen_map_cause: members(&u.round_evidence)
                .and_then(|rounds| rounds.iter().find_map(|r| get_str(r, "map_failure"))),
            round0_status: &u.round0_status,
            refusal_reasons: if u.edited { &u.final_refusal_reasons } else { &u.refusal_reasons },
            clang: clang_verdicts.get(&u.observer),
            verify,
        };
        if ev.clang.is_some()
            && matches!(
                ev.verify,
                Some(
                    VerifyVerdict::Accepted
                        | VerifyVerdict::Rejected { .. }
                        | VerifyVerdict::OwnershipPending
                        | VerifyVerdict::UndecidedPending { .. }
                )
            )
        {
            judged += 1;
        }
        if ev.clang.is_some() && matches!(ev.verify, Some(VerifyVerdict::AcceptedByOutcome { .. }))
        {
            judged_by_outcome += 1;
        }
        let (outcome, cause) = if opts.plan_only
            && !ev.verify.is_some_and(VerifyVerdict::is_residue)
            && needs_judges(u.edited, &u.round0_status)
        {
            (UnitOutcome::Unjudged, None)
        } else {
            classify_unit(&ev)
        };
        if matches!(ev.clang, Some(ClangVerdict::Rejected { .. })) {
            clang_failed += 1;
            if sound_plan && outcome == UnitOutcome::Refused {
                return Err(format!(
                    "a {} plan classified clang-rejected {} as refused",
                    summary.plan_state, u.main_path
                )
                .into());
            }
        }
        let cause = cause.map(|c| strip_prefixes(&c, &prefixes));
        let main = strip_prefixes(&u.main_path, &prefixes);
        if !u.edited
            && let Some((grade, why)) = ev.verify.and_then(VerifyVerdict::not_accepted)
        {
            let stops = direct.get(&u.observer);
            let why = strip_prefixes(stops.map_or(why, String::as_str), &prefixes);
            let row = format!("{main}: {grade} ({why}), counted as {}", outcome.name());
            unaccepted.push((stops.is_none(), row));
        }
        unit_results.push(UnitResult { observer: u.observer.clone(), main, outcome, cause });
    }
    unit_results.sort_by(|a, b| a.main.cmp(&b.main).then_with(|| a.observer.cmp(&b.observer)));

    let totals = tally_outcomes(&unit_results)?;

    // Print `WRONG` FIRST whenever `wrong > 0` (`docs/wp/WP-272.md` Scope 2).
    if totals.wrong > 0 {
        say(
            out,
            &format!(
                "WRONG: {} unit(s) accepted by verify but rejected by clang (MUST be 0):",
                totals.wrong
            ),
        );
    }
    for u in unit_results.iter().filter(|u| u.outcome == UnitOutcome::Wrong).take(20) {
        let detail = u.cause.as_deref().unwrap_or("clang rejected");
        match detail.strip_prefix(WRONG_BY_OUTCOME) {
            Some(d) => say(out, &format!("  WRONG (verified-by-outcome) {}: {d}", u.main)),
            None => say(out, &format!("  WRONG {}: {detail}", u.main)),
        }
    }
    let wrong_by_outcome = wrong_by_outcome(&unit_results);
    say(out, &format!("BROKEN: {} unit(s)", totals.broken));
    for u in unit_results.iter().filter(|u| u.outcome == UnitOutcome::Broken).take(20) {
        let detail = u.cause.as_deref().unwrap_or("");
        say(out, &format!("  BROKEN {}: {detail}", u.main));
    }
    unaccepted.sort();
    if !unaccepted.is_empty() {
        let n = unaccepted.len();
        say(out, &format!("NOT ACCEPTED: verify does not accept {n} unit(s) that are not edited:"));
    }
    for (_, row) in &unaccepted {
        say(out, &format!("  NOT ACCEPTED {row}"));
    }
    let assumptions_status = assumptions_status_text(summary.assumptions.as_ref());
    let mut outcomes_line = format!(
        "outcomes (total={}): moved={} wrong={} broken={} frozen={} verified={} verified_by_outcome={} \
         refused={} verify_rejected={} clang_rejected={} unchanged={} unchanged_ownership={} \
         unchanged_not_checked={} indeterminate={} \
         clang_failed={clang_failed} wrong_by_outcome={wrong_by_outcome} unobserved={} unread_headers={} {}{judge_label}",
        totals.total,
        summary.pins.moved_text(),
        totals.wrong,
        totals.broken,
        totals.frozen,
        totals.verified,
        totals.verified_by_outcome,
        totals.refused,
        totals.verify_rejected,
        totals.clang_rejected,
        totals.unchanged,
        totals.unchanged_ownership,
        totals.unchanged_not_checked,
        totals.indeterminate,
        summary.unobserved_files.len(),
        summary.unread_owned_headers.len(),
        premise_text(opts.closed_world, Some(selection)),
    );
    if let Some(tag) = &assumptions_status {
        outcomes_line.push(' ');
        outcomes_line.push_str(tag);
    }
    if let Some(reuse) = survey_reuse {
        let _ = write!(
            outcomes_line,
            " survey_reused={} survey_recomputed={}",
            reuse.reused, reuse.recomputed
        );
    }
    if opts.iteration {
        let _ = write!(
            outcomes_line,
            " verify_source={VERIFY_SOURCE_TOOL_JUDGE} audit={AUDIT_SKIPPED} met=false"
        );
    }
    say(out, &outcomes_line);
    let stops: Vec<_> =
        unaccepted.iter().filter(|(open, _)| !open).map(|(_, row)| row.as_str()).collect();
    if !stops.is_empty() {
        return Err(format!(
            "verify rejects {} unit(s) that read no changed file, so the set of affected units \
             or verify is wrong: {}",
            stops.len(),
            stops.join("; ")
        )
        .into());
    }
    if let Some(rows) =
        summary.assumptions.as_ref().and_then(|a| a.get("excluded")).and_then(members)
    {
        for row in rows {
            if let (Some(path), Some(class)) = (get_str(row, "path"), get_str(row, "class")) {
                let complete =
                    if matches!(class, "clear" | "touches_run") { " (complete)" } else { "" };
                say(out, &format!("  excluded {path}: {class}{complete}"));
            }
        }
    }
    if totals.unjudged > 0 {
        say(out, &format!("unjudged={} (plan only: no judge ran)", totals.unjudged));
    }
    if let Some(c) = &verify_cause_totals {
        for line in verify_causes_lines(c) {
            say(out, &line);
        }
    }
    if let Some(b) = &verify_blame_totals {
        for line in verify_blame_lines(b) {
            say(out, &line);
        }
    }
    let residue_fields = if let Some(budget) = opts.residue_budget.filter(|&n| n > 0) {
        say(
            out,
            &format!(
                "residue: {} site(s) of budget {}, {} unverified observer(s)",
                summary.residue.sites.len(),
                budget,
                totals.unverified,
            ),
        );
        for site in &summary.residue.sites {
            say(
                out,
                &format!(
                    "  {}:{}..{} ({})",
                    strip_prefixes(&site.path, &prefixes),
                    site.lo,
                    site.hi,
                    site.reasons.join(", "),
                ),
            );
        }
        vec![
            ("residue_budget", u64_val(budget)),
            ("residue_count", u64_val(summary.residue.sites.len() as u64)),
            (
                "residue",
                Value::Array(
                    summary.residue.sites.iter().map(|site| site.json(&prefixes)).collect(),
                ),
            ),
        ]
    } else {
        Vec::new()
    };

    // ----- Step 4: write last-run JSON & append history JSONL ----------------
    let total_wall_ns = elapsed_ns(total_start);
    let rss = summary
        .survey
        .rss
        .across(summary.plan.rss)
        .across(summary.coordinator.rss)
        .across(clang_rss)
        .across(verify_rss);

    let causes = collect_causes(&unit_results);
    let top_causes = build_top_causes(&causes, TOP_CAUSES_LIMIT);

    let summary_by_id: BTreeMap<_, _> =
        summary.units.iter().map(|unit| (unit.observer.as_str(), unit)).collect();
    // A run stopped by `max_rounds` did not reach its fixed point: a measurement, not
    // a result (WP-295, conv-plan-2 §2).
    let broken_plan = sound_plan && totals.broken > 0;
    let vacuous = witnesses.as_ref().is_some_and(|w| w.iter().any(|r| !r.ok()));
    let status = if fold_failed || totals.wrong > 0 || broken_plan {
        "error"
    } else if vacuous {
        // A witness did not end on its side: the run proved less than the target
        // asks (§6.6.2). Never `wrong`, which is verify's and clang's alone.
        "vacuous"
    } else if summary.stop_reason == "max_rounds" {
        "unfinished"
    } else {
        "ok"
    };

    let mut result_doc = obj(vec![
        ("corpus", Value::Str(c.name.clone())),
        ("commit", Value::Str(commit.to_owned())),
        ("kiln_pin", Value::Str(kiln_pin.to_owned())),
        ("slip_digest", Value::Str(slip_digest.to_owned())),
        ("from", Value::Str(opts.from.clone())),
        ("to", Value::Str(opts.to.clone())),
        ("selection", selection.clone()),
        ("status", Value::Str(status.to_owned())),
        ("blocked_by_fold", u64_val(if fold_failed { totals.total } else { 0 })),
        ("rounds_run", u64_val(summary.rounds_run)),
        ("stop_reason", Value::Str(summary.stop_reason.clone())),
        ("plan_state", Value::Str(summary.plan_state.clone())),
        ("clang_failed", u64_val(clang_failed)),
        ("s8_units", u64_val(summary.s8_units)),
        ("line_directives", summary.line_directives.map_or(Value::Null, u64_val)),
        ("line_shifting_edits", summary.line_shifting_edits.map_or(Value::Null, u64_val)),
        ("paired_routes", summary.paired_routes.map_or(Value::Null, u64_val)),
        ("frozen_observers", relative_json(&summary.frozen_observers, &prefixes)),
        (
            "ft1_unbound_pattern_fallback",
            summary.ft1_unbound_pattern_fallback.map_or(Value::Null, u64_val),
        ),
        ("rounds", relative_json(&summary.rounds_raw, &prefixes)),
        ("totals", totals_json(&totals)),
        ("wrong_by_outcome", u64_val(wrong_by_outcome)),
        ("policy", policy.as_ref().map_or(Value::Null, |(p, _)| p.clone())),
        ("witnesses", witnesses.as_deref().map_or(Value::Null, asked::witnesses_json)),
        ("kept", kept.as_ref().map_or(Value::Null, asked::kept_json)),
        ("verify_causes", verify_cause_totals.as_ref().map_or(Value::Null, verify_causes_json)),
        ("verify_blame", verify_blame_totals.as_ref().map_or(Value::Null, verify_blame_json)),
        ("moved_pct", summary.pins.moved_pct().map_or(Value::Null, Value::Float)),
        (
            "unobserved_files",
            relative_json(
                &Value::Array(summary.unobserved_files.iter().cloned().map(Value::Str).collect()),
                &prefixes,
            ),
        ),
        ("unobserved_count", u64_val(summary.unobserved_files.len() as u64)),
        (
            "unread_owned_headers",
            relative_json(
                &Value::Array(
                    summary.unread_owned_headers.iter().cloned().map(Value::Str).collect(),
                ),
                &prefixes,
            ),
        ),
        ("unread_owned_headers_count", u64_val(summary.unread_owned_headers.len() as u64)),
        ("stayer_census", summary.pins.stayer_census.clone()),
        (
            "assumptions",
            summary.assumptions.as_ref().map_or(Value::Null, |a| relative_json(a, &prefixes)),
        ),
        (
            "excluded_entries",
            obj(excluded_entries.into_iter().map(|(cause, n)| (cause, u64_val(n))).collect()),
        ),
        ("causes", causes_json(&causes)),
        (
            "phases",
            obj(vec![
                ("survey", phase_json(summary.survey.wall_ns, summary.survey.rss)),
                ("plan", phase_json(summary.plan.wall_ns, summary.plan.rss)),
                ("apply", phase_json(summary.apply.wall_ns, summary.apply.rss)),
                ("coordinator", phase_json(summary.coordinator.wall_ns, summary.coordinator.rss)),
                ("clang", phase_json(clang_wall_ns, clang_rss)),
                ("verify", phase_json(verify_wall_ns, verify_rss)),
            ]),
        ),
        ("wall_ns", u64_val(total_wall_ns)),
        ("peak_rss", u64_val(rss.max)),
        ("peak_rss_max", u64_val(rss.max)),
        ("peak_rss_sum", u64_val(rss.sum)),
        (
            "units",
            Value::Array(
                unit_results
                    .iter()
                    .map(|u| {
                        let evidence = summary_by_id[u.observer.as_str()];
                        let mut fields = vec![
                            ("observer", Value::Str(u.observer.clone())),
                            ("round_evidence", relative_json(&evidence.round_evidence, &prefixes)),
                            ("final_map_failed", Value::Bool(evidence.final_map_failed)),
                            ("frozen", Value::Bool(evidence.frozen)),
                            (
                                "final_refusal_reasons",
                                relative_json(
                                    &Value::Array(
                                        evidence
                                            .final_refusal_reasons
                                            .iter()
                                            .cloned()
                                            .map(Value::Str)
                                            .collect(),
                                    ),
                                    &prefixes,
                                ),
                            ),
                            (
                                "survey_digest_indeterminate",
                                evidence.survey_digest_indeterminate.clone(),
                            ),
                            ("main", Value::Str(u.main.clone())),
                            ("outcome", Value::Str(u.outcome.name().to_owned())),
                            (
                                "cause",
                                u.cause.as_ref().map_or(Value::Null, |s| Value::Str(s.clone())),
                            ),
                        ];
                        if u.outcome == UnitOutcome::Unverified
                            && let Some(ClangVerdict::Rejected { detail }) =
                                clang_verdicts.get(&u.observer)
                        {
                            fields.push((
                                "clang_rejection",
                                Value::Str(strip_prefixes(&clang_detail(detail), &prefixes)),
                            ));
                        }
                        if let Some(VerifyVerdict::UnverifiedResidue { independent: Some(v) }) =
                            verify_verdicts.get(&u.observer)
                        {
                            fields.push((
                                "verify_independent",
                                obj(vec![
                                    ("state", Value::Str(v.state.clone())),
                                    ("message", Value::Str(strip_prefixes(&v.message, &prefixes))),
                                    ("findings", u64_val(v.findings)),
                                    ("indeterminate", u64_val(v.indeterminate)),
                                ]),
                            ));
                        }
                        obj(fields)
                    })
                    .collect(),
            ),
        ),
    ]);

    if let (Some(t), Value::Object(fields)) = (target, &mut result_doc) {
        fields.insert(0, ("target".to_owned(), Value::Str(t.name.clone())));
        if opts.plan_only {
            fields.push(("plan_only".to_owned(), Value::Bool(true)));
        }
        fields.extend(t.result_fields.iter().map(|(k, v)| ((*k).to_owned(), v.clone())));
    }
    if let Value::Object(fields) = &mut result_doc {
        if let Some(written) = summary.pins.stayer_census.get("written_declarations") {
            fields.push(("written_declarations".to_owned(), written.clone()));
        }
        fields.extend(aliases.iter().map(|(k, v)| ((*k).to_owned(), v.clone())));
        fields.extend(judge_fields(opts, used).into_iter().map(|(k, v)| (k.to_owned(), v)));
        fields.extend(residue_fields.iter().map(|(key, value)| ((*key).to_owned(), value.clone())));
        if let Some(reuse) = survey_reuse {
            fields.push((
                "survey_reuse".to_owned(),
                obj(vec![
                    ("reused", u64_val(reuse.reused)),
                    ("recomputed", u64_val(reuse.recomputed)),
                ]),
            ));
        }
        if opts.iteration {
            fields.push(("audit".to_owned(), Value::Str(AUDIT_SKIPPED.to_owned())));
            fields.push((
                "verify_source".to_owned(),
                Value::Str(VERIFY_SOURCE_TOOL_JUDGE.to_owned()),
            ));
            fields.push(("met".to_owned(), Value::Bool(false)));
        }
    }
    if let Some(parent) = res_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let res_text = json::write_pretty(&result_doc)
        .map_err(|e| format!("cannot serialize result json: {e}"))?;
    write_file_atomic(res_path, res_text.as_bytes())?;
    say(out, &format!("result {}", res_path.strip_prefix(repo).unwrap_or(res_path).display()));
    if let (Some(n), Some(e)) = (summary.line_directives, summary.line_shifting_edits) {
        say(out, &format!("lines: {n} #line written by apply, {e} line-shifting edit(s)"));
    }

    let mut history = vec![
        ("rounds", u64_val(summary.rounds_run)),
        ("stop_reason", Value::Str(summary.stop_reason)),
        ("plan_state", Value::Str(summary.plan_state)),
        ("clang_failed", u64_val(clang_failed)),
        ("s8_units", u64_val(summary.s8_units)),
        ("line_directives", summary.line_directives.map_or(Value::Null, u64_val)),
        ("line_shifting_edits", summary.line_shifting_edits.map_or(Value::Null, u64_val)),
        (
            "ft1_unbound_pattern_fallback",
            summary.ft1_unbound_pattern_fallback.map_or(Value::Null, u64_val),
        ),
        ("status", Value::Str(status.to_owned())),
        ("blocked_by_fold", u64_val(if fold_failed { totals.total } else { 0 })),
        ("totals", totals_json(&totals)),
        ("judged", u64_val(judged)),
        ("judged_by_outcome", u64_val(judged_by_outcome)),
        ("wrong_by_outcome", u64_val(wrong_by_outcome)),
        ("top_causes", top_causes_json(&top_causes)),
        ("wall_ns", u64_val(total_wall_ns)),
        ("peak_rss", u64_val(rss.max)),
        ("peak_rss_max", u64_val(rss.max)),
        ("peak_rss_sum", u64_val(rss.sum)),
        ("unobserved_count", u64_val(summary.unobserved_files.len() as u64)),
        ("unread_owned_headers_count", u64_val(summary.unread_owned_headers.len() as u64)),
    ];
    history.extend(judge_fields(opts, used));
    history.extend(aliases);
    history.extend(residue_fields);
    history.extend(summary.pins.fields());
    if let Some(written) = summary.pins.stayer_census.get("written_declarations") {
        history.push(("written_declarations", written.clone()));
    }
    history.extend(asked_fields(
        policy.as_ref().map(|(_, c)| *c),
        witnesses.as_deref(),
        kept.as_ref(),
    ));
    if let Some(c) = &verify_cause_totals {
        history.push(("verify_causes", verify_causes_json(c)));
    }
    if let Some(b) = &verify_blame_totals {
        history.push(("verify_blame", verify_blame_json(b)));
    }
    if let Some(tag) = assumptions_status {
        history.push(("assumptions_status", Value::Str(tag)));
    }
    if let Some(reuse) = survey_reuse {
        history.push(("survey_reused", u64_val(reuse.reused)));
        history.push(("survey_recomputed", u64_val(reuse.recomputed)));
    }
    if opts.iteration {
        history.push(("audit", Value::Str(AUDIT_SKIPPED.to_owned())));
        history.push(("verify_source", Value::Str(VERIFY_SOURCE_TOOL_JUDGE.to_owned())));
        history.push(("met", Value::Bool(false)));
    }

    let iter_suffix = if opts.iteration {
        format!(" (audit={AUDIT_SKIPPED} verify_source={VERIFY_SOURCE_TOOL_JUDGE} met=false)")
    } else {
        String::new()
    };
    if fold_failed {
        say(out, &format!("corpus migrate: FAILED (fold_error){iter_suffix}"));
    } else if totals.wrong > 0 {
        say(out, &format!("corpus migrate: FAILED (wrong={}){iter_suffix}", totals.wrong));
    } else if broken_plan {
        say(out, &format!("corpus migrate: FAILED (broken={}){iter_suffix}", totals.broken));
    } else if vacuous {
        say(
            out,
            &format!(
                "corpus migrate: FAILED (vacuous: a witness did not end on its side){iter_suffix}"
            ),
        );
    } else if status == "unfinished" {
        say(out, &format!("corpus migrate: unfinished (max_rounds; not a result){iter_suffix}"));
    } else {
        say(out, &format!("corpus migrate: ok{iter_suffix}"));
    }
    Ok((!matches!(status, "error" | "vacuous"), history))
}

/// One line of the verify report's `causes` table (`spec/verify.md` §7.1,
/// WP-279): a cause (`None`: groups no shard names a cause for), its
/// groups, observers and groups with `pre` equal to `post`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CauseTotal {
    pub cause: Option<String>,
    pub groups: u64,
    pub observers: u64,
    pub pre_equals_post: u64,
}

/// One line of the verify report's `not_waived` (`spec/verify.md` §7.1,
/// WP-279).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotWaivedTotal {
    pub rule: String,
    pub cause: String,
    pub kind: String,
    pub observers: u64,
    pub keys: u64,
}

/// What a corpus run prints of the verify report's causes (WP-279).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerifyCauses {
    pub causes: Vec<CauseTotal>,
    pub not_waived: Vec<NotWaivedTotal>,
}

/// The verify report's `causes` and `not_waived` (`spec/verify.md` §7.1,
/// WP-279), each empty when the report has none.
///
/// # Errors
///
/// A member that is not the shape §7.1 gives.
pub fn verify_causes(report: &Value) -> Result<VerifyCauses, String> {
    let rows = |name: &str| -> Result<&[Value], String> {
        match get_field(report, name) {
            None => Ok(&[]),
            Some(v) => members(v).ok_or_else(|| format!("verify report `{name}` is not an array")),
        }
    };
    let num = |row: &Value, name: &str, k: &str| {
        get_u64(row, k).ok_or_else(|| format!("verify report `{name}` row without `{k}`"))
    };
    let text = |row: &Value, name: &str, k: &str| {
        get_str(row, k)
            .map(str::to_owned)
            .ok_or_else(|| format!("verify report `{name}` row without `{k}`"))
    };
    let mut out = VerifyCauses::default();
    for row in rows("causes")? {
        let cause = match get_field(row, "cause") {
            Some(Value::Null) => None,
            _ => Some(text(row, "causes", "cause")?),
        };
        out.causes.push(CauseTotal {
            cause,
            groups: num(row, "causes", "groups")?,
            observers: num(row, "causes", "observers")?,
            pre_equals_post: num(row, "causes", "pre_equals_post")?,
        });
    }
    for row in rows("not_waived")? {
        out.not_waived.push(NotWaivedTotal {
            rule: text(row, "not_waived", "rule")?,
            cause: text(row, "not_waived", "cause")?,
            kind: text(row, "not_waived", "kind")?,
            observers: num(row, "not_waived", "observers")?,
            keys: num(row, "not_waived", "keys")?,
        });
    }
    Ok(out)
}

/// The result's and history's `verify_causes` object (WP-279).
pub fn verify_causes_json(c: &VerifyCauses) -> Value {
    let causes = c
        .causes
        .iter()
        .map(|t| {
            Value::Object(vec![
                ("cause".to_owned(), t.cause.clone().map_or(Value::Null, Value::Str)),
                ("groups".to_owned(), u64_val(t.groups)),
                ("observers".to_owned(), u64_val(t.observers)),
                ("pre_equals_post".to_owned(), u64_val(t.pre_equals_post)),
            ])
        })
        .collect();
    let not_waived = c
        .not_waived
        .iter()
        .map(|t| {
            Value::Object(vec![
                ("rule".to_owned(), Value::Str(t.rule.clone())),
                ("cause".to_owned(), Value::Str(t.cause.clone())),
                ("kind".to_owned(), Value::Str(t.kind.clone())),
                ("observers".to_owned(), u64_val(t.observers)),
                ("keys".to_owned(), u64_val(t.keys)),
            ])
        })
        .collect();
    Value::Object(vec![
        ("causes".to_owned(), Value::Array(causes)),
        ("not_waived".to_owned(), Value::Array(not_waived)),
    ])
}

/// The corpus line's per-cause totals (WP-279): one line for the causes
/// of the indeterminate groups, `<cause>=<groups>/<observers>/<pre_equals_post>`
/// in the report's order (`-` for groups no shard names a cause for), and
/// one for what the tier did not waive, `<rule> <cause> <kind>=<observers>/<keys>`;
/// each only when not empty.
pub fn verify_causes_lines(c: &VerifyCauses) -> Vec<String> {
    let mut lines = Vec::new();
    if !c.causes.is_empty() {
        let parts: Vec<String> = c
            .causes
            .iter()
            .map(|t| {
                let cause = t.cause.as_deref().unwrap_or("-");
                format!("{cause}={}/{}/{}", t.groups, t.observers, t.pre_equals_post)
            })
            .collect();
        lines.push(format!(
            "verify causes (groups/observers/pre_equals_post): {}",
            parts.join("; ")
        ));
    }
    if !c.not_waived.is_empty() {
        let parts: Vec<String> = c
            .not_waived
            .iter()
            .map(|t| format!("{} {} {}={}/{}", t.rule, t.cause, t.kind, t.observers, t.keys))
            .collect();
        lines.push(format!("verify not_waived (observers/keys): {}", parts.join("; ")));
    }
    lines
}

/// One line of the verify report's `classes` table (`spec/verify.md`
/// §7.1, WP-287): a class of determinate findings, its observers and
/// findings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassTotal {
    pub class: String,
    pub observers: u64,
    pub keys: u64,
}

/// One line of the verify report's `overlay_read` table (`spec/verify.md`
/// §7.1, WP-287): a state, its observers that read a file of the overlay
/// and those that did not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayReadTotal {
    pub state: String,
    pub read: u64,
    pub not_read: u64,
}

/// What a corpus run prints of the verify report's blame (WP-287).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerifyBlame {
    pub classes: Vec<ClassTotal>,
    pub overlay_read: Vec<OverlayReadTotal>,
}

/// The verify report's `classes` and `overlay_read` (`spec/verify.md`
/// §7.1, WP-287), each empty when the report has none.
///
/// # Errors
///
/// A member that is not the shape §7.1 gives.
pub fn verify_blame(report: &Value) -> Result<VerifyBlame, String> {
    let rows = |name: &str| -> Result<&[Value], String> {
        match get_field(report, name) {
            None => Ok(&[]),
            Some(v) => members(v).ok_or_else(|| format!("verify report `{name}` is not an array")),
        }
    };
    let num = |row: &Value, name: &str, k: &str| {
        get_u64(row, k).ok_or_else(|| format!("verify report `{name}` row without `{k}`"))
    };
    let text = |row: &Value, name: &str, k: &str| {
        get_str(row, k)
            .map(str::to_owned)
            .ok_or_else(|| format!("verify report `{name}` row without `{k}`"))
    };
    let mut out = VerifyBlame::default();
    for row in rows("classes")? {
        out.classes.push(ClassTotal {
            class: text(row, "classes", "class")?,
            observers: num(row, "classes", "observers")?,
            keys: num(row, "classes", "keys")?,
        });
    }
    for row in rows("overlay_read")? {
        out.overlay_read.push(OverlayReadTotal {
            state: text(row, "overlay_read", "state")?,
            read: num(row, "overlay_read", "read")?,
            not_read: num(row, "overlay_read", "not_read")?,
        });
    }
    Ok(out)
}

/// The result's and history's `verify_blame` object (WP-287).
pub fn verify_blame_json(b: &VerifyBlame) -> Value {
    let classes = b
        .classes
        .iter()
        .map(|t| {
            Value::Object(vec![
                ("class".to_owned(), Value::Str(t.class.clone())),
                ("observers".to_owned(), u64_val(t.observers)),
                ("keys".to_owned(), u64_val(t.keys)),
            ])
        })
        .collect();
    let overlay_read = b
        .overlay_read
        .iter()
        .map(|t| {
            Value::Object(vec![
                ("state".to_owned(), Value::Str(t.state.clone())),
                ("read".to_owned(), u64_val(t.read)),
                ("not_read".to_owned(), u64_val(t.not_read)),
            ])
        })
        .collect();
    Value::Object(vec![
        ("classes".to_owned(), Value::Array(classes)),
        ("overlay_read".to_owned(), Value::Array(overlay_read)),
    ])
}

/// The corpus line's blame totals (WP-287): one line for the classes of
/// the determinate findings, `<class>=<observers>/<keys>` in the report's
/// order, and one for the overlay reads, `<state>=<read>/<not_read>` in
/// the order of the states; each only when not empty.
pub fn verify_blame_lines(b: &VerifyBlame) -> Vec<String> {
    let mut lines = Vec::new();
    if !b.classes.is_empty() {
        let parts: Vec<String> =
            b.classes.iter().map(|t| format!("{}={}/{}", t.class, t.observers, t.keys)).collect();
        lines.push(format!("verify classes (observers/keys): {}", parts.join("; ")));
    }
    if !b.overlay_read.is_empty() {
        let parts: Vec<String> = b
            .overlay_read
            .iter()
            .map(|t| format!("{}={}/{}", t.state, t.read, t.not_read))
            .collect();
        lines.push(format!("verify overlay_read (read/not_read): {}", parts.join("; ")));
    }
    lines
}

/// WP-466. Always read both counts from one census.
pub(super) fn movement(census: &Value) -> Option<(u64, u64)> {
    Some((get_u64(census, "movers")?, get_u64(census, "stayers")?))
}

/// WP-404: `moved %` with its counts, `32.3%(916/2840)`, or `-` with no units.
pub fn moved_text(movers: u64, stayers: u64) -> String {
    moved_pct(movers, stayers)
        .map_or_else(|| "-".to_owned(), |p| format!("{p:.1}%({movers}/{})", movers + stayers))
}

/// The history fields of §6.6.2: the policy entries asked and honoured, the
/// witnesses ok and failed, and verify's kept keys held, via and held by none.
/// A count the run has no source for (no fold, no verify report) is left out.
fn asked_fields(
    policy: Option<PolicyCounts>,
    witnesses: Option<&[WitnessResult]>,
    kept: Option<&KeptCounts>,
) -> RunFields {
    let mut f = Vec::new();
    if let Some(p) = policy {
        f.extend([
            ("policy_entries", u64_val(p.entries)),
            ("policy_honoured", u64_val(p.honoured)),
        ]);
    }
    // Only when the witnesses were checked: a run without witnesses, or whose fold
    // failed, writes none (the line's `-`).
    if let Some(w) = witnesses {
        let ok = w.iter().filter(|r| r.ok()).count() as u64;
        f.extend([
            ("witnesses_ok", u64_val(ok)),
            ("witnesses_failed", u64_val(w.len() as u64 - ok)),
        ]);
    }
    if let Some(k) = kept {
        f.extend([
            ("kept_held", u64_val(k.held)),
            ("kept_via", u64_val(k.via)),
            ("kept_held_0", u64_val(k.held_0.len() as u64)),
        ]);
    }
    f
}

/// Appends one compact JSON line to the convergence history file (`O_APPEND`,
/// never truncates or rewrites existing lines; `spec/harness.md` §6.6).
pub fn append_history_line(path: &Path, entry: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let mut line =
        json::write_compact(entry).map_err(|e| format!("cannot serialize history entry: {e}"))?;
    line.push('\n');
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("cannot open {} for append: {e}", path.display()))?;
    f.lock().map_err(|e| format!("cannot lock {}: {e}", path.display()))?;
    f.write_all(line.as_bytes()).map_err(|e| format!("cannot append to {}: {e}", path.display()))
}

// ---------------------------------------------------------------------------
// Work directory selection (supports read-only corpus directories!)

/// A run's tag, its work directory's name: `<from>-<to>-<pid>-<ns>`, `<ns>`
/// the wall clock in nanoseconds since the epoch, made strictly increasing
/// within the process. Process ids are reused, so the pid alone does not
/// make it unique (`spec/harness.md` §6.6).
fn run_tag(from: &str, to: &str, pid: u32) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
    let next = |last: u64| now.max(last.saturating_add(1));
    let last = LAST.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |l| Some(next(l)));
    format!("{}-{}-{pid}-{}", ns_slug(from), ns_slug(to), next(last.unwrap_or_else(|l| l)))
}

/// Creates a writable scratch directory for one migration run, locked
/// ([`slip_run::create_locked_dir`]) from its creation on. Prefers
/// `<layout.dir>/migrate/<tag>`; if `<layout.dir>` is read-only (e.g. a shared
/// read-only host corpus copy), falls back to `$CARGO_TARGET_DIR/tmp/corpus-migrate`
/// or `<repo>/target/tmp/corpus-migrate`.
fn make_work_dir(
    repo: &Path,
    layout: &Layout,
    corpus: &str,
    tag: &str,
    env: &Env,
) -> Result<(PathBuf, PathBuf), String> {
    let create = |parent: &Path| -> std::io::Result<PathBuf> {
        fs::create_dir_all(parent)?;
        let mut path = parent.join(tag);
        let mut suffix = 1_u64;
        loop {
            match slip_run::create_locked_dir(&path) {
                Ok(()) => return Ok(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    path = parent.join(format!("{tag}-{suffix}"));
                    suffix += 1;
                }
                Err(error) => return Err(error),
            }
        }
    };
    let primary_parent = layout.dir.join("migrate");
    if let Ok(primary) = create(&primary_parent) {
        return Ok((primary, primary_parent));
    }
    let fallback_root = env
        .target_dir
        .as_deref()
        .filter(|v| !v.is_empty())
        .map_or_else(|| repo.join("target"), PathBuf::from)
        .join("tmp")
        .join("corpus-migrate")
        .join(corpus);
    let fallback = create(&fallback_root)
        .map_err(|e| format!("cannot create work dir under {}: {e}", fallback_root.display()))?;
    Ok((fallback, fallback_root))
}

// ---------------------------------------------------------------------------
// Clang judge (D1 `oracles::clang_command` + identity check, matching §6.5 check 4)

struct ClangJob {
    observer: String,
    main: String,
    compiler: PathBuf,
    command: slip_model::Command,
}

#[derive(Default)]
struct ConcurrentRss {
    pids: BTreeSet<u32>,
    last: Option<Instant>,
    peak_sum: u64,
}

struct ClangSample<'a> {
    concurrent: &'a Mutex<ConcurrentRss>,
    pid: Option<u32>,
}

impl ClangSample<'_> {
    fn sample(&mut self, pid: u32) -> Sample {
        let observed = ProcSampler.sample(pid);
        let mut concurrent = self.concurrent.lock().unwrap_or_else(PoisonError::into_inner);
        let new = self.pid.replace(pid).is_none();
        if new {
            concurrent.pids.insert(pid);
        }
        let now = Instant::now();
        if new || concurrent.last.is_none_or(|last| now - last >= Duration::from_millis(10)) {
            let sum = concurrent.pids.iter().fold(0_u64, |sum, &other| {
                let rss = if other == pid { observed.rss } else { ProcSampler.sample(other).rss };
                sum.saturating_add(rss)
            });
            concurrent.last = Some(now);
            concurrent.peak_sum = concurrent.peak_sum.max(sum);
        }
        observed
    }
}

impl Drop for ClangSample<'_> {
    fn drop(&mut self) {
        if let Some(pid) = self.pid {
            self.concurrent.lock().unwrap_or_else(PoisonError::into_inner).pids.remove(&pid);
        }
    }
}

fn run_one_clang(
    job: &ClangJob,
    identified: &judge::Identified,
    vfs: &Path,
    tmp: &Path,
    concurrent: &Mutex<ConcurrentRss>,
) -> Result<(ClangVerdict, u64), String> {
    let mut args: Vec<OsString> =
        job.command.argv.iter().skip(1).map(|a| OsStr::from_bytes(a).to_owned()).collect();
    let dir = Path::new(OsStr::from_bytes(&job.command.directory));
    args.push(OsString::from("-ivfsoverlay"));
    args.push(vfs.as_os_str().to_owned());
    // Its own installation on standard error (`judge::Identified::check_run`).
    args.push(OsString::from(judge::VERBOSE));
    // D1 (`spec/harness.md` §6.6, Design 257r §2): `env_clear()`, `TMPDIR` only,
    // `--no-default-config` first, `-fsyntax-only`, `-fno-crash-diagnostics`,
    // absolute compiler path.
    let cmd = crate::transform::oracles::clang_command(&job.compiler, &args, dir, tmp, None);
    let mut sample = ClangSample { concurrent, pid: None };
    match run_sampled(cmd, Some(CLANG_TIMEOUT), |pid| sample.sample(pid)) {
        Ok(f) => {
            let err = String::from_utf8_lossy(&f.stderr);
            identified.check_run(&job.compiler, &err, &job.main)?;
            if rename::has_crash_text(&err) {
                return Err(format!(
                    "clang crashed on {} (exit {:?}): {}",
                    job.main,
                    f.status.code(),
                    judge::first_error_line(&err)
                ));
            }
            match f.status.code() {
                Some(0) => Ok((ClangVerdict::Accepted, f.peak_rss)),
                Some(1) => Ok((
                    ClangVerdict::Rejected { detail: judge::first_error_line(&err) },
                    f.peak_rss,
                )),
                Some(other) => Err(format!(
                    "clang abnormal exit {other} on {}: {}",
                    job.main,
                    judge::first_error_line(&err)
                )),
                None => Err(format!("clang killed by signal on {}", job.main)),
            }
        }
        Err(Bounded::TimedOut { .. }) => {
            Err(format!("clang timed out after {}s on {}", CLANG_TIMEOUT.as_secs(), job.main))
        }
        Err(Bounded::Spawn(e)) => Err(format!("cannot run {}: {e}", job.compiler.display())),
    }
}

fn run_clang_judge(
    jobs_list: &[ClangJob],
    identified: &judge::Identified,
    vfs: &Path,
    tmp: &Path,
    pool: &Pool,
    max_jobs: usize,
) -> Result<(BTreeMap<String, ClangVerdict>, RssPeaks), String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut out_map: BTreeMap<String, ClangVerdict> = BTreeMap::new();
    let mut first_err: Option<String> = None;
    let mut peak_rss = 0;
    let concurrent = Mutex::new(ConcurrentRss::default());
    std::thread::scope(|s| {
        for _ in 0..max_jobs.min(jobs_list.len()) {
            let (tx, next, concurrent) = (tx.clone(), &next, &concurrent);
            s.spawn(move || {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(job) = jobs_list.get(i) else { break };
                    let token = pool.acquire();
                    let r = run_one_clang(job, identified, vfs, tmp, concurrent);
                    drop(token);
                    if tx.send((job.observer.clone(), r)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for (obs, r) in rx {
            match r {
                Ok((verdict, peak)) => {
                    out_map.insert(obs, verdict);
                    peak_rss = peak_rss.max(peak);
                }
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
    });
    if let Some(e) = first_err {
        return Err(e);
    }
    let concurrent = concurrent.into_inner().unwrap_or_else(PoisonError::into_inner);
    Ok((out_map, RssPeaks::new(peak_rss, concurrent.peak_sum)))
}

// ---------------------------------------------------------------------------
// Verify overlay copy + report parser

fn read_store_plan(store_dir: &Path, id: Digest, name: &str) -> Result<Plan, String> {
    let store = Store::open(store_dir, Access::Shared)
        .map_err(|error| format!("cannot open {name} store: {error}"))?;
    let bytes = store
        .read_plan(&id)
        .map_err(|error| format!("cannot read plan {id}: {error}"))?
        .ok_or_else(|| format!("plan {id} missing from {name} store"))?;
    Plan::from_bytes(&bytes).map_err(|error| format!("invalid plan {id}: {error}"))
}

fn excluded_entry_counts(plan: &Plan) -> BTreeMap<&'static str, u64> {
    let mut counts = BTreeMap::new();
    for exclusion in &plan.excluded {
        *counts.entry(exclusion.reason.name()).or_default() += 1;
    }
    counts
}

fn selected_observers<'a>(
    plan: &'a Plan,
    only: &'a [String],
) -> impl Iterator<Item = &'a Observer> {
    plan.observers.iter().filter(move |obs| {
        only.is_empty()
            || only.iter().any(|pattern| {
                pattern.is_empty()
                    || obs.main.path.windows(pattern.len()).any(|part| part == pattern.as_bytes())
            })
    })
}

fn copy_overlay_between_stores(
    src_dir: &Path,
    dst_dir: &Path,
    ov_id: Digest,
) -> Result<Overlay, String> {
    let src = Store::open(src_dir, Access::Shared)
        .map_err(|e| format!("cannot open {}: {e}", src_dir.display()))?;
    let ov_bytes = src
        .read_object(Object::Overlay, &ov_id)
        .map_err(|e| format!("cannot read overlay {ov_id}: {e}"))?
        .ok_or_else(|| format!("overlay {ov_id} missing from migrate store"))?;
    let overlay =
        Overlay::from_bytes(&ov_bytes).map_err(|e| format!("invalid overlay {ov_id}: {e}"))?;
    let dst = Store::open(dst_dir, Access::Exclusive)
        .map_err(|e| format!("cannot open {}: {e}", dst_dir.display()))?;
    for f in &overlay.files {
        if !dst.blob_path(&f.post.content).is_file() {
            let blob = src
                .read_blob(&f.post.content)
                .map_err(|e| format!("cannot read blob {}: {e}", f.post.content))?
                .ok_or_else(|| format!("blob {} missing from migrate store", f.post.content))?;
            dst.publish_blob(&blob)
                .map_err(|e| format!("cannot publish blob {}: {e}", f.post.content))?;
        }
    }
    dst.publish_object(Object::Overlay, &ov_bytes)
        .map_err(|e| format!("cannot publish overlay {ov_id}: {e}"))?;
    Ok(overlay)
}

fn verify_status(report: &Value) -> Option<i32> {
    match get_str(report, "verdict")? {
        "verified" => Some(0),
        "not_verified" => Some(1),
        "incomplete" => Some(4),
        _ => None,
    }
}

/// The last round's `fold_error_detail` (WP-378): the fold error's own text,
/// which names its cause, where the round's `fold_error` is only its kind.
pub fn fold_error_detail(rounds: &Value) -> Option<&str> {
    match get_field(members(rounds)?.last()?, "fold_error_detail")? {
        Value::Str(detail) if !detail.is_empty() => Some(detail),
        _ => None,
    }
}

pub(super) fn premise_text(closed: bool, selection: Option<&Value>) -> String {
    let mut premise = format!("closed_world={closed}");
    if let Some(exclusions) = selection.and_then(|s| get_field(s, "excluded")).and_then(members) {
        for excluded in exclusions {
            if let (Some(unit), Some(why)) = (get_str(excluded, "unit"), get_str(excluded, "why")) {
                let _ = write!(premise, " excluded={unit} ({why})");
            }
        }
    }
    premise
}

/// Formats the distinct file and macro counts or the disabling causes
/// from a `summary.json` `assumptions` object when placement assumptions were
/// requested (WP-481). Returns `None` when absent or not requested.
pub(super) fn assumptions_status_text(assumptions: Option<&Value>) -> Option<String> {
    let assumptions = assumptions?;
    if matches!(assumptions, Value::Null) {
        return None;
    }
    let bool_field = |obj: &Value, key: &str| match get_field(obj, key) {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    };
    let requested = bool_field(assumptions, "requested")
        .or_else(|| get_field(assumptions, "a5").and_then(|a5| bool_field(a5, "requested")))?;
    if !requested {
        return None;
    }
    let enabled = bool_field(assumptions, "enabled")
        .or_else(|| get_field(assumptions, "a5").and_then(|a5| bool_field(a5, "enabled")))
        .unwrap_or(false);
    if enabled {
        let mut files = BTreeSet::new();
        let mut macros = BTreeSet::new();
        for row in assumptions.get("excluded").and_then(members).unwrap_or_default() {
            if let Some(paths) = row.get("files").and_then(members) {
                files.extend(paths.iter().filter_map(Value::as_str));
            }
            if let Some(defs) = row.get("macros").and_then(members) {
                macros.extend(defs.iter().filter_map(|d| get_str(d, "name")));
            }
        }
        return Some(format!(
            "assumptions=on(withheld {} files, {} macros)",
            files.len(),
            macros.len(),
        ));
    }
    let mut excluded = 0u64;
    let mut unselected = 0u64;
    let mut failed = 0u64;
    let mut not_closed_world = false;
    let mut no_observers = false;
    if let Some(rows) = get_field(assumptions, "disabled_by").and_then(members) {
        for row in rows {
            match get_str(row, "kind").unwrap_or("") {
                "excluded" => excluded += 1,
                "unselected" => {
                    let count = get_str(row, "reason")
                        .and_then(|r| r.split_whitespace().next())
                        .and_then(|n| n.parse::<u64>().ok())
                        .unwrap_or(1);
                    unselected += count;
                }
                "round0_failed" => failed += 1,
                "not_closed_world" => not_closed_world = true,
                "no_observers" => no_observers = true,
                _ => {}
            }
        }
    }
    let mut detail = format!("{excluded} excluded, {unselected} unselected, {failed} failed");
    if not_closed_world {
        detail.push_str(", not_closed_world");
    }
    if no_observers {
        detail.push_str(", no_observers");
    }
    Some(format!("assumptions=off({detail})"))
}

fn members(value: &Value) -> Option<&[Value]> {
    match value {
        Value::Array(items) => Some(items),
        _ => None,
    }
}

/// Reads the exact observer selection and reconciles the report's positive
/// state count with its exhaustive list of non-accepting states. `accepted`
/// gives the findings Rule S accepted in an observer (WP-562). It is only
/// asked about a row with a declared-site waiver.
///
/// # Errors
///
/// A report that is not of this plan, round and overlay, or one whose rows
/// cannot be classified. The error names the unit and the row.
pub fn parse_verify_verdicts(
    report: &Value,
    edited_units: &[&SummaryUnit],
    expected_plan: Digest,
    expected_round: u64,
    expected_overlay: Digest,
    accepted: &AcceptedIn<'_>,
) -> Result<BTreeMap<String, VerifyVerdict>, String> {
    if !matches!(report, Value::Object(_)) {
        return Err("slip verify report is not an object".to_owned());
    }
    let expected_round_val = if expected_round < 1 << 53 {
        Value::Int(i128::from(expected_round))
    } else {
        Value::Str(expected_round.to_string())
    };
    for (field, expected) in [
        ("plan", Value::Str(expected_plan.to_string())),
        ("round", expected_round_val),
        ("overlay", Value::Str(expected_overlay.to_string())),
    ] {
        check_report_field(field, get_field(report, field), &expected)?;
    }
    let units =
        Units(edited_units.iter().map(|u| (u.observer.as_str(), u.main_path.as_str())).collect());
    parse_report_outcomes(report, &units, edited_units.len() as u64, accepted)
        .map_err(|why| format!("slip verify report has inconsistent observer outcomes: {why}"))
}

/// What Rule S accepted in one observer, by the observer's id.
pub type AcceptedIn<'a> = dyn Fn(&str) -> Result<AcceptedSites, String> + 'a;

/// The transcript line of a report the run stops on: the units that are left
/// without a verdict (WP-562).
fn no_verdict_line(units: &[&SummaryUnit]) -> String {
    let named: Vec<_> = units.iter().take(20).map(|u| u.main_path.as_str()).collect();
    let more = units.len() - named.len();
    let more = if more == 0 { String::new() } else { format!(" and {more} more") };
    format!(
        "step verify: report refused, no verdict for {} unit(s): {}{more}",
        units.len(),
        named.join(", ")
    )
}

fn check_report_field(field: &str, actual: Option<&Value>, expected: &Value) -> Result<(), String> {
    if actual == Some(expected) {
        Ok(())
    } else {
        Err(format!(
            "slip verify report has mismatched {field}: expected {expected:?}, got {actual:?}"
        ))
    }
}

fn check_verify_report_binding(
    report: &Value,
    reported_path: &Path,
    declared: Digest,
    plan_observers: u64,
) -> Result<(), String> {
    check_report_field(
        "report",
        get_field(report, "report"),
        &Value::Str("slip.verify.v1".into()),
    )?;
    check_report_field(
        "declared",
        get_field(report, "declared"),
        &Value::Str(declared.to_string()),
    )?;
    check_report_field(
        "observers.plan",
        get_field(report, "observers").and_then(|counts| get_field(counts, "plan")),
        &Value::Int(i128::from(plan_observers)),
    )?;
    if !get_field(report, "run").is_some_and(|value| {
        crate::invariants::bytes(value, "run")
            .is_ok_and(|bytes| bytes == reported_path.as_os_str().as_encoded_bytes())
    }) {
        return Err(
            "slip verify report has mismatched run: expected the child's run path".to_owned()
        );
    }
    Ok(())
}

/// The judged units by observer, with their main files.
struct Units<'a>(BTreeMap<&'a str, &'a str>);

impl Units<'_> {
    fn has(&self, observer: &str) -> bool {
        self.0.contains_key(observer)
    }

    fn name(&self, observer: &str) -> String {
        match self.0.get(observer) {
            Some(main) => format!("{main} ({observer})"),
            None => format!("{observer}, which is not a judged unit"),
        }
    }

    /// Reads each row of a report list with its observer. An error names the
    /// list, the row and the unit.
    fn rows<'v>(
        &self,
        list: &str,
        rows: &'v Value,
        mut read: impl FnMut(&'v str, &'v Value) -> Result<(), String>,
    ) -> Result<(), String> {
        let rows = members(rows).ok_or_else(|| format!("`{list}` is not an array"))?;
        for (i, row) in rows.iter().enumerate() {
            let observer = row_str(row, "observer").map_err(|why| format!("{list}[{i}]: {why}"))?;
            read(observer, row)
                .map_err(|why| format!("{list}[{i}], {}: {why}", self.name(observer)))?;
        }
        Ok(())
    }
}

fn row_field<'a>(v: &'a Value, key: &str) -> Result<&'a Value, String> {
    get_field(v, key).ok_or_else(|| format!("no `{key}`"))
}

fn row_str<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    get_str(v, key).ok_or_else(|| format!("no text `{key}`"))
}

fn row_u64(v: &Value, key: &str) -> Result<u64, String> {
    get_u64(v, key).ok_or_else(|| format!("no count `{key}`"))
}

fn row_list<'a>(v: &'a Value, key: &str) -> Result<&'a [Value], String> {
    get_field(v, key).and_then(members).ok_or_else(|| format!("no array `{key}`"))
}

fn row_strs<'a>(v: &'a Value, key: &str) -> Result<Vec<&'a str>, String> {
    let items = row_list(v, key)?.iter().map(Value::as_str).collect::<Option<_>>();
    items.ok_or_else(|| format!("`{key}` is not an array of texts"))
}

fn ensure(holds: bool, why: impl FnOnce() -> String) -> Result<(), String> {
    if holds { Ok(()) } else { Err(why()) }
}

/// The report has to be of exactly the judged units, each once.
fn check_selection(
    report: &Value,
    counts: &Value,
    units: &Units<'_>,
    edited: u64,
) -> Result<(), String> {
    let selection = row_strs(report, "selected_observers")?;
    let selected: BTreeSet<_> = selection.iter().copied().collect();
    if let Some(unit) = units.0.keys().find(|unit| !selected.contains(*unit)) {
        return Err(format!("`selected_observers` has no {}", units.name(unit)));
    }
    if let Some(other) = selected.iter().find(|observer| !units.has(observer)) {
        return Err(format!("`selected_observers` has {}", units.name(other)));
    }
    let claimed = row_u64(counts, "selected")?;
    let lens = [selection.len() as u64, selected.len() as u64, claimed];
    ensure(lens == [edited; 3], || {
        format!(
            "{edited} unit(s) were judged, `selected_observers` has {} row(s) of {} unit(s) and \
             `observers.selected` is {claimed}",
            lens[0], lens[1]
        )
    })
}

fn parse_report_outcomes(
    report: &Value,
    units: &Units<'_>,
    edited: u64,
    accepted: &AcceptedIn<'_>,
) -> Result<BTreeMap<String, VerifyVerdict>, String> {
    let status = verify_status(report).ok_or_else(|| {
        format!("unknown run verdict {:?}", get_field(report, "verdict").unwrap_or(&Value::Null))
    })?;
    let counts = row_field(report, "observers")?;
    check_selection(report, counts, units, edited)?;

    let Value::Bool(run_wide_failure) = row_field(report, "run_wide_failure")? else {
        return Err("`run_wide_failure` is not a boolean".to_owned());
    };
    let accepting = row_strs(report, "accepting_observers")?;
    let mut accepting_ids = BTreeSet::new();
    for &observer in &accepting {
        ensure(units.has(observer), || {
            format!("`accepting_observers` has {}", units.name(observer))
        })?;
        ensure(accepting_ids.insert(observer), || {
            format!("`accepting_observers` has {} twice", units.name(observer))
        })?;
    }
    let residue = pattern_residue(report, units)?;
    let by_outcome = parse_by_outcome(report, counts, units, &accepting_ids, &residue, accepted)?;
    let mut verdicts = BTreeMap::new();
    let mut has_rejection = false;
    // The mismatches with indeterminate findings only.
    let mut undecided = BTreeSet::new();
    units.rows("not_verified", row_field(report, "not_verified")?, |observer, item| {
        let waived = by_outcome.contains(observer);
        let (verdict, rejects_run) = parse_not_verified(item, waived)?;
        has_rejection |= rejects_run;
        if rejects_run && !waived && matches!(verdict, VerifyVerdict::Indeterminate { .. }) {
            undecided.insert(observer);
        }
        ensure(units.has(observer), || "it was not selected".to_owned())?;
        ensure(!accepting_ids.contains(observer), || {
            "it is also in `accepting_observers`".to_owned()
        })?;
        ensure(verdicts.insert(observer.to_owned(), verdict).is_none(), || {
            "it is listed twice".to_owned()
        })
    })?;
    let (verified, unchanged) = (row_u64(counts, "verified")?, row_u64(counts, "unchanged")?);
    ensure(verified.checked_add(unchanged) == Some(accepting.len() as u64), || {
        format!(
            "{verified} verified and {unchanged} unchanged observer(s) are counted and \
             `accepting_observers` has {}",
            accepting.len()
        )
    })?;
    if let Some(lost) =
        units.0.keys().find(|unit| !accepting_ids.contains(*unit) && !verdicts.contains_key(**unit))
    {
        return Err(format!("no row grades {}", units.name(lost)));
    }
    // An unwitnessed site is residue even when the observer's comparison
    // was clean or the shard's substitution findings could be waived.
    for &observer in residue.keys() {
        has_rejection = true;
        verdicts.entry(observer.to_owned()).or_insert_with(|| VerifyVerdict::Indeterminate {
            cause: "pattern_unwitnessed".to_owned(),
        });
    }

    has_rejection |= apply_agreement(report, counts, units, &undecided, &mut verdicts)?;
    check_run_verdict(status, &verdicts, has_rejection, *run_wide_failure, units)?;
    let residue_incomplete = residue_only_incomplete(&verdicts);
    if let Some(rows) = get_field(report, "migration_verdicts") {
        let tiers = Tiers { units, accepting: &accepting_ids, by_outcome: &by_outcome };
        return parse_migration_verdicts(rows, &tiers, verdicts, status, residue_incomplete);
    }
    if (status != 4 || residue_incomplete) && !run_wide_failure {
        for observer in accepting_ids {
            verdicts.entry(observer.to_owned()).or_insert(VerifyVerdict::Accepted);
        }
        // The outcome tier (WP-342) accepts a `mismatch` the report lists in
        // `verified_by_outcome`, unless the agreement check rejected it.
        for observer in by_outcome {
            let verdict = verdicts.get_mut(observer).ok_or_else(|| {
                format!("`verified_by_outcome` has {} and no row does", units.name(observer))
            })?;
            if let VerifyVerdict::Indeterminate { cause } = verdict {
                *verdict = VerifyVerdict::AcceptedByOutcome { cause: std::mem::take(cause) };
            }
        }
    }
    Ok(verdicts)
}

/// Applies the units that `agreement` names: a stale one is rejected, and one
/// with pending ownership when its own comparison does not stand. `undecided`
/// has the mismatches with indeterminate findings only. Returns whether it
/// names any unit.
fn apply_agreement(
    report: &Value,
    counts: &Value,
    units: &Units<'_>,
    undecided: &BTreeSet<&str>,
    verdicts: &mut BTreeMap<String, VerifyVerdict>,
) -> Result<bool, String> {
    let Some(agreement) = get_field(report, "agreement") else { return Ok(false) };
    ensure(matches!(agreement, Value::Object(_)), || "`agreement` is not an object".to_owned())?;
    // The writer leaves out `ownership_pending`, not `stale`, when empty.
    row_list(agreement, "stale").map_err(|why| format!("`agreement`: {why}"))?;
    let mut named = false;
    for name in ["stale", OWNERSHIP_PENDING] {
        let Some(entries) = get_field(agreement, name) else { continue };
        let settled = name == OWNERSHIP_PENDING && ownership_is_settled(report, counts);
        units.rows(&format!("agreement.{name}"), entries, |observer, _| {
            ensure(units.has(observer), || "it was not selected".to_owned())?;
            named = true;
            let verdict = match verdicts.get(observer) {
                Some(prior) if prior.is_residue() => return Ok(()),
                None if settled => VerifyVerdict::OwnershipPending,
                Some(VerifyVerdict::Indeterminate { cause })
                    if settled && undecided.contains(observer) =>
                {
                    VerifyVerdict::UndecidedPending { cause: cause.clone() }
                }
                _ => VerifyVerdict::Rejected { cause: name.to_owned() },
            };
            verdicts.insert(observer.to_owned(), verdict);
            Ok(())
        })?;
    }
    Ok(named)
}

/// Whether the run's ownership fold has no finding of its own: a conflict, an
/// unkeyable entry or a compared observer it lacks puts `ownership` on every
/// observer (`spec/verify.md` §9.6).
fn ownership_is_settled(report: &Value, counts: &Value) -> bool {
    let Some(ownership) = get_field(report, "ownership") else { return false };
    let none = |list| get_field(ownership, list).and_then(|l| get_u64(l, "total")) == Some(0);
    let compared = ["verified", "unchanged", "mismatch"]
        .into_iter()
        .try_fold(0u64, |sum, state| sum.checked_add(get_u64(counts, state)?));
    none("conflicts")
        && none("unkeyable")
        && compared.is_some()
        && get_u64(ownership, "observers") == compared
}

/// The run's own verdict has to follow from its rows.
fn check_run_verdict(
    status: i32,
    verdicts: &BTreeMap<String, VerifyVerdict>,
    has_rejection: bool,
    run_wide_failure: bool,
    units: &Units<'_>,
) -> Result<(), String> {
    match status {
        0 if run_wide_failure => Err("a `verified` run has a run-wide failure".to_owned()),
        0 => match verdicts.keys().next() {
            Some(unit) => Err(format!("a `verified` run does not accept {}", units.name(unit))),
            None => Ok(()),
        },
        1 if !has_rejection && !run_wide_failure => {
            Err("a `not_verified` run rejects no unit".to_owned())
        }
        4 if has_rejection || run_wide_failure => {
            Err("an `incomplete` run has a rejection".to_owned())
        }
        _ => Ok(()),
    }
}

fn residue_only_incomplete(verdicts: &BTreeMap<String, VerifyVerdict>) -> bool {
    !verdicts.is_empty()
        && verdicts.values().all(|verdict| {
            matches!(verdict, VerifyVerdict::UnverifiedResidue { independent: Some(v) }
                if matches!(v.state.as_str(), "verified" | "unchanged"))
        })
}

/// The observers of a report by the tier its lists give them.
struct Tiers<'a> {
    units: &'a Units<'a>,
    accepting: &'a BTreeSet<&'a str>,
    by_outcome: &'a BTreeSet<&'a str>,
}

/// Reads the per-observer verdicts for this exact migration image. The
/// aggregate failure flag does not give or revoke a scoped grade.
fn parse_migration_verdicts(
    rows: &Value,
    tiers: &Tiers<'_>,
    mut comparisons: BTreeMap<String, VerifyVerdict>,
    status: i32,
    residue_incomplete: bool,
) -> Result<BTreeMap<String, VerifyVerdict>, String> {
    let mut verdicts = BTreeMap::new();
    tiers.units.rows("migration_verdicts", rows, |observer, row| {
        ensure(tiers.units.has(observer), || "it was not selected".to_owned())?;
        let verdict = migration_verdict(observer, row, tiers, comparisons.remove(observer))?;
        let consistent = match status {
            0 => matches!(verdict, VerifyVerdict::Accepted),
            4 if !residue_incomplete => !matches!(
                verdict,
                VerifyVerdict::Accepted | VerifyVerdict::AcceptedByOutcome { .. }
            ),
            _ => true,
        };
        ensure(consistent, || "its verdict disagrees with the run's".to_owned())?;
        ensure(verdicts.insert(observer.to_owned(), verdict).is_none(), || {
            "it is listed twice".to_owned()
        })
    })?;
    match tiers.units.0.keys().find(|unit| !verdicts.contains_key(**unit)) {
        Some(lost) => Err(format!("`migration_verdicts` has no {}", tiers.units.name(lost))),
        None => Ok(verdicts),
    }
}

fn migration_verdict(
    observer: &str,
    row: &Value,
    tiers: &Tiers<'_>,
    prior: Option<VerifyVerdict>,
) -> Result<VerifyVerdict, String> {
    let reasons = row_strs(row, "reasons")?;
    ensure(!reasons.contains(&""), || "an empty reason".to_owned())?;
    let sites = row_list(row, "sites")?;
    for site in sites {
        let path = row_field(site, "path")?;
        let valid_path = match path {
            Value::Str(path) => !path.is_empty(),
            _ => get_str(path, "hex").is_some_and(|hex| {
                !hex.is_empty()
                    && hex.len().is_multiple_of(2)
                    && hex.bytes().all(|b| b.is_ascii_hexdigit())
            }),
        };
        ensure(valid_path, || "a site without a valid `path`".to_owned())?;
        ensure(row_u64(site, "lo")? < row_u64(site, "hi")?, || "an empty site".to_owned())?;
    }

    let residue = reasons.contains(&"residue");
    ensure(residue || !prior.as_ref().is_some_and(VerifyVerdict::is_residue), || {
        "the reason `residue` is missing".to_owned()
    })?;
    let clean = reasons.is_empty() && sites.is_empty();
    let explained = !residue && !reasons.is_empty();
    let grade = row_str(row, "verdict")?;
    Ok(match (grade, prior) {
        ("verified" | "unchanged", None) if clean && tiers.accepting.contains(observer) => {
            VerifyVerdict::Accepted
        }
        ("verified_by_outcome", Some(VerifyVerdict::Indeterminate { cause }))
            if clean && tiers.by_outcome.contains(observer) =>
        {
            VerifyVerdict::AcceptedByOutcome { cause }
        }
        ("unverified", Some(v @ VerifyVerdict::UnverifiedResidue { .. })) if residue => v,
        ("unverified", Some(v @ VerifyVerdict::Rejected { .. })) if explained => v,
        ("unverified", Some(VerifyVerdict::OwnershipPending)) if explained => {
            if reasons == ["ownership"] {
                VerifyVerdict::OwnershipPending
            } else {
                VerifyVerdict::Rejected { cause: OWNERSHIP_PENDING.to_owned() }
            }
        }
        ("unverified", Some(v @ VerifyVerdict::UndecidedPending { .. })) if explained => {
            if reasons.iter().all(|r| matches!(*r, "mismatch" | "ownership")) {
                v
            } else {
                VerifyVerdict::Rejected { cause: OWNERSHIP_PENDING.to_owned() }
            }
        }
        ("unverified", _) if explained => {
            let cause = reasons.join(",");
            if reasons.contains(&"site_refuted") {
                VerifyVerdict::Rejected { cause }
            } else {
                VerifyVerdict::Indeterminate { cause }
            }
        }
        _ => {
            return Err(format!(
                "the verdict {grade:?} with the reasons {reasons:?} and {} site(s) does not \
                 follow from the report's lists",
                sites.len()
            ));
        }
    })
}

fn parse_not_verified(item: &Value, waived: bool) -> Result<(VerifyVerdict, bool), String> {
    let state = row_str(item, "state")?;
    let message = row_str(item, "message")?;
    let findings = row_u64(item, "findings")?;
    let indeterminate = row_u64(item, "indeterminate")?;
    if state == "unverifiable" && message == "residue" {
        let independent = if let Some(independent) = get_field(item, "independent") {
            Some(IndependentVerify {
                state: row_str(independent, "state")?.to_owned(),
                message: row_str(independent, "message")?.to_owned(),
                findings,
                indeterminate,
            })
        } else {
            None
        };
        let rejects_run = independent
            .as_ref()
            .is_some_and(|v| matches!(v.state.as_str(), "mismatch" | "not_parsed"));
        return Ok((VerifyVerdict::UnverifiedResidue { independent }, rejects_run));
    }
    let cause = if message.is_empty() { state.to_owned() } else { format!("{state}:{message}") };
    match state {
        // A tier entry has already accounted for all direct findings. Leave
        // it eligible until the agreement and migration verdicts have run.
        "mismatch" if waived || findings > 0 && findings == indeterminate => {
            Ok((VerifyVerdict::Indeterminate { cause }, true))
        }
        "mismatch" | "not_parsed" => Ok((VerifyVerdict::Rejected { cause }, true)),
        "failed" | "unverifiable" | "never_parsed" => {
            Ok((VerifyVerdict::Indeterminate { cause }, false))
        }
        _ => Err(format!("unknown state {state:?}")),
    }
}

/// Cross-observer pattern residue, before the outcome tier's waiver.
fn pattern_residue<'a>(
    report: &'a Value,
    units: &Units<'_>,
) -> Result<BTreeMap<&'a str, u64>, String> {
    let mut residue = BTreeMap::new();
    let Some(patterns) = get_field(report, "patterns") else { return Ok(residue) };
    ensure(matches!(patterns, Value::Object(_)), || "`patterns` is not an object".to_owned())?;
    let Some(list) = get_field(patterns, "residue_observers") else { return Ok(residue) };
    units.rows("patterns.residue_observers", list, |observer, entry| {
        let sites = row_u64(entry, "sites")?;
        ensure(sites != 0, || "it has no site".to_owned())?;
        ensure(units.has(observer), || "it was not selected".to_owned())?;
        ensure(residue.insert(observer, sites).is_none(), || "it is listed twice".to_owned())
    })?;
    Ok(residue)
}

/// The members `slip verify` writes for this overlay and declaration. Without
/// them the units would be graded by the lists alone.
fn check_report_scope(
    report: &Value,
    overlay: &Overlay,
    declared: &Declared,
) -> Result<(), String> {
    for (due, member, what) in [
        (
            !overlay.spelling_roles.is_empty(),
            "migration_verdicts",
            "the overlay has spelling roles",
        ),
        (!declared.rules().is_empty(), "agreement", "the declaration has rules"),
    ] {
        ensure(!due || get_field(report, member).is_some(), || {
            format!("slip verify report has no `{member}` and {what}")
        })?;
    }
    Ok(())
}

/// The observers with a finding that nothing waives and that verify could
/// decide, with verify's words for it. Only a `mismatch` has findings, also
/// one under residue. In a unit that reads no changed file such a row stops
/// the run (WP-562). `report` has been read by [`parse_verify_verdicts`].
fn direct_mismatches(report: &Value) -> Result<BTreeMap<String, String>, String> {
    let waived: BTreeSet<_> = match get_field(report, "verified_by_outcome") {
        Some(_) => row_list(report, "verified_by_outcome")?
            .iter()
            .map(|row| row_str(row, "observer"))
            .collect::<Result<_, _>>()?,
        None => BTreeSet::new(),
    };
    let mut direct = BTreeMap::new();
    for row in row_list(report, "not_verified")? {
        let observer = row_str(row, "observer")?;
        let message = row_str(get_field(row, "independent").unwrap_or(row), "message")?;
        let (findings, undecided) = (row_u64(row, "findings")?, row_u64(row, "indeterminate")?);
        if !waived.contains(observer) && findings != undecided {
            let why = if message.is_empty() { "mismatch" } else { message };
            let text = format!("{why}; {findings} finding(s), {undecided} indeterminate");
            direct.insert(observer.to_owned(), text);
        }
    }
    Ok(direct)
}

/// Every finding of a waived mismatch has one source: it is indeterminate,
/// a key of a cleared nomination pair, or accepted at a declared site
/// (WP-562). A sum that differs leaves a finding nothing waives.
fn check_waived_findings(entry: &Value, item: &Value, sites: u64) -> Result<(), String> {
    let findings = row_u64(item, "findings")?;
    let indeterminate = row_u64(item, "indeterminate")?;
    let keys = row_u64(entry, "keys")?;
    ensure(findings != 0, || "it has no finding to waive".to_owned())?;
    ensure(keys == findings, || format!("it waives {keys} of {findings} finding(s)"))?;
    let paired = cleared_pairs(entry, item)?;
    let sum = indeterminate.checked_add(paired).and_then(|n| n.checked_add(sites));
    ensure(sum == Some(findings), || {
        format!(
            "{findings} finding(s) are not the sum of {indeterminate} indeterminate, {paired} \
             in cleared nomination pairs and {sites} accepted at declared sites"
        )
    })
}

/// The report lists each written site, but only one removed and one
/// added finding per pair of keys. The number of those keys, 0 without
/// `nominations`.
fn cleared_pairs(entry: &Value, item: &Value) -> Result<u64, String> {
    if get_field(entry, "nominations").is_none() {
        return Ok(0);
    }
    let mut pairs = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for site in row_list(entry, "nominations")? {
        let key = |name: &str| {
            Digest::from_hex(row_str(site, name)?)
                .ok_or_else(|| format!("the nomination key `{name}` is not an id"))
        };
        let (removed, added) = (key("removed")?, key("added")?);
        let witnesses = row_u64(site, "witnesses")?;
        ensure(witnesses == 0, || format!("a cleared nomination has {witnesses} witness(es)"))?;
        ensure(
            !pairs.insert((removed, added)) || (keys.insert(removed) && keys.insert(added)),
            || "two nomination pairs share a key".to_owned(),
        )?;
    }
    let paired = keys.len() as u64;
    let nominations = row_u64(item, "nominations")?;
    let clear = row_u64(item, "nominations_clear")?;
    ensure(paired != 0 && nominations == paired && clear == paired, || {
        format!(
            "its nomination pairs have {paired} key(s), `nominations` is {nominations} and \
             `nominations_clear` is {clear}"
        )
    })?;
    Ok(paired)
}

/// Reads the outcome tier of the report. A new pattern waiver must match
/// its residue record and a complete closed-world report. A declared-site
/// waiver must match what `accepted` has for the observer.
fn parse_by_outcome<'a>(
    report: &'a Value,
    counts: &Value,
    units: &Units<'_>,
    accepting: &BTreeSet<&str>,
    residue: &BTreeMap<&str, u64>,
    accepted: &AcceptedIn<'_>,
) -> Result<BTreeSet<&'a str>, String> {
    let mut tier = BTreeSet::new();
    if let Some(list) = get_field(report, "verified_by_outcome") {
        let mut mismatches = BTreeMap::new();
        units.rows("not_verified", row_field(report, "not_verified")?, |observer, item| {
            if row_str(item, "state")? == "mismatch" {
                mismatches.insert(observer, item);
            }
            Ok(())
        })?;
        units.rows("verified_by_outcome", list, |observer, entry| {
            ensure(units.has(observer), || "it was not selected".to_owned())?;
            let sites = match get_field(entry, "pattern_sites") {
                Some(_) => Some(row_u64(entry, "pattern_sites")?),
                None => None,
            };
            let left = residue.get(observer).copied();
            ensure(sites == left, || {
                format!("it waives the pattern sites {sites:?} and the residue is {left:?}")
            })?;
            ensure(
                sites.is_none()
                    || (get_field(report, "closed_world_effective") == Some(&Value::Bool(true))
                        && get_field(report, "strict_patterns") == Some(&Value::Bool(false))),
                || "a pattern waiver without the closed world".to_owned(),
            )?;
            let declared = accepted_sites::waived_findings(entry, || accepted(observer))?;
            if sites.is_some() && row_u64(entry, "keys")? == 0 {
                ensure(
                    accepting.contains(observer)
                        && get_field(entry, "nominations").is_none()
                        && row_list(entry, "waived")?.is_empty(),
                    || "a waiver of pattern sites alone has other evidence".to_owned(),
                )?;
            } else {
                let item =
                    mismatches.get(observer).ok_or("`not_verified` has no mismatch of it")?;
                check_waived_findings(entry, item, declared)?;
                accepted_sites::check_covered(entry)?;
            }
            ensure(tier.insert(observer), || "it is listed twice".to_owned())
        })?;
    }
    let claimed =
        row_u64(counts, "verified_by_outcome").map_err(|why| format!("`observers`: {why}"))?;
    ensure(claimed == tier.len() as u64, || {
        format!(
            "`observers.verified_by_outcome` is {claimed} and `verified_by_outcome` has {}",
            tier.len()
        )
    })?;
    Ok(tier)
}

// ---------------------------------------------------------------------------
// Parsing `slip migrate run --summary` JSON

/// Per-unit record emitted by `slip migrate run --summary`.
#[derive(Debug, Clone)]
pub struct SummaryUnit {
    pub observer: String,
    pub frozen: bool,
    pub main_path: String,
    pub round0_status: String,
    pub edited: bool,
    pub final_map_failed: bool,
    pub refusal_reasons: Vec<String>,
    pub final_refusal_reasons: Vec<String>,
    pub round_evidence: Value,
    pub survey_digest_indeterminate: Value,
}

#[derive(Clone, Copy, Default)]
struct RssPeaks {
    max: u64,
    sum: u64,
}

impl RssPeaks {
    fn new(max: u64, sampled_sum: u64) -> Self {
        Self { max, sum: sampled_sum.max(max) }
    }

    fn across(self, other: Self) -> Self {
        Self { max: self.max.max(other.max), sum: self.sum.max(other.sum) }
    }
}

struct PhaseMetrics {
    wall_ns: u64,
    rss: RssPeaks,
}

struct MigrateSummary {
    plan_id: String,
    rounds_run: u64,
    stop_reason: String,
    plan_state: String,
    s8_units: u64,
    frozen_observers: Value,
    ft1_unbound_pattern_fallback: Option<u64>,
    /// WP-295 (D-C): the pins every round added, the run's pin budget (design 09
    /// §11.3) and whether the pins passed it; the last round's movers, stayers and
    /// stay set by first rule.
    pins: PinRecord,
    overlay_id: Option<String>,
    changed_files: Vec<String>,
    unobserved_files: Vec<String>,
    unread_owned_headers: Vec<String>,
    /// The `#line` directives apply wrote (WP-390); `None` from a slip that
    /// does not report them.
    line_directives: Option<u64>,
    /// The uses of replace edits that shift lines (WP-390); `None` likewise.
    line_shifting_edits: Option<u64>,
    certified_sites: u64,
    /// The ordinary routes the paired-route rule judged alive (WP-406); `None` from a
    /// slip that does not report them.
    paired_routes: Option<u64>,
    /// Placement A5/A6 assumptions summary emitted by `slip migrate run` (WP-449);
    /// `None` from a slip that does not report them.
    assumptions: Option<Value>,
    rounds_raw: Value,
    survey: PhaseMetrics,
    plan: PhaseMetrics,
    apply: PhaseMetrics,
    coordinator: PhaseMetrics,
    units: Vec<SummaryUnit>,
    residue: Residue,
}

impl MigrateSummary {
    /// WP-496. A legacy summary or an empty patch must not credit the
    /// attempted fold in results, history, or either command's text.
    fn withhold_moves(&mut self) -> Result<(), String> {
        let p = &mut self.pins;
        let written = p.stayer_census.get("written_declarations").and_then(movement);
        if p.movers == 0 && written.is_none_or(|(m, _)| m == 0) {
            return Ok(());
        }
        let owned = p
            .movers
            .checked_add(p.stayers)
            .ok_or_else(|| "migration summary owned count exceeds u64".to_owned())?;
        if let Value::Array(rounds) = &mut self.rounds_raw
            && let Some(Value::Object(fields)) = rounds.last_mut()
        {
            if !fields.iter().any(|(k, _)| k == "attempted") {
                fields.push((
                    "attempted".into(),
                    obj(vec![("movers", u64_val(p.movers)), ("stayers", u64_val(p.stayers))]),
                ));
            }
            for (name, value) in fields {
                match name.as_str() {
                    "movers" => *value = u64_val(0),
                    "stayers" => *value = u64_val(owned),
                    _ => {}
                }
            }
        }
        p.movers = 0;
        p.stayers = owned;
        if self.rounds_run == 1 {
            p.movers_round1 = 0;
        }
        let mut census = vec![
            ("movers", u64_val(0)),
            ("stayers", u64_val(owned)),
            ("moved_pct", moved_pct(0, owned).map_or(Value::Null, Value::Float)),
            (
                "by_rule",
                Value::Object(vec![(format!("stop:{}", self.stop_reason), u64_val(owned))]),
            ),
            ("pinned_by_class", Value::Object(Vec::new())),
        ];
        if let Some((movers, stayers)) = written {
            let all = movers
                .checked_add(stayers)
                .ok_or_else(|| "migration summary written count exceeds u64".to_owned())?;
            census.push((
                "written_declarations",
                obj(vec![
                    ("movers", u64_val(0)),
                    ("stayers", u64_val(all)),
                    ("moved_pct", moved_pct(0, all).map_or(Value::Null, Value::Float)),
                ]),
            ));
        }
        p.stayer_census = obj(census);
        Ok(())
    }
}

#[derive(Default)]
struct Residue {
    sites: Vec<ResidueSite>,
    observers: BTreeSet<String>,
}

struct ResidueSite {
    path: String,
    lo: u64,
    hi: u64,
    expected_entities: Vec<String>,
    reasons: Vec<String>,
    observers: Vec<String>,
}

impl ResidueSite {
    fn place(&self) -> (&str, u64, u64) {
        (&self.path, self.lo, self.hi)
    }

    fn json(&self, prefixes: &[String]) -> Value {
        let strings = |s: &[String]| Value::Array(s.iter().cloned().map(Value::Str).collect());
        obj(vec![
            ("path", Value::Str(strip_prefixes(&self.path, prefixes))),
            ("lo", u64_val(self.lo)),
            ("hi", u64_val(self.hi)),
            ("expected_entities", strings(&self.expected_entities)),
            ("reasons", strings(&self.reasons)),
            ("observers", strings(&self.observers)),
        ])
    }
}

fn parse_residue(v: &Value, budget: u64) -> Result<Residue, String> {
    if get_field(v, "residue").is_none() {
        return Ok(Residue::default());
    }
    let rows = summary_array(v, "residue")?;
    if budget == 0 || rows.len() as u64 > budget {
        return Err("migration summary residue exceeds the requested budget".to_owned());
    }
    let canonical_digest = |s: &String| Digest::from_hex(s).is_some_and(|id| id.to_string() == *s);
    let mut residue = Residue::default();
    for row in rows {
        let site = ResidueSite {
            path: summary_string(row, "path")?.to_owned(),
            lo: summary_number(row, "lo")?,
            hi: summary_number(row, "hi")?,
            expected_entities: summary_strings(row, "expected_entities")?,
            reasons: summary_strings(row, "reasons")?,
            observers: summary_strings(row, "observers")?,
        };
        if site.path.is_empty()
            || site.lo > site.hi
            || residue.sites.last().is_some_and(|prev| prev.place() >= site.place())
        {
            return Err(
                "migration summary residue sites must have distinct, sorted physical ranges"
                    .to_owned(),
            );
        }
        if site.reasons.is_empty()
            || site.reasons.iter().any(String::is_empty)
            || site.observers.is_empty()
            || !site.observers.iter().all(canonical_digest)
            || !site.expected_entities.iter().all(canonical_digest)
            || [&site.reasons, &site.observers, &site.expected_entities]
                .iter()
                .any(|items| items.windows(2).any(|w| w[0] >= w[1]))
        {
            return Err("migration summary residue requires sorted and unique reasons, observers, and expected entities".to_owned());
        }
        residue.observers.extend(site.observers.iter().cloned());
        residue.sites.push(site);
    }
    Ok(residue)
}

/// The pin and stay-set fields of a convergence point (WP-295, D-C), and the floor,
/// site and pin-split fields of conv-plan-2 §2.
struct PinRecord {
    pins_added: u64,
    pin_budget: u64,
    pins_over_budget: bool,
    movers: u64,
    stayers: u64,
    stay_seeds_by_rule: Value,
    /// Round 1's movers and stay set by first rule, and its refused sites by class.
    movers_round1: u64,
    stay_seeds_round1: Value,
    sites_round1: Value,
    /// The last round's `pin none` sites by class, their sum and their files.
    floor: Value,
    floor_sites: u64,
    floor_files: u64,
    /// Per round: new pins some class other than H-F pins, new pins only H-F pins,
    /// H-F roots.
    pins_per_use: Vec<u64>,
    pins_hf_only: Vec<u64>,
    hf_roots: Vec<u64>,
    /// M-0 (macro viability §3.5): the entities refused macro sites alone keep in
    /// the old root, the last round's refused macro sites with `pin none` (and by
    /// class), and its edits at a macro site by tier (1 = argument, 2 = replacement
    /// list).
    macro_held: u64,
    macro_pin_none: u64,
    macro_pin_none_by_reason: Value,
    macro_edited_t1: u64,
    macro_edited_t2: u64,
    /// WP-404: the summary's stayer census (`null` from a slip without one).
    stayer_census: Value,
}

/// WP-404: `moved %`, the last round's movers over its movers and stayers (owned units
/// under `--from`), in percent to one decimal; `null` with neither.
#[allow(clippy::cast_precision_loss, reason = "a display share of unit counts")]
pub fn moved_pct(movers: u64, stayers: u64) -> Option<f64> {
    let all = movers + stayers;
    (all > 0).then(|| (movers as f64 * 1000.0 / all as f64).round() / 10.0)
}

/// WP-404: checks the summary's stayer census against the last round: its movers and
/// stayers are the round's, `by_rule` sums to the stayers and `pinned_by_class` to
/// `by_rule["S6:pin"]`.
fn check_census(census: &Value, last: Option<&Value>) -> Result<(), String> {
    let bad = |what: &str| Err(format!("migration summary `stayer_census`: {what}"));
    let movers = summary_number(census, "movers")?;
    let stayers = summary_number(census, "stayers")?;
    if let Some(written) = census.get("written_declarations") {
        let moved = summary_number(written, "movers")?;
        let stayed = summary_number(written, "stayers")?;
        let expected = moved_pct(moved, stayed).map_or(Value::Null, Value::Float);
        if written.get("moved_pct") != Some(&expected) {
            return bad("written_declarations.moved_pct disagrees with its own counts");
        }
    }
    let (by_rule, rule_sum) = round_counts(census, "by_rule")?;
    let (_, pinned_sum) = round_counts(census, "pinned_by_class")?;
    if let Some(last) = last
        && (summary_number(last, "movers")?, summary_number(last, "stayers")?) != (movers, stayers)
    {
        return bad("movers and stayers are not the last round's");
    }
    if rule_sum != stayers {
        return bad("`by_rule` does not sum to `stayers`");
    }
    if pinned_sum != get_field(&by_rule, "S6:pin").and_then(get_count).unwrap_or(0) {
        return bad("`pinned_by_class` does not sum to `by_rule[\"S6:pin\"]`");
    }
    Ok(())
}

/// An object of non-negative counts in `round` and their sum.
fn round_counts(round: &Value, field: &str) -> Result<(Value, u64), String> {
    let counts = required(
        get_field(round, field).filter(|counts| {
            matches!(counts, Value::Object(fields) if fields.iter().all(|(_, n)| {
                matches!(n, Value::Int(n) if u64::try_from(*n).is_ok())
            }))
        }),
        field,
        "an object of non-negative counts",
    )?;
    let sum = match counts {
        Value::Object(fields) => {
            fields.iter().filter_map(|(_, n)| get_count(n)).fold(0u64, u64::saturating_add)
        }
        _ => 0,
    };
    Ok((counts.clone(), sum))
}

fn get_count(n: &Value) -> Option<u64> {
    if let Value::Int(n) = n { u64::try_from(*n).ok() } else { None }
}

impl PinRecord {
    /// Reads the run's pin fields from summary `v`, round 1's and the last round's
    /// fields from `rounds` and the split from every round (none, all zero: a run
    /// that planned no round).
    fn parse(v: &Value, rounds: &[Value]) -> Result<Self, String> {
        let empty = || Value::Object(Vec::new());
        let mut rec = PinRecord {
            pins_added: summary_number(v, "pins_added")?,
            pin_budget: summary_number(v, "pin_budget")?,
            pins_over_budget: summary_bool(v, "pins_over_budget")?,
            movers: 0,
            stayers: 0,
            stay_seeds_by_rule: empty(),
            movers_round1: 0,
            stay_seeds_round1: empty(),
            sites_round1: empty(),
            floor: empty(),
            floor_sites: 0,
            floor_files: 0,
            pins_per_use: Vec::with_capacity(rounds.len()),
            pins_hf_only: Vec::with_capacity(rounds.len()),
            hf_roots: Vec::with_capacity(rounds.len()),
            macro_held: summary_number(v, "macro_held")?,
            macro_pin_none: summary_number(v, "macro_pin_none")?,
            macro_pin_none_by_reason: round_counts(v, "macro_pin_none_by_reason")?.0,
            macro_edited_t1: summary_number(v, "macro_edited_t1")?,
            macro_edited_t2: summary_number(v, "macro_edited_t2")?,
            stayer_census: get_field(v, "stayer_census").cloned().unwrap_or(Value::Null),
        };
        if !matches!(rec.stayer_census, Value::Null) {
            check_census(&rec.stayer_census, rounds.last())?;
        }
        if round_counts(v, "macro_pin_none_by_reason")?.1 != rec.macro_pin_none {
            return Err("migration summary `macro_pin_none` is not the sum of \
                        `macro_pin_none_by_reason`"
                .to_owned());
        }
        for round in rounds {
            round_counts(round, "sites_by_reason")?;
            round_counts(round, "pin_none_by_reason")?;
            summary_number(round, "pin_none_files")?;
            rec.pins_per_use.push(summary_number(round, "pins_per_use")?);
            rec.pins_hf_only.push(summary_number(round, "pins_hf_only")?);
            rec.hf_roots.push(summary_number(round, "hf_roots")?);
        }
        if let Some(first) = rounds.first() {
            rec.movers_round1 = summary_number(first, "movers")?;
            rec.stay_seeds_round1 = round_counts(first, "stay_seeds_by_rule")?.0;
            rec.sites_round1 = round_counts(first, "sites_by_reason")?.0;
        }
        if let Some(last) = rounds.last() {
            rec.movers = summary_number(last, "movers")?;
            rec.stayers = summary_number(last, "stayers")?;
            rec.stay_seeds_by_rule = round_counts(last, "stay_seeds_by_rule")?.0;
            (rec.floor, rec.floor_sites) = round_counts(last, "pin_none_by_reason")?;
            rec.floor_files = summary_number(last, "pin_none_files")?;
        }
        Ok(rec)
    }

    fn moved_text(&self) -> String {
        let owned = moved_text(self.movers, self.stayers);
        match self.stayer_census.get("written_declarations").and_then(movement) {
            Some((m, s)) => format!("{owned} moved_written={}", moved_text(m, s)),
            None => owned,
        }
    }

    /// WP-404: see [`moved_pct`].
    fn moved_pct(&self) -> Option<f64> {
        moved_pct(self.movers, self.stayers)
    }

    fn fields(&self) -> Vec<(&'static str, Value)> {
        let per_round = |v: &[u64]| Value::Array(v.iter().map(|&n| u64_val(n)).collect());
        vec![
            ("movers", u64_val(self.movers)),
            ("stayers", u64_val(self.stayers)),
            ("moved_pct", self.moved_pct().map_or(Value::Null, Value::Float)),
            ("stay_seeds_by_rule", self.stay_seeds_by_rule.clone()),
            ("pins_added", u64_val(self.pins_added)),
            ("pin_budget", u64_val(self.pin_budget)),
            ("pins_over_budget", Value::Bool(self.pins_over_budget)),
            ("movers_round1", u64_val(self.movers_round1)),
            ("movers_final", u64_val(self.movers)),
            ("loss", u64_val(self.movers_round1.saturating_sub(self.movers))),
            ("stay_seeds_round1", self.stay_seeds_round1.clone()),
            ("sites_round1", self.sites_round1.clone()),
            ("floor", self.floor.clone()),
            ("floor_sites", u64_val(self.floor_sites)),
            ("floor_files", u64_val(self.floor_files)),
            ("pins_per_use", per_round(&self.pins_per_use)),
            ("pins_hf_only", per_round(&self.pins_hf_only)),
            ("hf_roots", per_round(&self.hf_roots)),
            ("macro_held", u64_val(self.macro_held)),
            ("macro_pin_none", u64_val(self.macro_pin_none)),
            ("macro_pin_none_by_reason", self.macro_pin_none_by_reason.clone()),
            ("macro_edited_t1", u64_val(self.macro_edited_t1)),
            ("macro_edited_t2", u64_val(self.macro_edited_t2)),
        ]
    }
}

fn required<T>(value: Option<T>, field: &str, kind: &str) -> Result<T, String> {
    value.ok_or_else(|| format!("migration summary requires `{field}` to be {kind}"))
}

fn summary_array<'a>(v: &'a Value, field: &str) -> Result<&'a [Value], String> {
    required(get_field(v, field).and_then(members), field, "an array")
}

fn summary_strings(v: &Value, field: &str) -> Result<Vec<String>, String> {
    let items = summary_array(v, field)?
        .iter()
        .map(|item| item.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>();
    required(items, field, "an array of strings")
}

fn summary_string<'a>(v: &'a Value, field: &str) -> Result<&'a str, String> {
    required(get_str(v, field), field, "a string")
}

fn summary_bool(v: &Value, field: &str) -> Result<bool, String> {
    match get_field(v, field) {
        Some(Value::Bool(value)) => Ok(*value),
        _ => required(None, field, "a boolean"),
    }
}

fn summary_number(v: &Value, field: &str) -> Result<u64, String> {
    required(get_u64(v, field), field, "a non-negative integer")
}

fn summary_records(v: &Value, field: &str) -> Result<Value, String> {
    let array = summary_array(v, field)?;
    required(
        array
            .iter()
            .all(|item| matches!(item, Value::Object(_)))
            .then(|| Value::Array(array.to_vec())),
        field,
        "an array of objects",
    )
}

fn optional_summary_strings(v: &Value, field: &str) -> Result<Vec<String>, String> {
    if get_field(v, field).is_some() { summary_strings(v, field) } else { Ok(Vec::new()) }
}

#[allow(clippy::too_many_lines, reason = "validates each field of the migrate summary JSON")]
fn parse_migrate_summary(v: &Value, residue_budget: u64) -> Result<MigrateSummary, String> {
    for field in ["tool_slip", "tool_kiln", "from", "to"] {
        summary_string(v, field)?;
    }
    summary_number(v, "max_rounds")?;
    let plan_id = summary_string(v, "plan")?.to_owned();
    let rounds_run = summary_number(v, "rounds_run")?;
    let stop_reason = summary_string(v, "stop_reason")?.to_owned();
    let plan_state = summary_string(v, "plan_state")?;
    if !matches!(plan_state, "refused" | "incomplete" | "partial" | "complete" | "residue") {
        return Err(format!("unknown migration summary plan_state {plan_state:?}"));
    }
    let ft1_unbound_pattern_fallback = get_field(v, "ft1_unbound_pattern_fallback")
        .map(|_| summary_number(v, "ft1_unbound_pattern_fallback"))
        .transpose()?;
    let overlay_id = match get_field(v, "overlay") {
        Some(Value::Null) => None,
        Some(Value::Str(id)) => Some(id.clone()),
        _ => return required(None, "overlay", "a string or null"),
    };
    let changed_files = summary_strings(v, "changed_files")?;
    let unobserved_files = optional_summary_strings(v, "unobserved_files")?;
    let unread_owned_headers = optional_summary_strings(v, "unread_owned_headers")?;
    let residue = parse_residue(v, residue_budget)?;
    if !residue.sites.is_empty() && overlay_id.is_none() {
        return Err("migration summary lists admitted residue without an overlay".to_owned());
    }
    let residue_stop = stop_reason == "residue";
    let has_residue = !residue.sites.is_empty();
    if has_residue != residue_stop
        || (plan_state == "residue" && !residue_stop)
        || (residue_stop && !matches!(plan_state, "residue" | "incomplete"))
    {
        return Err("migration summary has inconsistent residue stop, state, or sites".to_owned());
    }
    let line_directives = get_field(v, "line_directives")
        .map(|_| summary_number(v, "line_directives"))
        .transpose()?;
    let line_shifting_edits = get_field(v, "line_shifting_edits")
        .map(|_| summary_number(v, "line_shifting_edits"))
        .transpose()?;
    let paired_routes =
        get_field(v, "paired_routes").map(|_| summary_number(v, "paired_routes")).transpose()?;
    let assumptions = match get_field(v, "assumptions") {
        None | Some(Value::Null) => None,
        Some(obj @ Value::Object(_)) => Some(obj.clone()),
        Some(_) => return required(None, "assumptions", "an object or null"),
    };
    let rounds_raw = summary_records(v, "rounds")?;
    if members(&rounds_raw).is_none_or(|rounds| rounds.len() as u64 != rounds_run) {
        return Err("migration summary `rounds_run` does not match `rounds`".to_owned());
    }
    let pins = PinRecord::parse(v, members(&rounds_raw).unwrap_or(&[]))?;
    let certified_sites = final_certificate_count(&rounds_raw)?;
    let s8_units = members(&rounds_raw)
        .and_then(<[Value]>::last)
        .map_or(Ok(0), |round| summary_number(round, "s8_units"))?;
    let frozen_observers = summary_records(v, "frozen_observers")?;
    let phases = required(
        get_field(v, "phases").filter(|value| matches!(value, Value::Object(_))),
        "phases",
        "an object",
    )?;
    let phase = |name: &str| -> Result<PhaseMetrics, String> {
        let p = required(get_field(phases, name), name, "a phase record")?;
        let max = summary_number(p, "peak_rss_max")?;
        let sum = summary_number(p, "peak_rss_sum")?;
        if sum < max {
            return Err(format!(
                "migration summary `{name}` has peak_rss_sum {sum} below peak_rss_max {max}"
            ));
        }
        Ok(PhaseMetrics { wall_ns: summary_number(p, "wall_ns")?, rss: RssPeaks { max, sum } })
    };

    let units =
        summary_array(v, "units")?.iter().map(parse_summary_unit).collect::<Result<_, _>>()?;
    Ok(MigrateSummary {
        plan_id,
        rounds_run,
        stop_reason,
        plan_state: plan_state.to_owned(),
        s8_units,
        frozen_observers,
        ft1_unbound_pattern_fallback,
        pins,
        overlay_id,
        changed_files,
        unobserved_files,
        unread_owned_headers,
        line_directives,
        line_shifting_edits,
        certified_sites,
        paired_routes,
        assumptions,
        rounds_raw,
        survey: phase("survey")?,
        plan: phase("plan")?,
        apply: phase("apply")?,
        coordinator: phase("coordinator")?,
        units,
        residue,
    })
}

/// The driver writes both counts with the other fields of a judged round and
/// neither for a round without a judge.
fn final_certificate_count(rounds: &Value) -> Result<u64, String> {
    let Some(round) = members(rounds).and_then(<[Value]>::last) else { return Ok(0) };
    let fields = ["m4.rq.cert.plan", "m4.rq.cert.post"];
    if !fields.iter().chain(&["judge_passes"]).any(|f| get_field(round, f).is_some()) {
        return Ok(0);
    }
    fields.into_iter().try_fold(0u64, |sum, field| {
        sum.checked_add(summary_number(round, field)?)
            .ok_or_else(|| "migration summary certificate count exceeds u64".to_owned())
    })
}

fn parse_summary_unit(unit: &Value) -> Result<SummaryUnit, String> {
    let digest_counts = required(
        get_field(unit, "survey_digest_indeterminate").filter(|counts| {
            matches!(counts, Value::Object(fields) if fields.iter().all(|(_, count)| {
                matches!(count, Value::Int(n) if u64::try_from(*n).is_ok())
            }))
        }),
        "survey_digest_indeterminate",
        "an object of non-negative counts",
    )?;
    let observer = summary_string(unit, "observer")?.to_owned();
    let final_map_failed = summary_bool(unit, "final_map_failed")?;
    let refusal_reasons = summary_strings(unit, "refusal_reasons")?;
    let final_refusal_reasons = summary_strings(unit, "final_refusal_reasons")?;
    if final_map_failed && final_refusal_reasons.is_empty() {
        return Err(format!(
            "migration summary observer {observer} has `final_map_failed` with empty `final_refusal_reasons`"
        ));
    }
    if final_refusal_reasons.iter().any(|reason| !refusal_reasons.contains(reason)) {
        return Err(format!(
            "migration summary observer {observer} has `final_refusal_reasons` outside `refusal_reasons`"
        ));
    }
    Ok(SummaryUnit {
        observer,
        frozen: summary_bool(unit, "frozen")?,
        main_path: summary_string(unit, "main_path")?.to_owned(),
        round0_status: summary_string(unit, "round0_status")?.to_owned(),
        edited: summary_bool(unit, "edited")?,
        final_map_failed,
        refusal_reasons,
        final_refusal_reasons,
        round_evidence: summary_records(unit, "round_evidence")?,
        survey_digest_indeterminate: digest_counts.clone(),
    })
}

// ---------------------------------------------------------------------------
// JSON & metadata helpers

fn collect_causes(units: &[UnitResult]) -> BTreeMap<&'static str, BTreeMap<String, u64>> {
    let mut out: BTreeMap<&'static str, BTreeMap<String, u64>> = BTreeMap::new();
    for u in units {
        if let Some(cause) = &u.cause {
            let key = match u.outcome {
                UnitOutcome::ClangRejected | UnitOutcome::Wrong => {
                    if let Some(idx) = cause.find("error:") {
                        cause[idx..].trim().to_owned()
                    } else {
                        cause.clone()
                    }
                }
                _ => cause.clone(),
            };
            *out.entry(u.outcome.name()).or_default().entry(key).or_insert(0) += 1;
        }
    }
    out
}

/// Removes local corpus directory prefixes from diagnostic strings so result
/// JSON and history JSONL never leak absolute host paths (`spec/harness.md` §3.2).
fn relative_json(value: &Value, prefixes: &[String]) -> Value {
    match value {
        Value::Str(text) => Value::Str(strip_prefixes(text, prefixes)),
        Value::Array(items) => {
            Value::Array(items.iter().map(|item| relative_json(item, prefixes)).collect())
        }
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, val)| (strip_prefixes(key, prefixes), relative_json(val, prefixes)))
                .collect(),
        ),
        value => value.clone(),
    }
}

fn corpus_prefixes(layout: &Layout) -> Vec<String> {
    let mut prefixes: Vec<String> = Vec::new();
    for base in [&layout.src, &layout.dir] {
        if let Ok(real) = fs::canonicalize(base) {
            let p = real.display().to_string();
            prefixes.push(format!("{p}/"));
            prefixes.push(p);
        }
        let p = base.display().to_string();
        prefixes.push(format!("{p}/"));
        prefixes.push(p);
    }
    prefixes.sort_by_key(|b| std::cmp::Reverse(b.len()));
    prefixes.dedup();
    prefixes
}

fn strip_prefixes(text: &str, prefixes: &[String]) -> String {
    let mut s = text.to_owned();
    for pref in prefixes {
        if !pref.is_empty() && s.contains(pref) {
            s = s.replace(pref, "");
        }
    }
    s
}

fn build_top_causes(
    causes: &BTreeMap<&'static str, BTreeMap<String, u64>>,
    limit: usize,
) -> Vec<(String, String, u64)> {
    let mut flat: Vec<(String, String, u64)> = Vec::new();
    for (outcome, map) in causes {
        for (cause, &count) in map {
            flat.push(((*outcome).to_owned(), cause.clone(), count));
        }
    }
    flat.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)).then_with(|| a.1.cmp(&b.1)));
    flat.truncate(limit);
    flat
}

fn totals_json(t: &OutcomeTotals) -> Value {
    let mut fields = vec![
        ("total", u64_val(t.total)),
        ("wrong", u64_val(t.wrong)),
        ("broken", u64_val(t.broken)),
        ("frozen", u64_val(t.frozen)),
        ("verified", u64_val(t.verified)),
        ("verified_by_outcome", u64_val(t.verified_by_outcome)),
        ("refused", u64_val(t.refused)),
        ("verify_rejected", u64_val(t.verify_rejected)),
        ("clang_rejected", u64_val(t.clang_rejected)),
        ("unchanged", u64_val(t.unchanged)),
        ("unchanged_ownership", u64_val(t.unchanged_ownership)),
        ("unchanged_not_checked", u64_val(t.unchanged_not_checked)),
        ("indeterminate", u64_val(t.indeterminate)),
    ];
    // The curve never has one, and its lines stay as they were.
    if t.unjudged > 0 {
        fields.push(("unjudged", u64_val(t.unjudged)));
    }
    if t.unverified > 0 {
        fields.push(("unverified", u64_val(t.unverified)));
    }
    obj(fields)
}

fn causes_json(causes: &BTreeMap<&'static str, BTreeMap<String, u64>>) -> Value {
    let keys = [
        "wrong",
        "broken",
        "frozen",
        "refused",
        "verify_rejected",
        "clang_rejected",
        "indeterminate",
        "unverified",
    ];
    obj(keys
        .into_iter()
        .filter(|&k| k != "unverified" || causes.contains_key(k))
        .map(|k| {
            let inner = causes.get(k).map_or_else(
                || Value::Object(Vec::new()),
                |m| Value::Object(m.iter().map(|(c, &n)| (c.clone(), u64_val(n))).collect()),
            );
            (k, inner)
        })
        .collect())
}

fn top_causes_json(top: &[(String, String, u64)]) -> Value {
    Value::Array(
        top.iter()
            .map(|(outcome, cause, count)| {
                obj(vec![
                    ("outcome", Value::Str(outcome.clone())),
                    ("cause", Value::Str(cause.clone())),
                    ("count", u64_val(*count)),
                ])
            })
            .collect(),
    )
}

fn phase_json(wall_ns: u64, rss: RssPeaks) -> Value {
    obj(vec![
        ("wall_ns", u64_val(wall_ns)),
        ("peak_rss_max", u64_val(rss.max)),
        ("peak_rss_sum", u64_val(rss.sum)),
    ])
}

fn get_field<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    let Value::Object(entries) = v else { return None };
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    match get_field(v, key) {
        Some(Value::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn get_u64(v: &Value, key: &str) -> Option<u64> {
    match get_field(v, key) {
        Some(Value::Int(n)) => u64::try_from(*n).ok(),
        _ => None,
    }
}

fn obj(entries: Vec<(&str, Value)>) -> Value {
    Value::Object(entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn u64_val(v: u64) -> Value {
    Value::Int(i128::from(v))
}

fn rel_display(path: &str, base: &Path) -> String {
    let p = Path::new(path);
    if let Ok(rel) = p.strip_prefix(base) {
        let s = rel.display().to_string();
        return if s.is_empty() { ".".to_owned() } else { s };
    }
    if let Ok(real_base) = fs::canonicalize(base)
        && let Ok(rel) = p.strip_prefix(&real_base)
    {
        let s = rel.display().to_string();
        return if s.is_empty() { ".".to_owned() } else { s };
    }
    path.to_owned()
}

fn git_head(repo: &Path) -> String {
    Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(repo)
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}

pub(crate) fn git_kiln_pin(repo: &Path) -> String {
    let kiln_dir = repo.join("kiln");
    if kiln_dir.exists()
        && let Ok(o) = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&kiln_dir)
            .stdin(Stdio::null())
            .output()
        && o.status.success()
    {
        let s = String::from_utf8_lossy(&o.stdout).trim().to_owned();
        if !s.is_empty() {
            return s;
        }
    }
    "unknown".to_owned()
}

/// Formats the current UTC wall clock as `YYYY-MM-DDTHH:MM:SSZ` using Howard
/// Hinnant's civil-from-days algorithm (zero external crates).
pub fn utc_iso8601_now() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    format_utc_iso8601(secs)
}

/// Formats Unix seconds since 1970-01-01T00:00:00Z as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn format_utc_iso8601(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hh = rem / 3_600;
    let mm = (rem % 3_600) / 60;
    let ss = rem % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

fn elapsed_ns(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Bounds a subprocess of the verify phase, including its captured output.
pub fn run_verify_child(cmd: Command, phase: &str, timeout: Duration) -> Result<Finished, String> {
    match run_measured(cmd, Some(timeout)) {
        Ok(finished) => Ok(finished),
        Err(Bounded::TimedOut { .. }) => Err(format!("slip {phase} timed out after {timeout:?}")),
        Err(Bounded::Spawn(error)) => Err(format!("cannot run slip {phase}: {error}")),
    }
}

/// The pre-image plan is the one parse installed in the verify store.
fn parse_judge_plan(stdout: &[u8]) -> Result<Digest, String> {
    let mut plans =
        stdout.split(|&byte| byte == b'\n').filter_map(|line| line.strip_prefix(b"plan "));
    let Some(plan) = plans.next() else {
        return Err("`slip parse` omitted its plan identifier".to_owned());
    };
    if plans.next().is_some() {
        return Err("`slip parse` reported multiple plan identifiers".to_owned());
    }
    std::str::from_utf8(plan)
        .ok()
        .and_then(Digest::from_hex)
        .ok_or_else(|| "`slip parse` reported an invalid plan identifier".to_owned())
}

struct JudgedRun {
    rss: RssPeaks,
    reported_path: PathBuf,
    /// The shard of each observer's last attempt.
    shards: BTreeMap<Digest, Option<Digest>>,
}

fn judged_run(
    child: &Finished,
    phase: &str,
    expected_phase: Phase,
    expected_plan: Digest,
    expected_round: u64,
    verify_store: &Path,
    selected: &BTreeSet<Digest>,
) -> Result<JudgedRun, String> {
    let mut run_paths =
        child.stdout.split(|&byte| byte == b'\n').filter_map(|line| line.strip_prefix(b"run "));
    let Some(run_path) = run_paths.next() else {
        return Err(format!("`slip {phase}` omitted its run record"));
    };
    if run_paths.next().is_some() {
        return Err(format!("`slip {phase}` reported multiple run records"));
    }
    let path = slip_run::decode_path(run_path)
        .map_err(|error| format!("invalid `slip {phase}` run record path: {error}"))?;
    let reported_path = path.clone();
    let path = fs::canonicalize(path)
        .map_err(|error| format!("cannot read `slip {phase}` run record: {error}"))?;
    let store = fs::canonicalize(verify_store)
        .map_err(|error| format!("cannot resolve verify store: {error}"))?;
    let run_root = store.join("runs").join(expected_plan.to_string());
    if path == run_root || !path.starts_with(&run_root) {
        return Err(format!("`slip {phase}` run record is outside {}", run_root.display()));
    }
    let bytes = fs::read(path)
        .map_err(|error| format!("cannot read `slip {phase}` run record: {error}"))?;
    let run = RunRecord::from_bytes(&bytes)
        .map_err(|error| format!("invalid `slip {phase}` run record: {error}"))?;
    if run.run.phase != expected_phase {
        return Err(format!(
            "`slip {phase}` run record has phase {:?}, expected {expected_phase:?}",
            run.run.phase
        ));
    }
    if run.run.plan != expected_plan {
        return Err(format!(
            "`slip {phase}` run record has plan {}, expected {expected_plan}",
            run.run.plan
        ));
    }
    if run.run.round != expected_round {
        return Err(format!(
            "`slip {phase}` run record has round {}, expected {expected_round}",
            run.run.round
        ));
    }
    let spawned_at = child
        .spawned_at
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("invalid `slip {phase}` spawn time: {error}"))?
        .as_nanos();
    if u128::from(run.run.started_unix_ns) < spawned_at {
        return Err(format!("`slip {phase}` run record started before its child was spawned"));
    }
    let attempted: BTreeSet<_> = run.jobs.iter().map(|job| job.observer).collect();
    if &attempted != selected {
        let selection = match expected_phase {
            Phase::Map => "the plan's selected observers",
            Phase::Verify => "the edited observers",
        };
        return Err(format!("`slip {phase}` run record jobs do not cover {selection}"));
    }
    let worker_max = run.jobs.iter().map(|job| job.peak_rss).max().unwrap_or(0);
    let rss = RssPeaks::new(child.peak_rss.max(worker_max), run.run.peak_rss_sum);
    Ok(JudgedRun { rss, reported_path, shards: accepted_sites::last_shards(&run) })
}

fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".tmp.{}", std::process::id()));
    let tmp_path = PathBuf::from(tmp);
    fs::write(&tmp_path, bytes).map_err(|e| format!("cannot write {}: {e}", tmp_path.display()))?;
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("cannot rename {}: {e}", path.display()));
    }
    Ok(())
}

fn say(out: &mut dyn Write, line: &str) {
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

#[cfg(test)]
mod store_lock_tests {
    use super::*;

    // §6.6: the line of a refused report names 20 units and counts the others.
    #[test]
    fn s6_6_a_refused_report_names_20_units_and_counts_the_others() {
        let unit = |n: usize| SummaryUnit {
            observer: n.to_string(),
            frozen: false,
            main_path: format!("{n}.cpp"),
            round0_status: "ok".to_owned(),
            edited: true,
            final_map_failed: false,
            refusal_reasons: Vec::new(),
            final_refusal_reasons: Vec::new(),
            round_evidence: Value::Null,
            survey_digest_indeterminate: Value::Null,
        };
        let units: Vec<_> = (1..=23).map(unit).collect();
        let line = |n: usize| no_verdict_line(&units[..n].iter().collect::<Vec<_>>());
        assert!(line(20).ends_with(", 20.cpp"), "{}", line(20));
        assert!(line(23).contains("no verdict for 23 unit(s): 1.cpp, "), "{}", line(23));
        assert!(line(23).ends_with(", 20.cpp and 3 more"), "{}", line(23));
    }

    // §6.6: a run's tag is unique beyond its process id, which is reused.
    #[test]
    fn s6_6_two_run_tags_with_one_pid_differ() {
        let (a, b) = (run_tag("llvm", "mason", 7), run_tag("llvm", "mason", 7));
        assert_ne!(a, b);
        for t in [&a, &b] {
            let ns = t.strip_prefix("llvm-mason-7-").unwrap();
            assert!(!ns.is_empty() && ns.bytes().all(|c| c.is_ascii_digit()), "{t}");
        }
    }

    // §6.6: the work directory is locked when `make_work_dir` returns it,
    // before the run puts anything in it, and the run's own cleanup still
    // removes it.
    #[test]
    fn s6_6_the_work_dir_is_locked_from_its_creation() {
        let dir = crate::case_scratch::Scratch::in_absolute_test_root_or_temp("wp-store-lock", "")
            .unwrap();
        let layout = Layout::new(dir.path(), "c");
        fs::create_dir_all(&layout.dir).unwrap();
        let (work, parent) =
            make_work_dir(dir.path(), &layout, "c", "a-b-7-1", &Env::default()).unwrap();
        assert_eq!(parent, layout.dir.join("migrate"));
        assert_eq!(fs::read_dir(&work).unwrap().count(), 1, "only the lock file");
        let other = fs::File::open(work.join(slip_run::LOCK_FILE)).unwrap();
        assert!(matches!(other.try_lock(), Err(fs::TryLockError::WouldBlock)));
        slip_run::remove_tree(&parent, &work).unwrap();
        assert!(!work.exists());
    }
}
