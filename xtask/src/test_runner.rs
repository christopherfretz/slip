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

/// How long a binary of the `test` step runs before the gate prints what it wrote so far,
/// and between two such reports (WP-999, spec/harness.md §2.1). The longest binary of the
/// step takes two minutes in the hosted gate, whose job is cut after fifteen.
pub const TEST_STEP_REPORT_EVERY: Duration = Duration::from_mins(5);

/// The lines of a binary's output that such a report has at most, of each stream.
pub const REPORT_LINES: usize = 200;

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
        // Read and write: the gate reads the output back through these
        // handles (`execute_one`), not by name.
        let create = |p: &Path| {
            std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(p)
        };
        let out_file = create(out_path)?;
        let err_file = match create(err_path) {
            Ok(f) => f,
            Err(err) => {
                let _ = std::fs::remove_file(out_path);
                return Err(err);
            }
        };
        Ok((out_file, err_file))
    }

    /// Creates `dir` (not its parents) with mode 0700 on Unix, registered
    /// like a scratch directory. An existing `dir` is an error.
    fn create_private_dir(&self, dir: PathBuf) -> std::io::Result<PathBuf> {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if st.closed || signals::interrupted().is_some() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "runner interrupted before scratch creation",
            ));
        }
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(&dir)?;
        st.dirs.push(dir.clone());
        Ok(dir)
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

/// A private directory (mode 0700 on Unix) registered with the signal
/// cleanup as the scratch directories are (`SIGINT`/`SIGTERM`/`SIGHUP`/
/// `SIGQUIT` remove it); removed when dropped. The test step's session
/// directory (`ci_session`).
#[derive(Debug)]
pub struct RegisteredDir {
    dir: PathBuf,
}

impl RegisteredDir {
    /// Creates `dir`; its parent must exist and `dir` must not.
    pub fn create_private(dir: PathBuf) -> std::io::Result<Self> {
        install_signal_handlers();
        Ok(Self { dir: SCRATCH_REGISTRY.create_private_dir(dir)? })
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for RegisteredDir {
    fn drop(&mut self) {
        SCRATCH_REGISTRY.remove_dir(&self.dir);
    }
}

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

/// All relevant artifacts extracted from one Cargo JSON message stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedBuild {
    pub tests: Vec<TestArtifact>,
    /// The effective profile of every compiler artifact. Workspace metadata
    /// determines which opt-level [`Self::verify_gate_profiles`] requires in
    /// addition to the two compiler checks.
    profiles: Vec<ArtifactProfile>,
    /// `(package_id, bin_name) -> executable`, used by `transform` and
    /// `slip_run::find_slip` to take Cargo's reported `slip` executable. A
    /// second artifact for one key is an error of [`parse_cargo_messages`].
    pub bin_exes: BTreeMap<(String, String), PathBuf>,
}

/// The profile Cargo's report gives for one target.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ArtifactProfile {
    package_id: String,
    target_name: String,
    /// The compiler checks the report does not show as on.
    missing_checks: Vec<&'static str>,
    /// `None` when the report has no such text.
    opt_level: Option<String>,
    /// A custom build or a proc macro: its opt-level is free.
    host: bool,
}

/// A workspace crate the gate requires at another opt-level than 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptLevelException {
    pub krate: &'static str,
    /// The one level that passes.
    pub opt_level: &'static str,
    /// Why the crate is optimised; the measured cost is in `spec/harness.md`.
    pub reason: &'static str,
}

/// Every exception to opt-level 0 (`spec/harness.md` §2 "Build settings"). A
/// new row needs its measured cost there, and a test refuses a row that names
/// no crate of this workspace.
pub const OPT_LEVEL_EXCEPTIONS: &[OptLevelException] = &[
    OptLevelException {
        krate: "slip_model",
        opt_level: "3",
        reason: "every `slip migrate run` hashes its own executable with it",
    },
    OptLevelException {
        krate: "slip_digest",
        opt_level: "1",
        reason: "the tests of `slip migrate run` spend most of their CPU time in it",
    },
];

impl ParsedBuild {
    /// Requires debug assertions and overflow checks on every compiler
    /// artifact. Workspace targets other than custom builds and proc macros
    /// must have the opt-level of their row in [`OPT_LEVEL_EXCEPTIONS`], or 0
    /// without one. `metadata --no-deps` identifies workspace packages.
    pub fn verify_gate_profiles(&self, meta: &WorkspaceMeta) -> Result<(), String> {
        for artifact in &self.profiles {
            let workspace = meta.packages.get(&artifact.package_id);
            let exception =
                workspace.and_then(|p| OPT_LEVEL_EXCEPTIONS.iter().find(|row| row.krate == p.name));
            let opt_level = exception.map_or("0", |row| row.opt_level);
            let mut required: Vec<String> =
                artifact.missing_checks.iter().map(|&check| check.to_owned()).collect();
            let mut why = String::new();
            let mut remedy =
                "Remove the Cargo profile override or unset the profile environment variable"
                    .to_owned();
            if workspace.is_some()
                && !artifact.host
                && artifact.opt_level.as_deref() != Some(opt_level)
            {
                required.push(format!("opt_level={opt_level}"));
                if let Some(row) = exception {
                    why = format!(" ({})", row.reason);
                    remedy = format!(
                        "Set exactly this level in `[profile.dev.package.{}]` of Cargo.toml and remove any other override",
                        row.krate
                    );
                }
            }
            if required.is_empty() {
                continue;
            }

            let package = workspace.map_or_else(
                || format!("dependency package `{}`", artifact.package_id),
                |package| format!("workspace crate `{}`", package.name),
            );
            return Err(format!(
                "{package} artifact `{}` has an unpinned build profile. Required: {}{why}. {remedy}",
                artifact.target_name,
                required.join(", "),
            ));
        }
        Ok(())
    }
}

/// One test binary invocation captured directly from Cargo via
/// `xtask ci-run-test` (`docs/design/notes/258r-test-step-from-cargo.md` §4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedInvocation {
    pub executable: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: Vec<(OsString, OsString)>,
}

/// Package metadata extracted from `cargo metadata --no-deps --format-version 1`
/// for timing keys, `NOT_IN_GATE` package-id-to-name lookup and, in
/// [`ParsedBuild::verify_gate_profiles`], which packages are the workspace's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageMeta {
    pub id: String,
    pub name: String,
    pub manifest_path: PathBuf,
}

/// Workspace metadata used to locate `<target>` and join package IDs to names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceMeta {
    pub target_directory: Option<PathBuf>,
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
    /// Target identity from Cargo's JSON artifact (`Some` for Cargo-built specs).
    pub target_key: Option<TargetKey>,
    pub executable: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(OsString, OsString)>,
    /// When `true` (every spec captured from Cargo), `env` is the complete
    /// environment for the child process (`RunOptions::base_env` is ignored).
    /// When `false`, `env` is layered on top of `RunOptions::base_env`.
    pub replace_env: bool,
    /// Whether `executable` is a runner wrapping the test binary (so exit codes
    /// `> 128` are decoded as [`FailureReason::RunnerSignal`]).
    pub has_runner: bool,
    /// For a part of a split binary (spec/harness.md §2.1): the number of
    /// `--exact` names it was given. Its libtest summary must count exactly
    /// that many tests (passed + failed + ignored + measured), or it fails
    /// ([`FailureReason::TestCount`]).
    pub expected_tests: Option<usize>,
    /// The member of `E` (its index in A0's test executables) the spec
    /// was built from; its [`BinaryResult`] carries it, and the step's
    /// ledger matches results by it (`ci::ledger`). 0 for a spec not built
    /// by the test step.
    pub member: usize,
}

/// The specs built from the session's records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeferredBatch {
    pub specs: Vec<BinarySpec>,
    /// Runner description for [`format_step_header`]: `"none"`, the common
    /// words preceding the executable across all records, or `"mixed"`.
    pub runner_desc: String,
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
    /// Its output could not be read back from the capture file the gate
    /// kept open.
    Capture(String),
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
            FailureReason::Capture(err) => write!(f, "its output could not be read: {err}"),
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
    /// [`BinarySpec::member`].
    pub member: usize,
    /// The exit status the gate observed, or why there is none (it could
    /// not be started, waited for, or given its capture files).
    pub status: Result<std::process::ExitStatus, String>,
    /// The gate's own refusal, whatever the status: the memory cap, a
    /// split part's test count, an output that could not be read back.
    pub refused: Option<FailureReason>,
    /// [`BinarySpec::has_runner`], for [`BinaryResult::failure`]'s display.
    pub has_runner: bool,
}

impl BinaryResult {
    /// Whether it passed: it exited with status 0
    /// ([`std::process::ExitStatus::success`]) and the gate refused nothing
    /// (`docs/design/notes/258r2-test-step-accounting.md` §7). The only
    /// reader a verdict has.
    pub fn passed(&self) -> bool {
        self.refused.is_none() && self.status.as_ref().is_ok_and(std::process::ExitStatus::success)
    }

    /// Why it failed, for display; `None` when it [passed](Self::passed).
    pub fn failure(&self) -> Option<FailureReason> {
        if self.passed() {
            return None;
        }
        Some(match (&self.refused, &self.status) {
            (Some(reason), _) => reason.clone(),
            (None, Ok(status)) => status_failure(*status, self.has_runner),
            (None, Err(e)) => FailureReason::Spawn(e.clone()),
        })
    }
}

/// Aggregate outcome of running a batch of test binaries.
#[derive(Debug, Clone, Default, PartialEq)]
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
    pub scratch_base: Option<&'a Path>,
    pub heartbeat: Duration,
    /// When `true`, strips verbose passing-test `--show-output` blocks while
    /// surfacing and recording every skip line (WP-240).
    pub filter_show_output: bool,
    /// Base allow-listed environment passed to every child binary after
    /// `env_clear()` (WP-246 FR2 / Design 246r §2.1). Per-binary [`BinarySpec::env`]
    /// entries are layered on top unless [`BinarySpec::replace_env`] is `true`.
    pub base_env: &'a [(OsString, OsString)],
    /// The per-binary resident-memory cap in KiB (`SLIP_TEST_RSS_CAP_KB`;
    /// `None` or 0: none). A binary whose resident memory, summed with its
    /// descendants', passes it is killed and fails ([`FailureReason::RssCap`]);
    /// `xtask`'s own binaries are exempt (spec/harness.md §2.1).
    pub rss_cap_kb: Option<u64>,
    /// After each such time that a binary runs, what it wrote so far is printed, with the
    /// tests that started and did not end ([`unfinished_tests`]). It is not stopped, and
    /// its result does not change. `None`: no such report.
    pub report_every: Option<Duration>,
}

impl RunOptions<'_> {
    pub fn new(max_parallel: usize) -> Self {
        Self {
            max_parallel,
            scratch_base: None,
            heartbeat: DEFAULT_HEARTBEAT,
            filter_show_output: false,
            base_env: &[],
            rss_cap_kb: None,
            report_every: None,
        }
    }
}

/// Parses Cargo's newline-delimited JSON output from
/// `cargo test --no-run --message-format=json-render-diagnostics`
/// (or `cargo build --message-format=json-render-diagnostics`).
///
/// Fails closed on:
/// - any non-empty line that is not a valid JSON object with a string `reason`;
/// - any `compiler-artifact` missing `profile.test`, `package_id`,
///   `manifest_path`, `target.name`, or `target.kind`;
/// - any `profile.test == true` artifact missing a non-empty `executable` or
///   `target.src_path`;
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
    parsed.profiles.push(ArtifactProfile {
        package_id: package_id.to_owned(),
        target_name: target_name.to_owned(),
        missing_checks: unpinned_profile_checks(profile),
        opt_level: profile.get("opt_level").and_then(Value::as_str).map(str::to_owned),
        host: target_kind.iter().any(|kind| matches!(kind.as_str(), "custom-build" | "proc-macro")),
    });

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
/// Extracts `target_directory` and the package-id-to-name map used for timing
/// keys and `NOT_IN_GATE`. Fails closed on malformed JSON or missing required
/// package fields.
pub fn parse_metadata(text: &str) -> Result<WorkspaceMeta, String> {
    let value =
        json::parse(text.as_bytes()).map_err(|e| format!("malformed cargo metadata JSON: {e}"))?;
    let target_directory = value
        .get("target_directory")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let Some(arr) = value.get("packages").and_then(Value::as_array) else {
        return Err("cargo metadata: missing `packages` array".into());
    };
    let mut packages = BTreeMap::new();
    for pkg in arr {
        let meta = parse_package_meta(pkg)?;
        packages.insert(meta.id.clone(), meta);
    }
    Ok(WorkspaceMeta { target_directory, packages })
}

fn parse_package_meta(pkg: &Value) -> Result<PackageMeta, String> {
    let (Some(id), Some(name), Some(_version), Some(manifest_path)) = (
        pkg.get("id").and_then(Value::as_str),
        pkg.get("name").and_then(Value::as_str),
        pkg.get("version").and_then(Value::as_str),
        pkg.get("manifest_path").and_then(Value::as_str),
    ) else {
        return Err(
            "cargo metadata: package missing `id`, `name`, `version`, or `manifest_path`".into()
        );
    };
    if pkg.get("targets").and_then(Value::as_array).is_none() {
        return Err(format!("cargo metadata: package `{name}` missing `targets` array"));
    }
    Ok(PackageMeta {
        id: id.to_owned(),
        name: name.to_owned(),
        manifest_path: PathBuf::from(manifest_path),
    })
}

const CAPTURE_MAGIC: &[u8] = b"SLIPCAP1\0";

/// Raw platform bytes of an [`OsStr`] (verbatim on Unix).
pub fn os_to_bytes(s: &OsStr) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        s.as_bytes().to_vec()
    }
    #[cfg(not(unix))]
    {
        s.to_string_lossy().as_bytes().to_vec()
    }
}

/// An [`OsString`] of raw platform bytes (verbatim on Unix).
pub fn bytes_to_os(bytes: Vec<u8>) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt as _;
        OsString::from_vec(bytes)
    }
    #[cfg(not(unix))]
    {
        OsString::from(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// Whether `path` is safe to embed in Cargo's runner variable prefix and
/// `--config` literal string (`docs/design/notes/258r-test-step-from-cargo.md`
/// §4): non-empty UTF-8 whose every byte is ASCII alphanumeric or one of
/// `/ . _ - +`.
pub fn is_safe_runner_path(path: &Path) -> bool {
    let Some(s) = path.to_str() else {
        return false;
    };
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b'+'))
}

fn push_len_bytes(buf: &mut Vec<u8>, bytes: &[u8]) -> Result<(), String> {
    let len =
        u32::try_from(bytes.len()).map_err(|_| "capture field exceeds u32::MAX".to_owned())?;
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(bytes);
    Ok(())
}

/// Encodes one [`CapturedInvocation`] into the `SLIPCAP1` binary wire format
/// written by `xtask ci-run-test`.
pub fn encode_capture_record(inv: &CapturedInvocation) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    buf.extend_from_slice(CAPTURE_MAGIC);
    push_len_bytes(&mut buf, &os_to_bytes(inv.cwd.as_os_str()))?;
    let argv_len = u32::try_from(inv.args.len() + 1)
        .map_err(|_| "capture argv exceeds u32::MAX".to_owned())?;
    buf.extend_from_slice(&argv_len.to_le_bytes());
    push_len_bytes(&mut buf, &os_to_bytes(inv.executable.as_os_str()))?;
    for arg in &inv.args {
        push_len_bytes(&mut buf, &os_to_bytes(arg))?;
    }
    let env_len =
        u32::try_from(inv.env.len()).map_err(|_| "capture env exceeds u32::MAX".to_owned())?;
    buf.extend_from_slice(&env_len.to_le_bytes());
    for (k, v) in &inv.env {
        push_len_bytes(&mut buf, &os_to_bytes(k))?;
        push_len_bytes(&mut buf, &os_to_bytes(v))?;
    }
    Ok(buf)
}

fn take_u32(slice: &mut &[u8], what: &str) -> Result<usize, String> {
    if slice.len() < 4 {
        return Err(format!("truncated capture record while reading {what}"));
    }
    let (head, tail) = slice.split_at(4);
    *slice = tail;
    let n = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    usize::try_from(n).map_err(|_| format!("capture record {what} overflows usize"))
}

fn take_bytes(slice: &mut &[u8], what: &str) -> Result<Vec<u8>, String> {
    let len = take_u32(slice, what)?;
    if slice.len() < len {
        return Err(format!("truncated capture record while reading {what} bytes"));
    }
    let (head, tail) = slice.split_at(len);
    *slice = tail;
    Ok(head.to_vec())
}

/// Parses one binary capture record written by `xtask ci-run-test`,
/// failing closed on wrong magic, truncation, empty argv, or trailing bytes.
pub fn parse_capture_record(bytes: &[u8]) -> Result<CapturedInvocation, String> {
    let Some(mut rest) = bytes.strip_prefix(CAPTURE_MAGIC) else {
        return Err("malformed capture record: missing magic header".into());
    };
    let cwd_bytes = take_bytes(&mut rest, "cwd")?;
    if cwd_bytes.is_empty() {
        return Err("malformed capture record: empty cwd".into());
    }
    let cwd = PathBuf::from(bytes_to_os(cwd_bytes));
    let argv_len = take_u32(&mut rest, "argv length")?;
    if argv_len == 0 {
        return Err("malformed capture record: empty argv".into());
    }
    let exe_bytes = take_bytes(&mut rest, "executable")?;
    if exe_bytes.is_empty() {
        return Err("malformed capture record: empty executable".into());
    }
    let executable = PathBuf::from(bytes_to_os(exe_bytes));
    let mut args = Vec::with_capacity(argv_len - 1);
    for _ in 1..argv_len {
        args.push(bytes_to_os(take_bytes(&mut rest, "arg")?));
    }
    let env_len = take_u32(&mut rest, "env length")?;
    let mut env = Vec::with_capacity(env_len);
    for _ in 0..env_len {
        let k = take_bytes(&mut rest, "env key")?;
        if k.is_empty() {
            return Err("malformed capture record: empty env key".into());
        }
        let v = take_bytes(&mut rest, "env value")?;
        env.push((bytes_to_os(k), bytes_to_os(v)));
    }
    if !rest.is_empty() {
        return Err(format!("malformed capture record: {} trailing byte(s)", rest.len()));
    }
    Ok(CapturedInvocation { executable, args, cwd, env })
}

/// The key of a test binary across builds and slices:
/// `<package>::<kind>::<target>` ([`TIMES_FILE`], `bench/ci-shards.toml`).
pub fn timing_key(art: &TestArtifact, meta: &WorkspaceMeta) -> String {
    let pkg = meta
        .packages
        .get(&art.package_id)
        .or_else(|| meta.packages.values().find(|p| p.manifest_path == art.manifest_path));
    let pkg_name = pkg.map_or_else(
        || {
            art.manifest_path
                .parent()
                .and_then(Path::file_name)
                .and_then(OsStr::to_str)
                .unwrap_or(&art.target_name)
                .to_owned()
        },
        |p| p.name.clone(),
    );
    let kind_tag = art.target_kind.first().map_or("test", String::as_str);
    format!("{pkg_name}::{kind_tag}::{}", art.target_name)
}

/// The specs of the session's records
/// (`docs/design/notes/258r2-test-step-accounting.md` §4.1): one per
/// record, keyed by its member of `E` (the index in `parsed.tests`), in
/// `E`'s order, each the record's argv, cwd and environment and nothing
/// else. The record's argv holds the member's path exactly once (the gate
/// stored it only then); the words in front of it are the runner.
pub fn build_deferred_specs(
    parsed: &ParsedBuild,
    records: &BTreeMap<usize, CapturedInvocation>,
    meta: &WorkspaceMeta,
    root: &Path,
) -> Result<DeferredBatch, String> {
    let mut specs = Vec::with_capacity(records.len());
    let mut common_runner: Option<String> = None;
    for (&member, inv) in records {
        let art = parsed.tests.get(member).ok_or_else(|| {
            format!("a record for test binary {member}, which cargo did not name")
        })?;
        let path = os_to_bytes(art.executable.as_os_str());
        let argv: Vec<&OsStr> = std::iter::once(inv.executable.as_os_str())
            .chain(inv.args.iter().map(OsString::as_os_str))
            .collect();
        let at: Vec<usize> = argv
            .iter()
            .enumerate()
            .filter(|(_, a)| os_to_bytes(a) == path)
            .map(|(i, _)| i)
            .collect();
        let [at] = at[..] else {
            return Err(format!(
                "the record of `{}` names it {} times",
                art.executable.display(),
                at.len()
            ));
        };
        let this_runner = if at == 0 {
            "none".to_owned()
        } else {
            argv[..at].iter().map(|w| w.to_string_lossy()).collect::<Vec<_>>().join(" ")
        };
        match &mut common_runner {
            None => common_runner = Some(this_runner),
            Some(prev) if *prev != this_runner => "mixed".clone_into(prev),
            Some(_) => {}
        }
        let rel = art.src_path.strip_prefix(root).unwrap_or(&art.src_path);
        specs.push(BinarySpec {
            name: art.target_name.clone(),
            timing_key: timing_key(art, meta),
            display_path: format!("{} ({})", rel.display(), art.executable.display()),
            target_key: Some(art.target_key()),
            executable: inv.executable.clone(),
            args: inv.args.clone(),
            cwd: Some(inv.cwd.clone()),
            env: inv.env.clone(),
            replace_env: true,
            has_runner: at > 0,
            expected_tests: None,
            member,
        });
    }
    Ok(DeferredBatch { specs, runner_desc: common_runner.unwrap_or_else(|| "none".to_owned()) })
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
    runner_desc: &str,
) -> String {
    let word = if binary_count == 1 { "binary" } else { "binaries" };
    let js = pool.describe().unwrap_or_else(|| "none".to_owned());
    let runner_label = if runner_desc.is_empty() { "none" } else { runner_desc };
    match limit.memory_cap {
        Some(mc) => format!(
            "{step_name}: running {binary_count} {word} \
             (N={}, ci_jobs={}, mem_cap={mc}, jobserver={js}, runner={runner_label})",
            limit.max_parallel, limit.ci_jobs
        ),
        None => format!(
            "{step_name}: running {binary_count} {word} \
             (N={}, ci_jobs={}, mem_cap=unbounded, jobserver={js}, runner={runner_label})",
            limit.max_parallel, limit.ci_jobs
        ),
    }
}

/// The Cargo environment variable name for a target triple's runner:
/// `CARGO_TARGET_<TRIPLE_UPPER_UNDERSCORE>_RUNNER` (used by `ci-env` entry
/// probe).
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

/// Resolves the target triple using `env_vars` directly, running `rustc -vV`
/// through [`command_with_env`] (cleared environment). Used only by `ci`'s
/// `ci-env` entry probe (`docs/design/notes/258r-test-step-from-cargo.md` §10).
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

#[derive(Debug)]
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
    /// The result sent if the worker panics, and when it started.
    fallback: Option<(BinaryResult, Instant)>,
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
        if let Some((mut result, started)) = self.fallback.take() {
            result.duration = started.elapsed();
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
    out: &mut dyn Write,
) -> RunSummary {
    run_binaries_with_options(binaries, pool, &RunOptions::new(max_parallel), out)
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
        ok: results.iter().all(BinaryResult::passed),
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
        let mut reports: BTreeMap<usize, u32> = BTreeMap::new();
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
                        let base_env = opts.base_env;
                        let cap = opts.rss_cap_kb;
                        scope.spawn(move || {
                            run_worker(
                                job_id,
                                tok,
                                spec,
                                started,
                                tx_done,
                                (base_env, cap),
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
            if let Some(every) = opts.report_every {
                report_long_runs(out, every, &active, &mut reports, scratch_path);
            }
        }
        drop(token_req);
    });
}

/// What every test binary runs with: the base environment and the
/// resident-memory cap in KiB (`SLIP_TEST_RSS_CAP_KB`; `None` or `0` for
/// none).
type WorkerContext<'a> = (&'a [(OsString, OsString)], Option<u64>);

fn run_worker(
    job_id: usize,
    tok: Token,
    spec: BinarySpec,
    started: Instant,
    tx_done: mpsc::Sender<Event>,
    (base_env, rss_cap_kb): WorkerContext<'_>,
    scratch_path: &Path,
) {
    let guard = WorkerGuard {
        job_id,
        token: Some(tok),
        tx: tx_done,
        fallback: Some((
            BinaryResult {
                name: spec.name.clone(),
                timing_key: spec.timing_key.clone(),
                display_path: spec.display_path.clone(),
                target_key: spec.target_key.clone(),
                duration: Duration::ZERO,
                member: spec.member,
                status: Err("worker thread panicked".to_owned()),
                refused: None,
                has_runner: spec.has_runner,
            },
            started,
        )),
    };
    let ran = execute_one(&spec, (base_env, rss_cap_kb), scratch_path, job_id);
    let result = BinaryResult {
        name: spec.name,
        timing_key: spec.timing_key,
        display_path: spec.display_path,
        target_key: spec.target_key,
        duration: started.elapsed(),
        member: spec.member,
        status: ran.status,
        refused: ran.refused,
        has_runner: spec.has_runner,
    };
    let (stdout, stderr) = (ran.stdout, ran.stderr);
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
    let passed = done.result.passed();
    let (stdout, stderr, bin_skips, surfaced_skips) = extract_and_filter_output(
        &done.result.name,
        &done.stdout,
        &done.stderr,
        passed,
        filter_show_output,
    );
    write_buffered_output(out, &done.result, &stdout, &stderr, &surfaced_skips);
    skips.extend(bin_skips);
    if let Some(reason) = done.result.failure() {
        failures.push((done.result.name.clone(), done.result.display_path.clone(), reason));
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

/// Reports each binary of `active` that has run for `every` since it started or since its
/// last report. `reports` has the number of reports of each job.
fn report_long_runs(
    out: &mut dyn Write,
    every: Duration,
    active: &BTreeMap<usize, (String, Instant)>,
    reports: &mut BTreeMap<usize, u32>,
    scratch_path: &Path,
) {
    for (job_id, (name, started)) in active {
        let (elapsed, done) = (started.elapsed(), reports.entry(*job_id).or_default());
        if elapsed >= every.saturating_mul(*done + 1) {
            *done += 1;
            let read = |stream: &str| std::fs::read(capture_path(scratch_path, *job_id, stream));
            write_long_run(out, name, elapsed, &read("stdout"), &read("stderr"));
        }
    }
}

fn write_long_run(
    out: &mut dyn Write,
    name: &str,
    elapsed: Duration,
    stdout: &std::io::Result<Vec<u8>>,
    stderr: &std::io::Result<Vec<u8>>,
) {
    let _ = writeln!(
        out,
        "test `{name}` has not ended after {:.0}s; its output so far:",
        elapsed.as_secs_f64()
    );
    for (stream, read) in [("stdout", stdout), ("stderr", stderr)] {
        match read {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(bytes);
                let lines: Vec<&str> = text.lines().collect();
                let from = lines.len().saturating_sub(REPORT_LINES);
                let _ =
                    writeln!(out, "  {stream}, {} of {} line(s):", lines.len() - from, lines.len());
                for line in &lines[from..] {
                    let _ = writeln!(out, "  | {line}");
                }
            }
            Err(err) => {
                let _ = writeln!(out, "  {stream}: cannot be read: {err}");
            }
        }
    }
    let unfinished = stdout.as_ref().map(|bytes| unfinished_tests(bytes)).unwrap_or_default();
    let names = if unfinished.is_empty() {
        "none named in its output".to_owned()
    } else {
        unfinished.join(", ")
    };
    let _ = writeln!(out, "  tests of `{name}` that started and did not end: {names}");
    let _ = out.flush();
}

/// The tests that the output of a libtest binary shows as started and not as ended, in the
/// order in which it names them. With one thread libtest writes `test <name> ... ` when a
/// test starts. With more it names a test when that ends, and before only with the line
/// `test <name> has been running for over 60 seconds`.
pub fn unfinished_tests(stdout: &[u8]) -> Vec<String> {
    const LONG: &str = " has been running for over ";
    let text = String::from_utf8_lossy(stdout);
    let mut open: Vec<String> = Vec::new();
    // The test whose line has no result yet: libtest runs one at a time then.
    let mut waits: Option<String> = None;
    let ended = |rest: &str| ["ok", "FAILED", "ignored"].iter().any(|end| rest.starts_with(end));
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("test ") else {
            // The result comes alone where the test wrote to the line itself.
            if ended(line)
                && let Some(name) = waits.take()
            {
                open.retain(|one| *one != name);
            }
            continue;
        };
        // With one thread the notice of the 60 seconds follows on the line of the test.
        if let Some((name, _)) = rest.split_once(LONG).filter(|(name, _)| !name.contains(" ...")) {
            if !open.iter().any(|one| one == name) {
                open.push(name.to_owned());
            }
        } else if let Some((name, result)) = rest.split_once(" ...") {
            let name = name.split(" - ").next().unwrap_or(name);
            if let Some(before) = waits.take() {
                open.retain(|one| *one != before);
            }
            open.retain(|one| one != name);
            if !ended(result.trim_start()) {
                open.push(name.to_owned());
                waits = Some(name.to_owned());
            }
        }
    }
    open
}

fn capture_path(scratch_dir: &Path, job_id: usize, stream: &str) -> PathBuf {
    scratch_dir.join(format!("job-{job_id}.{stream}"))
}

/// What one run of a binary left: its output, its status (or why there
/// is none) and the gate's own refusal.
struct Ran {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    status: Result<std::process::ExitStatus, String>,
    refused: Option<FailureReason>,
}

impl Ran {
    fn not_run(why: String) -> Self {
        Self { stdout: Vec::new(), stderr: Vec::new(), status: Err(why), refused: None }
    }
}

/// Reads a capture file back from the start through the handle the gate
/// kept: a capture file removed meanwhile is still read.
fn read_back(file: &mut File) -> std::io::Result<Vec<u8>> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    file.seek(SeekFrom::Start(0))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    Ok(buf)
}

fn execute_one(
    spec: &BinarySpec,
    (base_env, rss_cap_kb): WorkerContext<'_>,
    scratch_dir: &Path,
    job_id: usize,
) -> Ran {
    let out_path = capture_path(scratch_dir, job_id, "stdout");
    let err_path = capture_path(scratch_dir, job_id, "stderr");
    let (mut out_file, mut err_file) =
        match SCRATCH_REGISTRY.create_capture_files(&out_path, &err_path) {
            Ok(files) => files,
            Err(err) => return Ran::not_run(format!("create output capture: {err}")),
        };
    let child_io = out_file.try_clone().and_then(|o| Ok((o, err_file.try_clone()?)));
    let (child_out, child_err) = match child_io {
        Ok(handles) => handles,
        Err(err) => {
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);
            return Ran::not_run(format!("create output capture: {err}"));
        }
    };

    let initial_env: &[(OsString, OsString)] = if spec.replace_env { &spec.env } else { base_env };
    let mut cmd = command_with_env(&spec.executable, initial_env);
    cmd.args(&spec.args);
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    if !spec.replace_env {
        for (k, v) in &spec.env {
            cmd.env(k, v);
        }
    }

    let io =
        Io { stdin: Stdio::null(), stdout: Stdio::from(child_out), stderr: Stdio::from(child_err) };
    let cap_kb = rss_cap_kb.filter(|&c| c > 0 && !rss_cap_exempt(&spec.executable));
    let limits = Limits { rss_cap: cap_kb.map(|c| c.saturating_mul(1024)), ..Limits::default() };
    let mut child = match Child::spawn(&cmd, io, &limits) {
        Ok(c) => c,
        Err(err) => {
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);
            return Ran::not_run(err.to_string());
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
    let read = read_back(&mut out_file).and_then(|o| Ok((o, read_back(&mut err_file)?)));
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&err_path);
    let (stdout, stderr) = match read {
        Ok(both) => both,
        Err(err) => {
            return Ran {
                stdout: Vec::new(),
                stderr: Vec::new(),
                status: status.map_err(|e| format!("wait failed: {e}")),
                refused: Some(FailureReason::Capture(err.to_string())),
            };
        }
    };
    let status = status.map_err(|e| format!("wait failed: {e}"));
    let refused = over.or_else(|| {
        let expected = spec.expected_tests?;
        if !status.as_ref().is_ok_and(std::process::ExitStatus::success) {
            return None;
        }
        let ran = libtest_counted(&stdout);
        (ran != Some(expected)).then_some(FailureReason::TestCount { expected, ran })
    });
    Ran { stdout, stderr, status, refused }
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
        && let Some(count_str) = after.trim_start().split([' ', '\t']).next()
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
    if let Some(reason) = result.failure() {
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
    use crate::case_scratch::Scratch;
    use std::sync::Barrier;

    fn test_base(tag: &str) -> Scratch {
        Scratch::in_test_root_or(&format!("xtask-scratch-reg-{tag}"), || {
            std::env::var_os("CARGO_TARGET_DIR")
                .filter(|v| !v.is_empty())
                .map_or_else(|| PathBuf::from("target"), PathBuf::from)
        })
        .unwrap()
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
