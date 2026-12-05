//! Parallel runner for test binaries built by `cargo test --no-run`
//! (`docs/wp/WP-206.md`).
//!
//! Parses Cargo's `--message-format=json-render-diagnostics` stream strictly
//! (failing closed on malformed JSON or incomplete test artifacts), cross-checks
//! discovered test targets against `cargo metadata --no-deps --format-version 1`,
//! enriches each binary with Cargo's runtime environment (including
//! `build-script-executed` `env` pairs such as `SLIP_KILN_PIN`), orders them
//! longest-first using `<target>/slip-ci-times.json`, and executes them
//! concurrently through [`slip_exec::process::Child`] under
//! `N = min(SLIP_CI_JOBS (default 4), memory.max / SLIP_CI_EST_RSS_KB)` with the
//! make FIFO jobserver as an additional bound and [`slip_exec::signals`]
//! cleanup on `SIGINT`/`SIGTERM`/`SIGHUP`/`SIGQUIT`.

use slip_exec::admission;
use slip_exec::jobserver::{self, Pool, Token};
use slip_exec::process::{Child, Io, Killed, Limits, ProcSampler, Sample, Sampler};
use slip_exec::signals;
use slip_model::json::{self, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// Builds a [`Command`] with a cleared environment populated solely with `env`
/// (`spec/harness.md` §2, Design 246r §2.1).
///
/// Every process started by `ci` and `test_runner` goes through this single
/// constructor so no ambient environment variable can ever leak to a child.
///
/// Note on [`slip_exec::process::Child::spawn`]: `Child::spawn` clones the
/// [`Command`] via [`Command::get_envs`], and Rust's stdlib does not expose
/// whether `Command::env_clear` was called (in fact `env_clear` discards
/// `env_remove` tombstones from `get_envs`). Because `xtask` is
/// `#![forbid(unsafe_code)]`, this process's environment is immutable, so
/// issuing `cmd.env_remove(k)` for every key in `std::env::vars_os()` before
/// applying `env` clears the child environment identically for both direct
/// [`Command`] spawns and [`slip_exec::process::Child::spawn`].
pub fn command_with_env(program: impl AsRef<OsStr>, env: &[(OsString, OsString)]) -> Command {
    let mut cmd = Command::new(program);
    for (k, _) in std::env::vars_os() {
        cmd.env_remove(k);
    }
    cmd.envs(env.iter().map(|(k, v)| (k.as_os_str(), v.as_os_str())));
    cmd
}

/// Name of the per-binary duration cache written under the Cargo target
/// directory. Never affects a step's verdict.
pub const TIMES_FILE: &str = "slip-ci-times.json";

/// Default upper bound on concurrent test binaries when `SLIP_CI_JOBS` is unset.
pub const DEFAULT_CI_JOBS: usize = 4;

/// Default per-binary scheduling RSS estimate in KiB (2 GiB) when
/// `SLIP_CI_EST_RSS_KB` is unset (separate from the per-binary kill cap
/// `SLIP_TEST_RSS_CAP_KB`; `kiln` binaries peak around 1.5 GiB tree RSS).
pub const DEFAULT_CI_EST_RSS_KB: u64 = 2 * 1024 * 1024;

/// Default interval between periodic "still running" heartbeat lines.
pub const DEFAULT_HEARTBEAT: Duration = Duration::from_mins(1);

/// Unique per-run counter for scratch output directories.
static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

/// Synchronises scratch directory creation, per-job capture file creation, and
/// signal-handler removal so a worker thread can never create `job-N.{stdout,stderr}`
/// (or a new `xtask-ci-out-*` directory) concurrently with `remove_dir_all` on
/// `SIGINT`/`SIGTERM`/`SIGHUP`/`SIGQUIT` (WP-229).
struct ScratchState {
    closed: bool,
    dirs: Vec<PathBuf>,
}

struct ScratchRegistry {
    state: Mutex<ScratchState>,
}

impl ScratchRegistry {
    const fn new() -> Self {
        Self { state: Mutex::new(ScratchState { closed: false, dirs: Vec::new() }) }
    }

    fn create_dir(&self, dir: PathBuf) -> std::io::Result<PathBuf> {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.closed || signals::interrupted().is_some() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "runner interrupted before scratch creation",
            ));
        }
        std::fs::create_dir_all(&dir)?;
        st.dirs.push(dir.clone());
        Ok(dir)
    }

    fn create_capture_files(
        &self,
        out_path: &Path,
        err_path: &Path,
    ) -> std::io::Result<(File, File)> {
        let st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.closed || signals::interrupted().is_some() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "runner interrupted before capture creation",
            ));
        }
        let out_file = File::create(out_path)?;
        let err_file = match File::create(err_path) {
            Ok(f) => f,
            Err(err) => {
                let _ = std::fs::remove_file(out_path);
                return Err(err);
            }
        };
        Ok((out_file, err_file))
    }

    fn remove_dir(&self, dir: &Path) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.dirs.retain(|d| d != dir);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn cleanup_all(&self) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.closed = true;
        let dirs = std::mem::take(&mut st.dirs);
        for dir in dirs {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Active run scratch directories coordinated with the signal cleanup callback.
static SCRATCH_REGISTRY: ScratchRegistry = ScratchRegistry::new();

/// Uniquely identifies a Cargo test target for `cargo metadata` cross-checking.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TargetKey {
    pub package_id: String,
    pub name: String,
    pub kind: Vec<String>,
    pub src_path: PathBuf,
}

/// One compiled test executable parsed from Cargo's JSON message stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestArtifact {
    pub executable: PathBuf,
    pub package_id: String,
    pub manifest_path: PathBuf,
    pub target_name: String,
    pub target_kind: Vec<String>,
    pub src_path: PathBuf,
}

impl TestArtifact {
    /// Target identity matching [`TargetMeta`] from `cargo metadata`.
    pub fn target_key(&self) -> TargetKey {
        TargetKey {
            package_id: self.package_id.clone(),
            name: self.target_name.clone(),
            kind: self.target_kind.clone(),
            src_path: self.src_path.clone(),
        }
    }
}

/// All relevant artifacts extracted from one `cargo test --no-run` JSON
/// message stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedBuild {
    pub tests: Vec<TestArtifact>,
    /// Compiler artifacts whose effective profile differs from the gate's
    /// required settings. Workspace metadata determines whether to require
    /// an unoptimized artifact in addition to the two compiler checks.
    profile_violations: Vec<ArtifactProfileViolation>,
    /// `(package_id, bin_name) -> executable`, used to populate
    /// `CARGO_BIN_EXE_<bin_name>` for integration tests in that package. A
    /// second artifact for one key is an error of [`parse_cargo_messages`].
    pub bin_exes: BTreeMap<(String, String), PathBuf>,
    /// `package_id -> runs` from `build-script-executed` messages, every
    /// run in message order. Cargo runs one package's build script more
    /// than once (for host and target, or with other features) and its
    /// messages do not say which run a test belongs to, so [`build_specs`]
    /// refuses a tested package with more than one distinct run.
    pub build_runs: BTreeMap<String, Vec<BuildScriptRun>>,
}

/// A target's nonconforming or missing profile settings in Cargo's report.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ArtifactProfileViolation {
    package_id: String,
    target_name: String,
    required_checks: Vec<&'static str>,
    opt_level_unpinned: bool,
}

impl ParsedBuild {
    /// Requires debug assertions and overflow checks on every compiler
    /// artifact, and opt-level 0 on workspace targets other than custom
    /// builds and proc macros. `metadata --no-deps` identifies workspace
    /// packages.
    pub fn verify_gate_profiles(&self, meta: &WorkspaceMeta) -> Result<(), String> {
        for violation in &self.profile_violations {
            let workspace = meta.packages.get(&violation.package_id);
            let opt_level_unpinned = workspace.is_some() && violation.opt_level_unpinned;
            if violation.required_checks.is_empty() && !opt_level_unpinned {
                continue;
            }

            let package = workspace.map_or_else(
                || format!("dependency package `{}`", violation.package_id),
                |package| format!("workspace crate `{}`", package.name),
            );
            let mut required = violation.required_checks.clone();
            if opt_level_unpinned {
                required.push("opt_level=0");
            }
            return Err(format!(
                "{package} artifact `{}` has an unpinned build profile. Required: {}. Remove the Cargo profile override or unset the profile environment variable",
                violation.target_name,
                required.join(", "),
            ));
        }
        Ok(())
    }
}

/// One `build-script-executed` message: its `out_dir` and its `env` entries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildScriptRun {
    pub out_dir: Option<PathBuf>,
    pub env: Vec<(String, String)>,
}

/// Target metadata extracted from `cargo metadata --no-deps --format-version 1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetMeta {
    pub name: String,
    pub kind: Vec<String>,
    pub src_path: PathBuf,
    pub test: bool,
    pub required_features: Vec<String>,
}

/// Package metadata extracted from `cargo metadata --no-deps --format-version 1`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageMeta {
    pub id: String,
    pub name: String,
    pub version: String,
    pub manifest_path: PathBuf,
    pub authors: Vec<String>,
    pub description: Option<String>,
    pub homepage: Option<String>,
    pub repository: Option<String>,
    pub license: Option<String>,
    pub features: BTreeMap<String, Vec<String>>,
    pub targets: Vec<TargetMeta>,
}

/// A `test: true` target skipped because one or more of its `required-features`
/// are not enabled for the step's feature set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedTarget {
    pub package: String,
    pub target: String,
    pub missing_features: Vec<String>,
}

/// Expected runnable test targets and any targets skipped due to disabled
/// `required-features`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpectedTargets {
    pub expected: BTreeSet<TargetKey>,
    pub skipped_by_features: Vec<SkippedTarget>,
}

/// Workspace metadata used to populate `CARGO_PKG_*`, locate `<target>`, and
/// cross-check discovered test targets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceMeta {
    pub target_directory: Option<PathBuf>,
    pub workspace_default_members: Vec<String>,
    pub packages: BTreeMap<String, PackageMeta>,
}

/// A single test binary ready to execute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinarySpec {
    /// Short target name shown in step summaries (e.g. `ranges`).
    pub name: String,
    /// Stable key across builds for [`TIMES_FILE`].
    pub timing_key: String,
    /// Header label printed in `Running <display_path>`.
    pub display_path: String,
    /// Identity for `cargo metadata` cross-check (`Some` for Cargo-built specs).
    pub target_key: Option<TargetKey>,
    pub executable: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(OsString, OsString)>,
    /// For a part of a split binary (spec/harness.md §2.1): the number of
    /// `--exact` names it was given. Its libtest summary must count exactly
    /// that many tests (passed + failed + ignored + measured), or it fails
    /// ([`FailureReason::TestCount`]).
    pub expected_tests: Option<usize>,
}

/// Why a test binary failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureReason {
    ExitCode(i32),
    Signal(i32),
    /// A runner wrapper (such as `capped-run.sh`) translated a signal death
    /// into exit status `128 + signal`.
    RunnerSignal {
        code: i32,
        signal: i32,
    },
    Spawn(String),
    /// The gate's resident-memory cap killed it (spec/harness.md §2.1): the
    /// binary and its descendants held `rss_kb` KiB, over `cap_kb`.
    RssCap {
        rss_kb: u64,
        cap_kb: u64,
    },
    /// A split part's libtest summary did not count the tests it was given
    /// (`ran` is `None` when it printed no summary).
    TestCount {
        expected: usize,
        ran: Option<usize>,
    },
    Unknown,
}

impl fmt::Display for FailureReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FailureReason::ExitCode(code) => write!(f, "exited with status {code}"),
            FailureReason::Signal(sig) => match signal_name(*sig) {
                Some(name) => write!(f, "killed by signal {sig} ({name})"),
                None => write!(f, "killed by signal {sig}"),
            },
            FailureReason::RunnerSignal { code, signal } => match signal_name(*signal) {
                Some(name) => write!(f, "killed by signal {signal} ({name}) (runner exit {code})"),
                None => write!(f, "killed by signal {signal} (runner exit {code})"),
            },
            FailureReason::Spawn(err) => write!(f, "failed to run: {err}"),
            FailureReason::TestCount { expected, ran: Some(ran) } => {
                write!(f, "ran {ran} test(s), but was given {expected} name(s) (--exact)")
            }
            FailureReason::TestCount { expected, ran: None } => {
                write!(f, "printed no test summary, but was given {expected} name(s) (--exact)")
            }
            FailureReason::RssCap { rss_kb, cap_kb } => write!(
                f,
                "killed: it and its children held {rss_kb} KiB resident, over \
                 SLIP_TEST_RSS_CAP_KB={cap_kb}"
            ),
            FailureReason::Unknown => write!(f, "failed with unknown status"),
        }
    }
}

/// One skip line emitted by a test binary and captured by the runner (WP-240).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkipEvent {
    /// Short name of the test binary that emitted the skip.
    pub binary: String,
    /// Trimmed skip line as printed by the test.
    pub line: String,
    /// Extracted skip reason used for `skips:` aggregation and `--require-no-skips`.
    pub reason: String,
}

/// Outcome of running a single [`BinarySpec`].
#[derive(Debug, Clone, PartialEq)]
pub struct BinaryResult {
    pub name: String,
    pub timing_key: String,
    pub display_path: String,
    pub target_key: Option<TargetKey>,
    pub duration: Duration,
    pub failure: Option<FailureReason>,
}

/// Aggregate outcome of running a batch of test binaries.
#[derive(Debug, Clone, PartialEq)]
pub struct RunSummary {
    pub ok: bool,
    pub binaries_run: usize,
    pub longest: Option<(String, Duration)>,
    pub results: Vec<BinaryResult>,
    pub failures: Vec<(String, String, FailureReason)>,
    pub skips: Vec<SkipEvent>,
}

/// Resolved concurrency limits for a test step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConcurrencyLimit {
    /// Final concurrency cap `N = min(ci_jobs, memory_cap).max(1)`.
    pub max_parallel: usize,
    /// Bound from `SLIP_CI_JOBS` (or default `min(DEFAULT_CI_JOBS, cores)`).
    pub ci_jobs: usize,
    /// Bound from `memory.max / per_binary_cap`, when cgroup memory is capped.
    pub memory_cap: Option<usize>,
}

/// Execution options for [`run_binaries_with_options`].
#[derive(Debug, Clone)]
pub struct RunOptions<'a> {
    pub max_parallel: usize,
    pub runner: Option<&'a [OsString]>,
    pub scratch_base: Option<&'a Path>,
    pub heartbeat: Duration,
    /// When `true`, strips verbose passing-test `--show-output` blocks while
    /// surfacing and recording every skip line (WP-240).
    pub filter_show_output: bool,
    /// Base allow-listed environment passed to every child binary after
    /// `env_clear()` (WP-246 FR2 / Design 246r §2.1). Per-binary [`BinarySpec::env`]
    /// entries are layered on top.
    pub base_env: &'a [(OsString, OsString)],
    /// The per-binary resident-memory cap in KiB (`SLIP_TEST_RSS_CAP_KB`;
    /// `None` or 0: none). A binary whose resident memory, summed with its
    /// descendants', passes it is killed and fails ([`FailureReason::RssCap`]);
    /// `xtask`'s own binaries are exempt (spec/harness.md §2.1).
    pub rss_cap_kb: Option<u64>,
}

impl<'a> RunOptions<'a> {
    pub fn new(max_parallel: usize, runner: Option<&'a [OsString]>) -> Self {
        Self {
            max_parallel,
            runner,
            scratch_base: None,
            heartbeat: DEFAULT_HEARTBEAT,
            filter_show_output: false,
            base_env: &[],
            rss_cap_kb: None,
        }
    }
}

/// Parses Cargo's newline-delimited JSON output from
/// `cargo test --no-run --message-format=json-render-diagnostics`.
///
/// Fails closed on:
/// - any non-empty line that is not a valid JSON object with a string `reason`;
/// - any `compiler-artifact` missing `profile.test`, `package_id`,
///   `manifest_path`, `target.name`, or `target.kind`;
/// - any `profile.test == true` artifact missing a non-empty `executable` or
///   `target.src_path`;
/// - any `build-script-executed` missing `package_id` or containing a
///   malformed `env` entry;
/// - any `build-finished` with `success == false`.
pub fn parse_cargo_messages(stream: &str) -> Result<ParsedBuild, String> {
    parse_cargo_output(stream, false)
}

/// Reads compiler profiles from a Cargo check-mode stream. Check-mode
/// test artifacts have profiles but no runnable test or binary paths.
pub(crate) fn parse_cargo_check_messages(stream: &str) -> Result<ParsedBuild, String> {
    parse_cargo_output(stream, true)
}

fn parse_cargo_output(stream: &str, check_only: bool) -> Result<ParsedBuild, String> {
    let mut parsed = ParsedBuild::default();
    let mut has_artifacts = false;
    let mut finished = false;

    for (idx, line) in stream.lines().enumerate() {
        let lineno = idx + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let value = json::parse(trimmed.as_bytes())
            .map_err(|e| format!("cargo JSON stream line {lineno}: malformed JSON: {e}"))?;
        if !matches!(value, Value::Object(_)) {
            return Err(format!("cargo JSON stream line {lineno}: expected JSON object"));
        }
        let Some(reason) = value.get("reason").and_then(Value::as_str) else {
            return Err(format!("cargo JSON stream line {lineno}: missing string `reason`"));
        };
        match reason {
            "build-script-executed" => parse_build_script_message(&value, lineno, &mut parsed)?,
            "compiler-artifact" => {
                parse_compiler_artifact_message(&value, lineno, &mut parsed, check_only)?;
                has_artifacts = true;
            }
            "build-finished" => {
                let success = value.get("success").and_then(Value::as_bool);
                if success == Some(false) {
                    return Err(format!(
                        "cargo JSON stream line {lineno}: build-finished reported success=false"
                    ));
                }
                if check_only && (finished || success != Some(true)) {
                    return Err(format!(
                        "cargo JSON stream line {lineno}: invalid or repeated build-finished record"
                    ));
                }
                finished = true;
            }
            _ => {}
        }
    }

    if check_only && !(has_artifacts && finished) {
        return Err("cargo check-mode JSON must report compiler-artifact and build-finished".into());
    }
    Ok(parsed)
}

fn parse_build_script_message(
    value: &Value,
    lineno: usize,
    parsed: &mut ParsedBuild,
) -> Result<(), String> {
    let Some(pkg_id) = value.get("package_id").and_then(Value::as_str).filter(|s| !s.is_empty())
    else {
        return Err(format!(
            "cargo JSON stream line {lineno}: build-script-executed missing `package_id`"
        ));
    };
    let mut run = BuildScriptRun {
        out_dir: value
            .get("out_dir")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from),
        env: Vec::new(),
    };
    if let Some(env_val) = value.get("env") {
        let Some(entries) = env_val.as_array() else {
            return Err(format!(
                "cargo JSON stream line {lineno}: build-script-executed `env` is not an array"
            ));
        };
        let mut pairs = Vec::with_capacity(entries.len());
        for entry in entries {
            let Some(pair) = entry.as_array() else {
                return Err(format!(
                    "cargo JSON stream line {lineno}: build-script-executed `env` entry is not a pair"
                ));
            };
            if pair.len() != 2 {
                return Err(format!(
                    "cargo JSON stream line {lineno}: build-script-executed `env` entry must have 2 elements"
                ));
            }
            let (Some(k), Some(v)) = (pair[0].as_str(), pair[1].as_str()) else {
                return Err(format!(
                    "cargo JSON stream line {lineno}: build-script-executed `env` pair must be strings"
                ));
            };
            pairs.push((k.to_owned(), v.to_owned()));
        }
        run.env = pairs;
    }
    parsed.build_runs.entry(pkg_id.to_owned()).or_default().push(run);
    Ok(())
}

/// The one build-script run of `package_id` its tests see, if it has one
/// (`spec/harness.md` §2 residue (7)): runs that are equal count once; two
/// distinct runs are an error, whatever their order in cargo's messages.
pub fn tested_build_run<'a>(
    parsed: &'a ParsedBuild,
    package_id: &str,
) -> Result<Option<&'a BuildScriptRun>, String> {
    let Some(runs) = parsed.build_runs.get(package_id) else {
        return Ok(None);
    };
    let mut distinct: Vec<&BuildScriptRun> = Vec::new();
    for run in runs {
        if !distinct.contains(&run) {
            distinct.push(run);
        }
    }
    match distinct.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one)),
        many => Err(format!(
            "package `{package_id}` ran its build script {} times; cargo's messages do not say which run its tests belong to",
            many.len()
        )),
    }
}

fn unpinned_profile_checks(profile: &Value) -> Vec<&'static str> {
    [
        (
            "debug_assertions=true",
            profile.get("debug_assertions").and_then(Value::as_bool) == Some(true),
        ),
        (
            "overflow_checks=true",
            profile.get("overflow_checks").and_then(Value::as_bool) == Some(true),
        ),
    ]
    .into_iter()
    .filter_map(|(setting, matches)| (!matches).then_some(setting))
    .collect()
}

fn parse_compiler_artifact_message(
    value: &Value,
    lineno: usize,
    parsed: &mut ParsedBuild,
    check_only: bool,
) -> Result<(), String> {
    let Some(package_id) =
        value.get("package_id").and_then(Value::as_str).filter(|s| !s.is_empty())
    else {
        return Err(format!(
            "cargo JSON stream line {lineno}: compiler-artifact missing `package_id`"
        ));
    };
    let Some(manifest_path) =
        value.get("manifest_path").and_then(Value::as_str).filter(|s| !s.is_empty())
    else {
        return Err(format!(
            "cargo JSON stream line {lineno}: compiler-artifact missing `manifest_path`"
        ));
    };
    let Some(target) = value.get("target") else {
        return Err(format!("cargo JSON stream line {lineno}: compiler-artifact missing `target`"));
    };
    let Some(target_name) = target.get("name").and_then(Value::as_str).filter(|s| !s.is_empty())
    else {
        return Err(format!(
            "cargo JSON stream line {lineno}: compiler-artifact missing `target.name`"
        ));
    };
    let Some(kind_arr) = target.get("kind").and_then(Value::as_array) else {
        return Err(format!(
            "cargo JSON stream line {lineno}: compiler-artifact missing `target.kind`"
        ));
    };
    let mut target_kind = Vec::with_capacity(kind_arr.len());
    for item in kind_arr {
        let Some(k) = item.as_str() else {
            return Err(format!(
                "cargo JSON stream line {lineno}: non-string entry in `target.kind`"
            ));
        };
        target_kind.push(k.to_owned());
    }
    let profile = value.get("profile").unwrap_or(&Value::Null);
    let Some(is_test) = profile.get("test").and_then(Value::as_bool) else {
        return Err(format!(
            "cargo JSON stream line {lineno}: compiler-artifact missing boolean `profile.test`"
        ));
    };
    let required_checks = unpinned_profile_checks(profile);
    let opt_level_unpinned = profile.get("opt_level").and_then(Value::as_str) != Some("0")
        && !target_kind.iter().any(|kind| matches!(kind.as_str(), "custom-build" | "proc-macro"));
    if !required_checks.is_empty() || opt_level_unpinned {
        parsed.profile_violations.push(ArtifactProfileViolation {
            package_id: package_id.to_owned(),
            target_name: target_name.to_owned(),
            required_checks,
            opt_level_unpinned,
        });
    }

    if check_only {
        return Ok(());
    }
    let exe = value.get("executable").and_then(Value::as_str).filter(|s| !s.is_empty());

    if is_test {
        let Some(exe) = exe else {
            return Err(format!(
                "cargo JSON stream line {lineno}: test artifact `{target_name}` missing `executable`"
            ));
        };
        let Some(src_path) =
            target.get("src_path").and_then(Value::as_str).filter(|s| !s.is_empty())
        else {
            return Err(format!(
                "cargo JSON stream line {lineno}: test artifact `{target_name}` missing `target.src_path`"
            ));
        };
        parsed.tests.push(TestArtifact {
            executable: PathBuf::from(exe),
            package_id: package_id.to_owned(),
            manifest_path: PathBuf::from(manifest_path),
            target_name: target_name.to_owned(),
            target_kind,
            src_path: PathBuf::from(src_path),
        });
    } else if let Some(exe) = exe
        && target_kind.iter().any(|k| k == "bin")
    {
        // A second `bin` artifact of one package and name (cargo's shape for
        // a build for two targets) is refused, not collapsed onto the last:
        // which executable is meant is not the parser's to pick
        // (`spec/landed/harness/WP-256.md`, "The build of `slip`" item 3).
        let key = (package_id.to_owned(), target_name.to_owned());
        if parsed.bin_exes.contains_key(&key) {
            return Err(format!(
                "cargo JSON stream line {lineno}: a second `bin` artifact `{target_name}` of package `{package_id}`"
            ));
        }
        parsed.bin_exes.insert(key, PathBuf::from(exe));
    }
    Ok(())
}

/// Parses the JSON output of `cargo metadata --no-deps --format-version 1`.
///
/// Fails closed on malformed JSON or missing required package/target fields.
pub fn parse_metadata(text: &str) -> Result<WorkspaceMeta, String> {
    let value =
        json::parse(text.as_bytes()).map_err(|e| format!("malformed cargo metadata JSON: {e}"))?;
    let target_directory = value
        .get("target_directory")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let workspace_default_members = match value.get("workspace_default_members") {
        Some(v) => {
            let Some(arr) = v.as_array() else {
                return Err("cargo metadata: `workspace_default_members` is not an array".into());
            };
            let mut members = Vec::with_capacity(arr.len());
            for item in arr {
                let Some(id) = item.as_str() else {
                    return Err(
                        "cargo metadata: non-string entry in `workspace_default_members`".into()
                    );
                };
                members.push(id.to_owned());
            }
            members
        }
        None => Vec::new(),
    };

    let Some(arr) = value.get("packages").and_then(Value::as_array) else {
        return Err("cargo metadata: missing `packages` array".into());
    };
    let mut packages = BTreeMap::new();
    for pkg in arr {
        let meta = parse_package_meta(pkg)?;
        packages.insert(meta.id.clone(), meta);
    }
    Ok(WorkspaceMeta { target_directory, workspace_default_members, packages })
}

fn parse_package_meta(pkg: &Value) -> Result<PackageMeta, String> {
    let (Some(id), Some(name), Some(version), Some(manifest_path)) = (
        pkg.get("id").and_then(Value::as_str),
        pkg.get("name").and_then(Value::as_str),
        pkg.get("version").and_then(Value::as_str),
        pkg.get("manifest_path").and_then(Value::as_str),
    ) else {
        return Err(
            "cargo metadata: package missing `id`, `name`, `version`, or `manifest_path`".into()
        );
    };
    let authors = pkg
        .get("authors")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    let features = parse_package_features(pkg, name)?;
    let Some(targets_arr) = pkg.get("targets").and_then(Value::as_array) else {
        return Err(format!("cargo metadata: package `{name}` missing `targets` array"));
    };
    let mut targets = Vec::with_capacity(targets_arr.len());
    for t in targets_arr {
        targets.push(parse_target_meta(t, name)?);
    }
    Ok(PackageMeta {
        id: id.to_owned(),
        name: name.to_owned(),
        version: version.to_owned(),
        manifest_path: PathBuf::from(manifest_path),
        authors,
        description: pkg.get("description").and_then(Value::as_str).map(str::to_owned),
        homepage: pkg.get("homepage").and_then(Value::as_str).map(str::to_owned),
        repository: pkg.get("repository").and_then(Value::as_str).map(str::to_owned),
        license: pkg.get("license").and_then(Value::as_str).map(str::to_owned),
        features,
        targets,
    })
}

fn parse_package_features(
    pkg: &Value,
    name: &str,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let Some(v) = pkg.get("features") else {
        return Ok(BTreeMap::new());
    };
    let Some(obj) = v.as_object() else {
        return Err(format!("cargo metadata: package `{name}` `features` is not an object"));
    };
    let mut map = BTreeMap::new();
    for (fname, fdeps) in obj {
        let Some(dep_arr) = fdeps.as_array() else {
            return Err(format!(
                "cargo metadata: package `{name}` feature `{fname}` is not an array"
            ));
        };
        let mut deps = Vec::with_capacity(dep_arr.len());
        for item in dep_arr {
            let Some(d) = item.as_str() else {
                return Err(format!(
                    "cargo metadata: package `{name}` feature `{fname}` has non-string entry"
                ));
            };
            deps.push(d.to_owned());
        }
        map.insert(fname.clone(), deps);
    }
    Ok(map)
}

fn parse_target_meta(t: &Value, pkg_name: &str) -> Result<TargetMeta, String> {
    let (Some(tname), Some(src_path), Some(test_flag)) = (
        t.get("name").and_then(Value::as_str),
        t.get("src_path").and_then(Value::as_str),
        t.get("test").and_then(Value::as_bool),
    ) else {
        return Err(format!(
            "cargo metadata: package `{pkg_name}` target missing `name`, `src_path`, or `test`"
        ));
    };
    let Some(kind_arr) = t.get("kind").and_then(Value::as_array) else {
        return Err(format!(
            "cargo metadata: package `{pkg_name}` target `{tname}` missing `kind`"
        ));
    };
    let mut kind = Vec::with_capacity(kind_arr.len());
    for item in kind_arr {
        let Some(k) = item.as_str() else {
            return Err(format!(
                "cargo metadata: package `{pkg_name}` target `{tname}` non-string `kind`"
            ));
        };
        kind.push(k.to_owned());
    }
    let required_features = match t.get("required-features") {
        Some(v) => {
            let Some(rf_arr) = v.as_array() else {
                return Err(format!(
                    "cargo metadata: package `{pkg_name}` target `{tname}` `required-features` is not an array"
                ));
            };
            let mut rfs = Vec::with_capacity(rf_arr.len());
            for item in rf_arr {
                let Some(rf) = item.as_str() else {
                    return Err(format!(
                        "cargo metadata: package `{pkg_name}` target `{tname}` non-string `required-features`"
                    ));
                };
                rfs.push(rf.to_owned());
            }
            rfs
        }
        None => Vec::new(),
    };
    Ok(TargetMeta {
        name: tname.to_owned(),
        kind,
        src_path: PathBuf::from(src_path),
        test: test_flag,
        required_features,
    })
}

/// Computes the set of features enabled for `pkg` under default features plus
/// any `extra_features` (or without `default` when `no_default_features`).
fn enabled_features(
    pkg: &PackageMeta,
    extra_features: &[&str],
    no_default_features: bool,
) -> BTreeSet<String> {
    let mut enabled = BTreeSet::new();
    let mut queue = VecDeque::new();
    if !no_default_features && pkg.features.contains_key("default") {
        queue.push_back("default".to_owned());
    }
    for &f in extra_features {
        if !f.is_empty() {
            queue.push_back(f.to_owned());
        }
    }
    while let Some(feat) = queue.pop_front() {
        if !enabled.insert(feat.clone()) {
            continue;
        }
        if let Some(deps) = pkg.features.get(&feat) {
            for dep in deps {
                if dep.starts_with("dep:") {
                    continue;
                }
                if let Some((dep_name, _)) = dep.split_once('/') {
                    let is_weak = dep_name.ends_with('?');
                    let clean = dep_name.trim_end_matches('?');
                    if !is_weak && pkg.features.contains_key(clean) {
                        queue.push_back(clean.to_owned());
                    }
                } else {
                    queue.push_back(dep.clone());
                }
            }
        }
    }
    enabled
}

/// Computes the exact set of runnable targets with `test == true` expected from
/// `cargo metadata` for the selected packages (`selected_packages` empty means
/// `workspace_default_members`, matching `cargo test` with no `-p`), using each
/// package's default features. Targets whose `required-features` are not
/// enabled are skipped and recorded in [`ExpectedTargets::skipped_by_features`].
pub fn expected_test_targets(
    meta: &WorkspaceMeta,
    selected_packages: &[&str],
) -> Result<ExpectedTargets, String> {
    expected_test_targets_with_features(meta, selected_packages, &[], false)
}

/// [`expected_test_targets`] with explicit feature selection.
pub fn expected_test_targets_with_features(
    meta: &WorkspaceMeta,
    selected_packages: &[&str],
    extra_features: &[&str],
    no_default_features: bool,
) -> Result<ExpectedTargets, String> {
    let mut selected: Vec<&PackageMeta> = Vec::new();
    if selected_packages.is_empty() {
        if meta.workspace_default_members.is_empty() {
            selected.extend(meta.packages.values());
        } else {
            for id in &meta.workspace_default_members {
                let Some(pkg) = meta.packages.get(id) else {
                    return Err(format!(
                        "cargo metadata: workspace default member `{id}` missing from `packages`"
                    ));
                };
                selected.push(pkg);
            }
        }
    } else {
        for &pkg_name in selected_packages {
            let matching: Vec<&PackageMeta> =
                meta.packages.values().filter(|p| p.name == pkg_name).collect();
            if matching.is_empty() {
                return Err(format!(
                    "cargo metadata: selected package `{pkg_name}` not found in workspace"
                ));
            }
            selected.extend(matching);
        }
    }

    let mut expected = BTreeSet::new();
    let mut skipped_by_features = Vec::new();
    for pkg in selected {
        let enabled = enabled_features(pkg, extra_features, no_default_features);
        for target in &pkg.targets {
            if !target.test {
                continue;
            }
            let missing_features: Vec<String> = target
                .required_features
                .iter()
                .filter(|rf| !enabled.contains(*rf))
                .cloned()
                .collect();
            if !missing_features.is_empty() {
                skipped_by_features.push(SkippedTarget {
                    package: pkg.name.clone(),
                    target: target.name.clone(),
                    missing_features,
                });
                continue;
            }
            expected.insert(TargetKey {
                package_id: pkg.id.clone(),
                name: target.name.clone(),
                kind: target.kind.clone(),
                src_path: target.src_path.clone(),
            });
        }
    }
    if expected.is_empty() {
        return Err("cargo metadata reported 0 targets with `test: true` for this step".into());
    }
    Ok(ExpectedTargets { expected, skipped_by_features })
}

/// Formats a clear note naming targets skipped due to disabled
/// `required-features`, or `None` when none were skipped.
pub fn format_skipped_features_note(step_name: &str, skipped: &[SkippedTarget]) -> Option<String> {
    if skipped.is_empty() {
        return None;
    }
    let word = if skipped.len() == 1 { "target" } else { "targets" };
    let items: Vec<String> = skipped
        .iter()
        .map(|s| {
            format!("{}::{} (requires {})", s.package, s.target, s.missing_features.join(", "))
        })
        .collect();
    Some(format!(
        "{step_name}: note: skipped {} test {word} with disabled required-features: {}",
        skipped.len(),
        items.join("; ")
    ))
}

/// Cross-checks that `specs` contains every runnable `test: true` target from
/// `meta` (within `selected_packages`, skipping targets whose
/// `required-features` are not enabled) **exactly once**, with no missing,
/// duplicate, or unexpected targets, and at least 1 binary.
pub fn verify_specs_match_metadata(
    specs: &[BinarySpec],
    meta: &WorkspaceMeta,
    selected_packages: &[&str],
) -> Result<ExpectedTargets, String> {
    let expected_targets = expected_test_targets(meta, selected_packages)?;
    let expected = &expected_targets.expected;
    if specs.is_empty() {
        return Err(format!(
            "discovered 0 test binaries, expected {} from cargo metadata",
            expected.len()
        ));
    }

    let mut seen = BTreeSet::new();
    for spec in specs {
        let Some(key) = &spec.target_key else {
            return Err(format!(
                "test binary `{}` is missing target metadata for cross-check",
                spec.name
            ));
        };
        if !seen.insert(key.clone()) {
            return Err(format!(
                "duplicate test target `{}` ({}) in build output",
                key.name,
                key.src_path.display()
            ));
        }
        if !expected.contains(key) {
            return Err(format!(
                "unexpected test target `{}` ({}) not in selected cargo metadata targets",
                key.name,
                key.src_path.display()
            ));
        }
    }

    let missing: Vec<String> = expected
        .difference(&seen)
        .map(|k| format!("{} ({})", k.name, k.src_path.display()))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "missing {} test target(s) declared in cargo metadata: {}",
            missing.len(),
            missing.join(", ")
        ));
    }
    Ok(expected_targets)
}

/// Verifies after execution that every expected test target ran exactly once.
pub fn verify_results_match_expected(
    summary: &RunSummary,
    expected: &BTreeSet<TargetKey>,
) -> Result<(), String> {
    if summary.binaries_run == 0 || summary.results.is_empty() {
        return Err(format!("ran 0 test binaries, expected {}", expected.len()));
    }
    if summary.binaries_run != expected.len() || summary.results.len() != expected.len() {
        return Err(format!(
            "ran {} test binaries ({} results), expected {}",
            summary.binaries_run,
            summary.results.len(),
            expected.len()
        ));
    }
    let mut ran = BTreeSet::new();
    for res in &summary.results {
        let Some(key) = &res.target_key else {
            return Err(format!("result `{}` missing target metadata", res.name));
        };
        if !ran.insert(key.clone()) {
            return Err(format!("test target `{}` ran more than once", key.name));
        }
    }
    if ran != *expected {
        let missing: Vec<String> = expected
            .difference(&ran)
            .map(|k| format!("{} ({})", k.name, k.src_path.display()))
            .collect();
        return Err(format!(
            "executed test targets did not match expected set (missing: {})",
            missing.join(", ")
        ));
    }
    Ok(())
}

/// Builds runnable [`BinarySpec`] entries from parsed Cargo artifacts and
/// workspace metadata.
///
/// Sets the exact runtime environment Cargo passes to test binaries:
/// `CARGO`, `CARGO_MANIFEST_DIR`, `CARGO_MANIFEST_PATH`, `CARGO_PKG_*`,
/// `OUT_DIR`, build-script `cargo:rustc-env` entries, and `CARGO_BIN_EXE_*`
/// (on integration tests only). Does not set compile-time-only variables
/// (`CARGO_CRATE_NAME`, `CARGO_TARGET_TMPDIR`).
///
/// A package with a test binary whose build script ran more than once
/// ([`tested_build_run`]) is an error: the first such package in
/// `package_id` order, whatever the order of cargo's messages.
pub fn build_specs(
    parsed: &ParsedBuild,
    meta: &WorkspaceMeta,
    cargo: &OsStr,
    root: &Path,
) -> Result<Vec<BinarySpec>, String> {
    let tested: BTreeSet<&str> = parsed.tests.iter().map(|art| art.package_id.as_str()).collect();
    for package_id in tested {
        tested_build_run(parsed, package_id)?;
    }
    Ok(parsed
        .tests
        .iter()
        .map(|art| {
            let pkg = meta
                .packages
                .get(&art.package_id)
                .or_else(|| meta.packages.values().find(|p| p.manifest_path == art.manifest_path));
            let manifest_dir = art.manifest_path.parent().map(Path::to_path_buf);
            let pkg_name = pkg.map_or_else(
                || {
                    manifest_dir
                        .as_deref()
                        .and_then(Path::file_name)
                        .and_then(OsStr::to_str)
                        .unwrap_or(&art.target_name)
                        .to_owned()
                },
                |p| p.name.clone(),
            );
            let kind_tag = art.target_kind.first().map_or("test", String::as_str);
            let timing_key = format!("{pkg_name}::{kind_tag}::{}", art.target_name);
            let rel = art.src_path.strip_prefix(root).unwrap_or(&art.src_path);
            let display_path = format!("{} ({})", rel.display(), art.executable.display());

            let mut env: Vec<(OsString, OsString)> = Vec::new();
            env.push(("CARGO".into(), cargo.to_os_string()));
            if let Some(dir) = &manifest_dir {
                env.push(("CARGO_MANIFEST_DIR".into(), dir.as_os_str().to_os_string()));
            }
            env.push(("CARGO_MANIFEST_PATH".into(), art.manifest_path.as_os_str().to_os_string()));

            if let Some(p) = pkg {
                env.push(("CARGO_PKG_NAME".into(), p.name.clone().into()));
                env.push(("CARGO_PKG_VERSION".into(), p.version.clone().into()));
                let (major, minor, patch, pre) = split_semver(&p.version);
                env.push(("CARGO_PKG_VERSION_MAJOR".into(), major.into()));
                env.push(("CARGO_PKG_VERSION_MINOR".into(), minor.into()));
                env.push(("CARGO_PKG_VERSION_PATCH".into(), patch.into()));
                env.push(("CARGO_PKG_VERSION_PRE".into(), pre.into()));
                env.push(("CARGO_PKG_AUTHORS".into(), p.authors.join(":").into()));
                env.push((
                    "CARGO_PKG_DESCRIPTION".into(),
                    p.description.clone().unwrap_or_default().into(),
                ));
                env.push((
                    "CARGO_PKG_HOMEPAGE".into(),
                    p.homepage.clone().unwrap_or_default().into(),
                ));
                env.push((
                    "CARGO_PKG_REPOSITORY".into(),
                    p.repository.clone().unwrap_or_default().into(),
                ));
                env.push((
                    "CARGO_PKG_LICENSE".into(),
                    p.license.clone().unwrap_or_default().into(),
                ));
            } else {
                env.push(("CARGO_PKG_NAME".into(), pkg_name.into()));
            }

            // Checked above: at most one distinct run.
            if let Ok(Some(run)) = tested_build_run(parsed, &art.package_id) {
                if let Some(out_dir) = &run.out_dir {
                    env.push(("OUT_DIR".into(), out_dir.as_os_str().to_os_string()));
                }
                for (k, v) in &run.env {
                    env.push((OsString::from(k), OsString::from(v)));
                }
            }
            // Cargo exposes `CARGO_BIN_EXE_<name>` only to integration tests
            // (`target.kind` contains `"test"`), not unit-test binaries.
            if art.target_kind.iter().any(|k| k == "test") {
                for ((bin_pkg, bin_name), exe) in &parsed.bin_exes {
                    if bin_pkg == &art.package_id {
                        env.push((
                            format!("CARGO_BIN_EXE_{bin_name}").into(),
                            exe.as_os_str().to_os_string(),
                        ));
                    }
                }
            }

            BinarySpec {
                name: art.target_name.clone(),
                timing_key,
                display_path,
                target_key: Some(art.target_key()),
                executable: art.executable.clone(),
                args: Vec::new(),
                cwd: manifest_dir,
                env,
                expected_tests: None,
            }
        })
        .collect())
}

/// Splits a semver string (`major.minor.patch[-pre][+build]`) into Cargo's
/// four `CARGO_PKG_VERSION_*` fields.
fn split_semver(version: &str) -> (&str, &str, &str, &str) {
    let without_build = version.split_once('+').map_or(version, |(v, _)| v);
    let (core, pre) = without_build.split_once('-').map_or((without_build, ""), |(c, p)| (c, p));
    let mut parts = core.split('.');
    let major = parts.next().unwrap_or("");
    let minor = parts.next().unwrap_or("");
    let patch = parts.next().unwrap_or("");
    (major, minor, patch, pre)
}

/// Reads the effective cgroup memory limit in bytes: cgroup v2 `memory.max`
/// (via [`slip_exec::admission::read_system`] with a direct fallback to
/// `/sys/fs/cgroup/memory.max`), then cgroup v1
/// `/sys/fs/cgroup/memory/memory.limit_in_bytes` (ignoring unlimited sentinel
/// values `>= 2^60`). Returns `None` when uncapped (`max`) or unavailable.
pub fn read_cgroup_memory_max() -> Option<u64> {
    // Cgroup v1 fallback ignores sentinel "unlimited" values near i64::MAX.
    const V1_UNLIMITED_THRESHOLD: u64 = 1 << 60;
    if let (Some(v), _) = admission::read_system() {
        return Some(v);
    }
    if let Some(v) = std::fs::read_to_string("/sys/fs/cgroup/memory.max")
        .ok()
        .and_then(|t| admission::cgroup_memory_max(&t))
    {
        return Some(v);
    }
    std::fs::read_to_string("/sys/fs/cgroup/memory/memory.limit_in_bytes")
        .ok()
        .and_then(|t| t.trim().parse::<u64>().ok())
        .filter(|&v| v > 0 && v < V1_UNLIMITED_THRESHOLD)
}

/// Computes the concurrency bound
/// `N = min(SLIP_CI_JOBS (default min(4, cores)), memory.max / est_rss_bytes).max(1)`.
///
/// Scheduling uses `SLIP_CI_EST_RSS_KB` (default [`DEFAULT_CI_EST_RSS_KB`] =
/// 2 GiB, separate from the per-binary kill cap `SLIP_TEST_RSS_CAP_KB`).
/// Setting `SLIP_CI_EST_RSS_KB=0` disables the memory bound (`memory_cap = None`).
/// `SLIP_TEST_RSS_CAP_KB` is validated as a non-negative integer (`0` means no
/// memory bound from the kill cap); non-numeric values for any of the three
/// variables and `SLIP_CI_JOBS=0` fail closed.
pub fn resolve_concurrency(
    ci_jobs_var: Option<&str>,
    est_rss_kb_var: Option<&str>,
    rss_cap_kb_var: Option<&str>,
    cgroup_memory_max: Option<u64>,
    available_cores: usize,
) -> Result<ConcurrencyLimit, String> {
    let ci_jobs = match ci_jobs_var {
        None => DEFAULT_CI_JOBS.min(available_cores.max(1)).max(1),
        Some(raw) => {
            let trimmed = raw.trim();
            let parsed = trimmed
                .parse::<usize>()
                .map_err(|_| format!("invalid SLIP_CI_JOBS `{raw}`: expected positive integer"))?;
            if parsed == 0 {
                return Err(format!("invalid SLIP_CI_JOBS `{raw}`: must be >= 1"));
            }
            parsed
        }
    };

    // SF-C: validate `SLIP_TEST_RSS_CAP_KB` when set; `0` means no bound from
    // the kill cap, while non-numeric / empty / negative values fail closed.
    if let Some(raw) = rss_cap_kb_var {
        let trimmed = raw.trim();
        let _parsed = trimmed.parse::<u64>().map_err(|_| {
            format!("invalid SLIP_TEST_RSS_CAP_KB `{raw}`: expected non-negative integer (KiB)")
        })?;
    }

    // SF-D: schedule concurrency on `SLIP_CI_EST_RSS_KB` (default 2 GiB; 0 = unbounded).
    let est_rss_kb = match est_rss_kb_var {
        None => Some(DEFAULT_CI_EST_RSS_KB),
        Some(raw) => {
            let trimmed = raw.trim();
            let parsed = trimmed.parse::<u64>().map_err(|_| {
                format!("invalid SLIP_CI_EST_RSS_KB `{raw}`: expected non-negative integer (KiB)")
            })?;
            if parsed == 0 { None } else { Some(parsed) }
        }
    };

    let memory_cap = match (cgroup_memory_max, est_rss_kb) {
        (Some(mem), Some(kb)) => {
            let est_bytes = kb.saturating_mul(1024).max(1);
            Some(usize::try_from(mem / est_bytes).unwrap_or(usize::MAX).max(1))
        }
        _ => None,
    };
    let max_parallel = memory_cap.map_or(ci_jobs, |mc| ci_jobs.min(mc)).max(1);

    Ok(ConcurrencyLimit { max_parallel, ci_jobs, memory_cap })
}

/// Connects to the make jobserver from `MAKEFLAGS` when present, bounding
/// concurrency by `max_parallel` **and** the jobserver (never exceeding
/// `max_parallel` even when the FIFO has more tokens).
pub fn resolve_pool(makeflags: Option<&str>, max_parallel: usize) -> (Pool, usize) {
    let cap = max_parallel.max(1);
    if let Some(flags) = makeflags {
        let pool = Pool::from_makeflags(flags);
        if !pool.is_free() {
            return (pool.with_jobs(cap), cap);
        }
    }
    (Pool::none().with_jobs(cap), cap)
}

/// Formats the step header line announcing binary count, `N`, jobserver, and
/// runner.
pub fn format_step_header(
    step_name: &str,
    binary_count: usize,
    limit: ConcurrencyLimit,
    pool: &Pool,
    runner: Option<&[OsString]>,
) -> String {
    let word = if binary_count == 1 { "binary" } else { "binaries" };
    let js = pool.describe().unwrap_or_else(|| "none".to_owned());
    let runner_desc = match runner {
        Some(parts) if !parts.is_empty() => {
            parts.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join(" ")
        }
        _ => "none".to_owned(),
    };
    match limit.memory_cap {
        Some(mc) => format!(
            "{step_name}: running {binary_count} {word} \
             (N={}, ci_jobs={}, mem_cap={mc}, jobserver={js}, runner={runner_desc})",
            limit.max_parallel, limit.ci_jobs
        ),
        None => format!(
            "{step_name}: running {binary_count} {word} \
             (N={}, ci_jobs={}, mem_cap=unbounded, jobserver={js}, runner={runner_desc})",
            limit.max_parallel, limit.ci_jobs
        ),
    }
}

/// The Cargo environment variable name for a target triple's runner:
/// `CARGO_TARGET_<TRIPLE_UPPER_UNDERSCORE>_RUNNER`.
pub fn runner_env_var(target_triple: &str) -> String {
    let upper: String = target_triple
        .chars()
        .map(|c| match c {
            '-' | '.' => '_',
            other => other.to_ascii_uppercase(),
        })
        .collect();
    format!("CARGO_TARGET_{upper}_RUNNER")
}

/// Splits a `CARGO_TARGET_<TRIPLE>_RUNNER` value on ASCII whitespace, matching
/// Cargo's runner argument splitting.
pub fn parse_runner(value: &str) -> Option<Vec<OsString>> {
    let parts: Vec<OsString> = value.split_ascii_whitespace().map(OsString::from).collect();
    if parts.is_empty() { None } else { Some(parts) }
}

/// Resolves the target triple (`CARGO_BUILD_TARGET` if set, else `rustc -vV`'s
/// `host:` line), consulting only `env` (never leaking ambient `PATH` or
/// `RUSTC` when `env` provides explicit values).
pub fn target_triple(env: &dyn Fn(&str) -> Option<OsString>) -> Option<String> {
    let mut pairs = Vec::new();
    for key in [
        "CARGO_BUILD_TARGET",
        "RUSTC",
        "PATH",
        "HOME",
        "CARGO_HOME",
        "RUSTUP_HOME",
        "RUSTUP_TOOLCHAIN",
    ] {
        if let Some(v) = env(key) {
            pairs.push((OsString::from(key), v));
        }
    }
    target_triple_with_env(&pairs)
}

/// Resolves the target triple using `env_vars` directly, running `rustc -vV`
/// through [`command_with_env`] (cleared environment).
pub fn target_triple_with_env(env_vars: &[(OsString, OsString)]) -> Option<String> {
    let lookup = |name: &str| -> Option<OsString> {
        env_vars.iter().rev().find(|(k, _)| k == OsStr::new(name)).map(|(_, v)| v.clone())
    };
    if let Some(target) =
        lookup("CARGO_BUILD_TARGET").and_then(|v| v.into_string().ok()).filter(|s| !s.is_empty())
    {
        return Some(target);
    }
    let rustc_raw =
        lookup("RUSTC").filter(|v| !v.is_empty()).unwrap_or_else(|| OsString::from("rustc"));
    let path_env = lookup("PATH");
    let rustc_prog = if Path::new(&rustc_raw).components().count() == 1 {
        let paths = path_env.as_deref()?;
        std::env::split_paths(paths)
            .map(|dir| dir.join(&rustc_raw))
            .find(|cand| is_executable_file(cand))?
            .into_os_string()
    } else {
        rustc_raw
    };
    let mut cmd = command_with_env(rustc_prog, env_vars);
    cmd.arg("-vV").stdin(Stdio::null());
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8(out.stdout).ok()?;
    stdout.lines().find_map(|line| line.strip_prefix("host: ").map(|h| h.trim().to_owned()))
}

/// Resolves the configured runner command (`[program, args...]`) from the
/// environment (`CARGO_TARGET_<TRIPLE>_RUNNER`) and `.cargo/config.toml` /
/// `.cargo/config` (walking upward from `root`, plus `cargo_home` if given).
///
/// Fails closed if:
/// - a runner variable or matching config entry is set but empty/malformed;
/// - `rustc -vV` cannot determine the target triple while a runner is configured;
/// - some `CARGO_TARGET_*_RUNNER` env var is set but none matches the active
///   target triple;
/// - the resolved runner executable does not exist or is not executable.
pub fn resolve_runner(
    root: &Path,
    cargo_home: Option<&Path>,
    env_vars: &[(OsString, OsString)],
) -> Result<Option<Vec<OsString>>, String> {
    let lookup = |name: &str| -> Option<OsString> {
        env_vars.iter().rev().find(|(k, _)| k == OsStr::new(name)).map(|(_, v)| v.clone())
    };
    let runner_env_keys: Vec<String> = env_vars
        .iter()
        .filter_map(|(k, _)| {
            let ks = k.to_str()?;
            if ks.starts_with("CARGO_TARGET_") && ks.ends_with("_RUNNER") {
                Some(ks.to_owned())
            } else {
                None
            }
        })
        .collect();
    let config_files = find_cargo_configs(root, cargo_home);

    let Some(triple) = target_triple_with_env(env_vars) else {
        if !runner_env_keys.is_empty() {
            return Err(format!(
                "runner env var(s) {} set, but could not determine target triple via `rustc -vV`",
                runner_env_keys.join(", ")
            ));
        }
        for path in &config_files {
            if let Ok(text) = std::fs::read_to_string(path)
                && config_mentions_any_runner(&text)
            {
                return Err(format!(
                    "{} configures a target runner, but could not determine target triple via `rustc -vV`",
                    path.display()
                ));
            }
        }
        return Ok(None);
    };

    let expected_var = runner_env_var(&triple);
    let candidate = if let Some(raw_val) = lookup(&expected_var) {
        let s = raw_val.into_string().map_err(|_| format!("{expected_var} is not valid UTF-8"))?;
        let parts = parse_runner(&s).ok_or_else(|| format!("{expected_var} is set but empty"))?;
        Some((expected_var, parts))
    } else if let Some((source, parts)) = resolve_runner_from_configs(&config_files, &triple)? {
        Some((source, parts))
    } else if !runner_env_keys.is_empty() {
        return Err(format!(
            "runner env var(s) {} set, but none matches target triple `{triple}` (expected `{expected_var}`)",
            runner_env_keys.join(", ")
        ));
    } else {
        None
    };

    if let Some((source, mut parts)) = candidate {
        let path_env = lookup("PATH");
        match resolve_executable(&parts[0], root, path_env.as_deref()) {
            Some(resolved) => {
                parts[0] = resolved;
                return Ok(Some(parts));
            }
            None => {
                return Err(format!(
                    "runner `{}` (from {source}) not found or not executable",
                    parts[0].to_string_lossy()
                ));
            }
        }
    }
    Ok(None)
}

fn find_cargo_configs(root: &Path, cargo_home: Option<&Path>) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut dir = Some(root);
    while let Some(d) = dir {
        let dot_cargo = d.join(".cargo");
        let toml = dot_cargo.join("config.toml");
        let legacy = dot_cargo.join("config");
        if toml.is_file() {
            files.push(toml);
        } else if legacy.is_file() {
            files.push(legacy);
        }
        dir = d.parent();
    }
    if let Some(home) = cargo_home {
        let toml = home.join("config.toml");
        let legacy = home.join("config");
        if toml.is_file() && !files.contains(&toml) {
            files.push(toml);
        } else if legacy.is_file() && !files.contains(&legacy) {
            files.push(legacy);
        }
    }
    files
}

fn config_mentions_any_runner(text: &str) -> bool {
    text.lines().any(|line| {
        let trimmed = strip_toml_comment(line).trim();
        trimmed.starts_with("runner") && trimmed.contains('=')
            || trimmed.starts_with("target.")
                && trimmed.contains(".runner")
                && trimmed.contains('=')
    })
}

fn resolve_runner_from_configs(
    configs: &[PathBuf],
    triple: &str,
) -> Result<Option<(String, Vec<OsString>)>, String> {
    for path in configs {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if let Some(parts) = parse_config_runner(&text, triple, path)? {
            return Ok(Some((path.display().to_string(), parts)));
        }
    }
    Ok(None)
}

/// Parses `[target.<triple>]` / `[target.'cfg(...)']` `runner = ...` entries
/// from a `.cargo/config.toml` file. Exact triple matches take precedence over
/// `cfg(...)` matches within the same file.
pub fn parse_config_runner(
    text: &str,
    triple: &str,
    source: &Path,
) -> Result<Option<Vec<OsString>>, String> {
    let mut exact_match: Option<Vec<OsString>> = None;
    let mut cfg_match: Option<Vec<OsString>> = None;
    let mut current_target: Option<String> = None;
    let mut in_target_root = false;

    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let stripped = strip_toml_comment(lines[i]).trim();
        i += 1;
        if stripped.is_empty() {
            continue;
        }
        if stripped.starts_with('[') && !stripped.starts_with("[[") {
            let Some(inner) = stripped.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
                continue;
            };
            let header = inner.trim();
            if header == "target" {
                in_target_root = true;
                current_target = None;
            } else if let Some(rest) = header.strip_prefix("target.") {
                in_target_root = false;
                current_target = Some(unquote_toml_key(rest.trim())?);
            } else {
                in_target_root = false;
                current_target = None;
            }
            continue;
        }

        let Some((lhs_raw, rhs_first)) = stripped.split_once('=') else {
            continue;
        };
        let lhs = lhs_raw.trim();

        // Determine if this key defines a target runner and for which target spec.
        let target_spec = if lhs == "runner" {
            current_target.clone()
        } else if in_target_root && let Some(spec) = lhs.strip_suffix(".runner") {
            Some(unquote_toml_key(spec.trim())?)
        } else if let Some(rest) = lhs.strip_prefix("target.")
            && let Some(spec) = rest.strip_suffix(".runner")
        {
            Some(unquote_toml_key(spec.trim())?)
        } else {
            None
        };

        let Some(spec) = target_spec else {
            continue;
        };

        // Accumulate multiline array value if needed.
        let mut rhs = rhs_first.trim().to_owned();
        if rhs.starts_with('[') && !bracket_balanced(&rhs) {
            while i < lines.len() {
                let next_part = strip_toml_comment(lines[i]).trim();
                i += 1;
                if !next_part.is_empty() {
                    rhs.push(' ');
                    rhs.push_str(next_part);
                }
                if bracket_balanced(&rhs) {
                    break;
                }
            }
        }

        let is_exact = spec == triple;
        let is_cfg = !is_exact && spec.starts_with("cfg(") && eval_target_cfg(&spec, triple);
        if !is_exact && !is_cfg {
            continue;
        }

        let parts = parse_toml_runner_value(&rhs)
            .map_err(|e| format!("{} ([target.{spec}].runner): {e}", source.display()))?;
        if is_exact {
            exact_match = Some(parts);
        } else if cfg_match.is_none() {
            cfg_match = Some(parts);
        }
    }

    Ok(exact_match.or(cfg_match))
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '#' && !in_single && !in_double {
            return &line[..idx];
        }
    }
    line
}

fn bracket_balanced(s: &str) -> bool {
    let mut depth: i32 = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if !in_single && !in_double {
            if ch == '[' {
                depth += 1;
            } else if ch == ']' {
                depth -= 1;
            }
        }
    }
    depth <= 0
}

fn unquote_toml_key(raw: &str) -> Result<String, String> {
    if raw.starts_with('"') || raw.starts_with('\'') {
        parse_toml_string(raw)
    } else {
        Ok(raw.to_owned())
    }
}

fn parse_toml_string(raw: &str) -> Result<String, String> {
    if let Some(inner) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return Ok(inner.to_owned());
    }
    if let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some(other) => return Err(format!("unsupported escape `\\{other}`")),
                    None => return Err("unterminated escape sequence".into()),
                }
            } else {
                out.push(c);
            }
        }
        return Ok(out);
    }
    Err(format!("expected quoted string, got `{raw}`"))
}

fn parse_toml_runner_value(rhs: &str) -> Result<Vec<OsString>, String> {
    let trimmed = rhs.trim();
    if trimmed.starts_with('[') {
        let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
            return Err("unterminated runner array".into());
        };
        let mut parts = Vec::new();
        let mut cur = String::new();
        let mut in_single = false;
        let mut in_double = false;
        let mut escaped = false;
        for ch in inner.chars() {
            if escaped {
                cur.push(ch);
                escaped = false;
                continue;
            }
            if in_double && ch == '\\' {
                cur.push(ch);
                escaped = true;
                continue;
            }
            if ch == '"' && !in_single {
                in_double = !in_double;
                cur.push(ch);
            } else if ch == '\'' && !in_double {
                in_single = !in_single;
                cur.push(ch);
            } else if ch == ',' && !in_single && !in_double {
                let item = cur.trim();
                if !item.is_empty() {
                    let s = parse_toml_string(item)?;
                    if s.is_empty() && parts.is_empty() {
                        return Err("runner program must not be empty".into());
                    }
                    parts.push(OsString::from(s));
                }
                cur.clear();
            } else {
                cur.push(ch);
            }
        }
        let tail = cur.trim();
        if !tail.is_empty() {
            let s = parse_toml_string(tail)?;
            if s.is_empty() && parts.is_empty() {
                return Err("runner program must not be empty".into());
            }
            parts.push(OsString::from(s));
        }
        if parts.is_empty() {
            return Err("runner array is empty".into());
        }
        Ok(parts)
    } else {
        let s = parse_toml_string(trimmed)?;
        parse_runner(&s).ok_or_else(|| "runner string is empty".into())
    }
}

/// Evaluates common `cfg(...)` target predicates from `.cargo/config.toml`
/// against `triple`.
fn eval_target_cfg(spec: &str, triple: &str) -> bool {
    let Some(inner) = spec.strip_prefix("cfg(").and_then(|s| s.strip_suffix(')')) else {
        return false;
    };
    let parts: Vec<&str> = triple.split('-').collect();
    let arch = parts.first().copied().unwrap_or("");
    let os = if parts.contains(&"linux") {
        "linux"
    } else if parts.contains(&"darwin") {
        "macos"
    } else if parts.contains(&"windows") {
        "windows"
    } else if parts.contains(&"freebsd") {
        "freebsd"
    } else if parts.contains(&"netbsd") {
        "netbsd"
    } else if parts.contains(&"openbsd") {
        "openbsd"
    } else if parts.contains(&"android") {
        "android"
    } else if parts.contains(&"ios") {
        "ios"
    } else {
        ""
    };
    let env = if parts.iter().any(|&p| p.starts_with("gnu")) {
        "gnu"
    } else if parts.iter().any(|&p| p.starts_with("musl")) {
        "musl"
    } else if parts.contains(&"msvc") {
        "msvc"
    } else {
        ""
    };
    let is_unix =
        matches!(os, "linux" | "macos" | "freebsd" | "netbsd" | "openbsd" | "android" | "ios");
    eval_cfg_expr(inner.trim(), arch, os, env, is_unix)
}

fn eval_cfg_expr(expr: &str, arch: &str, os: &str, env: &str, is_unix: bool) -> bool {
    let expr = expr.trim();
    if let Some(rest) = expr.strip_prefix("all(").and_then(|s| s.strip_suffix(')')) {
        return split_cfg_args(rest)
            .into_iter()
            .all(|sub| eval_cfg_expr(sub, arch, os, env, is_unix));
    }
    if let Some(rest) = expr.strip_prefix("any(").and_then(|s| s.strip_suffix(')')) {
        return split_cfg_args(rest)
            .into_iter()
            .any(|sub| eval_cfg_expr(sub, arch, os, env, is_unix));
    }
    if let Some(rest) = expr.strip_prefix("not(").and_then(|s| s.strip_suffix(')')) {
        return !eval_cfg_expr(rest, arch, os, env, is_unix);
    }
    if let Some((k, v)) = expr.split_once('=') {
        let key = k.trim();
        let val = v.trim().trim_matches('"');
        return match key {
            "target_arch" => arch == val,
            "target_os" => os == val,
            "target_env" => env == val,
            "target_family" => (val == "unix" && is_unix) || (val == "windows" && os == "windows"),
            _ => false,
        };
    }
    match expr {
        "unix" => is_unix,
        "windows" => os == "windows",
        "true" => true,
        _ => false,
    }
}

fn split_cfg_args(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                let part = s[start..idx].trim();
                if !part.is_empty() {
                    out.push(part);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn resolve_executable(program: &OsStr, root: &Path, path_env: Option<&OsStr>) -> Option<OsString> {
    let p = Path::new(program);
    if p.is_absolute() {
        return is_executable_file(p).then(|| program.to_os_string());
    }
    if p.components().count() > 1 {
        let joined = root.join(p);
        if is_executable_file(&joined) {
            return Some(joined.into_os_string());
        }
        if is_executable_file(p) {
            return Some(
                std::env::current_dir()
                    .map_or_else(|_| p.to_path_buf(), |cwd| cwd.join(p))
                    .into_os_string(),
            );
        }
        return None;
    }
    let paths = path_env?;
    std::env::split_paths(paths)
        .map(|dir| dir.join(p))
        .find(|cand| is_executable_file(cand))
        .map(PathBuf::into_os_string)
}

pub(crate) fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Loads previously recorded per-binary durations (seconds) from `path`.
/// Missing or corrupt files are ignored and yield an empty map.
pub fn load_times(path: &Path) -> BTreeMap<String, f64> {
    let Ok(bytes) = std::fs::read(path) else {
        return BTreeMap::new();
    };
    let Ok(Value::Object(entries)) = json::parse(&bytes) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (key, val) in entries {
        let secs = match val {
            Value::Float(f) if f.is_finite() && f >= 0.0 => Some(f),
            Value::Int(i) => u32::try_from(i).ok().map(f64::from),
            _ => None,
        };
        if let Some(s) = secs {
            out.insert(key, s);
        }
    }
    out
}

/// Merges `updates` into `path` (atomic write via rename). Errors are ignored
/// because the timing file is purely advisory and never part of a verdict.
pub fn save_times(path: &Path, updates: &BTreeMap<String, f64>) {
    if updates.is_empty() {
        return;
    }
    let mut merged = load_times(path);
    for (k, &v) in updates {
        if v.is_finite() && v >= 0.0 {
            // Round to milliseconds for compact, readable JSON.
            let rounded = (v * 1000.0).round() / 1000.0;
            merged.insert(k.clone(), rounded);
        }
    }
    let obj = Value::Object(merged.into_iter().map(|(k, v)| (k, Value::Float(v))).collect());
    let Ok(text) = json::write_pretty(&obj) else {
        return;
    };
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    if std::fs::write(&tmp, text.as_bytes()).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

/// Orders `binaries` longest-first according to `times` (previous durations
/// in seconds), breaking ties and ordering unrecorded binaries by
/// `timing_key` then `executable`.
pub fn order_longest_first(binaries: &mut [BinarySpec], times: &BTreeMap<String, f64>) {
    binaries.sort_by(|a, b| {
        let ta = times.get(&a.timing_key).copied();
        let tb = times.get(&b.timing_key).copied();
        match (ta, tb) {
            (Some(da), Some(db)) => db.total_cmp(&da),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
        .then_with(|| a.timing_key.cmp(&b.timing_key))
        .then_with(|| a.executable.cmp(&b.executable))
    });
}

/// Installs [`slip_exec::signals`] (idempotently) so `SIGINT`/`SIGTERM`/
/// `SIGHUP`/`SIGQUIT` kills all live child process groups, releases all held
/// jobserver tokens, and removes temporary output directories before exiting
/// with the signal.
pub fn install_signal_handlers() {
    let _ = signals::install(Box::new(|| {
        SCRATCH_REGISTRY.cleanup_all();
    }));
}

/// Parses a scratch directory name of the exact form `xtask-ci-out-<pid>-<seq>`
/// (canonical decimal `pid > 0` and `seq`), returning `pid`.
fn parse_scratch_dir_pid(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("xtask-ci-out-")?;
    let (pid_str, seq_str) = rest.split_once('-')?;
    let pid: u32 = pid_str.parse().ok()?;
    if pid == 0 || pid.to_string() != pid_str {
        return None;
    }
    let seq: u64 = seq_str.parse().ok()?;
    if seq.to_string() != seq_str {
        return None;
    }
    Some(pid)
}

/// Whether process `pid` is currently alive. Uses `/proc/<pid>` on Linux
/// (matching `slip_exec::store`, zero `unsafe`) and `kill -0` on non-Linux Unix.
fn pid_is_alive(pid: u32) -> bool {
    if Path::new("/proc/self").exists() {
        return Path::new("/proc").join(pid.to_string()).exists();
    }
    #[cfg(unix)]
    {
        match command_with_env("kill", &[])
            .args(["-0", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            Ok(st) => st.success(),
            Err(_) => true,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

/// Removes stale `xtask-ci-out-<dead pid>-*` directories under `base` left
/// behind by previously killed runs (e.g. `SIGKILL`). Never touches entries
/// belonging to our own process, live processes, symlinks, or unrelated names.
/// Returns the number of stale directories removed.
pub fn sweep_stale_scratch_dirs(base: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(base) else {
        return 0;
    };
    let my_pid = std::process::id();
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() || !ft.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        let Some(pid) = parse_scratch_dir_pid(name_str) else {
            continue;
        };
        if pid == my_pid || pid_is_alive(pid) {
            continue;
        }
        if std::fs::remove_dir_all(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

pub(crate) struct ScratchDirGuard {
    dir: PathBuf,
}

impl ScratchDirGuard {
    pub(crate) fn create(
        base: Option<&Path>,
        base_env: &[(OsString, OsString)],
    ) -> std::io::Result<Self> {
        let lookup = |name: &str| {
            base_env
                .iter()
                .rev()
                .find(|(k, _)| k == OsStr::new(name))
                .map(|(_, v)| v)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let root = base
            .map(Path::to_path_buf)
            .or_else(|| lookup("SLIP_TEST_ROOT"))
            .or_else(|| lookup("CARGO_TARGET_DIR"))
            .unwrap_or_else(|| {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("target")
            });
        let _ = sweep_stale_scratch_dirs(&root);
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!("xtask-ci-out-{}-{seq}", std::process::id()));
        let dir = SCRATCH_REGISTRY.create_dir(dir)?;
        Ok(Self { dir })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for ScratchDirGuard {
    fn drop(&mut self) {
        SCRATCH_REGISTRY.remove_dir(&self.dir);
    }
}

enum Event {
    Token(Token),
    Done(Box<Completed>),
}

struct Completed {
    job_id: usize,
    result: BinaryResult,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Ensures `Event::Done` is delivered even if a worker thread panics, and
/// guarantees the jobserver `Token` is always dropped before signaling
/// completion.
struct WorkerGuard {
    job_id: usize,
    token: Option<Token>,
    tx: mpsc::Sender<Event>,
    fallback: Option<(String, String, String, Option<TargetKey>, Instant)>,
}

impl WorkerGuard {
    fn finish(mut self, result: BinaryResult, stdout: Vec<u8>, stderr: Vec<u8>) {
        self.fallback = None;
        // Drop the jobserver token before notifying the scheduler so the
        // slot is immediately available for the next binary.
        drop(self.token.take());
        let _ = self.tx.send(Event::Done(Box::new(Completed {
            job_id: self.job_id,
            result,
            stdout,
            stderr,
        })));
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        drop(self.token.take());
        if let Some((name, timing_key, display_path, target_key, started)) = self.fallback.take() {
            let result = BinaryResult {
                name,
                timing_key,
                display_path,
                target_key,
                duration: started.elapsed(),
                failure: Some(FailureReason::Spawn("worker thread panicked".to_owned())),
            };
            let _ = self.tx.send(Event::Done(Box::new(Completed {
                job_id: self.job_id,
                result,
                stdout: Vec::new(),
                stderr: Vec::new(),
            })));
        }
    }
}

/// Runs `binaries` concurrently, bounded by both `max_parallel` and `pool`,
/// with default heartbeat (60 s) and scratch directory.
pub fn run_binaries(
    binaries: Vec<BinarySpec>,
    pool: &Pool,
    max_parallel: usize,
    runner: Option<&[OsString]>,
    out: &mut dyn Write,
) -> RunSummary {
    run_binaries_with_options(binaries, pool, &RunOptions::new(max_parallel, runner), out)
}

/// Runs `binaries` concurrently with explicit [`RunOptions`].
///
/// Each binary runs in its own process group via [`slip_exec::process::Child`]
/// with stdout/stderr redirected to files under the run's scratch directory
/// (never `/tmp`, never blocking on orphaned grandchildren holding pipes).
/// Prints a periodic heartbeat line every `opts.heartbeat` while binaries are
/// active. On `SIGINT`/`SIGTERM`, [`slip_exec::signals`] kills all child
/// process groups, returns all jobserver tokens, and terminates with the
/// signal.
pub fn run_binaries_with_options(
    binaries: Vec<BinarySpec>,
    pool: &Pool,
    opts: &RunOptions<'_>,
    out: &mut dyn Write,
) -> RunSummary {
    install_signal_handlers();

    let total = binaries.len();
    if total == 0 {
        return RunSummary {
            ok: false,
            binaries_run: 0,
            longest: None,
            results: Vec::new(),
            failures: vec![(
                "test_runner".to_owned(),
                String::new(),
                FailureReason::Spawn("no test binaries to run".to_owned()),
            )],
            skips: Vec::new(),
        };
    }

    let scratch = match ScratchDirGuard::create(opts.scratch_base, opts.base_env) {
        Ok(g) => g,
        Err(e) => {
            let msg = format!("cannot create scratch directory for test output: {e}");
            let _ = writeln!(out, "error: {msg}");
            let _ = out.flush();
            return RunSummary {
                ok: false,
                binaries_run: 0,
                longest: None,
                results: Vec::new(),
                failures: vec![(
                    "test_runner".to_owned(),
                    String::new(),
                    FailureReason::Spawn(msg),
                )],
                skips: Vec::new(),
            };
        }
    };

    let mut results: Vec<BinaryResult> = Vec::with_capacity(total);
    let mut failures: Vec<(String, String, FailureReason)> = Vec::new();
    let mut skips: Vec<SkipEvent> = Vec::new();
    run_scheduler_loop(
        binaries,
        pool,
        opts,
        scratch.path(),
        &mut results,
        &mut failures,
        &mut skips,
        out,
    );
    drop(scratch);

    if signals::interrupted().is_some() {
        signals::exit_interrupted();
    }

    if !failures.is_empty() {
        let _ = writeln!(out, "failed test binaries:");
        for (name, path, reason) in &failures {
            let _ = writeln!(out, "  {name} ({path}): {reason}");
        }
        let _ = out.flush();
    }

    let longest = results
        .iter()
        .max_by(|a, b| a.duration.cmp(&b.duration).then_with(|| b.name.cmp(&a.name)))
        .map(|r| (r.name.clone(), r.duration));

    RunSummary {
        ok: failures.is_empty(),
        binaries_run: results.len(),
        longest,
        results,
        failures,
        skips,
    }
}

#[allow(clippy::too_many_arguments, reason = "scheduler state slices passed from run_binaries")]
fn run_scheduler_loop(
    binaries: Vec<BinarySpec>,
    pool: &Pool,
    opts: &RunOptions<'_>,
    scratch_path: &Path,
    results: &mut Vec<BinaryResult>,
    failures: &mut Vec<(String, String, FailureReason)>,
    skips: &mut Vec<SkipEvent>,
    out: &mut dyn Write,
) {
    let total = binaries.len();
    let max_parallel = opts.max_parallel.max(1);
    let heartbeat = if opts.heartbeat.is_zero() { DEFAULT_HEARTBEAT } else { opts.heartbeat };
    let mut pending: VecDeque<BinarySpec> = binaries.into();
    let (tx, rx) = mpsc::channel::<Event>();
    let run_start = Instant::now();
    let mut last_heartbeat = Instant::now();

    std::thread::scope(|scope| {
        let mut active: BTreeMap<usize, (String, Instant)> = BTreeMap::new();
        let mut next_job_id: usize = 0;
        let mut token_req: Option<jobserver::Request> = None;

        while !pending.is_empty() || !active.is_empty() {
            if signals::interrupted().is_some() {
                pending.clear();
                token_req = None;
            }
            if !pending.is_empty() && active.len() < max_parallel && token_req.is_none() {
                let tx_tok = tx.clone();
                token_req = Some(pool.request(move |tok| {
                    let _ = tx_tok.send(Event::Token(tok));
                }));
            }

            let wait = Duration::from_millis(100).min(
                heartbeat.saturating_sub(last_heartbeat.elapsed()).max(Duration::from_millis(1)),
            );
            let event = match rx.recv_timeout(wait) {
                Ok(ev) => Some(ev),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };

            if let Some(event) = event {
                match event {
                    Event::Token(tok) => {
                        token_req = None;
                        if signals::interrupted().is_some() {
                            drop(tok);
                            pending.clear();
                            continue;
                        }
                        let Some(spec) = pending.pop_front() else {
                            drop(tok);
                            continue;
                        };
                        let job_id = next_job_id;
                        next_job_id += 1;
                        let started = Instant::now();
                        active.insert(job_id, (spec.name.clone(), started));
                        let tx_done = tx.clone();
                        let runner = opts.runner;
                        let base_env = opts.base_env;
                        let cap = opts.rss_cap_kb;
                        scope.spawn(move || {
                            run_worker(
                                job_id,
                                tok,
                                spec,
                                started,
                                tx_done,
                                (runner, base_env, cap),
                                scratch_path,
                            );
                        });
                    }
                    Event::Done(done) => {
                        active.remove(&done.job_id);
                        record_completed(
                            *done,
                            opts.filter_show_output,
                            results,
                            failures,
                            skips,
                            out,
                        );
                    }
                }
            }

            if !active.is_empty() && last_heartbeat.elapsed() >= heartbeat {
                write_heartbeat(out, run_start.elapsed(), results.len(), total, &active);
                last_heartbeat = Instant::now();
            }
        }
        drop(token_req);
    });
}

/// What every test binary runs with: the runner prefix, the base environment
/// and the resident-memory cap in KiB (`SLIP_TEST_RSS_CAP_KB`; `None` or `0`
/// for none).
type WorkerContext<'a> = (Option<&'a [OsString]>, &'a [(OsString, OsString)], Option<u64>);

#[allow(clippy::too_many_arguments, reason = "worker thread payload from run_scheduler_loop")]
fn run_worker(
    job_id: usize,
    tok: Token,
    spec: BinarySpec,
    started: Instant,
    tx_done: mpsc::Sender<Event>,
    (runner, base_env, rss_cap_kb): WorkerContext<'_>,
    scratch_path: &Path,
) {
    let guard = WorkerGuard {
        job_id,
        token: Some(tok),
        tx: tx_done,
        fallback: Some((
            spec.name.clone(),
            spec.timing_key.clone(),
            spec.display_path.clone(),
            spec.target_key.clone(),
            started,
        )),
    };
    let (stdout, stderr, failure) =
        execute_one(&spec, (runner, base_env, rss_cap_kb), scratch_path, job_id);
    let result = BinaryResult {
        name: spec.name,
        timing_key: spec.timing_key,
        display_path: spec.display_path,
        target_key: spec.target_key,
        duration: started.elapsed(),
        failure,
    };
    guard.finish(result, stdout, stderr);
}

fn record_completed(
    done: Completed,
    filter_show_output: bool,
    results: &mut Vec<BinaryResult>,
    failures: &mut Vec<(String, String, FailureReason)>,
    skips: &mut Vec<SkipEvent>,
    out: &mut dyn Write,
) {
    let passed = done.result.failure.is_none();
    let (stdout, stderr, bin_skips, surfaced_skips) = extract_and_filter_output(
        &done.result.name,
        &done.stdout,
        &done.stderr,
        passed,
        filter_show_output,
    );
    write_buffered_output(out, &done.result, &stdout, &stderr, &surfaced_skips);
    skips.extend(bin_skips);
    if let Some(reason) = &done.result.failure {
        failures.push((done.result.name.clone(), done.result.display_path.clone(), reason.clone()));
    }
    results.push(done.result);
}

fn write_heartbeat(
    out: &mut dyn Write,
    elapsed: Duration,
    done: usize,
    total: usize,
    active: &BTreeMap<usize, (String, Instant)>,
) {
    let mut items: Vec<(&str, Duration)> =
        active.values().map(|(name, started)| (name.as_str(), started.elapsed())).collect();
    items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let list: Vec<String> = items
        .into_iter()
        .map(|(name, dur)| format!("{name} ({:.0}s)", dur.as_secs_f64()))
        .collect();
    let _ = writeln!(
        out,
        "still running ({:.0}s elapsed; {done}/{total} done, {} active): {}",
        elapsed.as_secs_f64(),
        active.len(),
        list.join(", ")
    );
    let _ = out.flush();
}

fn execute_one(
    spec: &BinarySpec,
    (runner, base_env, rss_cap_kb): WorkerContext<'_>,
    scratch_dir: &Path,
    job_id: usize,
) -> (Vec<u8>, Vec<u8>, Option<FailureReason>) {
    let out_path = scratch_dir.join(format!("job-{job_id}.stdout"));
    let err_path = scratch_dir.join(format!("job-{job_id}.stderr"));
    let (out_file, err_file) = match SCRATCH_REGISTRY.create_capture_files(&out_path, &err_path) {
        Ok(files) => files,
        Err(err) => {
            return (
                Vec::new(),
                Vec::new(),
                Some(FailureReason::Spawn(format!("create output capture: {err}"))),
            );
        }
    };

    let has_runner = runner.is_some_and(|r| !r.is_empty());
    let mut cmd = match runner {
        Some([program, args @ ..]) => {
            let mut c = command_with_env(program, base_env);
            c.args(args).arg(&spec.executable);
            c
        }
        _ => command_with_env(&spec.executable, base_env),
    };
    cmd.args(&spec.args);
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }

    let io =
        Io { stdin: Stdio::null(), stdout: Stdio::from(out_file), stderr: Stdio::from(err_file) };
    let cap_kb = rss_cap_kb.filter(|&c| c > 0 && !rss_cap_exempt(&spec.executable));
    let limits = Limits { rss_cap: cap_kb.map(|c| c.saturating_mul(1024)), ..Limits::default() };
    let mut child = match Child::spawn(&cmd, io, &limits) {
        Ok(c) => c,
        Err(err) => {
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);
            return (Vec::new(), Vec::new(), Some(FailureReason::Spawn(err.to_string())));
        }
    };

    let (status, over) = match cap_kb {
        None => (child.wait(), None),
        Some(cap_kb) => match child.wait_supervised(
            &TreeSampler { cap: cap_kb.saturating_mul(1024), env: base_env },
            RSS_SAMPLE_INTERVAL,
        ) {
            Ok(exit) if exit.killed == Some(Killed::Memory) => (
                Ok(exit.status),
                Some(FailureReason::RssCap { rss_kb: exit.peak.rss / 1024, cap_kb }),
            ),
            Ok(exit) => (Ok(exit.status), None),
            Err(err) => (Err(err), None),
        },
    };
    let stdout = std::fs::read(&out_path).unwrap_or_default();
    let stderr = std::fs::read(&err_path).unwrap_or_default();
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&err_path);

    match status {
        Ok(_) if over.is_some() => (stdout, stderr, over),
        Ok(status) => {
            let failure = if !status.success() {
                Some(status_failure(status, has_runner))
            } else if let Some(expected) = spec.expected_tests
                && let ran = libtest_counted(&stdout)
                && ran != Some(expected)
            {
                Some(FailureReason::TestCount { expected, ran })
            } else {
                None
            };
            (stdout, stderr, failure)
        }
        Err(err) => (stdout, stderr, Some(FailureReason::Spawn(format!("wait failed: {err}")))),
    }
}

/// The tests libtest's `test result:` lines in `stdout` count (passed +
/// failed + ignored + measured, summed over the lines); `None` without one.
pub fn libtest_counted(stdout: &[u8]) -> Option<usize> {
    let text = String::from_utf8_lossy(stdout);
    let mut total = None;
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("test result: ") else { continue };
        let mut n = 0;
        for part in rest.split(';') {
            let mut words = part.split_whitespace().rev();
            let (Some(what), Some(count)) = (words.next(), words.next()) else { continue };
            if matches!(what, "passed" | "failed" | "ignored" | "measured")
                && let Ok(c) = count.parse::<usize>()
            {
                n += c;
            }
        }
        total = Some(total.unwrap_or(0) + n);
    }
    total
}

/// How often the gate samples a capped binary's resident memory: twice a
/// second, as `capped-run.sh` did.
const RSS_SAMPLE_INTERVAL: Duration = Duration::from_millis(500);

/// `xtask`'s own binaries (`xtask`, `xtask-<hash>`) are exempt from the
/// resident-memory cap: the build driver, not a test, which starts `slip`,
/// whose workers carry the product's own limits.
fn rss_cap_exempt(executable: &Path) -> bool {
    executable
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|n| n == "xtask" || n.starts_with("xtask-"))
}

/// A process's resident memory summed with all its descendants' (through
/// `/proc/<pid>/task/<tid>/children`), so a test binary cannot pass the cap
/// by doing its work in a child. 0 where `/proc` cannot be read (preflight
/// fails then, `ci::rss_cap_preflight`).
///
/// When the sum is over `cap` (bytes), it sends `SIGKILL` to every process
/// of the tree it just read before returning the sample, as
/// `scripts/capped-run.sh` does: the supervisor's own kill that follows
/// reaches only the binary's process group, and a descendant in a group or
/// session of its own (`setsid`, `setpgid`; `slip`'s workers) would keep
/// its memory (WP-275 re-check SF-3). The pids are fresh: the binary is not
/// reaped yet, and a descendant that left it is killed moments after it was
/// read. A grandchild re-parented away from the tree (a double fork) is
/// neither counted nor killed; closing that needs a cgroup per binary
/// (`spec/harness.md` §2.1, residue).
struct TreeSampler<'a> {
    cap: u64,
    /// The gate environment, for the `kill` it starts.
    env: &'a [(OsString, OsString)],
}

impl Sampler for TreeSampler<'_> {
    fn sample(&self, pid: u32) -> Sample {
        let mut total = Sample::default();
        let mut seen = BTreeSet::new();
        let mut todo = vec![pid];
        while let Some(p) = todo.pop() {
            if !seen.insert(p) {
                continue;
            }
            let one = ProcSampler.sample(p);
            total.rss = total.rss.saturating_add(one.rss);
            total.hwm = total.hwm.saturating_add(one.hwm);
            let Ok(tasks) = std::fs::read_dir(format!("/proc/{p}/task")) else { continue };
            for task in tasks.flatten() {
                if let Ok(kids) = std::fs::read_to_string(task.path().join("children")) {
                    todo.extend(kids.split_whitespace().filter_map(|k| k.parse::<u32>().ok()));
                }
            }
        }
        if total.rss > self.cap {
            kill_all(&seen, self.env);
        }
        total
    }
}

/// `SIGKILL` to each of `pids`, through the `kill` executable (as
/// `slip_exec`'s group kill), else the shell's builtin.
fn kill_all(pids: &BTreeSet<u32>, env: &[(OsString, OsString)]) {
    if pids.is_empty() {
        return;
    }
    let list: Vec<String> = pids.iter().map(u32::to_string).collect();
    let quiet = |c: &mut Command| {
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status()
    };
    if quiet(command_with_env("kill", env).arg("-KILL").args(&list)).is_err() {
        let _ = quiet(
            command_with_env("sh", env).arg("-c").arg(format!("kill -KILL {}", list.join(" "))),
        );
    }
}

fn status_failure(status: std::process::ExitStatus, has_runner: bool) -> FailureReason {
    if let Some(code) = status.code() {
        if has_runner && code > 128 {
            let sig = code - 128;
            if signal_name(sig).is_some() {
                return FailureReason::RunnerSignal { code, signal: sig };
            }
        }
        return FailureReason::ExitCode(code);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        if let Some(sig) = status.signal() {
            return FailureReason::Signal(sig);
        }
    }
    FailureReason::Unknown
}

/// Extracts the canonical skip reason from a single line of test output, or
/// `None` if the line is not a test skip line (WP-240).
///
/// Recognises:
/// - `skipped: <reason>`
/// - `<prefix>: skipped: <reason>`
/// - `<prefix>: verify skipped: <reason>`
/// - `skipped <n>: <reason>`
/// - `SKIP: <reason>` / `SKIPPED: <reason>`
/// - `SKIP <test>: <reason>` / `SKIPPED <test>: <reason>` (with parenthesised
///   cause prefixes such as `SKIP item 7 unit (clang's dump over the limit): <unit>`
///   aggregated by cause rather than by unit name)
/// - `pitfalls: … SKIP(T2) <n>` when `<n> > 0`
/// - glued libtest lines `test <name> ... <skip line>`
///
/// Strips per-run absolute temp paths from volume/directory skip reasons so
/// `skips:` groups cleanly across binaries and temp roots, and ignores libtest
/// framing lines (`running ...`, `test ... ... ok/FAILED/ignored`,
/// `test result: ...`, `---- ... ----`, `successes:`, `failures:`).
pub fn parse_skip_reason(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("test ")
        && let Some((_, tail)) = rest.split_once(" ... ")
    {
        if matches!(tail, "ok" | "FAILED" | "ignored") {
            return None;
        }
        return parse_skip_reason(tail);
    }
    if is_libtest_result_line(trimmed)
        || (trimmed.starts_with("---- ") && trimmed.ends_with(" ----"))
        || trimmed == "successes:"
        || trimmed == "failures:"
        || trimmed == "running 1 test"
        || (trimmed.starts_with("running ") && trimmed.ends_with(" tests"))
    {
        return None;
    }

    if trimmed.starts_with("pitfalls:")
        && let Some((_, after)) = trimmed.split_once("SKIP(T2) ")
        && let Some(count_str) = after.split_whitespace().next()
        && let Ok(count) = count_str.parse::<usize>()
        && count > 0
    {
        return Some(format!("pitfalls tier T2 skipped ({count} trees)"));
    }

    if let Some(rest) = trimmed
        .strip_prefix("skipped: ")
        .or_else(|| trimmed.strip_prefix("SKIP: "))
        .or_else(|| trimmed.strip_prefix("SKIPPED: "))
    {
        let r = rest.trim();
        return (!r.is_empty()).then(|| normalize_skip_reason(r));
    }

    if let Some((prefix, rest)) = trimmed.split_once(": skipped: ")
        && !prefix.is_empty()
    {
        let r = rest.trim();
        return (!r.is_empty()).then(|| normalize_skip_reason(r));
    }

    if let Some((prefix, rest)) = trimmed.split_once(": verify skipped: ")
        && !prefix.is_empty()
    {
        let r = rest.trim();
        return (!r.is_empty()).then(|| normalize_skip_reason(r));
    }

    if let Some(rest) = trimmed.strip_prefix("skipped ")
        && let Some((count, reason)) = rest.split_once(": ")
        && !count.is_empty()
        && count.bytes().all(|b| b.is_ascii_digit())
    {
        let r = reason.trim();
        return (!r.is_empty()).then(|| normalize_skip_reason(r));
    }

    if let Some(rest) = trimmed.strip_prefix("SKIP ").or_else(|| trimmed.strip_prefix("SKIPPED ")) {
        let r = match rest.split_once(": ") {
            Some((head, reason)) => {
                let head = head.trim();
                // e.g. `SKIP item 7 unit (clang's dump over the limit): <unit>`:
                // aggregate by the parenthesised cause, not by the individual unit name.
                if head.contains('(') && head.ends_with(')') { head } else { reason.trim() }
            }
            None => rest.trim(),
        };
        return (!r.is_empty()).then(|| normalize_skip_reason(r));
    }

    None
}

/// Normalises volatile absolute temp-directory paths inside host-property skip
/// reasons so repeated skips across tests/binaries aggregate under one key.
fn normalize_skip_reason(reason: &str) -> String {
    if let Some(prefix) = reason.strip_suffix(" does not fold case")
        && prefix.starts_with('/')
    {
        return "<dir> does not fold case".to_owned();
    }
    if let Some(path) = reason.strip_prefix("cannot make a directory in ")
        && path.starts_with('/')
        && path != "/dev/shm"
        && path != "/tmp"
    {
        return "cannot make a directory in <dir>".to_owned();
    }
    if let Some((prefix, _)) = reason.split_once(" is on a case-sensitive volume")
        && prefix.starts_with('/')
    {
        return "<dir> is on a case-sensitive volume".to_owned();
    }
    if let Some((prefix, _)) = reason.split_once(" is on a volume where ")
        && prefix.starts_with('/')
    {
        return "<dir> is on a volume that does not fold case".to_owned();
    }
    if reason.starts_with("no volume that folds here (the folding root ")
        && reason.ends_with(" and the source tree are case-sensitive)")
    {
        return "no volume that folds here (folding root and source tree are case-sensitive)"
            .to_owned();
    }
    reason.to_owned()
}

fn is_libtest_result_line(trimmed: &str) -> bool {
    trimmed.starts_with("test result: ")
        && trimmed.contains(" passed; ")
        && trimmed.contains(" failed; ")
}

/// Scans a test binary's captured `stdout` and `stderr` for skip lines, and
/// when `passed && filter_show_output` strips libtest's verbose `successes:`
/// `--show-output` blocks while surfacing any skip lines found inside them so
/// they always reach the CI log.
pub fn extract_and_filter_output(
    binary: &str,
    stdout: &[u8],
    stderr: &[u8],
    passed: bool,
    filter_show_output: bool,
) -> (Vec<u8>, Vec<u8>, Vec<SkipEvent>, Vec<String>) {
    let mut skips = Vec::new();
    let mut surfaced = Vec::new();
    let filter = passed && filter_show_output;

    let stdout_text = String::from_utf8_lossy(stdout);
    let mut filtered_stdout = String::with_capacity(if filter { stdout.len() } else { 0 });
    let mut in_successes = false;
    let mut in_test_output = false;

    for raw_line in stdout_text.split_inclusive('\n') {
        let line = raw_line.trim_end_matches(['\r', '\n']);
        if in_successes {
            if is_libtest_result_line(line.trim()) {
                in_successes = false;
                in_test_output = false;
                if filter {
                    if !filtered_stdout.is_empty() && !filtered_stdout.ends_with("\n\n") {
                        if !filtered_stdout.ends_with('\n') {
                            filtered_stdout.push('\n');
                        }
                        filtered_stdout.push('\n');
                    }
                    filtered_stdout.push_str(raw_line);
                }
                continue;
            }
            if line == "successes:" {
                in_test_output = false;
                continue;
            }
            if line.starts_with("---- ") && line.ends_with(" stdout ----") {
                in_test_output = true;
                continue;
            }
            if in_test_output && let Some(reason) = parse_skip_reason(line) {
                let trimmed = line.trim().to_owned();
                skips.push(SkipEvent { binary: binary.to_owned(), line: trimmed.clone(), reason });
                if filter {
                    surfaced.push(trimmed);
                }
            }
            continue;
        }

        if line == "successes:" {
            in_successes = true;
            in_test_output = false;
            continue;
        }

        if let Some(reason) = parse_skip_reason(line) {
            skips.push(SkipEvent {
                binary: binary.to_owned(),
                line: line.trim().to_owned(),
                reason,
            });
        }
        if filter {
            filtered_stdout.push_str(raw_line);
        }
    }

    let stderr_text = String::from_utf8_lossy(stderr);
    for raw_line in stderr_text.split_inclusive('\n') {
        let line = raw_line.trim_end_matches(['\r', '\n']);
        if let Some(reason) = parse_skip_reason(line) {
            skips.push(SkipEvent {
                binary: binary.to_owned(),
                line: line.trim().to_owned(),
                reason,
            });
        }
    }

    if filter {
        (filtered_stdout.into_bytes(), stderr.to_vec(), skips, surfaced)
    } else {
        (stdout.to_vec(), stderr.to_vec(), skips, Vec::new())
    }
}

fn write_buffered_output(
    out: &mut dyn Write,
    result: &BinaryResult,
    stdout: &[u8],
    stderr: &[u8],
    surfaced_skips: &[String],
) {
    let _ = writeln!(out, "Running {}", result.display_path);
    if !stdout.is_empty() {
        let _ = out.write_all(stdout);
        if !stdout.ends_with(b"\n") {
            let _ = writeln!(out);
        }
    }
    if !stderr.is_empty() {
        let _ = out.write_all(stderr);
        if !stderr.ends_with(b"\n") {
            let _ = writeln!(out);
        }
    }
    for skip_line in surfaced_skips {
        let _ = writeln!(out, "  {skip_line}");
    }
    if let Some(reason) = &result.failure {
        let _ = writeln!(out, "error: test `{}` {}", result.name, reason);
    }
    let _ = out.flush();
}

/// Maps POSIX signal numbers to their canonical names.
pub fn signal_name(sig: i32) -> Option<&'static str> {
    match sig {
        1 => Some("SIGHUP"),
        2 => Some("SIGINT"),
        3 => Some("SIGQUIT"),
        4 => Some("SIGILL"),
        5 => Some("SIGTRAP"),
        6 => Some("SIGABRT"),
        7 => Some("SIGBUS"),
        8 => Some("SIGFPE"),
        9 => Some("SIGKILL"),
        11 => Some("SIGSEGV"),
        13 => Some("SIGPIPE"),
        14 => Some("SIGALRM"),
        15 => Some("SIGTERM"),
        24 => Some("SIGXCPU"),
        25 => Some("SIGXFSZ"),
        31 => Some("SIGSYS"),
        _ => None,
    }
}

#[cfg(test)]
mod scratch_cleanup_tests {
    use super::*;
    use std::sync::Barrier;

    fn test_base(tag: &str) -> PathBuf {
        let root = std::env::var_os("SLIP_TEST_ROOT")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("CARGO_TARGET_DIR").filter(|v| !v.is_empty()).map(PathBuf::from)
            })
            .unwrap_or_else(|| PathBuf::from("target"));
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!("xtask-scratch-reg-{}-{tag}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn scratch_registry_blocks_capture_creation_after_cleanup() {
        let base = test_base("after-cleanup-capture");
        let reg = ScratchRegistry::new();
        let scratch = reg.create_dir(base.join("xtask-ci-out-1-0")).unwrap();
        reg.cleanup_all();
        assert!(!scratch.exists(), "cleanup_all must remove scratch dir");
        let err = reg
            .create_capture_files(&scratch.join("job-0.stdout"), &scratch.join("job-0.stderr"))
            .expect_err("capture creation after cleanup must fail with Interrupted");
        assert_eq!(err.kind(), std::io::ErrorKind::Interrupted);
        assert!(std::fs::read_dir(&base).unwrap().next().is_none(), "base dir must stay empty");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn scratch_registry_blocks_dir_creation_after_cleanup() {
        let base = test_base("after-cleanup-dir");
        let reg = ScratchRegistry::new();
        reg.cleanup_all();
        let err = reg
            .create_dir(base.join("xtask-ci-out-1-1"))
            .expect_err("dir creation after cleanup must fail with Interrupted");
        assert_eq!(err.kind(), std::io::ErrorKind::Interrupted);
        assert!(std::fs::read_dir(&base).unwrap().next().is_none(), "base dir must stay empty");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn scratch_registry_concurrent_capture_vs_cleanup_leaves_empty_dir() {
        let base = test_base("concurrent-race");
        for iter in 0..50usize {
            let reg = ScratchRegistry::new();
            let scratch = reg.create_dir(base.join(format!("xtask-ci-out-1-{iter}"))).unwrap();
            let workers = 8usize;
            let barrier = Barrier::new(workers + 1);
            std::thread::scope(|s| {
                for w in 0..workers {
                    let reg = &reg;
                    let scratch = &scratch;
                    let barrier = &barrier;
                    s.spawn(move || {
                        barrier.wait();
                        for j in 0..8usize {
                            let id = w * 8 + j;
                            let _ = reg.create_capture_files(
                                &scratch.join(format!("job-{id}.stdout")),
                                &scratch.join(format!("job-{id}.stderr")),
                            );
                        }
                    });
                }
                barrier.wait();
                reg.cleanup_all();
            });
            let leftovers: Vec<_> = std::fs::read_dir(&base).unwrap().flatten().collect();
            assert!(
                leftovers.is_empty(),
                "iter {iter}: scratch leftovers survived cleanup_all: {leftovers:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn scratch_registry_concurrent_dir_creation_vs_cleanup_leaves_empty_dir() {
        let base = test_base("concurrent-mkdir-race");
        for iter in 0..50usize {
            let reg = ScratchRegistry::new();
            let workers = 8usize;
            let barrier = Barrier::new(workers + 1);
            std::thread::scope(|s| {
                for w in 0..workers {
                    let reg = &reg;
                    let base = &base;
                    let barrier = &barrier;
                    s.spawn(move || {
                        barrier.wait();
                        let _ = reg.create_dir(base.join(format!("xtask-ci-out-{iter}-{w}")));
                    });
                }
                barrier.wait();
                reg.cleanup_all();
            });
            let leftovers: Vec<_> = std::fs::read_dir(&base).unwrap().flatten().collect();
            assert!(
                leftovers.is_empty(),
                "iter {iter}: scratch dir survived concurrent create_dir vs cleanup_all: {leftovers:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
