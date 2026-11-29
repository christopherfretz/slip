//! Parallel runner for test binaries built by `cargo test --no-run`
//! (`docs/wp/WP-206.md`).
//!
//! Parses Cargo's `--message-format=json-render-diagnostics` stream for
//! `compiler-artifact` entries with `profile.test == true` and a non-null
//! `executable`, enriches each binary with the runtime environment Cargo
//! provides (`CARGO_MANIFEST_DIR`, `CARGO_PKG_*`, `OUT_DIR`,
//! `CARGO_BIN_EXE_*`), orders them longest-first using
//! `<target>/slip-ci-times.json`, and executes them concurrently under the
//! make jobserver (when `MAKEFLAGS` names a FIFO jobserver) or a default
//! concurrency cap of `(available_parallelism / 4).max(1)`.

use slip_exec::jobserver::{self, Pool, Token};
use slip_model::json::{self, Value};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Name of the per-binary duration cache written under the Cargo target
/// directory. Never affects a step's verdict.
pub const TIMES_FILE: &str = "slip-ci-times.json";

/// One compiled test executable parsed from Cargo's JSON message stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestArtifact {
    pub executable: PathBuf,
    pub package_id: String,
    pub manifest_path: PathBuf,
    pub target_name: String,
    pub target_kind: Vec<String>,
    pub src_path: Option<PathBuf>,
}

/// All relevant artifacts extracted from one `cargo test --no-run` JSON
/// message stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedBuild {
    pub tests: Vec<TestArtifact>,
    /// `(package_id, bin_name) -> executable`, used to populate
    /// `CARGO_BIN_EXE_<bin_name>` for tests in that package.
    pub bin_exes: BTreeMap<(String, String), PathBuf>,
    /// `package_id -> out_dir` from `build-script-executed` messages.
    pub out_dirs: BTreeMap<String, PathBuf>,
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
}

/// Workspace metadata used to populate `CARGO_PKG_*` and locate `<target>`.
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
    pub executable: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(OsString, OsString)>,
    pub env_remove: Vec<OsString>,
}

/// Why a test binary failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureReason {
    ExitCode(i32),
    Signal(i32),
    Spawn(String),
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
            FailureReason::Spawn(err) => write!(f, "failed to run: {err}"),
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

/// Parses Cargo's newline-delimited JSON output from
/// `cargo test --no-run --message-format=json-render-diagnostics`.
///
/// Picks every `compiler-artifact` message with `profile.test == true` and a
/// non-null, non-empty `executable` string, deduplicated by executable path
/// in stream order. Also records non-test binary executables (for
/// `CARGO_BIN_EXE_*`) and `build-script-executed` `out_dir` entries (for
/// `OUT_DIR`). Non-JSON lines and unrelated message reasons are ignored.
pub fn parse_cargo_messages(stream: &str) -> ParsedBuild {
    let mut parsed = ParsedBuild::default();
    let mut seen_exes: HashSet<PathBuf> = HashSet::new();

    for line in stream.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        let Ok(value) = json::parse(trimmed.as_bytes()) else {
            continue;
        };
        let Some(reason) = value.get("reason").and_then(Value::as_str) else {
            continue;
        };
        match reason {
            "build-script-executed" => {
                if let (Some(pkg_id), Some(out_dir)) = (
                    value.get("package_id").and_then(Value::as_str),
                    value.get("out_dir").and_then(Value::as_str),
                ) && !out_dir.is_empty()
                {
                    parsed.out_dirs.insert(pkg_id.to_owned(), PathBuf::from(out_dir));
                }
            }
            "compiler-artifact" => {
                let Some(exe) =
                    value.get("executable").and_then(Value::as_str).filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let Some(package_id) = value.get("package_id").and_then(Value::as_str) else {
                    continue;
                };
                let Some(manifest_path) = value.get("manifest_path").and_then(Value::as_str) else {
                    continue;
                };
                let Some(target) = value.get("target") else {
                    continue;
                };
                let Some(target_name) = target.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let target_kind: Vec<String> = target
                    .get("kind")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                    .unwrap_or_default();
                let src_path = target
                    .get("src_path")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from);
                let is_test = value
                    .get("profile")
                    .and_then(|p| p.get("test"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);

                let exe_path = PathBuf::from(exe);
                if is_test {
                    if seen_exes.insert(exe_path.clone()) {
                        parsed.tests.push(TestArtifact {
                            executable: exe_path,
                            package_id: package_id.to_owned(),
                            manifest_path: PathBuf::from(manifest_path),
                            target_name: target_name.to_owned(),
                            target_kind,
                            src_path,
                        });
                    }
                } else if target_kind.iter().any(|k| k == "bin") {
                    parsed
                        .bin_exes
                        .insert((package_id.to_owned(), target_name.to_owned()), exe_path);
                }
            }
            _ => {}
        }
    }

    parsed
}

/// Parses the JSON output of `cargo metadata --no-deps --format-version 1`.
pub fn parse_metadata(text: &str) -> Option<WorkspaceMeta> {
    let value = json::parse(text.as_bytes()).ok()?;
    let target_directory = value
        .get("target_directory")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let mut packages = BTreeMap::new();
    if let Some(arr) = value.get("packages").and_then(Value::as_array) {
        for pkg in arr {
            let (Some(id), Some(name), Some(version), Some(manifest_path)) = (
                pkg.get("id").and_then(Value::as_str),
                pkg.get("name").and_then(Value::as_str),
                pkg.get("version").and_then(Value::as_str),
                pkg.get("manifest_path").and_then(Value::as_str),
            ) else {
                continue;
            };
            let authors = pkg
                .get("authors")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .unwrap_or_default();
            let meta = PackageMeta {
                id: id.to_owned(),
                name: name.to_owned(),
                version: version.to_owned(),
                manifest_path: PathBuf::from(manifest_path),
                authors,
                description: pkg.get("description").and_then(Value::as_str).map(str::to_owned),
                homepage: pkg.get("homepage").and_then(Value::as_str).map(str::to_owned),
                repository: pkg.get("repository").and_then(Value::as_str).map(str::to_owned),
                license: pkg.get("license").and_then(Value::as_str).map(str::to_owned),
            };
            packages.insert(meta.id.clone(), meta);
        }
    }
    Some(WorkspaceMeta { target_directory, packages })
}

/// Builds runnable [`BinarySpec`] entries from parsed Cargo artifacts and
/// workspace metadata.
pub fn build_specs(
    parsed: &ParsedBuild,
    meta: &WorkspaceMeta,
    cargo: &OsStr,
    root: &Path,
    target_dir: &Path,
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
            let display_path = match &art.src_path {
                Some(src) => {
                    let rel = src.strip_prefix(root).unwrap_or(src);
                    format!("{} ({})", rel.display(), art.executable.display())
                }
                None => art.executable.display().to_string(),
            };

            let mut env: Vec<(OsString, OsString)> = Vec::new();
            env.push(("CARGO".into(), cargo.to_os_string()));
            if let Some(dir) = &manifest_dir {
                env.push(("CARGO_MANIFEST_DIR".into(), dir.as_os_str().to_os_string()));
            }
            env.push(("CARGO_MANIFEST_PATH".into(), art.manifest_path.as_os_str().to_os_string()));
            env.push(("CARGO_CRATE_NAME".into(), art.target_name.replace('-', "_").into()));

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
            if art.target_kind.iter().any(|k| k == "test") {
                env.push(("CARGO_TARGET_TMPDIR".into(), target_dir.join("tmp").into_os_string()));
            }
            for ((bin_pkg, bin_name), exe) in &parsed.bin_exes {
                if bin_pkg == &art.package_id {
                    env.push((
                        format!("CARGO_BIN_EXE_{bin_name}").into(),
                        exe.as_os_str().to_os_string(),
                    ));
                }
            }

            BinarySpec {
                name: art.target_name.clone(),
                timing_key,
                display_path,
                executable: art.executable.clone(),
                args: Vec::new(),
                cwd: manifest_dir,
                env,
                env_remove: remove.clone(),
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

/// Default concurrency without a jobserver: `(available_parallelism / 4).max(1)`.
pub fn default_parallelism() -> usize {
    (jobserver::available_cores() / 4).max(1)
}

/// Connects to the make jobserver from `MAKEFLAGS` when present, returning
/// the pool and the upper concurrency bound.
///
/// With a live FIFO jobserver, the jobserver itself bounds concurrency across
/// clients (using 1 implicit token + 1 FIFO token per extra binary), capped
/// at `available_cores()`. Without one, concurrency is bounded by
/// [`default_parallelism`].
pub fn resolve_pool(makeflags: Option<&str>) -> (Pool, usize) {
    if let Some(flags) = makeflags {
        let pool = Pool::from_makeflags(flags);
        if !pool.is_free() {
            let cap = jobserver::available_cores().max(1);
            return (pool.with_jobs(cap), cap);
        }
    }
    let cap = default_parallelism();
    (Pool::none().with_jobs(cap), cap)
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
/// `host:` line).
pub fn target_triple(env: &dyn Fn(&str) -> Option<OsString>) -> Option<String> {
    if let Some(target) =
        env("CARGO_BUILD_TARGET").and_then(|v| v.into_string().ok()).filter(|s| !s.is_empty())
    {
        return Some(target);
    }
    let rustc = env("RUSTC").filter(|v| !v.is_empty()).unwrap_or_else(|| OsString::from("rustc"));
    let out = Command::new(rustc).arg("-vV").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8(out.stdout).ok()?;
    stdout.lines().find_map(|line| line.strip_prefix("host: ").map(|h| h.trim().to_owned()))
}

/// Resolves the configured runner command (`[program, args...]`) from the
/// environment for the current target triple.
pub fn resolve_runner(env: &dyn Fn(&str) -> Option<OsString>) -> Option<Vec<OsString>> {
    let triple = target_triple(env)?;
    let var = runner_env_var(&triple);
    let value = env(&var)?.into_string().ok()?;
    parse_runner(&value)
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

enum Event {
    Token(Token),
    Done(Completed),
}

struct Completed {
    result: BinaryResult,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Ensures `Event::Done` is delivered even if a worker thread panics, and
/// guarantees the jobserver `Token` is always dropped before signaling
/// completion.
struct WorkerGuard {
    token: Option<Token>,
    tx: mpsc::Sender<Event>,
    fallback: Option<(String, String, String, Instant)>,
}

impl WorkerGuard {
    fn finish(mut self, result: BinaryResult, stdout: Vec<u8>, stderr: Vec<u8>) {
        self.fallback = None;
        // Drop the jobserver token before notifying the scheduler so the
        // slot is immediately available for the next binary.
        drop(self.token.take());
        let _ = self.tx.send(Event::Done(Completed { result, stdout, stderr }));
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        drop(self.token.take());
        if let Some((name, timing_key, display_path, started)) = self.fallback.take() {
            let result = BinaryResult {
                name,
                timing_key,
                display_path,
                duration: started.elapsed(),
                failure: Some(FailureReason::Spawn("worker thread panicked".to_owned())),
            };
            let _ = self.tx.send(Event::Done(Completed {
                result,
                stdout: Vec::new(),
                stderr: Vec::new(),
            }));
        }
    }
}

/// Runs `binaries` concurrently, bounded by both `max_parallel` and `pool`.
///
/// Every binary's output is buffered and written whole to `out` under a
/// `Running <display_path>` header as soon as it finishes. Failures are
/// recorded while all remaining binaries still run to completion; every
/// failure is listed at the end.
pub fn run_binaries(
    binaries: Vec<BinarySpec>,
    pool: &Pool,
    max_parallel: usize,
    runner: Option<&[OsString]>,
    out: &mut dyn Write,
) -> RunSummary {
    let total = binaries.len();
    if total == 0 {
        return RunSummary {
            ok: true,
            binaries_run: 0,
            longest: None,
            results: Vec::new(),
            failures: Vec::new(),
        };
    }

    let max_parallel = max_parallel.max(1);
    let mut pending: VecDeque<BinarySpec> = binaries.into();
    let mut results: Vec<BinaryResult> = Vec::with_capacity(total);
    let mut failures: Vec<(String, String, FailureReason)> = Vec::new();
    let (tx, rx) = mpsc::channel::<Event>();

    std::thread::scope(|scope| {
        let mut in_flight: usize = 0;
        let mut token_req: Option<jobserver::Request> = None;

        while !pending.is_empty() || in_flight > 0 {
            if !pending.is_empty() && in_flight < max_parallel && token_req.is_none() {
                let tx_tok = tx.clone();
                token_req = Some(pool.request(move |tok| {
                    let _ = tx_tok.send(Event::Token(tok));
                }));
            }

            let Ok(event) = rx.recv() else {
                break;
            };

            match event {
                Event::Token(tok) => {
                    token_req = None;
                    let Some(spec) = pending.pop_front() else {
                        drop(tok);
                        continue;
                    };
                    in_flight += 1;
                    let tx_done = tx.clone();
                    let runner_owned: Option<Vec<OsString>> = runner.map(<[OsString]>::to_vec);
                    scope.spawn(move || {
                        let started = Instant::now();
                        let guard = WorkerGuard {
                            token: Some(tok),
                            tx: tx_done,
                            fallback: Some((
                                spec.name.clone(),
                                spec.timing_key.clone(),
                                spec.display_path.clone(),
                                started,
                            )),
                        };
                        let (stdout, stderr, failure) = execute_one(&spec, runner_owned.as_deref());
                        let result = BinaryResult {
                            name: spec.name,
                            timing_key: spec.timing_key,
                            display_path: spec.display_path,
                            duration: started.elapsed(),
                            failure,
                        };
                        guard.finish(result, stdout, stderr);
                    });
                }
                Event::Done(done) => {
                    in_flight = in_flight.saturating_sub(1);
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
        drop(token_req);
    });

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

fn execute_one(
    spec: &BinarySpec,
    runner: Option<&[OsString]>,
) -> (Vec<u8>, Vec<u8>, Option<FailureReason>) {
    let mut cmd = match runner {
        Some([program, args @ ..]) => {
            let mut c = Command::new(program);
            c.args(args).arg(&spec.executable);
            c
        }
        _ => Command::new(&spec.executable),
    };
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
    match cmd.output() {
        Ok(output) => {
            let failure =
                if output.status.success() { None } else { Some(status_failure(output.status)) };
            (output.stdout, output.stderr, failure)
        }
        Err(err) => (Vec::new(), Vec::new(), Some(FailureReason::Spawn(err.to_string()))),
    }
}

fn status_failure(status: std::process::ExitStatus) -> FailureReason {
    if let Some(code) = status.code() {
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

fn signal_name(sig: i32) -> Option<&'static str> {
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
        _ => None,
    }
}
