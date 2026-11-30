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
use slip_exec::process::{Child, Io, Limits};
use slip_exec::signals;
use slip_model::json::{self, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// Name of the per-binary duration cache written under the Cargo target
/// directory. Never affects a step's verdict.
pub const TIMES_FILE: &str = "slip-ci-times.json";

/// Relative path of the checked-in shard durations and split table
/// (`docs/wp/WP-213.md`).
pub const SHARDS_CONFIG_FILE: &str = "xtask/ci-shards.toml";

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

/// Active run scratch directories removed by the signal cleanup callback.
static SCRATCH_DIRS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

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
    /// `(package_id, bin_name) -> executable`, used to populate
    /// `CARGO_BIN_EXE_<bin_name>` for integration tests in that package.
    pub bin_exes: BTreeMap<(String, String), PathBuf>,
    /// `package_id -> out_dir` from `build-script-executed` messages.
    pub out_dirs: BTreeMap<String, PathBuf>,
    /// `package_id -> [(key, value)]` from `build-script-executed` `env` entries.
    pub build_env: BTreeMap<String, Vec<(String, String)>>,
}

/// Target metadata extracted from `cargo metadata --no-deps --format-version 1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetMeta {
    pub name: String,
    pub kind: Vec<String>,
    pub src_path: PathBuf,
    pub test: bool,
    /// cargo's `doctest` (absent in hand-written metadata: `true`).
    pub doctest: bool,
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
    pub env_remove: Vec<OsString>,
    /// The tests the binary must record in libtest's `--logfile`, each
    /// once ([`check_logged_tests`]).
    pub expected_tests: ExpectedTests,
}

/// What a test binary's run is counted against. A counted binary runs with
/// `--logfile <scratch file>`: libtest itself writes one line per test it
/// ran there, apart from standard output, which the tests, their children
/// (a nested `cargo test`) and anything else that inherits it share, and
/// which can carry any `test result:` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpectedTests {
    /// A libtest binary run whole: its `--list` (through the runner),
    /// taken just before the run. A binary that lists these tests and does
    /// not record each of them once fails: a runner such as `true`, or a
    /// test that ends the process early with status 0, records fewer.
    Listed,
    /// A slice of a split binary (`--exact <names…>`): the names it was
    /// given. libtest exits 0 when `--exact` matches nothing, so a slice
    /// that ran fewer tests than it named fails instead.
    Exact(Vec<String>),
    /// Not counted: a `harness = false` target on the allow-list, or a
    /// binary that is not libtest's.
    Uncounted,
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
    /// A slice of a split binary did not report the tests it named.
    TestCount(String),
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
            FailureReason::TestCount(msg) => write!(f, "ran the wrong number of tests: {msg}"),
            FailureReason::Unknown => write!(f, "failed with unknown status"),
        }
    }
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
}

impl<'a> RunOptions<'a> {
    pub fn new(max_parallel: usize, runner: Option<&'a [OsString]>) -> Self {
        Self { max_parallel, runner, scratch_base: None, heartbeat: DEFAULT_HEARTBEAT }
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
    let mut parsed = ParsedBuild::default();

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
            "compiler-artifact" => parse_compiler_artifact_message(&value, lineno, &mut parsed)?,
            "build-finished" => {
                if value.get("success").and_then(Value::as_bool) == Some(false) {
                    return Err(format!(
                        "cargo JSON stream line {lineno}: build-finished reported success=false"
                    ));
                }
            }
            _ => {}
        }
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
    if let Some(out_dir) = value.get("out_dir").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        parsed.out_dirs.insert(pkg_id.to_owned(), PathBuf::from(out_dir));
    }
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
        if !pairs.is_empty() {
            parsed.build_env.entry(pkg_id.to_owned()).or_default().extend(pairs);
        }
    }
    Ok(())
}

fn parse_compiler_artifact_message(
    value: &Value,
    lineno: usize,
    parsed: &mut ParsedBuild,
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
    let Some(is_test) = value.get("profile").and_then(|p| p.get("test")).and_then(Value::as_bool)
    else {
        return Err(format!(
            "cargo JSON stream line {lineno}: compiler-artifact missing boolean `profile.test`"
        ));
    };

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
        parsed.bin_exes.insert((package_id.to_owned(), target_name.to_owned()), PathBuf::from(exe));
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
        doctest: t.get("doctest").and_then(Value::as_bool).unwrap_or(true),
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
pub fn build_specs(
    parsed: &ParsedBuild,
    meta: &WorkspaceMeta,
    cargo: &OsStr,
    root: &Path,
    env_remove: &[&str],
) -> Vec<BinarySpec> {
    let remove: Vec<OsString> = env_remove.iter().map(OsString::from).collect();
    parsed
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

            if let Some(out_dir) = parsed.out_dirs.get(&art.package_id) {
                env.push(("OUT_DIR".into(), out_dir.as_os_str().to_os_string()));
            }
            if let Some(build_vars) = parsed.build_env.get(&art.package_id) {
                for (k, v) in build_vars {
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
                env_remove: remove.clone(),
                expected_tests: ExpectedTests::Listed,
            }
        })
        .collect()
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
    format_step_header_with_shard(step_name, binary_count, None, limit, pool, runner)
}

/// Formats the step header line announcing binary count, optional shard, `N`,
/// jobserver, and runner.
pub fn format_step_header_with_shard(
    step_name: &str,
    binary_count: usize,
    shard: Option<ShardSpec>,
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
    let shard_prefix = match shard {
        Some(s) => format!("shard {}/{}, ", s.index, s.total),
        None => String::new(),
    };
    match limit.memory_cap {
        Some(mc) => format!(
            "{step_name}: running {binary_count} {word} \
             ({shard_prefix}N={}, ci_jobs={}, mem_cap={mc}, jobserver={js}, runner={runner_desc})",
            limit.max_parallel, limit.ci_jobs
        ),
        None => format!(
            "{step_name}: running {binary_count} {word} \
             ({shard_prefix}N={}, ci_jobs={}, mem_cap=unbounded, jobserver={js}, runner={runner_desc})",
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
    if let Some(target) =
        env("CARGO_BUILD_TARGET").and_then(|v| v.into_string().ok()).filter(|s| !s.is_empty())
    {
        return Some(target);
    }
    let rustc_raw =
        env("RUSTC").filter(|v| !v.is_empty()).unwrap_or_else(|| OsString::from("rustc"));
    let path_env = env("PATH");
    let rustc_prog = if Path::new(&rustc_raw).components().count() == 1 {
        let paths = path_env.as_deref()?;
        std::env::split_paths(paths)
            .map(|dir| dir.join(&rustc_raw))
            .find(|cand| is_executable_file(cand))?
            .into_os_string()
    } else {
        rustc_raw
    };
    let mut cmd = Command::new(rustc_prog);
    cmd.arg("-vV");
    if let Some(path) = path_env {
        cmd.env("PATH", path);
    }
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

    let Some(triple) = target_triple(&lookup) else {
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

/// The cargo config files a cargo call in `root` reads, present ones only,
/// in cargo's order (the root's first). Where a directory has both
/// `config` and `config.toml`, cargo reads `config` (and warns), so that
/// is the one returned.
fn find_cargo_configs(root: &Path, cargo_home: Option<&Path>) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    for pair in cargo_config_candidates(root, cargo_home).chunks(2) {
        if let Some(found) = pair.iter().find(|p| p.is_file())
            && !files.contains(found)
        {
            files.push(found.clone());
        }
    }
    files
}

/// Every place a cargo call in `root` looks for a config file, present or
/// not, in pairs (`config`, then `config.toml`): `.cargo/` in `root` and
/// each directory above it, then `cargo_home`.
pub fn cargo_config_candidates(root: &Path, cargo_home: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut dir = Some(root);
    while let Some(d) = dir {
        let dot_cargo = d.join(".cargo");
        out.push(dot_cargo.join("config"));
        out.push(dot_cargo.join("config.toml"));
        dir = d.parent();
    }
    if let Some(home) = cargo_home {
        out.push(home.join("config"));
        out.push(home.join("config.toml"));
    }
    out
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

/// `program` as a path to an executable file: an absolute one as it is,
/// one with a directory against `root` (else the current directory), a
/// bare name looked up on `path_env`.
pub fn resolve_executable(
    program: &OsStr,
    root: &Path,
    path_env: Option<&OsStr>,
) -> Option<OsString> {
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

fn is_executable_file(path: &Path) -> bool {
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

/// 1-based shard selector (`<i>/<n>` with `1 <= index <= total`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShardSpec {
    pub index: usize,
    pub total: usize,
}

impl fmt::Display for ShardSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.index, self.total)
    }
}

impl ShardSpec {
    /// Parses `<index>/<total>` (strict ASCII positive integers, `1 <= index <= total`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        let Some((lhs, rhs)) = raw.split_once('/') else {
            return Err(format!("invalid --shard `{raw}`: expected <i>/<n>"));
        };
        if rhs.contains('/') {
            return Err(format!("invalid --shard `{raw}`: expected <i>/<n>"));
        }
        let parse_pos = |part: &str| -> Option<usize> {
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            part.parse::<usize>().ok().filter(|&v| v >= 1)
        };
        let Some(index) = parse_pos(lhs) else {
            return Err(format!("invalid --shard `{raw}`: index must be a positive integer >= 1"));
        };
        let Some(total) = parse_pos(rhs) else {
            return Err(format!("invalid --shard `{raw}`: total must be a positive integer >= 1"));
        };
        if index > total {
            return Err(format!("invalid --shard `{raw}`: index {index} exceeds total {total}"));
        }
        Ok(Self { index, total })
    }
}

/// Checked-in shard configuration loaded from [`SHARDS_CONFIG_FILE`]
/// (`[durations]` in seconds and `[splits]` part counts).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShardConfig {
    pub durations: BTreeMap<String, f64>,
    pub splits: BTreeMap<String, usize>,
}

/// Nominal duration weight (seconds) added to a shard when placing an unknown
/// binary (one not in `[durations]`) so multiple unknown binaries spread across
/// the lightest shards instead of piling onto one.
const UNKNOWN_BINARY_WEIGHT_SECS: f64 = 1.0;

impl ShardConfig {
    /// Loads a [`ShardConfig`] from `path`. A missing file is not an error and
    /// yields an empty configuration (round-robin, no splits). Malformed files
    /// fail closed.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse_toml(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("cannot read {}: {e}", path.display())),
        }
    }

    /// Parses the `[durations]` and `[splits]` tables of `ci-shards.toml`.
    pub fn parse_toml(text: &str) -> Result<Self, String> {
        #[derive(Clone, Copy)]
        enum Section {
            None,
            Durations,
            Splits,
        }

        let mut cfg = Self::default();
        let mut section = Section::None;
        for (idx, line) in text.lines().enumerate() {
            let lineno = idx + 1;
            let trimmed = strip_toml_comment(line).trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') && !trimmed.starts_with("[[") {
                let header = trimmed[1..trimmed.len() - 1].trim();
                section = match header {
                    "durations" => Section::Durations,
                    "splits" => Section::Splits,
                    other => return Err(format!("line {lineno}: unknown section `[{other}]`")),
                };
                continue;
            }
            let Some((raw_key, raw_val)) = trimmed.split_once('=') else {
                return Err(format!("line {lineno}: expected `key = value` or `[section]`"));
            };
            let key = unquote_toml_key(raw_key.trim())
                .map_err(|e| format!("line {lineno}: invalid key: {e}"))?;
            if key.is_empty() {
                return Err(format!("line {lineno}: key must not be empty"));
            }
            let val = raw_val.trim();
            match section {
                Section::None => {
                    return Err(format!(
                        "line {lineno}: entry `{key}` outside `[durations]`/`[splits]`"
                    ));
                }
                Section::Durations => {
                    let secs = val.parse::<f64>().map_err(|_| {
                        format!("line {lineno}: invalid duration `{val}` for `{key}`")
                    })?;
                    if !secs.is_finite() || secs < 0.0 {
                        return Err(format!(
                            "line {lineno}: duration for `{key}` must be finite and >= 0"
                        ));
                    }
                    if cfg.durations.insert(key.clone(), secs).is_some() {
                        return Err(format!("line {lineno}: duplicate duration key `{key}`"));
                    }
                }
                Section::Splits => {
                    if val.is_empty() || !val.bytes().all(|b| b.is_ascii_digit()) {
                        return Err(format!(
                            "line {lineno}: split count `{val}` for `{key}` must be a positive integer"
                        ));
                    }
                    let parts = val.parse::<usize>().ok().filter(|&n| n >= 1).ok_or_else(|| {
                        format!(
                            "line {lineno}: split count `{val}` for `{key}` must be a positive integer >= 1"
                        )
                    })?;
                    if cfg.splits.insert(key.clone(), parts).is_some() {
                        return Err(format!("line {lineno}: duplicate split key `{key}`"));
                    }
                }
            }
        }
        Ok(cfg)
    }

    /// Formats this configuration as deterministic TOML.
    pub fn format_toml(&self) -> String {
        let mut out = String::new();
        out.push_str(
            "# Per-binary durations (seconds) and split table for `cargo xtask ci --shard`.\n\
             # Regenerate durations with:\n\
             #   cargo xtask ci --record-durations xtask/ci-shards.toml\n\n",
        );
        out.push_str("[splits]\n");
        for (k, v) in &self.splits {
            let escaped = k.replace('\\', "\\\\").replace('"', "\\\"");
            let _ = writeln!(out, "\"{escaped}\" = {v}");
        }
        out.push_str("\n[durations]\n");
        for (k, v) in &self.durations {
            let escaped = k.replace('\\', "\\\\").replace('"', "\\\"");
            let rounded = (v * 100.0).round() / 100.0;
            let _ = writeln!(out, "\"{escaped}\" = {rounded:.2}");
        }
        out
    }

    /// Merges measured per-binary durations into `path` (preserving any
    /// existing `[splits]` table and unmeasured `[durations]` entries), writing
    /// atomically via a sibling temporary file.
    pub fn save_durations(path: &Path, updates: &BTreeMap<String, f64>) -> Result<(), String> {
        let mut cfg = Self::load(path)?;
        for (k, &v) in updates {
            if v.is_finite() && v >= 0.0 {
                let rounded = (v * 100.0).round() / 100.0;
                cfg.durations.insert(k.clone(), rounded);
            }
        }
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        let text = cfg.format_toml();
        let file_name = path.file_name().and_then(OsStr::to_str).unwrap_or("ci-shards.toml");
        let tmp = path.with_file_name(format!("{file_name}.tmp.{}", std::process::id()));
        std::fs::write(&tmp, text.as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("cannot rename {} to {}: {e}", tmp.display(), path.display())
        })
    }

    /// Returns the recorded duration (seconds) for `timing_key`, checking exact
    /// `pkg::kind::target` first and `pkg::target` shorthand second.
    pub fn duration_for(&self, timing_key: &str) -> Option<f64> {
        self.durations.get(timing_key).copied().or_else(|| {
            shorthand_timing_key(timing_key).and_then(|k| self.durations.get(&k).copied())
        })
    }

    /// Returns the split part count for `timing_key` (`>= 1`), checking exact
    /// `pkg::kind::target` first and `pkg::target` shorthand second.
    pub fn split_parts(&self, timing_key: &str) -> usize {
        self.splits
            .get(timing_key)
            .copied()
            .or_else(|| shorthand_timing_key(timing_key).and_then(|k| self.splits.get(&k).copied()))
            .unwrap_or(1)
            .max(1)
    }
}

/// Converts a 3-part `pkg::kind::target` timing key into its `pkg::target`
/// shorthand.
fn shorthand_timing_key(timing_key: &str) -> Option<String> {
    let mut parts = timing_key.split("::");
    let pkg = parts.next()?;
    let _kind = parts.next()?;
    let target = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some(format!("{pkg}::{target}"))
}

/// One work item assigned to a shard by [`assign_shards`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShardAssignment {
    /// Index into the `specs` slice passed to [`assign_shards`].
    pub spec_index: usize,
    /// `None` for an unsplit binary; `Some((part_index, total_parts))` (0-based
    /// `part_index`) for one slice of a split binary.
    pub split: Option<(usize, usize)>,
}

/// Deterministically partitions `specs` across `total_shards` buckets.
///
/// - For `total_shards == 1`: returns every spec unsplit in its input order.
/// - For `total_shards >= 2`: sorts binaries by `(timing_key, executable)`,
///   expands any binary in `config.splits` into `parts` slice items, and
///   assigns items via greedy longest-processing-time balance when
///   `config.durations` is non-empty (placing unknown binaries on the lightest
///   shard) or round-robin when `config.durations` is empty.
pub fn assign_shards(
    specs: &[BinarySpec],
    config: &ShardConfig,
    total_shards: usize,
) -> Vec<Vec<ShardAssignment>> {
    struct WorkItem<'a> {
        spec_index: usize,
        timing_key: &'a str,
        executable: &'a Path,
        split: Option<(usize, usize)>,
        duration: Option<f64>,
    }

    assert!(total_shards >= 1, "total_shards must be >= 1");
    if total_shards == 1 {
        return vec![
            (0..specs.len())
                .map(|spec_index| ShardAssignment { spec_index, split: None })
                .collect(),
        ];
    }

    let mut ordered_indices: Vec<usize> = (0..specs.len()).collect();
    ordered_indices.sort_by(|&a, &b| {
        specs[a]
            .timing_key
            .cmp(&specs[b].timing_key)
            .then_with(|| specs[a].executable.cmp(&specs[b].executable))
            .then_with(|| a.cmp(&b))
    });

    let mut items: Vec<WorkItem<'_>> = Vec::new();
    for spec_index in ordered_indices {
        let spec = &specs[spec_index];
        let parts = config.split_parts(&spec.timing_key);
        let dur = config.duration_for(&spec.timing_key);
        if parts <= 1 {
            items.push(WorkItem {
                spec_index,
                timing_key: &spec.timing_key,
                executable: &spec.executable,
                split: None,
                duration: dur,
            });
        } else {
            let slice_dur = dur.map(|d| d / f64::from(u32::try_from(parts).unwrap_or(u32::MAX)));
            for part_idx in 0..parts {
                items.push(WorkItem {
                    spec_index,
                    timing_key: &spec.timing_key,
                    executable: &spec.executable,
                    split: Some((part_idx, parts)),
                    duration: slice_dur,
                });
            }
        }
    }

    let mut buckets: Vec<Vec<ShardAssignment>> = vec![Vec::new(); total_shards];
    if config.durations.is_empty() {
        for (idx, item) in items.into_iter().enumerate() {
            buckets[idx % total_shards]
                .push(ShardAssignment { spec_index: item.spec_index, split: item.split });
        }
        return buckets;
    }

    // Greedy LPT: known-duration items longest-first, then unknown items by key.
    items.sort_by(|a, b| {
        match (a.duration, b.duration) {
            (Some(da), Some(db)) => db.total_cmp(&da),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
        .then_with(|| a.timing_key.cmp(b.timing_key))
        .then_with(|| a.executable.cmp(b.executable))
        .then_with(|| a.split.cmp(&b.split))
    });

    let mut loads = vec![0.0_f64; total_shards];
    let mut counts = vec![0_usize; total_shards];
    for item in items {
        let target = (0..total_shards)
            .min_by(|&a, &b| {
                loads[a]
                    .total_cmp(&loads[b])
                    .then_with(|| counts[a].cmp(&counts[b]))
                    .then_with(|| a.cmp(&b))
            })
            .unwrap_or(0);
        buckets[target].push(ShardAssignment { spec_index: item.spec_index, split: item.split });
        loads[target] += item.duration.unwrap_or(UNKNOWN_BINARY_WEIGHT_SECS);
        counts[target] += 1;
    }
    buckets
}

/// Strictly parses `libtest`'s `--list` stdout into a sorted, deduplicated list
/// of test names, failing closed on unexpected lines, duplicates, a missing
/// summary line (`<n> tests, <m> benchmarks`: exactly one, last) or a summary
/// whose counts differ from the lines. Empty output has no summary and is
/// refused: a harness that ignores `--list` must not read as "no tests".
pub fn parse_test_list(stdout: &str) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut benchmarks: usize = 0;
    let mut saw_summary = false;

    for (idx, raw_line) in stdout.lines().enumerate() {
        let lineno = idx + 1;
        let line = raw_line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        if saw_summary {
            return Err(format!(
                "test --list line {lineno}: unexpected content after summary: `{line}`"
            ));
        }
        if let Some(name) = line.strip_suffix(": test") {
            if name.is_empty() {
                return Err(format!("test --list line {lineno}: empty test name"));
            }
            if !seen.insert(name.to_owned()) {
                return Err(format!("test --list line {lineno}: duplicate test name `{name}`"));
            }
            names.push(name.to_owned());
        } else if let Some(name) = line.strip_suffix(": benchmark") {
            if name.is_empty() {
                return Err(format!("test --list line {lineno}: empty benchmark name"));
            }
            benchmarks += 1;
        } else if let Some((t_count, b_count)) = parse_libtest_summary(line) {
            if t_count != names.len() || b_count != benchmarks {
                return Err(format!(
                    "test --list line {lineno}: summary reported {t_count} tests and {b_count} benchmarks, parsed {} tests and {benchmarks} benchmarks",
                    names.len()
                ));
            }
            saw_summary = true;
        } else {
            return Err(format!("test --list line {lineno}: unexpected output `{line}`"));
        }
    }
    if !saw_summary {
        return Err(format!(
            "test --list: no libtest summary line (`<n> tests, <m> benchmarks`) after {} test name(s)",
            names.len()
        ));
    }
    names.sort();
    Ok(names)
}

fn parse_libtest_summary(line: &str) -> Option<(usize, usize)> {
    let (lhs, rhs) = line.trim().split_once(", ")?;
    let t_str = lhs.strip_suffix(" tests").or_else(|| lhs.strip_suffix(" test"))?;
    let b_str = rhs.strip_suffix(" benchmarks").or_else(|| rhs.strip_suffix(" benchmark"))?;
    if !t_str.bytes().all(|b| b.is_ascii_digit()) || !b_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((t_str.parse().ok()?, b_str.parse().ok()?))
}

/// Deterministically partitions `names` into `parts` pairwise-disjoint subsets
/// and verifies that the union of the partitions equals the full input list.
pub fn partition_test_names(names: &[String], parts: usize) -> Result<Vec<Vec<String>>, String> {
    if parts == 0 {
        return Err("partition parts must be >= 1".into());
    }
    let mut sorted = names.to_vec();
    sorted.sort();
    for pair in sorted.windows(2) {
        if pair[0] == pair[1] {
            return Err(format!("duplicate test name `{}` in split partition input", pair[0]));
        }
    }

    let mut buckets: Vec<Vec<String>> = vec![Vec::new(); parts];
    for (idx, name) in sorted.iter().enumerate() {
        buckets[idx % parts].push(name.clone());
    }

    // Self-check: disjoint union must equal `sorted` exactly.
    let mut union: Vec<String> = Vec::with_capacity(sorted.len());
    for bucket in &buckets {
        union.extend(bucket.iter().cloned());
    }
    if union.len() != sorted.len() {
        return Err(format!(
            "internal split invariant failed: union has {} names, expected {}",
            union.len(),
            sorted.len()
        ));
    }
    union.sort();
    if union != sorted {
        return Err(
            "internal split invariant failed: partition union does not equal full test list".into(),
        );
    }
    Ok(buckets)
}

/// Invokes `spec` with `--list` (through `runner` if configured) and returns
/// its sorted list of test names; listing none is an error.
pub fn list_binary_tests(
    spec: &BinarySpec,
    runner: Option<&[OsString]>,
) -> Result<Vec<String>, String> {
    let names = list_tests(spec, runner)?;
    if names.is_empty() {
        // A binary is split because it has tests; none listed means the list
        // is not the binary's tests (and every slice would be empty).
        return Err(format!("{}: test --list lists no tests", spec.timing_key));
    }
    Ok(names)
}

/// Invokes `spec` with `--list` (through `runner` if configured) and returns
/// its sorted list of test names, which may be empty (`0 tests, 0
/// benchmarks`).
pub fn list_tests(spec: &BinarySpec, runner: Option<&[OsString]>) -> Result<Vec<String>, String> {
    let mut cmd = match runner {
        Some([program, args @ ..]) => {
            let mut c = Command::new(program);
            c.args(args).arg(&spec.executable);
            c
        }
        _ => Command::new(&spec.executable),
    };
    cmd.args(&spec.args).arg("--list");
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    for var in &spec.env_remove {
        cmd.env_remove(var);
    }
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
    let io = Io { stdin: Stdio::null(), stdout: Stdio::piped(), stderr: Stdio::piped() };
    let mut child = Child::spawn(&cmd, io, &Limits::default())
        .map_err(|e| format!("cannot run `{} --list`: {e}", spec.executable.display()))?;
    let mut out_pipe = child.take_stdout();
    let mut err_pipe = child.take_stderr();
    let (out_res, err_res) = std::thread::scope(|s| {
        let h_out = s.spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut r) = out_pipe {
                r.read_to_end(&mut buf)?;
            }
            Ok::<Vec<u8>, std::io::Error>(buf)
        });
        let h_err = s.spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut r) = err_pipe {
                r.read_to_end(&mut buf)?;
            }
            Ok::<Vec<u8>, std::io::Error>(buf)
        });
        (
            h_out
                .join()
                .unwrap_or_else(|_| Err(std::io::Error::other("stdout reader thread panicked"))),
            h_err
                .join()
                .unwrap_or_else(|_| Err(std::io::Error::other("stderr reader thread panicked"))),
        )
    });
    let status = child
        .wait()
        .map_err(|e| format!("cannot wait for `{} --list`: {e}", spec.executable.display()))?;
    let stdout = out_res
        .map_err(|e| format!("error reading `{} --list` stdout: {e}", spec.executable.display()))?;
    let stderr_bytes = err_res.unwrap_or_default();
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let detail =
            if stderr.trim().is_empty() { String::new() } else { format!(": {}", stderr.trim()) };
        return Err(format!("`{} --list` failed ({status}){detail}", spec.executable.display()));
    }
    let text = String::from_utf8(stdout).map_err(|e| {
        format!("non-UTF-8 stdout from `{} --list`: {e}", spec.executable.display())
    })?;
    parse_test_list(&text).map_err(|e| format!("{}: {e}", spec.timing_key))
}

/// Materializes the runnable [`BinarySpec`] list for a single `shard` from the
/// full step `specs`.
///
/// - For `shard.total == 1`: preserves today's exact behavior and order
///   ([`order_longest_first`] over `prev_times`, with no splitting).
/// - For `shard.total >= 2`: selects this shard's [`assign_shards`] bucket,
///   partitions split binaries' `--list` test names via
///   [`partition_test_names`] (skipping any empty partition so a binary is
///   never run unfiltered), attaches `--exact <names...>`, and orders the
///   shard's runnable specs longest-first.
pub fn materialize_shard_specs(
    specs: &[BinarySpec],
    config: &ShardConfig,
    shard: ShardSpec,
    prev_times: &BTreeMap<String, f64>,
    list_tests: &mut dyn FnMut(&BinarySpec) -> Result<Vec<String>, String>,
) -> Result<Vec<BinarySpec>, String> {
    if shard.total == 1 {
        let mut out = specs.to_vec();
        order_longest_first(&mut out, prev_times);
        return Ok(out);
    }

    let buckets = assign_shards(specs, config, shard.total);
    let my_bucket = &buckets[shard.index - 1];
    let mut cached_lists: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut runnable: Vec<(BinarySpec, Option<f64>)> = Vec::with_capacity(my_bucket.len());

    for item in my_bucket {
        let base = &specs[item.spec_index];
        let base_dur = prev_times
            .get(&base.timing_key)
            .copied()
            .or_else(|| config.duration_for(&base.timing_key));
        match item.split {
            None => runnable.push((base.clone(), base_dur)),
            Some((part_idx, total_parts)) => {
                let names = if let Some(cached) = cached_lists.get(&item.spec_index) {
                    cached
                } else {
                    let listed = list_tests(base)?;
                    cached_lists.insert(item.spec_index, listed);
                    &cached_lists[&item.spec_index]
                };
                let partitions = partition_test_names(names, total_parts)?;
                let slice = &partitions[part_idx];
                // Never invoke a libtest binary with `--exact` and 0 filter args,
                // as that would run every test in the binary.
                if slice.is_empty() {
                    continue;
                }
                let mut spec = base.clone();
                spec.args.push(OsString::from("--exact"));
                for name in slice {
                    spec.args.push(OsString::from(name));
                }
                spec.expected_tests = ExpectedTests::Exact(slice.clone());
                spec.name = format!("{} [{}/{}]", base.name, part_idx + 1, total_parts);
                spec.display_path = format!(
                    "{} [part {}/{total_parts}, {} {}]",
                    base.display_path,
                    part_idx + 1,
                    slice.len(),
                    if slice.len() == 1 { "test" } else { "tests" }
                );
                let slice_dur =
                    base_dur.map(|d| d / f64::from(u32::try_from(total_parts).unwrap_or(u32::MAX)));
                runnable.push((spec, slice_dur));
            }
        }
    }

    runnable.sort_by(|(a, da), (b, db)| {
        match (da, db) {
            (Some(ta), Some(tb)) => tb.total_cmp(ta),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
        .then_with(|| a.timing_key.cmp(&b.timing_key))
        .then_with(|| a.name.cmp(&b.name))
        .then_with(|| a.executable.cmp(&b.executable))
    });
    Ok(runnable.into_iter().map(|(s, _)| s).collect())
}

/// Verifies after sharded execution that every assigned spec (including
/// distinct slices of a split binary) ran exactly once.
pub fn verify_shard_results_match_assigned(
    summary: &RunSummary,
    assigned: &[BinarySpec],
) -> Result<(), String> {
    if summary.binaries_run != assigned.len() || summary.results.len() != assigned.len() {
        return Err(format!(
            "ran {} test binaries ({} results), expected {} for shard",
            summary.binaries_run,
            summary.results.len(),
            assigned.len()
        ));
    }
    let mut expected: BTreeMap<(Option<TargetKey>, String), usize> = BTreeMap::new();
    for spec in assigned {
        *expected.entry((spec.target_key.clone(), spec.name.clone())).or_insert(0) += 1;
    }
    let mut ran: BTreeMap<(Option<TargetKey>, String), usize> = BTreeMap::new();
    for res in &summary.results {
        *ran.entry((res.target_key.clone(), res.name.clone())).or_insert(0) += 1;
    }
    if ran != expected {
        return Err("executed shard test binaries did not match assigned set".into());
    }
    Ok(())
}

/// Installs [`slip_exec::signals`] (idempotently) so `SIGINT`/`SIGTERM`/
/// `SIGHUP`/`SIGQUIT` kills all live child process groups, releases all held
/// jobserver tokens, and removes temporary output directories before exiting
/// with the signal.
pub fn install_signal_handlers() {
    let _ = signals::install(Box::new(|| {
        let dirs: Vec<PathBuf> = {
            let mut guard = SCRATCH_DIRS.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *guard)
        };
        for dir in dirs {
            let _ = std::fs::remove_dir_all(dir);
        }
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
        match Command::new("kill")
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

struct ScratchDirGuard {
    dir: PathBuf,
}

impl ScratchDirGuard {
    fn create(base: Option<&Path>) -> std::io::Result<Self> {
        let root = base
            .map(Path::to_path_buf)
            .or_else(|| {
                std::env::var_os("SLIP_TEST_ROOT").filter(|v| !v.is_empty()).map(PathBuf::from)
            })
            .or_else(|| {
                std::env::var_os("CARGO_TARGET_DIR").filter(|v| !v.is_empty()).map(PathBuf::from)
            })
            .unwrap_or_else(|| {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("target")
            });
        let _ = sweep_stale_scratch_dirs(&root);
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!("xtask-ci-out-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        SCRATCH_DIRS.lock().unwrap_or_else(PoisonError::into_inner).push(dir.clone());
        Ok(Self { dir })
    }

    fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for ScratchDirGuard {
    fn drop(&mut self) {
        SCRATCH_DIRS.lock().unwrap_or_else(PoisonError::into_inner).retain(|d| d != &self.dir);
        let _ = std::fs::remove_dir_all(&self.dir);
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
        };
    }

    let scratch = match ScratchDirGuard::create(opts.scratch_base) {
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
            };
        }
    };

    let mut results: Vec<BinaryResult> = Vec::with_capacity(total);
    let mut failures: Vec<(String, String, FailureReason)> = Vec::new();
    run_scheduler_loop(binaries, pool, opts, scratch.path(), &mut results, &mut failures, out);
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

    RunSummary { ok: failures.is_empty(), binaries_run: results.len(), longest, results, failures }
}

fn run_scheduler_loop(
    binaries: Vec<BinarySpec>,
    pool: &Pool,
    opts: &RunOptions<'_>,
    scratch_path: &Path,
    results: &mut Vec<BinaryResult>,
    failures: &mut Vec<(String, String, FailureReason)>,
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
                        let runner_owned: Option<Vec<OsString>> =
                            opts.runner.map(<[OsString]>::to_vec);
                        let scratch_dir = scratch_path.to_path_buf();
                        scope.spawn(move || {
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
                                run_counted(&spec, runner_owned.as_deref(), &scratch_dir, job_id);
                            let result = BinaryResult {
                                name: spec.name,
                                timing_key: spec.timing_key,
                                display_path: spec.display_path,
                                target_key: spec.target_key,
                                duration: started.elapsed(),
                                failure,
                            };
                            guard.finish(result, stdout, stderr);
                        });
                    }
                    Event::Done(done) => {
                        active.remove(&done.job_id);
                        write_buffered_output(out, &done.result, &done.stdout, &done.stderr);
                        if let Some(reason) = &done.result.failure {
                            failures.push((
                                done.result.name.clone(),
                                done.result.display_path.clone(),
                                reason.clone(),
                            ));
                        }
                        results.push(done.result);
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
    runner: Option<&[OsString]>,
    scratch_dir: &Path,
    job_id: usize,
    logfile: Option<&Path>,
) -> (Vec<u8>, Vec<u8>, Option<FailureReason>) {
    let out_path = scratch_dir.join(format!("job-{job_id}.stdout"));
    let err_path = scratch_dir.join(format!("job-{job_id}.stderr"));
    let out_file = match File::create(&out_path) {
        Ok(f) => f,
        Err(err) => {
            return (
                Vec::new(),
                Vec::new(),
                Some(FailureReason::Spawn(format!("create stdout capture: {err}"))),
            );
        }
    };
    let err_file = match File::create(&err_path) {
        Ok(f) => f,
        Err(err) => {
            let _ = std::fs::remove_file(&out_path);
            return (
                Vec::new(),
                Vec::new(),
                Some(FailureReason::Spawn(format!("create stderr capture: {err}"))),
            );
        }
    };

    let has_runner = runner.is_some_and(|r| !r.is_empty());
    let mut cmd = match runner {
        Some([program, args @ ..]) => {
            let mut c = Command::new(program);
            c.args(args).arg(&spec.executable);
            c
        }
        _ => Command::new(&spec.executable),
    };
    // `--logfile` first: libtest reads options anywhere, and a slice's
    // `--exact <names…>` stays last.
    if let Some(log) = logfile {
        cmd.arg("--logfile").arg(log);
    }
    cmd.args(&spec.args);
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    for var in &spec.env_remove {
        cmd.env_remove(var);
    }
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }

    let io =
        Io { stdin: Stdio::null(), stdout: Stdio::from(out_file), stderr: Stdio::from(err_file) };
    let mut child = match Child::spawn(&cmd, io, &Limits::default()) {
        Ok(c) => c,
        Err(err) => {
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);
            return (Vec::new(), Vec::new(), Some(FailureReason::Spawn(err.to_string())));
        }
    };

    let status = child.wait();
    let stdout = std::fs::read(&out_path).unwrap_or_default();
    let mut stderr = std::fs::read(&err_path).unwrap_or_default();
    if logfile.is_some()
        && let Some(rest) = stderr.strip_prefix(LOGFILE_DEPRECATED.as_bytes())
    {
        stderr = rest.to_vec();
    }
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&err_path);

    match status {
        Ok(status) => {
            let failure =
                if status.success() { None } else { Some(status_failure(status, has_runner)) };
            (stdout, stderr, failure)
        }
        Err(err) => (stdout, stderr, Some(FailureReason::Spawn(format!("wait failed: {err}")))),
    }
}

/// What libtest prints on standard error, without a newline, when it is
/// given `--logfile` (deprecated, still honoured): removed from a counted
/// binary's captured standard error.
const LOGFILE_DEPRECATED: &str = "warning: `--logfile` is deprecated";

/// [`execute_one`], with the count of [`BinarySpec::expected_tests`]: a
/// whole libtest binary is listed first, and every counted binary must
/// record in its `--logfile` exactly the tests it was expected to run.
fn run_counted(
    spec: &BinarySpec,
    runner: Option<&[OsString]>,
    scratch_dir: &Path,
    job_id: usize,
) -> (Vec<u8>, Vec<u8>, Option<FailureReason>) {
    let expected = match &spec.expected_tests {
        ExpectedTests::Uncounted => None,
        ExpectedTests::Exact(names) => Some(names.clone()),
        ExpectedTests::Listed => match list_tests(spec, runner) {
            Ok(names) => Some(names),
            Err(e) => {
                let msg = format!("cannot list its tests: {e}");
                return (Vec::new(), Vec::new(), Some(FailureReason::TestCount(msg)));
            }
        },
    };
    let Some(expected) = expected else {
        return execute_one(spec, runner, scratch_dir, job_id, None);
    };
    // Absolute: the binary may run in another directory (`spec.cwd`).
    let log = match std::path::absolute(scratch_dir.join(format!("job-{job_id}.testlog"))) {
        Ok(p) => p,
        Err(e) => {
            let msg = format!("cannot name its --logfile: {e}");
            return (Vec::new(), Vec::new(), Some(FailureReason::TestCount(msg)));
        }
    };
    if let Err(e) = std::fs::remove_file(&log)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        let msg = format!("cannot remove a stale {}: {e}", log.display());
        return (Vec::new(), Vec::new(), Some(FailureReason::TestCount(msg)));
    }
    let (stdout, stderr, mut failure) = execute_one(spec, runner, scratch_dir, job_id, Some(&log));
    let record = std::fs::read_to_string(&log).ok();
    let _ = std::fs::remove_file(&log);
    if failure.is_none()
        && let Err(msg) = check_logged_tests(&expected, record.as_deref())
    {
        failure = Some(FailureReason::TestCount(msg));
    }
    (stdout, stderr, failure)
}

/// Checks libtest's `--logfile` record `log` (`None`: no file was written)
/// against the tests `expected` to run: one line `ok <name>`, `failed
/// <name>`, `ignored <name>` or `ignored: <reason> <name>` (an `#[ignore =
/// "reason"]`, whose reason may hold spaces: the name is the longest
/// expected one the line ends with) for each, and nothing else. (A failed
/// test's line can carry a message over several lines; a binary with a
/// failed test fails by its exit status, and its record is not read. It is
/// read only after the binary exited 0, so a `failed` line there means the
/// process ended with 0 after a test failed, and is refused.) The record is
/// written by libtest, not by what the tests print, so a `test result:` line
/// a test or its child prints does not count, and a runner that does not
/// run the binary, or a test that ends the process early, leaves tests out.
pub fn check_logged_tests(expected: &[String], log: Option<&str>) -> Result<(), String> {
    let Some(log) = log else {
        return Err(format!(
            "expected {} test(s), and libtest wrote no --logfile record (the binary did not run, \
             or it is not libtest's)",
            expected.len()
        ));
    };
    let want: BTreeSet<&str> = expected.iter().map(String::as_str).collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for (idx, line) in log.lines().enumerate() {
        let lineno = idx + 1;
        let name = if let Some(rest) = line.strip_prefix("ignored: ") {
            want.iter()
                .filter(|n| rest.strip_suffix(**n).is_some_and(|r| r.ends_with(' ')))
                .max_by_key(|n| n.len())
                .copied()
                .or_else(|| rest.rsplit_once(' ').map(|(_, n)| n))
        } else {
            match line.split_once(' ') {
                Some(("ok" | "failed" | "ignored", n)) => Some(n),
                _ => None,
            }
        };
        let Some(name) = name.filter(|n| !n.is_empty()) else {
            return Err(format!("--logfile line {lineno}: cannot read `{line}`"));
        };
        if line.starts_with("failed") {
            return Err(format!(
                "--logfile line {lineno}: `{name}` failed, and the binary exited 0"
            ));
        }
        if !seen.insert(name) {
            return Err(format!("--logfile line {lineno}: `{name}` recorded twice"));
        }
    }
    let missing: Vec<&str> = want.difference(&seen).copied().collect();
    let extra: Vec<&str> = seen.difference(&want).copied().collect();
    if missing.is_empty() && extra.is_empty() {
        return Ok(());
    }
    let show = |v: &[&str]| {
        let shown = v.iter().take(5).map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
        if v.len() > 5 { format!("{shown} and {} more", v.len() - 5) } else { shown }
    };
    let mut parts =
        vec![format!("expected {} test(s), libtest recorded {}", want.len(), seen.len())];
    if !missing.is_empty() {
        parts.push(format!("not run: {}", show(&missing)));
    }
    if !extra.is_empty() {
        parts.push(format!("not expected: {}", show(&extra)));
    }
    let msg = parts.join("; ");
    Err(msg)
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

fn write_buffered_output(out: &mut dyn Write, result: &BinaryResult, stdout: &[u8], stderr: &[u8]) {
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
