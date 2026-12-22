//! `cargo xtask corpus rename` (`spec/harness.md` §6.5): a native rename
//! over a corpus, with `slip rename`, and the six checks of its outcome.
//!
//! ```text
//! cargo xtask corpus rename <corpus> --from <name> --to <identifier> [--kind <k>]
//!         [--owned <path>]… [--readonly <path>]… [--rebuilt <path>]…
//!         [--dependent offer|refuse|leave] [--expect <state>] [--accept] [--build]
//!         [--test <binary>]… [--skip-census] [-j <n>] [--slip <path>]
//! ```
//!
//! The command never edits C++ itself: it hands names to `slip rename`,
//! applies the patch `slip` wrote with `patch`, and compares files byte for
//! byte. Everything it makes is under the corpus directory
//! `<root>/<corpus>/` ([`Paths`]):
//!
//! - `slip-store/`: the store of every run, so the plan is built once and
//!   found again (`slip rename --db` finds an existing plan as `parse`
//!   does);
//! - `rename/<target>.patch` and `rename/<target>.vfs.json`: the patch and
//!   the clang overlay file of the last run of a target, kept;
//! - `rename-copy/` and `rename-build/` (`--build`): a copy of the source
//!   directory (`src/`, the whole checkout; its `.git` is not copied) with
//!   the patch applied, and its configured and built tree. Both are removed
//!   by explicit path when the checks pass and kept when one fails.
//!
//! The result file is `bench/results/<corpus>.rename.<target>.json`
//! ([`result_json`]); `<target>` is `--from` with `::` written `.`
//! ([`target_name`]).

use super::build_env::{BuildEnv, Jobserver};
use crate::census;
use crate::corpus::candidate::{self, Judged};
use crate::corpus::closure;
use crate::corpus::rows::{ExpectedExcluded, ExpectedUnparsed};
use crate::corpus::support_tests::{DEFAULT_TEST_TIMEOUT, TestOutcome, parse_gtest_json};
use crate::corpus::{self, Corpus, Ctx, Layout, build_tree, judge, rows};
use crate::invariants::{self, Failure, Side};
use crate::perf::{self, Measured};
use crate::slip_run::{self, Ran};
use crate::transform::run::{Bounded, Lines, cmdline, read_object, read_result, run_bounded};
use slip_exec::jobserver::Pool;
use slip_exec::store::{Access, Store};
use slip_model::edits::Reason;
use slip_model::editset::EditSet;
use slip_model::json::{self, Value};
use slip_model::overlay::Overlay;
use slip_model::result::{Category, State, TransformResult};
use slip_model::transform::Dependent;
use slip_model::transform_run::{StepName, TransformRun};
use slip_model::{Digest, Language, Plan, Reason as PlanReason, RunRecord, Status};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const USAGE: &str = "\
usage: cargo xtask corpus rename <corpus> --from <name> --to <identifier> [--kind <k>]
               [--owned <path>]… [--readonly <path>]… [--rebuilt <path>]…
               [--dependent offer|refuse|leave] [--expect <state>] [--accept] [--build]
               [--test <binary>]… [--skip-census] [-j <n>] [--slip <path>]";

/// The clang runs of `--accept` that take longer than this are a failure
/// of the check, not a wait without end.
pub const CLANG_TIMEOUT: Duration = Duration::from_hours(1);

/// At most this many lines of a failing check's differences are printed.
pub const LISTED: usize = 20;

/// At most this many broken database entries are printed before `slip` runs
/// (`spec/harness.md` §6.5).
pub const DB_LISTED: usize = 10;

/// At most this many unexpected or mismatched observers are printed when
/// `coverage` fails (`spec/harness.md` §6.5).
pub const COVERAGE_LISTED: usize = 10;

/// The top-level directory of the source directory that is not copied and
/// not compared: the clone's git metadata (see [`copy_tree`]).
pub const NOT_COPIED: &str = ".git";

/// The members of the result file that are compared exactly with the file
/// already there (`spec/harness.md` §6.5): everything deterministic.
pub const EXACT: [&str; 7] =
    ["state", "counters", "tally", "agreement", "spellings", "residue", "not_plain_at_macro"];

// ---------------------------------------------------------------------------
// Arguments

/// The options after `rename <corpus>`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub from: String,
    pub to: String,
    pub kind: Option<String>,
    /// As given; resolved via [`corpus::resolve_ownership`] and checked under
    /// the source directory.
    pub owned: Vec<PathBuf>,
    /// As given; resolved via [`corpus::resolve_ownership`].
    pub readonly: Vec<PathBuf>,
    /// As given; resolved via [`corpus::resolve_ownership`] (defaults to
    /// `<corpus>/build` when present).
    pub rebuilt: Vec<PathBuf>,
    /// Forwarded as `--dependent <mode>` to `slip rename` when given.
    pub dependent: Option<Dependent>,
    /// `None`: `verified` or `verified_with_residue`.
    pub expect: Option<State>,
    pub accept: bool,
    pub build: bool,
    /// `--test <binary>`: the `CMake` targets of gtest binaries that
    /// `--build` builds in the copy and runs (`spec/harness.md` §6.5 check
    /// 5); none: the candidate's tests are `not_run`.
    pub tests: Vec<String>,
    pub skip_census: bool,
    pub jobs: Option<usize>,
    /// The `slip` executable (as `invariants` and `demo` take it).
    pub slip: Option<PathBuf>,
}

/// Whether this rename requires a clean census before its map phase
/// (`spec/harness.md` §6.5): every run whose expected state is `verified` or
/// `verified_with_residue` — including runs with no `--expect` (since
/// [`check_state`] defaults to `verified` or `verified_with_residue`). Only
/// runs whose `--expect` names a non-verified state (`refused`,
/// `not_verified`, `incomplete`) skip the census.
pub fn needs_census(o: &Options) -> bool {
    !matches!(o.expect, Some(State::Refused | State::NotVerified | State::Incomplete))
}

/// The state named `name` (`spec/edits.md` §8.5).
pub fn state_named(name: &str) -> Option<State> {
    State::ALL.into_iter().find(|s| s.name() == name)
}

/// The corpus and the options; `Err` is a usage error.
pub fn parse_args(args: &[String]) -> Result<(String, Options), String> {
    let (corpus, rest) = match args {
        [c, rest @ ..] if !c.starts_with('-') => (c.clone(), rest),
        _ => return Err("missing corpus".to_owned()),
    };
    let mut o = Options::default();
    let (mut from, mut to) = (None, None);
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("`{arg}` needs a value"));
        let twice = || format!("`{arg}` is given twice");
        match arg.as_str() {
            "--from" if from.is_none() => from = Some(value()?),
            "--to" if to.is_none() => to = Some(value()?),
            "--kind" if o.kind.is_none() => o.kind = Some(value()?),
            "--owned" => o.owned.push(PathBuf::from(value()?)),
            "--readonly" => o.readonly.push(PathBuf::from(value()?)),
            "--rebuilt" => o.rebuilt.push(PathBuf::from(value()?)),
            "--dependent" if o.dependent.is_none() => {
                let v = value()?;
                o.dependent = Some(Dependent::from_name(&v).ok_or_else(|| {
                    format!("`--dependent {v}` is not a mode (offer, refuse, leave)")
                })?);
            }
            "--expect" if o.expect.is_none() => {
                let v = value()?;
                o.expect = Some(state_named(&v).ok_or_else(|| {
                    format!(
                        "`--expect {v}` is not a state ({})",
                        State::ALL.map(State::name).join(", ")
                    )
                })?);
            }
            "--accept" if !o.accept => o.accept = true,
            "--build" if !o.build => o.build = true,
            "--test" => {
                let v = value()?;
                if o.tests.contains(&v) {
                    return Err(twice());
                }
                o.tests.push(v);
            }
            "--skip-census" if !o.skip_census => o.skip_census = true,
            "-j" if o.jobs.is_none() => {
                let v = value()?;
                let n = v
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
                    .ok_or_else(|| format!("-j: `{v}` is not a positive integer"))?;
                o.jobs = Some(n);
            }
            "--slip" if o.slip.is_none() => o.slip = Some(PathBuf::from(value()?)),
            "--from" | "--to" | "--kind" | "--dependent" | "--expect" | "--accept" | "--build"
            | "--skip-census" | "-j" | "--slip" => return Err(twice()),
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    o.from = from.ok_or("missing `--from <name>`")?;
    o.to = to.ok_or("missing `--to <identifier>`")?;
    if !o.tests.is_empty() && !o.build {
        return Err("`--test` runs a test binary of `--build`'s tree: give `--build`".to_owned());
    }
    Ok((corpus, o))
}

fn identifier(s: &str) -> bool {
    let mut b = s.bytes();
    b.next().is_some_and(|c| c == b'_' || c.is_ascii_alphabetic())
        && b.all(|c| c == b'_' || c.is_ascii_alphanumeric())
}

/// `<target>` of the result file's name: `--from` without a leading `::`,
/// each `::` written `.`. `--from` must be identifiers joined by `::`
/// (the names a rename takes), so the file name is a plain name.
pub fn target_name(from: &str) -> Result<String, String> {
    let bare = from.strip_prefix("::").unwrap_or(from);
    let parts: Vec<&str> = bare.split("::").collect();
    if parts.iter().all(|p| identifier(p)) {
        Ok(parts.join("."))
    } else {
        Err(format!("`--from {from}` is not a qualified name (identifiers joined by `::`)"))
    }
}

// ---------------------------------------------------------------------------
// Paths

/// What the command makes under the corpus directory `dir`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// `<dir>/slip-store`.
    pub store: PathBuf,
    /// `<dir>/rename`: the patches and overlay files.
    pub files: PathBuf,
    /// `<dir>/rename/<target>.patch`.
    pub patch: PathBuf,
    /// `<dir>/rename/<target>.vfs.json`.
    pub vfs: PathBuf,
    /// `<dir>/rename-copy`.
    pub copy: PathBuf,
    /// `<dir>/rename-build`.
    pub build: PathBuf,
    /// `<dir>/rename-build/slip-store`: the store of the inverse rename.
    pub back_store: PathBuf,
}

impl Paths {
    pub fn new(dir: &Path, target: &str) -> Paths {
        let files = dir.join("rename");
        let build = dir.join("rename-build");
        Paths {
            store: dir.join("slip-store"),
            patch: files.join(format!("{target}.patch")),
            vfs: files.join(format!("{target}.vfs.json")),
            files,
            copy: dir.join("rename-copy"),
            back_store: build.join("slip-store"),
            build,
        }
    }
}

/// `bench/results/<corpus>.rename.<target>.json` in the repository.
pub fn result_path(repo: &Path, corpus: &str, target: &str) -> PathBuf {
    repo.join("bench").join("results").join(format!("{corpus}.rename.{target}.json"))
}

/// The same path with `.new` appended: where a run's file goes when it does
/// not replace the one there.
pub fn new_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".new");
    PathBuf::from(s)
}

// ---------------------------------------------------------------------------
// Checks

/// How a check ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ok(String),
    Fail(String),
    /// Not asked for (`--accept`, `--build`).
    Skipped(String),
    /// An earlier check failed.
    NotRun,
}

impl Outcome {
    pub fn word(&self) -> &'static str {
        match self {
            Outcome::Ok(_) => "ok",
            Outcome::Fail(_) => "FAIL",
            Outcome::Skipped(_) => "skipped",
            Outcome::NotRun => "not run",
        }
    }

    /// The name in the result file.
    pub fn name(&self) -> &'static str {
        match self {
            Outcome::Ok(_) => "ok",
            Outcome::Fail(_) => "fail",
            Outcome::Skipped(_) => "skipped",
            Outcome::NotRun => "not_run",
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            Outcome::Ok(d) | Outcome::Fail(d) | Outcome::Skipped(d) => d,
            Outcome::NotRun => "an earlier check failed",
        }
    }
}

/// One of the six checks, in order: `coverage`, `state`, `determinism`,
/// `accept`, `build`, `back`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    pub outcome: Outcome,
    pub wall_ns: u64,
}

impl Check {
    /// `check <name>: <word> (<detail>)`.
    pub fn line(&self) -> String {
        format!("check {}: {} ({})", self.name, self.outcome.word(), self.outcome.detail())
    }
}

/// Pre-flight database check (`spec/harness.md` §6.5): before `slip` runs,
/// every database entry's `directory` must exist and be a directory, and its
/// `file` (resolved against `directory` when relative) must exist. Returns
/// `Err` naming the count and the first [`DB_LISTED`] failing entries.
pub fn check_database(path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: cannot read: {e}", path.display()))?;
    let doc = json::parse(&bytes).map_err(|e| format!("{}: not JSON: {e}", path.display()))?;
    let Some(entries) = doc.as_array() else {
        return Err(format!("{}: not a JSON array", path.display()));
    };
    let mut dir_cache: BTreeMap<&str, Result<(), String>> = BTreeMap::new();
    let mut broken = 0usize;
    let mut first: Vec<String> = Vec::new();
    let mut record = |line: String| {
        broken += 1;
        if first.len() < DB_LISTED {
            first.push(line);
        }
    };
    for (i, entry) in entries.iter().enumerate() {
        if entry.as_object().is_none() {
            record(format!("entry {i}: not a JSON object"));
            continue;
        }
        let Some(dir) = entry.get("directory").and_then(Value::as_str) else {
            record(format!("entry {i}: missing `directory`"));
            continue;
        };
        if dir.is_empty() {
            record(format!("entry {i}: empty `directory`"));
            continue;
        }
        let dir_res = dir_cache.entry(dir).or_insert_with(|| {
            if !Path::new(dir).is_absolute() {
                return Err("not an absolute path".to_owned());
            }
            match std::fs::metadata(dir) {
                Ok(m) if m.is_dir() => Ok(()),
                Ok(_) => Err("not a directory".to_owned()),
                Err(e) => Err(e.to_string()),
            }
        });
        if let Err(why) = dir_res {
            record(format!("{dir}: {why}"));
            continue;
        }
        let Some(file) = entry.get("file").and_then(Value::as_str) else {
            record(format!("{dir}: missing `file`"));
            continue;
        };
        if file.is_empty() {
            record(format!("{dir}: empty `file`"));
            continue;
        }
        let p = Path::new(file);
        let resolved = if p.is_absolute() { p.to_path_buf() } else { Path::new(dir).join(p) };
        match std::fs::metadata(&resolved) {
            Ok(m) if m.is_file() => {}
            Ok(_) => record(format!("{}: not a regular file", resolved.display())),
            Err(e) => record(format!("{}: {e}", resolved.display())),
        }
    }
    if broken == 0 {
        return Ok(());
    }
    let noun = if broken == 1 { "entry" } else { "entries" };
    let mut msg = format!("{broken} database {noun} cannot run: {}", first[0]);
    for line in &first[1..] {
        msg.push_str("\n  ");
        msg.push_str(line);
    }
    Err(msg)
}

struct CoverageIssues {
    unexpected_excl: Vec<(String, PlanReason, String)>,
    mismatched_excl: Vec<(String, PlanReason, String, String)>,
    unexpected: Vec<(String, String, String)>,
    mismatched: Vec<(String, Status, String, String)>,
}

fn collect_excluded(
    plan: &Plan,
    src: &Path,
    expected_excluded: &[ExpectedExcluded],
    issues: &mut CoverageIssues,
) -> Vec<String> {
    let mut non_compiles = Vec::new();
    let expected_map: BTreeMap<&str, PlanReason> =
        expected_excluded.iter().map(|e| (e.path.as_str(), e.reason)).collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for ex in &plan.excluded {
        let ex_path = Path::new(OsStr::from_bytes(&ex.file));
        let rel = if ex_path.is_absolute() {
            ex_path.strip_prefix(src).ok().and_then(Path::to_str)
        } else {
            ex_path.to_str().filter(|s| !s.is_empty())
        };
        let display_path = if ex.file.is_empty() {
            format!("entry {}", ex.entry)
        } else {
            rel.map_or_else(|| perf::render::text(&ex.file), str::to_owned)
        };
        // List every such entry, including explicit expectations. This
        // inventory is independent of the cap on failure diagnostics.
        let non_compile = ex.reason == PlanReason::NotACompile;
        if non_compile {
            non_compiles
                .push(format!("  excluded {display_path}: {}", perf::reason_name(ex.reason)));
        }
        let first_detail = ex.detail.lines().next().unwrap_or("").to_owned();
        if let Some(r) = rel
            && let Some(&want) = expected_map.get(r)
        {
            seen.insert(r);
            if ex.reason != want {
                issues.mismatched_excl.push((
                    r.to_owned(),
                    want,
                    perf::reason_name(ex.reason).to_owned(),
                    first_detail,
                ));
            }
        } else if !non_compile {
            issues.unexpected_excl.push((display_path, ex.reason, first_detail));
        }
    }
    for e in expected_excluded {
        if !seen.contains(e.path.as_str()) {
            issues.mismatched_excl.push((
                e.path.clone(),
                e.reason,
                "not excluded".to_owned(),
                String::new(),
            ));
        }
    }
    non_compiles
}

fn collect_observers(
    loaded: &perf::Loaded,
    src: &Path,
    expected_unparsed: &[ExpectedUnparsed],
    issues: &mut CoverageIssues,
) -> usize {
    let expected_map: BTreeMap<&str, Status> =
        expected_unparsed.iter().map(|e| (e.path.as_str(), e.status)).collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut ok_count = 0usize;
    for o in &loaded.plan.observers {
        let main_path = Path::new(OsStr::from_bytes(&o.main.path));
        let rel = main_path.strip_prefix(src).ok().and_then(Path::to_str);
        let display_path = rel.map_or_else(|| perf::render::text(&o.main.path), str::to_owned);
        let (actual_status, outcome_name, first_err) = match invariants::side(loaded, &o.id) {
            Side::Shard(status, _) => {
                let first = loaded
                    .shards
                    .get(&o.id)
                    .and_then(Option::as_ref)
                    .map_or("", |s| s.outcome.message.lines().next().unwrap_or(""));
                (Some(status), perf::status_name(status).to_owned(), first.to_owned())
            }
            Side::NoJob => (None, "no job".to_owned(), String::new()),
            Side::NoShard(end) => {
                (None, format!("no shard ({})", perf::end_name(end)), String::new())
            }
            Side::Absent(_) => (None, "missing shard".to_owned(), String::new()),
            Side::Other(_) => (None, "other shard".to_owned(), String::new()),
        };
        if let Some(r) = rel
            && let Some(&want) = expected_map.get(r)
        {
            seen.insert(r);
            if actual_status != Some(want) {
                issues.mismatched.push((r.to_owned(), want, outcome_name, first_err));
            }
        } else if actual_status == Some(Status::Ok) {
            ok_count += 1;
        } else {
            issues.unexpected.push((display_path, outcome_name, first_err));
        }
    }
    for e in expected_unparsed {
        if !seen.contains(e.path.as_str()) {
            issues.mismatched.push((
                e.path.clone(),
                e.status,
                "absent from plan".to_owned(),
                String::new(),
            ));
        }
    }
    ok_count
}

fn format_coverage_failure(
    issues: &CoverageIssues,
    expected_unparsed: usize,
    expected_excluded: usize,
) -> (String, Vec<String>) {
    let total_issues = issues.unexpected_excl.len()
        + issues.mismatched_excl.len()
        + issues.unexpected.len()
        + issues.mismatched.len();
    let mut lines = Vec::new();
    let mut push_line = |line: String| {
        if lines.len() < COVERAGE_LISTED {
            lines.push(line);
        }
    };
    let with_tail = |head: String, tail: &str| {
        if tail.is_empty() {
            head
        } else {
            format!("{head}: {}", perf::render::text(tail.as_bytes()))
        }
    };
    for (path, reason, detail) in &issues.unexpected_excl {
        push_line(with_tail(format!("  excluded {path}: {}", perf::reason_name(*reason)), detail));
    }
    for (path, want, actual, detail) in &issues.mismatched_excl {
        push_line(with_tail(
            format!("  excluded {path}: {actual} (expected {})", perf::reason_name(*want)),
            detail,
        ));
    }
    for (path, outcome, err) in &issues.unexpected {
        push_line(with_tail(format!("  {path}: {outcome}"), err));
    }
    for (path, want, outcome, err) in &issues.mismatched {
        push_line(with_tail(
            format!("  {path}: {outcome} (expected {})", perf::status_name(*want)),
            err,
        ));
    }
    if total_issues > COVERAGE_LISTED {
        lines.push(format!("  (+{} more)", total_issues - COVERAGE_LISTED));
    }
    let detail = if !issues.unexpected_excl.is_empty() {
        let n = issues.unexpected_excl.len();
        let noun = if n == 1 { "entry" } else { "entries" };
        format!("{n} database {noun} excluded beyond the expected {expected_excluded}")
    } else if !issues.mismatched_excl.is_empty() {
        let (path, _, actual, _) = &issues.mismatched_excl[0];
        if issues.mismatched_excl.len() == 1 {
            format!("expected excluded entry {path} is {actual}")
        } else {
            format!(
                "expected excluded entry {path} is {actual} (+{} more)",
                issues.mismatched_excl.len() - 1
            )
        }
    } else if !issues.unexpected.is_empty() {
        let n = issues.unexpected.len();
        let noun = if n == 1 { "observer" } else { "observers" };
        format!("{n} {noun} not ok beyond the expected {expected_unparsed}")
    } else {
        let (path, _, outcome, _) = &issues.mismatched[0];
        if issues.mismatched.len() == 1 {
            format!("expected unparsed observer {path} is {outcome}")
        } else {
            format!(
                "expected unparsed observer {path} is {outcome} (+{} more)",
                issues.mismatched.len() - 1
            )
        }
    };
    (detail, lines)
}

/// Check 1 (`coverage`, `spec/harness.md` §6.5): require the listed exclusions
/// and non-`ok` observers with their exact reasons and outcomes. Additional
/// `not_a_compile` entries are allowed. Return their full inventory, followed
/// by at most [`COVERAGE_LISTED`] failures and a count of any further failures.
pub fn check_coverage(
    loaded: &perf::Loaded,
    src: &Path,
    expected_unparsed: &[ExpectedUnparsed],
    expected_excluded: &[ExpectedExcluded],
) -> (Outcome, Vec<String>) {
    let mut issues = CoverageIssues {
        unexpected_excl: Vec::new(),
        mismatched_excl: Vec::new(),
        unexpected: Vec::new(),
        mismatched: Vec::new(),
    };
    let mut lines = collect_excluded(&loaded.plan, src, expected_excluded, &mut issues);
    let count = lines.len();
    let ok_count = collect_observers(loaded, src, expected_unparsed, &mut issues);
    if issues.unexpected_excl.is_empty()
        && issues.mismatched_excl.is_empty()
        && issues.unexpected.is_empty()
        && issues.mismatched.is_empty()
    {
        let total = loaded.plan.observers.len();
        let obs_noun = if total == 1 { "observer" } else { "observers" };
        let mut notes = Vec::new();
        if !expected_unparsed.is_empty() {
            notes.push(format!("{} expected unparsed", expected_unparsed.len()));
        }
        if !expected_excluded.is_empty() {
            notes.push(format!("{} expected excluded", expected_excluded.len()));
        }
        let detail = if notes.is_empty() {
            format!("{ok_count} of {total} {obs_noun} ok")
        } else {
            format!("{ok_count} of {total} {obs_noun} ok ({})", notes.join(", "))
        };
        return (Outcome::Ok(format!("{detail}, {count} not_a_compile")), lines);
    }
    let (detail, failures) =
        format_coverage_failure(&issues, expected_unparsed.len(), expected_excluded.len());
    lines.extend(failures);
    (Outcome::Fail(format!("{detail}, {count} not_a_compile")), lines)
}

/// A state that permits a patch: verified, with residue, or by outcome.
fn accepted(state: State) -> bool {
    matches!(state, State::Verified | State::VerifiedWithResidue | State::VerifiedByOutcome)
}

/// The `build` check's outcome, and what it did for the candidate's
/// judgement (`spec/edits.md` §8.6): whether the copy built, and whether
/// the `--test` binaries passed (`not_run` without `--test`, or when the
/// build failed). The outcome fails when the build or a test fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildCheck {
    pub outcome: Outcome,
    pub build: candidate::Ran,
    pub tests: candidate::Ran,
}

impl BuildCheck {
    /// A check that did not build (skipped, not run, or failed before a
    /// build ran): nothing is judged by it.
    fn none(outcome: Outcome) -> BuildCheck {
        BuildCheck { outcome, build: candidate::Ran::NotRun, tests: candidate::Ran::NotRun }
    }

    /// A build that ran and failed.
    fn failed(why: String) -> BuildCheck {
        BuildCheck {
            outcome: Outcome::Fail(why),
            build: candidate::Ran::Failed,
            tests: candidate::Ran::NotRun,
        }
    }
}

/// The judgement of the candidate of a result in `state` by the `build`
/// check (`spec/edits.md` §8.6): `None` when the build did not run. A
/// candidate that builds and ran no test is counted apart
/// ([`Judged::AcceptedBuildsUntested`], [`Judged::RefusedBuildsUntested`]).
pub fn judge_build(state: State, b: &BuildCheck) -> Option<Judged> {
    Judged::of(accepted(state), b.build, b.tests)
}

/// Whether one run of a gtest binary passed: it exited 0 in time, wrote
/// its report, and no test in it failed. A test binary is not compared
/// with a run before the rename: a test that fails on the corpus as
/// fetched fails every candidate.
pub fn tests_passed(
    exit: Option<i32>,
    timed_out: bool,
    report: Option<&BTreeMap<String, TestOutcome>>,
) -> bool {
    exit == Some(0)
        && !timed_out
        && report.is_some_and(|r| !r.is_empty() && r.values().all(|o| *o != TestOutcome::Failed))
}

/// Whether a check before `build` that failed stops it: any but `state`
/// (`spec/edits.md` §8.6: the candidate is built whatever the state).
pub fn build_blocked(checks: &[Check]) -> bool {
    checks.iter().any(|c| c.name != "state" && matches!(c.outcome, Outcome::Fail(_)))
}

/// Whether the state named `name` is accepted ([`accepted`]).
pub fn accepted_name(name: &str) -> bool {
    state_named(name).is_some_and(accepted)
}

/// Check 2 (`state`): the state is `expect`, or `verified`,
/// `verified_with_residue` or `verified_by_outcome` without one.
pub fn check_state(state: State, expect: Option<State>) -> Outcome {
    let ok = match expect {
        Some(e) => state == e,
        None => accepted(state),
    };
    let wanted =
        expect.map_or("verified, verified_with_residue or verified_by_outcome", State::name);
    if ok {
        Outcome::Ok(state.name().to_owned())
    } else {
        Outcome::Fail(format!("state {}, expected {wanted}", state.name()))
    }
}

// ---------------------------------------------------------------------------
// The records of a run

/// What the command reads back from the store after `slip rename`: the
/// result, its edit set, the transform run record that names the result,
/// and the measurements of the phase run records it names.
#[derive(Debug, Clone)]
pub struct Records {
    pub result_id: Digest,
    pub result: TransformResult,
    pub set: EditSet,
    pub run: TransformRun,
    /// Path of the map phase run record named by `run`, if any.
    pub map_run: Option<PathBuf>,
    /// `(step name, measured)` for each step with a phase run record.
    pub phases: Vec<(&'static str, Measured)>,
}

fn is_run(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e == "run")
}

fn names_in(dir: &Path) -> Result<Vec<String>, String> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let e = e.map_err(|e| format!("{}: {e}", dir.display()))?;
        if let Some(n) = e.file_name().to_str() {
            v.push(n.to_owned());
        }
    }
    v.sort();
    Ok(v)
}

/// Reads the records of the result `result_id` (as printed) from `store`.
pub fn read_records(store: &Path, result_id: &str) -> Result<Records, String> {
    let (_, result) = read_result(store, result_id)?;
    let id = crate::transform::run::digest("result", result_id)?;
    let (_, set) =
        read_object(store, "edit set", ("edits", "edts"), &result.edits, EditSet::from_bytes)?;
    let runs = store.join("runs").join(result.plan.to_string());
    let names = names_in(&runs)?;
    let mut found: Option<TransformRun> = None;
    for n in names.iter().filter(|n| n.starts_with("transform.") && is_run(n)) {
        let p = runs.join(n);
        let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let r = TransformRun::from_bytes(&bytes).map_err(|e| format!("{}: {e}", p.display()))?;
        if r.result == Some(id)
            && found.as_ref().is_none_or(|f| r.started_unix_ns > f.started_unix_ns)
        {
            found = Some(r);
        }
    }
    let run = found.ok_or_else(|| {
        format!("{}: no transform run record names the result {id}", runs.display())
    })?;
    let mut map_run = None;
    let mut phases = Vec::new();
    for step in &run.steps {
        let Some(rid) = step.run else { continue };
        let prefix = match step.name {
            StepName::Map => "map.",
            StepName::Verify => "verify.",
            other => {
                return Err(format!(
                    "the transform run record's step `{}` names a run record",
                    other.name()
                ));
            }
        };
        let mut record = None;
        for n in names.iter().filter(|n| n.starts_with(prefix) && is_run(n)) {
            let p = runs.join(n);
            let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            if slip_model::formats::content_id(&bytes).ok() == Some(rid) {
                let parsed =
                    RunRecord::from_bytes(&bytes).map_err(|e| format!("{}: {e}", p.display()))?;
                record = Some((p, parsed));
                break;
            }
        }
        let (path, record) = record.ok_or_else(|| {
            format!("{}: no {} run record {rid}, which the transform run names", runs.display(), {
                step.name.name()
            })
        })?;
        if step.name == StepName::Map {
            map_run = Some(path);
        }
        phases.push((step.name.name(), perf::measured(&record)?));
    }
    Ok(Records { result_id: id, result, set, run, map_run, phases })
}

// ---------------------------------------------------------------------------
// The result file

fn int(n: u64) -> Value {
    Value::Int(i128::from(n))
}

fn obj(members: Vec<(&str, Value)>) -> Value {
    Value::Object(members.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn id_or_null(d: Option<Digest>) -> Value {
    d.map_or(Value::Null, |d| Value::Str(d.to_string()))
}

/// What the result file says of the run besides its records.
#[derive(Debug, Clone)]
pub struct Header<'a> {
    pub corpus: &'a Corpus,
    pub opts: &'a Options,
    /// `--owned`, relative to the source directory (`.` for itself).
    pub owned: Vec<String>,
}

/// The exact part of the result file: the members of [`EXACT`].
pub fn exact(r: &Records) -> Vec<(String, Value)> {
    let t = &r.result.tally;
    let counters =
        Value::Object(r.set.counters.iter().map(|c| (c.name.clone(), int(c.value))).collect());
    let tally = obj(vec![
        ("selected", int(t.selected)),
        ("unparsed", int(t.unparsed)),
        ("failed_runs", int(t.failed_runs)),
        ("error_reports", int(t.error_reports)),
        ("verified", int(t.verified)),
        ("unchanged", int(t.unchanged)),
        ("mismatch", int(t.mismatch)),
        ("not_parsed", int(t.not_parsed)),
        ("unverifiable", int(t.unverifiable)),
        ("never_parsed", int(t.never_parsed)),
        ("failed", int(t.failed)),
    ]);
    let agreement = obj(vec![
        ("stale", int(r.result.agreement.len() as u64)),
        ("unused_rules", int(r.result.unused.len() as u64)),
    ]);
    let s = &r.result.spellings;
    let spellings = obj(vec![
        ("obligations", int(s.obligations)),
        ("passed", int(s.passed)),
        ("failed", int(s.failed.len() as u64)),
    ]);
    let residue = Value::Object(
        Category::ALL
            .iter()
            .map(|c| {
                let n = r.result.residue.iter().filter(|e| e.category == *c).count() as u64;
                (c.name().to_owned(), int(n))
            })
            .collect(),
    );
    vec![
        ("state".to_owned(), Value::Str(r.result.state.name().to_owned())),
        ("counters".to_owned(), counters),
        ("tally".to_owned(), tally),
        ("agreement".to_owned(), agreement),
        ("spellings".to_owned(), spellings),
        ("residue".to_owned(), residue),
        ("not_plain_at_macro".to_owned(), int(not_plain_at_macro(&r.set))),
    ]
}

/// The refusals of `set` with reason `not_plain` at a macro invocation
/// (`spec/edits.md` §6): the sites a rename leaves because a macro wrote
/// them, which demo-2's record counts.
pub fn not_plain_at_macro(set: &EditSet) -> u64 {
    set.refusals.iter().filter(|r| r.reason == Reason::NotPlain && r.macro_site.is_some()).count()
        as u64
}

/// The result file (`spec/harness.md` §6.5): the run's identity, the
/// checks, the exact part ([`exact`]) and the measurements (`measured`:
/// wall time, cpu time and peak resident size of the coordinator per step
/// of the transform run record, the phases' measurements, and each check's
/// wall time), which are reported and never compared.
pub fn result_json(h: &Header<'_>, r: &Records, checks: &[Check]) -> Value {
    let s = |t: &str| Value::Str(t.to_owned());
    let run = &r.run;
    let steps = run
        .steps
        .iter()
        .map(|st| {
            obj(vec![
                ("step", s(st.name.name())),
                ("wall_ns", int(st.wall_ns)),
                ("cpu_ns", int(st.cpu_ns)),
                ("peak_rss", int(st.peak_rss)),
            ])
        })
        .collect();
    let phases = r
        .phases
        .iter()
        .map(|(name, m)| {
            obj(vec![
                ("phase", s(name)),
                ("wall_ns", int(m.wall_ns)),
                ("cpu_ns", int(m.cpu_ns)),
                ("peak_rss_max", int(m.peak_rss_max)),
                ("peak_rss_sum", int(m.peak_rss_sum)),
                ("workers_max", int(m.workers_max)),
                ("cores", int(m.cores)),
                ("memory_budget", int(m.memory_budget)),
            ])
        })
        .collect();
    let check_times = checks
        .iter()
        .map(|c| obj(vec![("check", s(c.name)), ("wall_ns", int(c.wall_ns))]))
        .collect();
    let o = h.opts;
    let mut doc = vec![
        ("corpus".to_owned(), s(&h.corpus.name)),
        ("pin".to_owned(), s(&h.corpus.tag)),
        ("from".to_owned(), s(&o.from)),
        ("to".to_owned(), s(&o.to)),
        ("kind".to_owned(), o.kind.as_deref().map_or(Value::Null, s)),
        (
            "options".to_owned(),
            obj(vec![
                ("owned", Value::Array(h.owned.iter().map(|p| s(p)).collect())),
                ("expect", o.expect.map_or(Value::Null, |e| s(e.name()))),
                ("accept", Value::Bool(o.accept)),
                ("build", Value::Bool(o.build)),
                ("skip_census", Value::Bool(o.skip_census)),
                ("jobs", o.jobs.map_or(Value::Null, |j| int(j as u64))),
            ]),
        ),
        ("tool_slip".to_owned(), s(&run.tool_slip)),
        ("tool_kiln".to_owned(), s(&run.tool_kiln)),
        ("plan".to_owned(), s(&r.result.plan.to_string())),
        ("round".to_owned(), int(r.result.round)),
        ("transform".to_owned(), s(&r.result.transform.to_string())),
        ("edits".to_owned(), s(&r.result.edits.to_string())),
        ("declared".to_owned(), id_or_null(r.result.declared)),
        ("overlay".to_owned(), id_or_null(r.result.overlay)),
        ("result".to_owned(), s(&r.result_id.to_string())),
        (
            "checks".to_owned(),
            Value::Array(
                checks
                    .iter()
                    .map(|c| {
                        obj(vec![
                            ("check", s(c.name)),
                            ("outcome", s(c.outcome.name())),
                            ("detail", s(c.outcome.detail())),
                        ])
                    })
                    .collect(),
            ),
        ),
    ];
    doc.extend(exact(r));
    doc.push((
        "measured".to_owned(),
        obj(vec![
            ("wall_ns", int(run.wall_ns)),
            ("steps", Value::Array(steps)),
            ("phases", Value::Array(phases)),
            ("checks", Value::Array(check_times)),
        ]),
    ));
    Value::Object(doc)
}

fn compact(v: Option<&Value>) -> String {
    v.map_or("absent".to_owned(), |v| json::write_compact(v).unwrap_or_else(|e| e.to_string()))
}

/// The differences of the exact members ([`EXACT`]) between the file
/// already there (`old`) and this run's (`new`): one line per member that
/// differs, `<member>[.<name>]: <old> -> <new>`, an object compared member
/// by member. Times and sizes are not compared.
pub fn exact_differences(old: &Value, new: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for key in EXACT {
        let (a, b) = (old.get(key), new.get(key));
        match (a.and_then(Value::as_object), b.and_then(Value::as_object)) {
            (Some(ao), Some(bo)) => {
                let mut names: Vec<&str> =
                    ao.iter().chain(bo.iter()).map(|(k, _)| k.as_str()).collect();
                names.sort_unstable();
                names.dedup();
                for n in names {
                    let (x, y) = (a.and_then(|v| v.get(n)), b.and_then(|v| v.get(n)));
                    if x != y {
                        out.push(format!("{key}.{n}: {} -> {}", compact(x), compact(y)));
                    }
                }
            }
            _ if a != b => out.push(format!("{key}: {} -> {}", compact(a), compact(b))),
            _ => {}
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Files: the copy, its comparison, sizes

/// Copies the directory `from` to `to`, which must not exist, as `cp -a`
/// would: directories, regular files with their bytes, permissions and
/// modification time, and symbolic links as links. Every file is a new
/// file whose bytes are read and written here: never a hard link, never a
/// reflink or an in-kernel copy (on this workspace's mount a replaced
/// hard-linked name can show another entry's bytes). The top-level entry
/// named `skip` is not copied. Any other kind of file is an error. Returns
/// the files and the bytes copied.
pub fn copy_tree(from: &Path, to: &Path, skip: Option<&str>) -> Result<(u64, u64), String> {
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(format!("{} exists already", to.display()));
    }
    let mut n = (0, 0);
    copy_dir(from, to, skip, &mut n)?;
    Ok(n)
}

fn copy_dir(from: &Path, to: &Path, skip: Option<&str>, n: &mut (u64, u64)) -> Result<(), String> {
    let meta = std::fs::metadata(from).map_err(|e| format!("{}: {e}", from.display()))?;
    std::fs::create_dir(to).map_err(|e| format!("cannot create {}: {e}", to.display()))?;
    let mut entries = Vec::new();
    for e in std::fs::read_dir(from).map_err(|e| format!("cannot read {}: {e}", from.display()))? {
        let e = e.map_err(|e| format!("cannot read {}: {e}", from.display()))?;
        if skip.is_some_and(|s| e.file_name() == OsStr::new(s)) {
            continue;
        }
        entries.push(e.file_name());
    }
    entries.sort();
    for name in entries {
        let (src, dst) = (from.join(&name), to.join(&name));
        let m = std::fs::symlink_metadata(&src).map_err(|e| format!("{}: {e}", src.display()))?;
        let kind = m.file_type();
        if kind.is_dir() {
            copy_dir(&src, &dst, None, n)?;
        } else if kind.is_symlink() {
            let target = std::fs::read_link(&src).map_err(|e| format!("{}: {e}", src.display()))?;
            std::os::unix::fs::symlink(&target, &dst)
                .map_err(|e| format!("cannot create {}: {e}", dst.display()))?;
        } else if kind.is_file() {
            n.1 += copy_file(&src, &dst, &m)?;
            n.0 += 1;
        } else {
            return Err(format!("{}: not a file, a directory or a symbolic link", src.display()));
        }
    }
    // Last, so that a read-only directory could be filled.
    std::fs::set_permissions(to, meta.permissions())
        .map_err(|e| format!("cannot set the mode of {}: {e}", to.display()))
}

fn copy_file(src: &Path, dst: &Path, m: &std::fs::Metadata) -> Result<u64, String> {
    let mut input = std::fs::File::open(src).map_err(|e| format!("{}: {e}", src.display()))?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)
        .map_err(|e| format!("cannot create {}: {e}", dst.display()))?;
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        let k = input.read(&mut buf).map_err(|e| format!("{}: {e}", src.display()))?;
        if k == 0 {
            break;
        }
        output.write_all(&buf[..k]).map_err(|e| format!("{}: {e}", dst.display()))?;
        total += k as u64;
    }
    if let Ok(t) = m.modified() {
        output
            .set_times(std::fs::FileTimes::new().set_modified(t))
            .map_err(|e| format!("cannot set the time of {}: {e}", dst.display()))?;
    }
    drop(output);
    std::fs::set_permissions(dst, m.permissions())
        .map_err(|e| format!("cannot set the mode of {}: {e}", dst.display()))?;
    Ok(total)
}

/// The differences between the trees `a` (the source; its top-level entry
/// `skip_a` left out) and `b`: a path in one only, of another kind in the
/// other, a regular file with other bytes, a link with another target.
/// Modes and times are not compared. Returns the count of differences and
/// the first `limit` as lines, in path order.
pub fn tree_differences(
    a: &Path,
    b: &Path,
    skip_a: Option<&str>,
    limit: usize,
) -> Result<(u64, Vec<String>), String> {
    let mut d = (0u64, Vec::new());
    diff_dir(a, b, Path::new(""), skip_a, limit, &mut d)?;
    Ok(d)
}

fn listing(dir: &Path, skip: Option<&str>) -> Result<Vec<OsString>, String> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))? {
        let e = e.map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
        if skip.is_none_or(|s| e.file_name() != OsStr::new(s)) {
            v.push(e.file_name());
        }
    }
    v.sort();
    Ok(v)
}

#[derive(PartialEq, Eq)]
enum Kind {
    Dir,
    File,
    Link,
    Other,
}

fn kind_of(p: &Path) -> Result<Kind, String> {
    let t = std::fs::symlink_metadata(p).map_err(|e| format!("{}: {e}", p.display()))?.file_type();
    Ok(if t.is_dir() {
        Kind::Dir
    } else if t.is_symlink() {
        Kind::Link
    } else if t.is_file() {
        Kind::File
    } else {
        Kind::Other
    })
}

/// Reads into `buf` until it is full or the file ends; the bytes read.
fn fill(f: &mut std::fs::File, buf: &mut [u8], path: &Path) -> Result<usize, String> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Ok(n)
}

fn same_bytes(left: &Path, right: &Path) -> Result<bool, String> {
    let open = |p: &Path| std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()));
    let (mut fl, mut fr) = (open(left)?, open(right)?);
    let len = |f: &std::fs::File, p: &Path| {
        f.metadata().map(|m| m.len()).map_err(|e| format!("{}: {e}", p.display()))
    };
    if len(&fl, left)? != len(&fr, right)? {
        return Ok(false);
    }
    let (mut bl, mut br) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let nl = fill(&mut fl, &mut bl, left)?;
        let nr = fill(&mut fr, &mut br, right)?;
        if nl != nr || bl[..nl] != br[..nr] {
            return Ok(false);
        }
        if nl == 0 {
            return Ok(true);
        }
    }
}

fn diff_dir(
    src: &Path,
    copy: &Path,
    rel: &Path,
    skip_a: Option<&str>,
    limit: usize,
    d: &mut (u64, Vec<String>),
) -> Result<(), String> {
    let say = |d: &mut (u64, Vec<String>), line: String| {
        d.0 += 1;
        if d.1.len() < limit {
            d.1.push(line);
        }
    };
    let (la, lb) = (listing(src, skip_a)?, listing(copy, None)?);
    let mut names: Vec<&OsString> = la.iter().chain(lb.iter()).collect();
    names.sort();
    names.dedup();
    for name in names {
        let r = rel.join(name);
        let (pa, pb) = (src.join(name), copy.join(name));
        match (la.contains(name), lb.contains(name)) {
            (true, false) => say(d, format!("{}: only in the source", r.display())),
            (false, true) => say(d, format!("{}: only in the copy", r.display())),
            _ => {
                let (ka, kb) = (kind_of(&pa)?, kind_of(&pb)?);
                if ka != kb {
                    say(d, format!("{}: of another kind in the copy", r.display()));
                    continue;
                }
                match ka {
                    Kind::Dir => diff_dir(&pa, &pb, &r, None, limit, d)?,
                    Kind::File => {
                        if !same_bytes(&pa, &pb)? {
                            say(d, format!("{}: other bytes", r.display()));
                        }
                    }
                    Kind::Link => {
                        let t = |p: &Path| {
                            std::fs::read_link(p).map_err(|e| format!("{}: {e}", p.display()))
                        };
                        if t(&pa)? != t(&pb)? {
                            say(d, format!("{}: a link to another target", r.display()));
                        }
                    }
                    Kind::Other => say(d, format!("{}: not a file", r.display())),
                }
            }
        }
    }
    Ok(())
}

/// The bytes of the regular files under `dir`, its top-level entry `skip`
/// left out (what [`copy_tree`] copies).
pub fn tree_size(dir: &Path, skip: Option<&str>) -> Result<u64, String> {
    let mut total = 0u64;
    for name in listing(dir, skip)? {
        let p = dir.join(&name);
        let m = std::fs::symlink_metadata(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        if m.is_dir() {
            total += tree_size(&p, None)?;
        } else if m.is_file() {
            total += m.len();
        }
    }
    Ok(total)
}

/// The available bytes of the file system of `dir`, from the output of
/// `df -Pk <dir>`: the fourth column of its second line, in KiB.
pub fn parse_df(text: &str) -> Option<u64> {
    let line = text.lines().nth(1)?;
    let kib: u64 = line.split_whitespace().nth(3)?.parse().ok()?;
    kib.checked_mul(1024)
}

// ---------------------------------------------------------------------------
// --accept

/// The clang VFS overlay file (YAML's JSON form) that maps each `(path,
/// blob)`, both absolute, to the blob: one directory entry per directory,
/// with `use-external-names` off so that clang names the overlay path.
pub fn vfs_overlay(files: &[(Vec<u8>, PathBuf)]) -> Result<String, String> {
    let utf8 = |b: &[u8]| {
        std::str::from_utf8(b).map(str::to_owned).map_err(|_| {
            format!("{} cannot be written in a VFS overlay: not UTF-8", String::from_utf8_lossy(b))
        })
    };
    let mut dirs: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (path, blob) in files {
        let p = utf8(path)?;
        let (dir, base) = p
            .rsplit_once('/')
            .filter(|(_, b)| !b.is_empty())
            .ok_or_else(|| format!("{p}: not an absolute path of a file"))?;
        let dir = if dir.is_empty() { "/".to_owned() } else { dir.to_owned() };
        let blob = utf8(blob.as_os_str().as_bytes())?;
        dirs.entry(dir).or_default().push(obj(vec![
            ("name", Value::Str(base.to_owned())),
            ("type", Value::Str("file".to_owned())),
            ("external-contents", Value::Str(blob)),
        ]));
    }
    let roots = dirs
        .into_iter()
        .map(|(dir, contents)| {
            obj(vec![
                ("name", Value::Str(dir)),
                ("type", Value::Str("directory".to_owned())),
                ("contents", Value::Array(contents)),
            ])
        })
        .collect();
    let doc = obj(vec![
        ("version", int(0)),
        ("case-sensitive", Value::Str("true".to_owned())),
        ("use-external-names", Value::Bool(false)),
        ("roots", Value::Array(roots)),
    ]);
    json::write_pretty(&doc).map_err(|e| format!("the VFS overlay: {e}"))
}

/// Substrings of clang's standard error that mark a compiler crash even when
/// the driver exits with status 1 (`spec/harness.md` §6.5).
pub const CRASH_MARKERS: [&str; 2] =
    ["PLEASE submit a bug report", "frontend command failed due to signal"];

/// Whether `stderr` contains clang's crash diagnostic text.
pub fn has_crash_text(stderr: &str) -> bool {
    CRASH_MARKERS.iter().any(|m| stderr.contains(m))
}

/// How one clang run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    /// Exited (with status `Some(c)` or a signal `None`) with crash text on
    /// standard error.
    Crashed(Option<i32>),
    Killed,
    TimedOut,
}

impl Exit {
    fn text(&self) -> String {
        match self {
            Exit::Code(c) => format!("exit {c}"),
            Exit::Crashed(Some(c)) => format!("crashed (exit {c})"),
            Exit::Crashed(None) => "crashed (killed)".to_owned(),
            Exit::Killed => "killed".to_owned(),
            Exit::TimedOut => format!("no end within {} s", CLANG_TIMEOUT.as_secs()),
        }
    }

    /// Only status `0` (accepted) and status `1` without crash text (rejected)
    /// may match across images; any other exit status, a signal, a timeout, or
    /// crash text on standard error is a failure of `--accept`.
    fn is_normal(&self) -> bool {
        matches!(self, Exit::Code(0 | 1))
    }
}

/// One command of the plan as `--accept` runs it.
#[derive(Debug, Clone)]
struct Unit {
    main: String,
    clang: PathBuf,
    command: slip_model::Command,
}

/// The unit's own arguments (its command without the compiler).
fn unit_args(u: &Unit) -> Vec<&OsStr> {
    u.command.argv.iter().skip(1).map(|a| OsStr::from_bytes(a)).collect()
}

/// One run of `u` on the pre-image, or with `vfs` on the post-image, with
/// [`judge::VERBOSE`]: the run must report the identified installation
/// ([`judge::Identified::check_run`]) before its exit counts.
fn clang_run(
    u: &Unit,
    identified: Option<&judge::Identified>,
    vfs: Option<&Path>,
    tmp: &Path,
) -> Result<(Exit, String), String> {
    let mut args = unit_args(u);
    if let Some(v) = vfs {
        args.push(OsStr::new("-ivfsoverlay"));
        args.push(v.as_os_str());
    }
    args.push(OsStr::new(judge::VERBOSE));
    let dir = Path::new(OsStr::from_bytes(&u.command.directory));
    let cmd = crate::transform::oracles::clang_command(&u.clang, &args, dir, tmp, None);
    match run_bounded(cmd, CLANG_TIMEOUT) {
        Ok(f) => {
            let err = String::from_utf8_lossy(&f.stderr);
            if let Some(id) = identified {
                id.check_run(&u.clang, &err, &u.main)?;
            }
            let crashed = has_crash_text(&err);
            let first = judge::first_error_line(&err);
            let exit = if crashed {
                Exit::Crashed(f.status.code())
            } else {
                f.status.code().map_or(Exit::Killed, Exit::Code)
            };
            Ok((exit, first))
        }
        Err(Bounded::TimedOut { .. }) => Ok((Exit::TimedOut, String::new())),
        Err(Bounded::Spawn(e)) => Err(format!("cannot run {}: {e}", u.clang.display())),
    }
}

type Pair = ((Exit, String), (Exit, String));

/// Evaluates the pre/post clang exit pairs of `--accept`, printing up to
/// [`LISTED`] failing commands. Only matching clean accepts (`exit 0`) or
/// matching clean rejections (`exit 1` without crash text) pass.
fn judge_accept(units: &[Unit], results: &[Pair], out: &mut dyn Write) -> Outcome {
    let mut both = 0u64;
    let mut crashed = 0u64;
    let mut differ = Vec::new();
    for (u, ((pre, pre_why), (post, post_why))) in units.iter().zip(results) {
        if pre == post && pre.is_normal() {
            both += u64::from(*pre == Exit::Code(1));
        } else {
            if !pre.is_normal() || !post.is_normal() {
                crashed += 1;
            }
            let why = if !pre.is_normal() {
                if pre_why.is_empty() { post_why } else { pre_why }
            } else if post_why.is_empty() {
                pre_why
            } else {
                post_why
            };
            differ.push(format!(
                "  {}: pre-image {}, post-image {}{}",
                u.main,
                pre.text(),
                post.text(),
                if why.is_empty() { String::new() } else { format!(": {why}") }
            ));
        }
    }
    for l in differ.iter().take(LISTED) {
        say(out, l);
    }
    if differ.is_empty() {
        Outcome::Ok(format!(
            "{} commands; {both} rejected on both images, none otherwise",
            units.len()
        ))
    } else if crashed > 0 {
        Outcome::Fail(format!(
            "{} of {} commands failed ({crashed} crashed or abnormal exit)",
            differ.len(),
            units.len()
        ))
    } else {
        Outcome::Fail(format!(
            "{} of {} commands end otherwise on the post-image",
            differ.len(),
            units.len()
        ))
    }
}

// ---------------------------------------------------------------------------
// The command

/// The environment the command reads.
#[derive(Debug, Clone, Default)]
pub struct Env {
    /// `$SLIP_CORPUS_DIR`.
    pub corpus_dir: Option<OsString>,
    /// `$CARGO_TARGET_DIR`, for the default `slip`.
    pub target_dir: Option<OsString>,
    /// `$PATH`, where the tools are looked up (the corpus's compilers,
    /// `cmake`, `make`, `patch`, `df`).
    pub path: Option<OsString>,
    /// `$MAKEFLAGS`, read only for the jobserver FIFO of `--build`.
    pub makeflags: Option<OsString>,
}

/// `cargo xtask corpus rename …` with the process's environment.
pub fn main(repo: &Path, args: &[String]) -> ExitCode {
    let env = Env {
        corpus_dir: std::env::var_os("SLIP_CORPUS_DIR"),
        target_dir: std::env::var_os("CARGO_TARGET_DIR"),
        path: std::env::var_os("PATH"),
        makeflags: std::env::var_os("MAKEFLAGS"),
    };
    let mut stdout = std::io::stdout();
    match run(repo, args, &env, &mut stdout) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(Failure::Usage(e)) => {
            eprintln!("xtask corpus rename: {e}\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Error(e)) => {
            eprintln!("xtask corpus rename: {e}");
            ExitCode::from(2)
        }
    }
}

/// Runs `args` (after `rename`), writing the lines to `out`. `Ok(false)`:
/// a check failed, or the counters differ from the file already there.
pub fn run(repo: &Path, args: &[String], env: &Env, out: &mut dyn Write) -> Result<bool, Failure> {
    let (name, opts) = parse_args(args).map_err(Failure::Usage)?;
    let target = target_name(&opts.from).map_err(Failure::Usage)?;
    if !identifier(&opts.to) {
        return Err(Failure::Usage(format!("`--to {}` is not an identifier", opts.to)));
    }
    let e = Failure::Error;
    let corpora = rows::load(repo).map_err(e)?;
    let c = rows::find(&corpora, &name).map_err(e)?;
    let root = corpus::corpus_root(repo, env.corpus_dir.as_deref()).map_err(e)?;
    let layout = Layout::new(&root, &c.name);
    let s = corpus::status(c, &layout);
    if !(s.configured && s.generated && matches!(s.database, Some(Ok(_)))) {
        return Err(Failure::Error(format!(
            "corpus `{}` is not configured: run `cargo xtask corpus configure {}`",
            c.name, c.name
        )));
    }
    let slip =
        slip_run::find_slip(repo, opts.slip.as_deref(), env.target_dir.as_deref()).map_err(e)?;
    let paths = Paths::new(&layout.dir, &target);
    let r = Rename { repo, c, layout, paths, opts: &opts, target, slip, env };
    r.execute(out).map_err(Failure::Error)
}

struct Rename<'a> {
    repo: &'a Path,
    c: &'a Corpus,
    layout: Layout,
    paths: Paths,
    opts: &'a Options,
    target: String,
    slip: PathBuf,
    env: &'a Env,
}

fn say(out: &mut dyn Write, line: &str) {
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn secs(t: Instant) -> String {
    format!("{:.1}s", t.elapsed().as_secs_f64())
}

fn ns(t: Instant) -> u64 {
    u64::try_from(t.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Runs `slip` with `args`, its standard output copied line by line to
/// `out` (each line after `prefix`) as it comes, and kept.
fn run_streamed(
    slip: &Path,
    args: &[OsString],
    prefix: &str,
    out: &mut dyn Write,
) -> Result<Ran, String> {
    use slip_exec::process::{Child, Io, Limits};
    use std::os::unix::process::ExitStatusExt;
    let shown = slip.display();
    let mut cmd = Command::new(slip);
    cmd.args(args);
    let mut child = Child::spawn(
        &cmd,
        Io { stdin: Stdio::null(), stdout: Stdio::piped(), stderr: Stdio::inherit() },
        &Limits::default(),
    )
    .map_err(|e| format!("cannot run {shown}: {e}"))?;
    let mut text = Vec::new();
    if let Some(pipe) = child.take_stdout() {
        let mut r = std::io::BufReader::new(pipe);
        loop {
            let mut line = Vec::new();
            let n = r.read_until(b'\n', &mut line).map_err(|e| format!("{shown}: {e}"))?;
            if n == 0 {
                break;
            }
            let _ = out.write_all(prefix.as_bytes());
            let _ = out.write_all(&line);
            if !line.ends_with(b"\n") {
                let _ = out.write_all(b"\n");
            }
            let _ = out.flush();
            text.extend_from_slice(&line);
        }
    }
    let status = child.wait().map_err(|e| format!("{shown}: {e}"))?;
    let status = match (status.code(), status.signal()) {
        (Some(code), _) => code,
        (None, Some(sig)) => return Err(format!("{shown} was killed by signal {sig}")),
        (None, None) => return Err(format!("{shown} ended without an exit status")),
    };
    let stdout =
        String::from_utf8(text).map_err(|e| format!("the output of {shown} is not UTF-8: {e}"))?;
    Ok(Ran { status, stdout })
}

/// The meaning of an exit status of `slip rename` without a result
/// (`spec/edits.md` §10.5).
fn status_meaning(status: i32) -> &'static str {
    match status {
        2 => "a usage error",
        3 => "an input error",
        _ => "not a status of `slip rename`",
    }
}

impl Rename<'_> {
    fn tool(&self, name: &str) -> Result<PathBuf, String> {
        corpus::find_tool(name, self.env.path.as_deref())
    }

    /// Resolves `(owned, readonly, rebuilt)` through [`corpus::resolve_ownership`]
    /// (shared with `corpus migrate`), then checks that every `--owned` path
    /// canonicalizes under the corpus source directory.
    fn ownership(&self) -> Result<corpus::ResolvedOwnership, String> {
        let (owned, readonly, rebuilt) = corpus::resolve_ownership(
            &self.c.name,
            &self.layout,
            &self.opts.owned,
            &self.opts.readonly,
            &self.opts.rebuilt,
            corpus::DefaultOwned::SourceDir,
            &[],
        )?;
        let src = std::fs::canonicalize(&self.layout.src)
            .map_err(|e| format!("{}: {e}", self.layout.src.display()))?;
        let owned = owned
            .into_iter()
            .map(|p| {
                let real = std::fs::canonicalize(&p)
                    .map_err(|e| format!("--owned {}: {e}", p.display()))?;
                if real.starts_with(&src) {
                    Ok(real)
                } else {
                    Err(format!(
                        "--owned {}: not under the corpus's source directory {}",
                        p.display(),
                        src.display()
                    ))
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok((owned, readonly, rebuilt))
    }

    fn dependent_args(&self) -> Vec<OsString> {
        self.opts.dependent.map_or_else(Vec::new, |d| vec!["--dependent".into(), d.name().into()])
    }

    /// Match the plan's main paths under the source tree for this direction.
    fn unparsed_args(&self, args: &mut Vec<OsString>, root: &Path) -> Result<(), String> {
        if !self.c.expected_unparsed.is_empty() {
            let root =
                std::fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
            for expected in &self.c.expected_unparsed {
                args.extend(["--allow-unparsed".into(), root.join(&expected.path).into()]);
            }
        }
        Ok(())
    }

    fn remap_for_back(&self, path: &Path, src: &Path, build: Option<&Path>) -> PathBuf {
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Ok(rel) = real.strip_prefix(src) {
            self.paths.copy.join(rel)
        } else if let Some(b) = build
            && let Ok(rel) = real.strip_prefix(b)
        {
            self.paths.build.join(rel)
        } else {
            path.to_path_buf()
        }
    }

    fn jobs_args(&self) -> Vec<OsString> {
        self.opts.jobs.map_or_else(Vec::new, |j| vec!["-j".into(), j.to_string().into()])
    }

    fn kind_args(&self) -> Vec<OsString> {
        self.opts.kind.as_ref().map_or_else(Vec::new, |k| vec!["--kind".into(), k.into()])
    }

    /// Before anything runs, for `--build`: the tools are there, the free
    /// space is at least twice what is copied, and the copy and build tree
    /// of an earlier run are removed.
    fn prepare_build(&self, build_env: &BuildEnv, out: &mut dyn Write) -> Result<(), String> {
        for t in ["cmake", "make", "patch", "df"] {
            self.tool(t)?;
        }
        self.tool(&self.c.c_compiler)?;
        self.tool(&self.c.cxx_compiler)?;
        let size = tree_size(&self.layout.src, Some(NOT_COPIED))?;
        let df = build_env
            .command(&self.tool("df")?)
            .arg("-Pk")
            .arg(&self.layout.dir)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cannot run df: {e}"))?;
        let free = parse_df(&String::from_utf8_lossy(&df.stdout)).ok_or_else(|| {
            format!("`df -Pk {}` printed no available size", self.layout.dir.display())
        })?;
        if free / 2 < size {
            return Err(format!(
                "--build: {} has {free} bytes free, less than twice the {size} bytes of {} that \
                 are copied; nothing was run",
                self.layout.dir.display(),
                self.layout.src.display()
            ));
        }
        for p in [&self.paths.copy, &self.paths.build] {
            if std::fs::symlink_metadata(p).is_ok() {
                say(out, &format!("build: removing {} of an earlier run", p.display()));
                slip_run::remove_tree(&self.layout.dir, p)?;
            }
        }
        Ok(())
    }

    /// Pre-flight census check (§6.5): returns `Ok(true)` to continue,
    /// `Ok(false)` when refused because the census is not clean.
    fn check_census(&self, out: &mut dyn Write) -> Result<bool, String> {
        if self.opts.skip_census {
            say(out, "census: skipped (--skip-census)");
            return Ok(true);
        }
        let mut census_opts = census::Options::default();
        census_opts.common.jobs = self.opts.jobs.map(|j| j.to_string());
        let outcome = census::execute(self.repo, self.c, &self.layout, &self.slip, &census_opts)
            .map_err(|e| format!("census: {e}"))?;
        say(out, &outcome.last_line());
        if outcome.census.is_clean() {
            return Ok(true);
        }
        say(
            out,
            &format!(
                "corpus rename: refused: census is not clean; run `cargo xtask census {}` to \
                 inspect, or pass `--skip-census`",
                self.c.name
            ),
        );
        Ok(false)
    }

    fn execute(&self, out: &mut dyn Write) -> Result<bool, String> {
        if !self.opts.build {
            return self.execute_checks(None, out);
        }
        let build_tmp = self.paths.files.join("build-tmp");
        let jobs = Jobserver::of_caller(self.env.makeflags.as_deref())?;
        let build_env =
            BuildEnv::new(self.env.path.as_deref().unwrap_or_default(), &build_tmp, &jobs)?;
        std::fs::create_dir_all(&build_tmp)
            .map_err(|e| format!("cannot create {}: {e}", build_tmp.display()))?;
        let outcome = self.execute_checks(Some((&build_env, &build_tmp, &jobs)), out);
        let _ = std::fs::remove_dir_all(&build_tmp);
        outcome
    }

    fn execute_checks(
        &self,
        build: Option<(&BuildEnv, &Path, &Jobserver)>,
        out: &mut dyn Write,
    ) -> Result<bool, String> {
        say(out, &format!("corpus rename {}: {} to {}", self.c.name, self.opts.from, self.opts.to));
        let ownership = self.ownership()?;
        check_database(&self.layout.database())?;
        let check_census = needs_census(self.opts);
        if check_census && !self.check_census(out)? {
            return Ok(false);
        }
        if let Some((build_env, _, _)) = build {
            self.prepare_build(build_env, out)?;
        }
        let ran = self.rename(&ownership, out).map_err(|e| format!("rename: {e}"))?;
        let records = self.records(&ran).map_err(|e| format!("rename: {e}"))?;

        let mut checks: Vec<Check> = Vec::new();
        let gate = |checks: &mut Vec<Check>,
                    out: &mut dyn Write,
                    name: &'static str,
                    f: &mut dyn FnMut(&mut dyn Write) -> Outcome| {
            let failed = checks.iter().any(|c| matches!(c.outcome, Outcome::Fail(_)));
            let t = Instant::now();
            let outcome = if failed { Outcome::NotRun } else { f(out) };
            let c = Check { name, outcome, wall_ns: ns(t) };
            say(out, &c.line());
            checks.push(c);
        };
        let state = records.result.state;
        // A refused result has no overlay and `slip` wrote no patch: there
        // is no post-image to compile, build or rename back.
        let no_image = records
            .result
            .overlay
            .is_none()
            .then(|| format!("the result is {}: there is no post-image", state.name()));
        let patched = self.paths.patch.is_file();
        gate(&mut checks, out, "coverage", &mut |out| self.coverage(&records, out));
        gate(&mut checks, out, "state", &mut |_| match check_state(state, self.opts.expect) {
            // `--candidate-patch` refused (`not_owned`, `not_canonical`,
            // `stale_file`): the state permits a patch and none was written.
            Outcome::Ok(_) if accepted(state) && !patched => Outcome::Fail(format!(
                "state {}, but slip wrote no patch: its lines say why",
                state.name()
            )),
            other => other,
        });
        gate(&mut checks, out, "determinism", &mut |out| self.determinism(&records, out));
        gate(&mut checks, out, "accept", &mut |out| {
            if let Some(why) = &no_image {
                Outcome::Skipped(why.clone())
            } else if self.opts.accept {
                self.accept(&records, out).unwrap_or_else(Outcome::Fail)
            } else {
                Outcome::Skipped("not asked: --accept".to_owned())
            }
        });
        let mut made = false;
        // `spec/edits.md` §8.6: the candidate is built whatever the state,
        // so a failed `state` check alone does not stop the build.
        let t = Instant::now();
        let b = if build_blocked(&checks) {
            BuildCheck::none(Outcome::NotRun)
        } else if let Some(why) = &no_image {
            BuildCheck::none(Outcome::Skipped(why.clone()))
        } else if let Some((build_env, build_tmp, jobs)) = build {
            made = true;
            self.build_in(build_tmp, build_env, jobs, out)
                .unwrap_or_else(|e| BuildCheck::none(Outcome::Fail(e)))
        } else {
            BuildCheck::none(Outcome::Skipped("not asked: --build".to_owned()))
        };
        let c = Check { name: "build", outcome: b.outcome.clone(), wall_ns: ns(t) };
        say(out, &c.line());
        checks.push(c);
        say(out, &candidate::line(accepted(state), state.name(), b.build, b.tests));
        gate(&mut checks, out, "back", &mut |out| {
            if let Some(why) = &no_image {
                Outcome::Skipped(why.clone())
            } else if self.opts.build {
                self.back(&ownership, out).unwrap_or_else(Outcome::Fail)
            } else {
                Outcome::Skipped("not asked: --build".to_owned())
            }
        });
        let passed = !checks.iter().any(|c| matches!(c.outcome, Outcome::Fail(_)));
        if made {
            for p in [&self.paths.copy, &self.paths.build] {
                if passed {
                    slip_run::remove_tree(&self.layout.dir, p)?;
                    say(out, &format!("removed {}", p.display()));
                } else if std::fs::symlink_metadata(p).is_ok() {
                    say(out, &format!("kept {}", p.display()));
                }
            }
        }
        let same = self.write_result(&records, &checks, (b.build, b.tests), passed, out)?;
        let failed: Vec<&str> = checks
            .iter()
            .filter(|c| matches!(c.outcome, Outcome::Fail(_)))
            .map(|c| c.name)
            .chain((!same).then_some("counters"))
            .collect();
        let skipped = if check_census && self.opts.skip_census { " (census skipped)" } else { "" };
        if failed.is_empty() {
            say(out, &format!("corpus rename: ok{skipped}"));
        } else {
            say(out, &format!("corpus rename: FAILED ({}){skipped}", failed.join(", ")));
        }
        Ok(failed.is_empty())
    }

    /// `slip rename` over the corpus's database, writing the candidate
    /// patch (`spec/edits.md` §8.6) whatever the state.
    fn rename(
        &self,
        ownership: &corpus::ResolvedOwnership,
        out: &mut dyn Write,
    ) -> Result<Ran, String> {
        let (owned, readonly, rebuilt) = ownership;
        let p = &self.paths;
        std::fs::create_dir_all(&p.files)
            .map_err(|e| format!("cannot create {}: {e}", p.files.display()))?;
        match std::fs::remove_file(&p.patch) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("cannot remove {}: {e}", p.patch.display()));
            }
            _ => {}
        }
        let mut args: Vec<OsString> = vec![
            "rename".into(),
            "--from".into(),
            (&self.opts.from).into(),
            "--to".into(),
            (&self.opts.to).into(),
        ];
        args.extend(self.kind_args());
        args.extend(["--db".into(), self.layout.database().into()]);
        for o in owned {
            args.extend(["--owned".into(), o.into()]);
        }
        for r in readonly {
            args.extend(["--readonly".into(), r.into()]);
        }
        for r in rebuilt {
            args.extend(["--rebuilt".into(), r.into()]);
        }
        args.extend(self.dependent_args());
        self.unparsed_args(&mut args, &self.layout.src)?;
        args.extend([
            "--store".into(),
            p.store.clone().into(),
            "--allow-residue".into(),
            "--candidate-patch".into(),
            p.patch.clone().into(),
            "--relative-to".into(),
            self.layout.src.clone().into(),
        ]);
        args.extend(self.jobs_args());
        let t = Instant::now();
        say(out, &format!("step rename: started (slip rename, store {})", p.store.display()));
        let ran = run_streamed(&self.slip, &args, "", out)?;
        say(out, &format!("step rename: done in {} (exit status {})", secs(t), ran.status));
        if !matches!(ran.status, 0 | 1 | 4) {
            return Err(format!(
                "`slip rename` exited with status {}, {}",
                ran.status,
                status_meaning(ran.status)
            ));
        }
        Ok(ran)
    }

    fn records(&self, ran: &Ran) -> Result<Records, String> {
        let lines = Lines::read(&ran.stdout);
        let id = lines.result.as_deref().ok_or("`slip rename` printed no `result <id>` line")?;
        let r = read_records(&self.paths.store, id)?;
        let printed = lines.state.as_deref().unwrap_or("none");
        if printed != r.result.state.name() {
            return Err(format!(
                "`slip rename` printed state {printed}, its result {id} says {}",
                r.result.state.name()
            ));
        }
        Ok(r)
    }

    /// Check 1 (`coverage`): every observer of the plan has map outcome `ok`,
    /// except the corpus's `expected_unparsed` list with their exact outcomes.
    fn coverage(&self, r: &Records, out: &mut dyn Write) -> Outcome {
        let Some(map_run) = r.map_run.as_deref() else {
            return Outcome::Fail("the transform run record names no map run record".to_owned());
        };
        let src = match std::fs::canonicalize(&self.layout.src) {
            Ok(s) => s,
            Err(e) => return Outcome::Fail(format!("{}: {e}", self.layout.src.display())),
        };
        let loaded = match perf::load(map_run) {
            Ok(l) => l,
            Err(e) => return Outcome::Fail(e),
        };
        let (outcome, lines) =
            check_coverage(&loaded, &src, &self.c.expected_unparsed, &self.c.expected_excluded);
        for l in &lines {
            say(out, l);
        }
        outcome
    }

    /// Check 3 (`determinism`): `slip reduce` over the round's shards gives
    /// the run's edit set id.
    fn determinism(&self, r: &Records, out: &mut dyn Write) -> Outcome {
        let mut args: Vec<OsString> = vec![
            "reduce".into(),
            "--plan".into(),
            r.result.plan.to_string().into(),
            "--round".into(),
            r.result.round.to_string().into(),
            "--store".into(),
            self.paths.store.clone().into(),
        ];
        args.extend(self.jobs_args());
        let t = Instant::now();
        say(out, "step reduce: started (slip reduce of the same round)");
        let ran = match run_streamed(&self.slip, &args, "reduce| ", out) {
            Ok(r) => r,
            Err(e) => return Outcome::Fail(format!("reduce: {e}")),
        };
        say(out, &format!("step reduce: done in {} (exit status {})", secs(t), ran.status));
        if !matches!(ran.status, 0 | 1) {
            return Outcome::Fail(format!("`slip reduce` exited with status {}", ran.status));
        }
        let want = r.result.edits.to_string();
        match Lines::read(&ran.stdout).edits {
            Some(id) if id == want => Outcome::Ok(format!("edits {id}")),
            Some(id) => {
                Outcome::Fail(format!("`slip reduce` gave the edit set {id}, the run {want}"))
            }
            None => Outcome::Fail("`slip reduce` printed no `edits <id>` line".to_owned()),
        }
    }

    /// Check 4 (`accept`): every command of the plan, by the corpus's compiler
    /// with `-fsyntax-only`, exits on the post-image (through a VFS overlay of
    /// the overlay's changed files) as it does on the pre-image.
    fn accept(&self, r: &Records, out: &mut dyn Write) -> Result<Outcome, String> {
        let store = &self.paths.store;
        let Some(ov_id) = r.result.overlay else {
            return Err("the result has no overlay".to_owned());
        };
        let (_, overlay) =
            read_object(store, "overlay", ("overlays", "ovly"), &ov_id, Overlay::from_bytes)?;
        let st = Store::open(store, Access::Shared)
            .map_err(|e| format!("{}: cannot open the store: {e}", store.display()))?;
        let plan_bytes = st
            .read_plan(&r.result.plan)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("{}: no plan {}", store.display(), r.result.plan))?;
        // Read by id: compared with it, as the product's reads are
        // (`spec/exec.md` §2.1 "Which reads are checked").
        if slip_model::formats::content_id(&plan_bytes).ok() != Some(r.result.plan) {
            return Err(format!(
                "{}: the plan {}: the file's content id is not its name",
                store.display(),
                r.result.plan
            ));
        }
        let plan = Plan::from_bytes(&plan_bytes).map_err(|e| format!("the plan: {e}"))?;
        let mut mapped = Vec::new();
        for f in overlay.files.iter().filter(|f| f.post.content != f.pre.content) {
            let blob = st.blob_path(&f.post.content);
            if !blob.is_file() {
                return Err(format!("{}: the post-image blob is missing", blob.display()));
            }
            mapped.push((f.path.clone(), blob));
        }
        let text = vfs_overlay(&mapped)?;
        std::fs::write(&self.paths.vfs, text)
            .map_err(|e| format!("cannot write {}: {e}", self.paths.vfs.display()))?;
        // Only the drivers the commands use are resolved and identified
        // (`corpus::judge`, the rule `corpus migrate` follows too).
        let driver_of = |o: &slip_model::Observer| {
            if matches!(o.language, Language::C | Language::ObjC) {
                self.c.c_compiler.as_str()
            } else {
                self.c.cxx_compiler.as_str()
            }
        };
        let compilers = judge::resolve_drivers(
            plan.observers.iter().map(driver_of),
            self.repo,
            self.env.path.as_deref(),
        )?;
        let units: Vec<Unit> = plan
            .observers
            .iter()
            .map(|o| Unit {
                main: String::from_utf8_lossy(&o.main.path).into_owned(),
                clang: compilers[driver_of(o)].clone(),
                command: o.command.clone(),
            })
            .collect();
        let judges: Vec<_> = compilers.values().map(PathBuf::as_path).collect();
        let accept_tmp = self.paths.files.join("accept-tmp");
        let identified = if judges.is_empty() {
            None
        } else {
            let id = judge::identify(
                &self.slip,
                &judges,
                self.env.path.as_deref(),
                &accept_tmp,
                "accept",
            );
            if id.is_err() {
                let _ = std::fs::remove_dir_all(&accept_tmp);
            }
            Some(id?)
        };
        let pool = Pool::from_env();
        let jobs = self.opts.jobs.unwrap_or_else(|| pool.jobs()).max(1);
        let pool = pool.with_jobs(jobs);
        let t = Instant::now();
        say(
            out,
            &format!(
                "step accept: started ({} commands, each on both images; at most {jobs} at once; \
                 overlay {})",
                units.len(),
                self.paths.vfs.display()
            ),
        );
        std::fs::create_dir_all(&accept_tmp)
            .map_err(|e| format!("cannot create {}: {e}", accept_tmp.display()))?;
        let results =
            run_units(&units, identified.as_ref(), &self.paths.vfs, &accept_tmp, &pool, jobs, out);
        let _ = std::fs::remove_dir_all(&accept_tmp);
        let results = results?;
        say(out, &format!("step accept: done in {}", secs(t)));
        Ok(judge_accept(&units, &results, out))
    }

    /// Resolves both `CMake` drivers and identifies them (scratch under
    /// `build_tmp`), returning `(cc, cxx)`: both compile the build (a C file
    /// is compiled with the C driver whatever the plan judged), so both are
    /// identified, in every mode, before anything is configured (fix round 1,
    /// WA-2).
    fn build_drivers(
        &self,
        build_tmp: &Path,
        build_env: &BuildEnv,
    ) -> Result<(PathBuf, PathBuf), String> {
        let drivers = judge::resolve_drivers(
            [self.c.c_compiler.as_str(), self.c.cxx_compiler.as_str()],
            self.repo,
            self.env.path.as_deref(),
        )?;
        let judges: Vec<&Path> = drivers.values().map(PathBuf::as_path).collect();
        let identified =
            judge::identify(&self.slip, &judges, self.env.path.as_deref(), build_tmp, "build")?;
        let cc = &drivers[self.c.c_compiler.as_str()];
        let cxx = &drivers[self.c.cxx_compiler.as_str()];
        for (driver, language, filename) in
            [(cc, "c", "build-probe.c"), (cxx, "c++", "build-probe.cpp")]
        {
            let source = build_tmp.join(filename);
            std::fs::write(&source, []).map_err(|error| {
                format!(
                    "build: cannot write the {language} driver probe {}: {error}",
                    source.display()
                )
            })?;
            let mut probe = build_env.command(driver);
            probe.args(["-v", "-fsyntax-only", "-x", language, filename]).current_dir(build_tmp);
            let finished = run_bounded(probe, CLANG_TIMEOUT).map_err(|failure| match failure {
                Bounded::Spawn(error) => {
                    format!("build: cannot run the {language} driver {}: {error}", driver.display())
                }
                Bounded::TimedOut { .. } => {
                    format!(
                        "build: the {language} driver {} did not finish the probe",
                        driver.display()
                    )
                }
            })?;
            let stderr = String::from_utf8_lossy(&finished.stderr);
            identified.check_run(driver, &stderr, &format!("the {language} build probe"))?;
            if !finished.status.success() {
                return Err(format!(
                    "build: the {language} driver {} failed its probe ({}): {}",
                    driver.display(),
                    finished.status,
                    judge::first_error_line(&stderr)
                ));
            }
        }
        Ok((cc.clone(), cxx.clone()))
    }

    /// Check 5 (`build`): the copy patched and built ([`Self::build_copy`]),
    /// then each `--test` binary built in it and run, for the candidate's
    /// judgement ([`BuildCheck`]).
    fn build_in(
        &self,
        build_tmp: &Path,
        build_env: &BuildEnv,
        jobs: &Jobserver,
        out: &mut dyn Write,
    ) -> Result<BuildCheck, String> {
        let built = match self.build_copy(build_tmp, build_env, jobs, out)? {
            Outcome::Ok(m) => m,
            Outcome::Fail(why) => return Ok(BuildCheck::failed(why)),
            other => return Ok(BuildCheck::none(other)),
        };
        if self.opts.tests.is_empty() {
            return Ok(BuildCheck {
                outcome: Outcome::Ok(format!("{built}; no `--test`: tests not_run")),
                build: candidate::Ran::Passed,
                tests: candidate::Ran::NotRun,
            });
        }
        let p = &self.paths;
        let targets = closure::read_codemodel(&p.build)?;
        let make = self.tool("make")?;
        let mut ran = Vec::new();
        let mut passed = true;
        for name in &self.opts.tests {
            let log = p.build.join("tests.log");
            let mut ctx = Ctx { layout: self.layout.clone(), path: self.env.path.clone(), out };
            let t = Instant::now();
            ctx.say(&format!(
                "step test {name}: build started (make {name}; log {})",
                log.display()
            ));
            let mut cmd = build_env.command(&make);
            cmd.arg(name).current_dir(&p.build);
            if let Err(e) = corpus::run_logged(&mut cmd, "make", &log, &mut ctx) {
                return Ok(BuildCheck::failed(format!("build: make {name}: {e}")));
            }
            let binary = targets
                .values()
                .find(|t| t.name == *name && t.target_type == "EXECUTABLE")
                .and_then(|t| t.artifacts.first())
                .map(|a| p.build.join(a))
                .ok_or_else(|| format!("--test {name}: no executable target of that name"))?;
            let report = build_tmp.join(format!("{name}.gtest.json"));
            let _ = std::fs::remove_file(&report);
            let mut cmd = build_env.command(&binary);
            cmd.arg(format!("--gtest_output=json:{}", report.display()))
                .arg("--gtest_color=no")
                .current_dir(binary.parent().unwrap_or(&p.build));
            let (exit, timed_out) = match run_bounded(cmd, DEFAULT_TEST_TIMEOUT) {
                Ok(f) => {
                    let mut text = f.stdout;
                    text.extend_from_slice(&f.stderr);
                    let log = p.build.join(format!("{name}.test.log"));
                    std::fs::write(&log, &text)
                        .map_err(|e| format!("cannot write {}: {e}", log.display()))?;
                    (f.status.code(), false)
                }
                Err(Bounded::TimedOut { .. }) => (None, true),
                Err(Bounded::Spawn(e)) => {
                    return Err(format!("cannot run {}: {e}", binary.display()));
                }
            };
            let tests = match std::fs::read(&report) {
                Ok(bytes) => Some(parse_gtest_json(&bytes)?),
                Err(_) => None,
            };
            let ok = tests_passed(exit, timed_out, tests.as_ref());
            passed &= ok;
            let count = |o: TestOutcome| tests.iter().flatten().filter(|(_, v)| **v == o).count();
            let line = format!(
                "{name} {}: exit {}, {} tests, {} failed",
                if ok { "passed" } else { "FAILED" },
                exit.map_or_else(
                    || if timed_out { "timed out".to_owned() } else { "none".to_owned() },
                    |c| c.to_string()
                ),
                tests.as_ref().map_or(0, BTreeMap::len),
                count(TestOutcome::Failed)
            );
            ctx.say(&format!("step test {name}: done in {} ({line})", secs(t)));
            ran.push(line);
        }
        let what = format!("{built}; tests {}", ran.join("; "));
        Ok(BuildCheck {
            outcome: if passed { Outcome::Ok(what) } else { Outcome::Fail(what) },
            build: candidate::Ran::Passed,
            tests: candidate::Ran::of(passed),
        })
    }

    /// The copy patched, configured, generated and built (`make all`).
    fn build_copy(
        &self,
        build_tmp: &Path,
        build_env: &BuildEnv,
        jobs: &Jobserver,
        out: &mut dyn Write,
    ) -> Result<Outcome, String> {
        let p = &self.paths;
        let (cc, cxx) = self.build_drivers(build_tmp, build_env)?;
        let t = Instant::now();
        say(
            out,
            &format!("step copy: started ({} to {})", self.layout.src.display(), p.copy.display()),
        );
        let (files, bytes) = copy_tree(&self.layout.src, &p.copy, Some(NOT_COPIED))
            .map_err(|e| format!("copy: {e}"))?;
        say(out, &format!("step copy: done in {} ({files} files, {bytes} bytes)", secs(t)));
        std::fs::create_dir_all(&p.build)
            .map_err(|e| format!("cannot create {}: {e}", p.build.display()))?;
        // The codemodel names each `--test` binary's file (check 5).
        closure::write_query(&p.build)?;
        let mut ctx = Ctx {
            layout: Layout {
                dir: self.layout.dir.clone(),
                src: p.copy.clone(),
                build: p.build.clone(),
            },
            path: self.env.path.clone(),
            out,
        };
        let t = Instant::now();
        ctx.say(&format!("step patch: started ({})", p.patch.display()));
        let size = std::fs::metadata(&p.patch)
            .map_err(|e| format!("patch: slip wrote no patch {}: {e}", p.patch.display()))?
            .len();
        if size > 0 {
            let patch = self.tool("patch")?;
            if let Err(e) = corpus::run_logged(
                build_env
                    .command(&patch)
                    .args(["-p0", "--batch", "--forward", "--no-backup-if-mismatch", "-i"])
                    .arg(&p.patch)
                    .current_dir(&p.copy),
                "patch",
                &p.build.join("patch.log"),
                &mut ctx,
            ) {
                return Ok(Outcome::Fail(format!("patch: {e}")));
            }
        }
        ctx.say(&format!("step patch: done in {}", secs(t)));
        let args = corpus::cmake_args(self.c, &ctx.layout, &cc, &cxx);
        let make = self.tool("make")?;
        let log = p.build.join("configure.log");
        let t = Instant::now();
        ctx.say(&format!("step configure: started (cmake; log {})", log.display()));
        let mut cmake = build_env.command(&self.tool("cmake")?);
        cmake.args(&args).current_dir(&p.build);
        if let Err(e) = corpus::run_logged(&mut cmake, "cmake", &log, &mut ctx) {
            return Ok(Outcome::Fail(format!("configure: {e}")));
        }
        ctx.say(&format!("step configure: done in {}", secs(t)));
        let plan = match build_tree::plan(&p.build, &self.c.generate) {
            Ok(plan) => plan,
            Err(e) => return Ok(Outcome::Fail(format!("generate: {e}"))),
        };
        let log = p.build.join("generate.log");
        let t = Instant::now();
        let jobs = jobs.progress();
        ctx.say(&format!("step generate: started ({jobs}; log {})", log.display()));
        let mut makes: Vec<Vec<String>> = Vec::new();
        if !plan.targets.is_empty() {
            makes.push(plan.targets.clone());
        }
        for (makefile, file) in &plan.files {
            makes.push(vec!["-f".to_owned(), makefile.clone(), file.clone()]);
        }
        for m in makes {
            let mut cmd = build_env.command(&make);
            cmd.args(&m).current_dir(&p.build);
            if let Err(e) = corpus::run_logged(&mut cmd, "make", &log, &mut ctx) {
                return Ok(Outcome::Fail(format!("generate: {e}")));
            }
        }
        ctx.say(&format!("step generate: done in {}", secs(t)));
        let log = p.build.join("build.log");
        let t = Instant::now();
        ctx.say(&format!("step build: started (make all; {jobs}; log {})", log.display()));
        let mut cmd = build_env.command(&make);
        cmd.arg("all").current_dir(&p.build);
        if let Err(e) = corpus::run_logged(&mut cmd, "make all", &log, &mut ctx) {
            return Ok(Outcome::Fail(format!("build: {e}")));
        }
        ctx.say(&format!("step build: done in {}", secs(t)));
        if !ctx.layout.database().is_file() {
            return Ok(Outcome::Fail(format!(
                "configure: cmake wrote no {}",
                ctx.layout.database().display()
            )));
        }
        Ok(Outcome::Ok(format!(
            "patched, configured, generated and built in {}",
            p.build.display()
        )))
    }

    /// Check 6 (`back`): the inverse rename over the copy's database, with
    /// `--write`, leaves the copy byte-identical to the source directory.
    fn back(
        &self,
        ownership: &corpus::ResolvedOwnership,
        out: &mut dyn Write,
    ) -> Result<Outcome, String> {
        let (owned, readonly, rebuilt) = ownership;
        let p = &self.paths;
        let back_db = p.build.join("compile_commands.json");
        if let Err(e) = check_database(&back_db) {
            return Ok(Outcome::Fail(format!("database: {e}")));
        }
        let run: Vec<String> = ["rename", "--from", &self.opts.from, "--to", &self.opts.to]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let inverse = cmdline::inverse(&run).ok_or_else(|| {
            format!("no inverse of `--from {} --to {}`", self.opts.from, self.opts.to)
        })?;
        let src = std::fs::canonicalize(&self.layout.src)
            .map_err(|e| format!("{}: {e}", self.layout.src.display()))?;
        let build = std::fs::canonicalize(&self.layout.build).ok();
        let mut args: Vec<OsString> = inverse.iter().map(OsString::from).collect();
        args.extend(self.kind_args());
        args.extend(["--db".into(), back_db.into()]);
        for o in owned {
            let rel = o.strip_prefix(&src).unwrap_or(Path::new(""));
            args.extend(["--owned".into(), p.copy.join(rel).into()]);
        }
        for r in readonly {
            args.extend([
                "--readonly".into(),
                self.remap_for_back(r, &src, build.as_deref()).into(),
            ]);
        }
        for r in rebuilt {
            args.extend([
                "--rebuilt".into(),
                self.remap_for_back(r, &src, build.as_deref()).into(),
            ]);
        }
        args.extend(self.dependent_args());
        self.unparsed_args(&mut args, &p.copy)?;
        args.extend([
            "--store".into(),
            p.back_store.clone().into(),
            "--allow-residue".into(),
            "--write".into(),
        ]);
        args.extend(self.jobs_args());
        let t = Instant::now();
        say(
            out,
            &format!("step back: started (slip {} over the copy, --write)", inverse[1..].join(" ")),
        );
        let ran = run_streamed(&self.slip, &args, "back| ", out)?;
        say(out, &format!("step back: done in {} (exit status {})", secs(t), ran.status));
        if !matches!(ran.status, 0 | 1) {
            return Ok(Outcome::Fail(format!(
                "the inverse rename exited with status {}",
                ran.status
            )));
        }
        let state = Lines::read(&ran.stdout).state.unwrap_or_else(|| "none".to_owned());
        let t = Instant::now();
        say(out, "step compare: started (every file of the copy against the source)");
        let (n, lines) = tree_differences(&self.layout.src, &p.copy, Some(NOT_COPIED), LISTED)?;
        say(out, &format!("step compare: done in {}", secs(t)));
        for l in &lines {
            say(out, &format!("  {l}"));
        }
        Ok(if n == 0 {
            Outcome::Ok(format!("the inverse rename ended {state}; the copy is the source again"))
        } else {
            Outcome::Fail(format!(
                "the inverse rename ended {state}; {n} difference(s) from the source"
            ))
        })
    }

    /// Writes the result file: replaces `bench/results/<corpus>.rename.
    /// <target>.json` when every check passed and its exact members equal
    /// those of the file there (or there is none); otherwise writes
    /// `<file>.new` beside it and leaves the file. Returns whether the exact
    /// members are the file's (true when there was none).
    fn write_result(
        &self,
        r: &Records,
        checks: &[Check],
        judged: (candidate::Ran, candidate::Ran),
        passed: bool,
        out: &mut dyn Write,
    ) -> Result<bool, String> {
        let src = std::fs::canonicalize(&self.layout.src)
            .map_err(|e| format!("{}: {e}", self.layout.src.display()))?;
        let (owned_paths, _, _) = self.ownership()?;
        let owned = owned_paths
            .iter()
            .map(|o| {
                let rel = o.strip_prefix(&src).unwrap_or(o).display().to_string();
                if rel.is_empty() { ".".to_owned() } else { rel }
            })
            .collect();
        let h = Header { corpus: self.c, opts: self.opts, owned };
        let mut doc = result_json(&h, r, checks);
        if let Value::Object(members) = &mut doc {
            members.push(("candidate".to_owned(), {
                candidate::json(accepted(r.result.state), judged.0, judged.1)
            }));
        }
        let text = json::write_pretty(&doc).map_err(|e| format!("the result file: {e}"))?;
        let path = result_path(self.repo, &self.c.name, &self.target);
        let shown = path.strip_prefix(self.repo).unwrap_or(&path).display().to_string();
        let same = match std::fs::read(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                say(out, &format!("counters: new ({shown} does not exist)"));
                true
            }
            Err(e) => return Err(format!("{}: {e}", path.display())),
            Ok(bytes) => {
                let old = json::parse(&bytes)
                    .map_err(|e| format!("{}: not JSON: {e}", path.display()))?;
                let d = exact_differences(&old, &doc);
                if d.is_empty() {
                    say(out, &format!("counters: the same as {shown}"));
                } else {
                    say(out, &format!("counters: DIFFERENT from {shown} ({} member(s))", d.len()));
                    for l in &d {
                        say(out, &format!("  {l}"));
                    }
                }
                d.is_empty()
            }
        };
        let dir = path.parent().unwrap_or(self.repo);
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let new = new_path(&path);
        if passed && same {
            write_file(&path, &text)?;
            match std::fs::remove_file(&new) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(format!("cannot remove {}: {e}", new.display()));
                }
                _ => {}
            }
            say(out, &format!("result {shown}"));
        } else {
            write_file(&new, &text)?;
            say(out, &format!("result {shown}.new ({shown} not replaced)"));
        }
        Ok(same)
    }
}

/// Writes `text` to `path` through `<path>.tmp` and a rename.
fn write_file(path: &Path, text: &str) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Runs every unit on the pre-image and then on the post-image (`vfs`),
/// each pair under one jobserver token, at most `jobs` pairs at once;
/// prints a line at each tenth done. In the order of `units`.
#[allow(clippy::type_complexity, reason = "a pair of (exit, first error line) per unit")]
fn run_units(
    units: &[Unit],
    identified: Option<&judge::Identified>,
    vfs: &Path,
    tmp: &Path,
    pool: &Pool,
    jobs: usize,
    out: &mut dyn Write,
) -> Result<Vec<((Exit, String), (Exit, String))>, String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut results: Vec<Option<((Exit, String), (Exit, String))>> = vec![None; units.len()];
    let mut first_error: Option<String> = None;
    std::thread::scope(|s| {
        for _ in 0..jobs.min(units.len()) {
            let (tx, next) = (tx.clone(), &next);
            s.spawn(move || {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(u) = units.get(i) else { break };
                    let token = pool.acquire();
                    let pair = clang_run(u, identified, None, tmp)
                        .and_then(|pre| Ok((pre, clang_run(u, identified, Some(vfs), tmp)?)));
                    drop(token);
                    if tx.send((i, pair)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        let mut done = 0usize;
        let n = units.len();
        for (i, pair) in rx {
            done += 1;
            match pair {
                Ok(p) => results[i] = Some(p),
                Err(e) => {
                    if first_error.is_none() {
                        first_error = Some(e);
                    }
                    // Nothing more is started: every worker stops at its next unit.
                    next.store(n, std::sync::atomic::Ordering::Relaxed);
                }
            }
            if done * 10 / n.max(1) > (done - 1) * 10 / n.max(1) {
                say(out, &format!("accept: {done} of {n} commands"));
            }
        }
    });
    if let Some(e) = first_error {
        return Err(e);
    }
    results
        .into_iter()
        .enumerate()
        .map(|(i, r)| r.ok_or_else(|| format!("the command of {} was not run", units[i].main)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn df_output() {
        let text = "Filesystem     1024-blocks      Used Available Capacity Mounted on\n\
                    /dev/vda1        100000000  40000000  60000000      40% /\n";
        assert_eq!(parse_df(text), Some(60_000_000 * 1024));
        assert_eq!(parse_df("Filesystem\n"), None);
        assert_eq!(parse_df(""), None);
    }

    /// `spec/edits.md` §8.6: the build check judges the candidate of a
    /// result in any state: `wrong` for an accepted one whose build or
    /// tests fail, a false refusal only for one not accepted whose tests
    /// ran and passed, a candidate that builds untested counted apart,
    /// nothing when the build did not run.
    #[test]
    fn the_build_judges_the_candidate() {
        use candidate::Ran::{Failed, NotRun, Passed};
        let b = |build, tests| BuildCheck { outcome: Outcome::NotRun, build, tests };
        assert_eq!(judge_build(State::Verified, &b(Passed, Passed)), Some(Judged::Right));
        assert_eq!(judge_build(State::VerifiedByOutcome, &b(Failed, NotRun)), Some(Judged::Wrong));
        assert_eq!(judge_build(State::Verified, &b(Passed, Failed)), Some(Judged::Wrong));
        assert_eq!(
            judge_build(State::Verified, &b(Passed, NotRun)),
            Some(Judged::AcceptedBuildsUntested)
        );
        assert_eq!(judge_build(State::NotVerified, &b(Passed, Passed)), Some(Judged::FalseRefusal));
        assert_eq!(
            judge_build(State::NotVerified, &b(Passed, NotRun)),
            Some(Judged::RefusedBuildsUntested)
        );
        assert_eq!(judge_build(State::NotVerified, &b(Failed, NotRun)), Some(Judged::Refused));
        assert_eq!(judge_build(State::NotVerified, &BuildCheck::none(Outcome::NotRun)), None);
        let failed = BuildCheck::failed("build: make".to_owned());
        assert_eq!((failed.build, failed.tests), (Failed, NotRun));
        assert!(accepted_name("verified_by_outcome") && !accepted_name("not_verified"));
        let check = |name, outcome| Check { name, outcome, wall_ns: 0 };
        let state_failed = [
            check("coverage", Outcome::Ok(String::new())),
            check("state", Outcome::Fail("state not_verified".to_owned())),
            check("determinism", Outcome::Ok(String::new())),
        ];
        assert!(!build_blocked(&state_failed), "a candidate not accepted is built");
        let coverage_failed = [check("coverage", Outcome::Fail(String::new()))];
        assert!(build_blocked(&coverage_failed));
    }

    /// Check 5's tests pass only when the binary exited 0 in time and its
    /// report lists tests, none failed.
    #[test]
    fn a_test_binary_passes_only_with_a_report_and_no_failure() {
        let report = |o: &[TestOutcome]| -> BTreeMap<String, TestOutcome> {
            o.iter().enumerate().map(|(i, o)| (format!("S.t{i}"), *o)).collect()
        };
        let ok = report(&[TestOutcome::Passed, TestOutcome::Skipped]);
        assert!(tests_passed(Some(0), false, Some(&ok)));
        assert!(!tests_passed(Some(1), false, Some(&ok)));
        assert!(!tests_passed(None, true, Some(&ok)));
        assert!(!tests_passed(Some(0), false, None), "no report");
        assert!(!tests_passed(Some(0), false, Some(&report(&[]))), "no test");
        let failed = report(&[TestOutcome::Passed, TestOutcome::Failed]);
        assert!(!tests_passed(Some(0), false, Some(&failed)));
        let args = |a: &[&str]| -> Vec<String> { a.iter().map(|s| (*s).to_owned()).collect() };
        let (_, o) =
            parse_args(&args(&["llvm", "--from", "a", "--to", "b", "--build", "--test", "T"]))
                .unwrap();
        assert_eq!(o.tests, ["T"]);
        assert!(parse_args(&args(&["llvm", "--from", "a", "--to", "b", "--test", "T"])).is_err());
    }

    #[test]
    fn target_names() {
        assert_eq!(target_name("llvm::getAsUnsignedInteger").unwrap(), "llvm.getAsUnsignedInteger");
        assert_eq!(target_name("::a::b_2").unwrap(), "a.b_2");
        assert_eq!(target_name("f").unwrap(), "f");
        for bad in ["", "::", "a::", "a::::b", "a/b", "a::1b", "../x", "a.b"] {
            assert!(target_name(bad).is_err(), "{bad}");
        }
    }

    fn test_unit(main: &str) -> Unit {
        Unit {
            main: main.to_owned(),
            clang: PathBuf::from("clang++"),
            command: slip_model::Command {
                directory: Vec::new(),
                argv: Vec::new(),
                env: Vec::new(),
            },
        }
    }

    #[test]
    fn judge_accept_rejects_abnormal_exits() {
        let u = [test_unit("a.cpp")];
        let run = |pre: (Exit, &str), post: (Exit, &str)| {
            let pairs = [((pre.0, pre.1.to_owned()), (post.0, post.1.to_owned()))];
            let mut out = Vec::new();
            let outcome = judge_accept(&u, &pairs, &mut out);
            (outcome, String::from_utf8(out).unwrap())
        };

        // Controls: matching clean accepts (0) and clean rejections (1) pass;
        // clean regression (0 -> 1) fails without abnormal-exit wording.
        let (ok0, out0) = run((Exit::Code(0), ""), (Exit::Code(0), ""));
        assert!(matches!(ok0, Outcome::Ok(ref s) if s.contains("0 rejected on both")), "{ok0:?}");
        assert!(out0.is_empty(), "{out0}");

        let (ok1, out1) =
            run((Exit::Code(1), "a.cpp:1:1: error: bad"), (Exit::Code(1), "a.cpp:1:1: error: bad"));
        assert!(matches!(ok1, Outcome::Ok(ref s) if s.contains("1 rejected on both")), "{ok1:?}");
        assert!(out1.is_empty(), "{out1}");

        let (reg, out_reg) =
            run((Exit::Code(0), ""), (Exit::Code(1), "a.cpp:1:1: error: undeclared"));
        assert!(
            matches!(reg, Outcome::Fail(ref s) if s.contains("end otherwise on the post-image")),
            "{reg:?}"
        );
        assert!(out_reg.contains("error: undeclared"), "{out_reg}");

        // Abnormal exits fail even when both images match.
        let cases = [
            ("timeout/timeout", (Exit::TimedOut, ""), (Exit::TimedOut, ""), "no end within"),
            ("code2/code2", (Exit::Code(2), ""), (Exit::Code(2), ""), "exit 2"),
            ("code254/code254", (Exit::Code(254), ""), (Exit::Code(254), ""), "exit 254"),
            (
                "crashed0/code0",
                (Exit::Crashed(Some(0)), "PLEASE submit a bug report"),
                (Exit::Code(0), ""),
                "crashed (exit 0)",
            ),
            (
                "crashed0/crashed0",
                (Exit::Crashed(Some(0)), "PLEASE submit a bug report"),
                (Exit::Crashed(Some(0)), "PLEASE submit a bug report"),
                "crashed (exit 0)",
            ),
            (
                "code139/code1",
                (Exit::Code(139), "Segmentation fault"),
                (Exit::Code(1), "a.cpp:1:1: error: bad"),
                "exit 139",
            ),
            (
                "code1/code139",
                (Exit::Code(1), "a.cpp:1:1: error: bad"),
                (Exit::Code(139), "Segmentation fault"),
                "exit 139",
            ),
        ];
        for (name, pre, post, needle) in cases {
            let (outcome, out) = run(pre, post);
            assert!(
                matches!(outcome, Outcome::Fail(ref s) if s.contains("crashed or abnormal exit")),
                "{name}: expected abnormal Fail, got {outcome:?}"
            );
            assert!(out.contains("a.cpp") && out.contains(needle), "{name}: {out}");
        }
    }

    #[test]
    fn judge_accept_prefers_crashed_side_diagnostic() {
        let u = [test_unit("a.cpp")];
        let run = |pre: (Exit, &str), post: (Exit, &str)| {
            let pairs = [((pre.0, pre.1.to_owned()), (post.0, post.1.to_owned()))];
            let mut out = Vec::new();
            let outcome = judge_accept(&u, &pairs, &mut out);
            (outcome, String::from_utf8(out).unwrap())
        };

        // Pre crashed (139), post clean rejection (1): print pre's crash line.
        let (outcome, out) = run(
            (Exit::Code(139), "PLEASE submit a bug report"),
            (Exit::Code(1), "a.cpp:1:1: error: expected ';'"),
        );
        assert!(matches!(outcome, Outcome::Fail(_)), "{outcome:?}");
        assert!(out.contains("PLEASE submit a bug report"), "{out}");
        assert!(!out.contains("error: expected ';'"), "{out}");

        // Mirror: pre clean rejection (1), post crashed (139): print post's crash line.
        let (outcome, out) = run(
            (Exit::Code(1), "a.cpp:1:1: error: expected ';'"),
            (Exit::Code(139), "PLEASE submit a bug report"),
        );
        assert!(matches!(outcome, Outcome::Fail(_)), "{outcome:?}");
        assert!(out.contains("PLEASE submit a bug report"), "{out}");
        assert!(!out.contains("error: expected ';'"), "{out}");

        // Fallback when the crashed side has no stderr line.
        let (_, out) = run((Exit::Killed, ""), (Exit::Code(1), "a.cpp:1:1: error: fallback"));
        assert!(out.contains("error: fallback"), "{out}");

        // Both abnormal: first non-empty crash line (pre first).
        let (_, out) = run((Exit::Code(139), "pre crash line"), (Exit::Code(139), "post crash"));
        assert!(out.contains("pre crash line"), "{out}");
    }
}
