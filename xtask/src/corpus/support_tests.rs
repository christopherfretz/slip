//! `cargo xtask corpus support-tests` (`docs/wp/WP-364.md`), now an alias of
//! `cargo xtask corpus target run support` (`spec/harness.md` §6.6.3), and
//! the pieces tests before and after are made of: copies of the corpus
//! sources, their configure and build, gtest's JSON report, the per-test
//! comparison and the reaper. [`crate::corpus::target_tests`] runs them for
//! any registry target with tests.
//!
//! ```text
//! cargo xtask corpus support-tests llvm --from <ns> --to <ns> [--work <dir>]
//!         [--slip <path>] [-j <n>] [--max-rounds <n>] [--verify-timeout <seconds>]
//!         [--test-timeout <seconds>] [--keep]
//! ```
//!
//! `--from` and `--to` must be the `support` row's. The builds use the `Unix
//! Makefiles` generator of `CMake` and no `-j`: GNU make takes its jobs from
//! the caller's `MAKEFLAGS` jobserver FIFO (`spec/harness.md` §5), so the
//! builds share the host's pool.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use slip_model::json::{self, Value};

use crate::corpus::build_env::{BuildEnv, Jobserver};
use crate::corpus::closure::{self, TargetInfo, read_codemodel, read_json, root_relative};
use crate::corpus::targets::{self, RunOptions};
use crate::corpus::{self, Corpus, Layout, find_tool};
use crate::slip_run;
use crate::transform::run::{Bounded, run_measured};

pub const USAGE: &str = "\
usage: cargo xtask corpus support-tests llvm --from <ns> --to <ns> [--work <dir>]
               [--slip <path>] [-j <n>] [--max-rounds <n>] [--verify-timeout <seconds>]
               [--test-timeout <seconds>] [--keep]";

/// The corpus of the `support` target.
pub const CORPUS: &str = "llvm";

/// The registry target the alias runs.
pub const TARGET: &str = "support";

pub const DEFAULT_TEST_TIMEOUT: Duration = Duration::from_mins(30);

/// Parsed options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub from: String,
    pub to: String,
    pub work: Option<PathBuf>,
    pub slip: Option<PathBuf>,
    pub jobs: Option<usize>,
    /// `--max-rounds`; without it the registry row's.
    pub max_rounds: Option<u64>,
    pub verify_timeout: Option<u64>,
    pub test_timeout: Duration,
    pub keep: bool,
}

/// Parses the arguments after `corpus support-tests`.
pub fn parse_args(args: &[String]) -> Result<(String, Options), String> {
    let (corpus, rest) = match args {
        [c, rest @ ..] if !c.starts_with('-') => (c.clone(), rest),
        _ => return Err("missing corpus".to_owned()),
    };
    if corpus != CORPUS {
        return Err(format!("only `{CORPUS}` has the `{TARGET}` target, not `{corpus}`"));
    }
    let positive = |arg: &str, v: &str| {
        v.parse::<u64>()
            .ok()
            .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()))
            .ok_or_else(|| format!("{arg}: `{v}` is not a positive integer"))
    };
    let mut from = None;
    let mut to = None;
    let mut work = None;
    let mut slip = None;
    let mut jobs = None;
    let mut max_rounds = None;
    let mut verify_timeout = None;
    let mut test_timeout = None;
    let mut keep = false;
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("`{arg}` needs a value"));
        match arg.as_str() {
            "--from" if from.is_none() => from = Some(value()?),
            "--to" if to.is_none() => to = Some(value()?),
            "--work" if work.is_none() => {
                let w = PathBuf::from(value()?);
                if !w.is_absolute() {
                    return Err(format!("--work must be an absolute path, not `{}`", w.display()));
                }
                work = Some(w);
            }
            "--slip" if slip.is_none() => slip = Some(PathBuf::from(value()?)),
            "-j" if jobs.is_none() => jobs = Some(positive(arg, &value()?)? as usize),
            "--max-rounds" if max_rounds.is_none() => max_rounds = Some(positive(arg, &value()?)?),
            "--verify-timeout" if verify_timeout.is_none() => {
                verify_timeout = Some(positive(arg, &value()?)?);
            }
            "--test-timeout" if test_timeout.is_none() => {
                test_timeout = Some(Duration::from_secs(positive(arg, &value()?)?));
            }
            "--keep" if !keep => keep = true,
            "--from" | "--to" | "--work" | "--slip" | "-j" | "--max-rounds"
            | "--verify-timeout" | "--test-timeout" | "--keep" => {
                return Err(format!("`{arg}` is given twice"));
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    let from = from.filter(|s| !s.is_empty()).ok_or("missing `--from <ns>`")?;
    let to = to.filter(|s| !s.is_empty()).ok_or("missing `--to <ns>`")?;
    if from == to {
        return Err(format!("`--from` and `--to` must differ (`{from}`)"));
    }
    Ok((
        corpus,
        Options {
            from,
            to,
            work,
            slip,
            jobs,
            max_rounds,
            verify_timeout,
            test_timeout: test_timeout.unwrap_or(DEFAULT_TEST_TIMEOUT),
            keep,
        },
    ))
}

// ---------------------------------------------------------------------------
// Test outcomes and the comparison

/// One test's outcome in one run, as gtest's JSON report gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TestOutcome {
    Passed,
    Failed,
    Skipped,
    /// Disabled (`status` `NOTRUN`).
    NotRun,
}

impl TestOutcome {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Passed => "pass",
            Self::Failed => "fail",
            Self::Skipped => "skip",
            Self::NotRun => "notrun",
        }
    }

    /// The outcome [`TestOutcome::name`] names.
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Passed, Self::Failed, Self::Skipped, Self::NotRun]
            .into_iter()
            .find(|o| o.name() == name)
    }
}

/// The tests of a gtest `--gtest_output=json` report, by `Suite.Name`.
pub fn parse_gtest_json(bytes: &[u8]) -> Result<BTreeMap<String, TestOutcome>, String> {
    let doc = json::parse(bytes).map_err(|e| format!("gtest report: invalid JSON: {e}"))?;
    let suites = doc
        .get("testsuites")
        .and_then(Value::as_array)
        .ok_or("gtest report: no `testsuites` array")?;
    let mut tests = BTreeMap::new();
    for suite in suites {
        let suite_name =
            suite.get("name").and_then(Value::as_str).ok_or("gtest report: a suite has no name")?;
        let cases = suite
            .get("testsuite")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("gtest report: suite {suite_name} has no `testsuite` array"))?;
        for case in cases {
            let name = case
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("gtest report: a test of {suite_name} has no name"))?;
            let full = format!("{suite_name}.{name}");
            let status = case.get("status").and_then(Value::as_str);
            let result = case.get("result").and_then(Value::as_str);
            let failed =
                case.get("failures").and_then(Value::as_array).is_some_and(|f| !f.is_empty());
            let outcome = match (status, result) {
                (Some("NOTRUN"), _) => TestOutcome::NotRun,
                (_, Some("SKIPPED")) => TestOutcome::Skipped,
                _ if failed => TestOutcome::Failed,
                (Some("RUN"), Some("COMPLETED")) => TestOutcome::Passed,
                _ => {
                    return Err(format!(
                        "gtest report: {full} has status {status:?} and result {result:?}"
                    ));
                }
            };
            if tests.insert(full.clone(), outcome).is_some() {
                return Err(format!("gtest report: {full} is listed twice"));
            }
        }
    }
    Ok(tests)
}

/// A test whose outcome differs from the baseline's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    pub test: String,
    pub baseline: Option<TestOutcome>,
    pub migrated: Option<TestOutcome>,
}

/// Every test of the three runs, sorted into exactly one of three lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comparison {
    /// Differs between the two baseline runs (or is in one of them only):
    /// left out of the comparison.
    pub flakes: Vec<String>,
    pub identical: Vec<String>,
    pub differ: Vec<Difference>,
}

/// Compares per test. A test absent from a side is a difference, not a
/// skip; one whose two baseline outcomes differ is a flake.
pub fn compare(
    first: &BTreeMap<String, TestOutcome>,
    second: &BTreeMap<String, TestOutcome>,
    migrated: &BTreeMap<String, TestOutcome>,
) -> Comparison {
    let names: BTreeSet<&String> =
        first.keys().chain(second.keys()).chain(migrated.keys()).collect();
    let mut c = Comparison::default();
    for name in names {
        let (a, b, m) = (first.get(name), second.get(name), migrated.get(name));
        if a != b {
            c.flakes.push(name.clone());
        } else if a == m {
            c.identical.push(name.clone());
        } else {
            c.differ.push(Difference {
                test: name.clone(),
                baseline: a.copied(),
                migrated: m.copied(),
            });
        }
    }
    c
}

// ---------------------------------------------------------------------------
// Build logs and `time -v`

/// A target `make -k` could not build, with the first error line of its
/// recipe's output, whether the failure occurred at link time, and any
/// undefined symbols reported by the linker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildFailure {
    /// The make target (an object file, a generated file, an artifact),
    /// relative to the build directory.
    pub target: String,
    pub first_error: Option<String>,
    pub is_link: bool,
    pub undefined_symbols: Vec<String>,
}

/// The name a recipe's progress line (`[ 12%] Building CXX object x.o`,
/// `[ 40%] Linking CXX executable SupportTests`, `[  3%] Building foo.inc...`)
/// announces, plus whether it is a link step.
fn progress_name(line: &str) -> Option<(&str, bool)> {
    let rest = line.strip_prefix('[')?;
    let (pct, rest) = rest.split_once("%] ")?;
    if !pct.trim().bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let is_link = rest.starts_with("Linking ");
    let last = rest.split_whitespace().last()?;
    Some((last.trim_end_matches("..."), is_link))
}

fn extract_undefined_symbol(line: &str) -> Option<String> {
    if let Some((_, sym)) = line.split_once("undefined symbol: ") {
        return Some(sym.trim().to_owned());
    }
    if let Some((_, rest)) = line.split_once("undefined reference to `")
        && let Some((sym, _)) = rest.split_once('\'')
    {
        return Some(sym.trim().to_owned());
    }
    if let Some((_, rest)) = line.split_once("undefined reference to '")
        && let Some((sym, _)) = rest.split_once('\'')
    {
        return Some(sym.trim().to_owned());
    }
    None
}

fn is_linker_error_line(line: &str) -> bool {
    line.contains("undefined symbol:")
        || line.contains("undefined reference to ")
        || line.contains("ld.lld: error:")
        || line.contains("ld: error:")
        || line.contains("collect2: error:")
        || line.contains("Undefined symbols")
}

/// The target of a make error line for a recipe of a per-target
/// `build.make` (`make[2]: *** [<dir>/build.make:<n>: <target>] Error 1`,
/// or the signal that ended it).
/// The recursive makes' error lines for their aggregate targets (in
/// `Makefile2` and `Makefile`: `…/all`, the phony target) are not.
fn make_error_target(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once("*** [")?;
    let (inside, after) = rest.rsplit_once(']')?;
    // `Error <n>`, or the signal that killed the recipe.
    if after.trim().is_empty() {
        return None;
    }
    let (makefile, target) = inside.split_once(": ")?;
    let makefile = makefile.rsplit_once(':').map_or(makefile, |(m, _)| m);
    (makefile == "build.make" || makefile.ends_with("/build.make")).then_some(target)
}

/// The failed recipes of a `make -k --output-sync=target` log. Output
/// sync keeps each recipe's output in one block that starts with its
/// progress line, so a recipe's first `error:` line is found in its own
/// block. A failed recipe whose block has no `error:` line is reported
/// with none.
pub fn parse_build_log(log: &str) -> Vec<BuildFailure> {
    #[derive(Default)]
    struct RecipeAcc<'a> {
        first_error: Option<&'a str>,
        is_link: bool,
        undefined_symbols: Vec<String>,
    }
    let mut acc: BTreeMap<&str, RecipeAcc<'_>> = BTreeMap::new();
    let mut current: Option<&str> = None;
    let mut failed: Vec<&str> = Vec::new();
    for line in log.lines() {
        if let Some((name, is_link)) = progress_name(line) {
            current = Some(name);
            let e = acc.entry(name).or_default();
            e.is_link |= is_link;
        } else if let Some(t) = make_error_target(line) {
            failed.push(t);
        } else if let Some(name) = current {
            let is_link_err = is_linker_error_line(line);
            if line.contains("error:") || is_link_err {
                let e = acc.entry(name).or_default();
                e.first_error.get_or_insert(line.trim());
                if is_link_err {
                    e.is_link = true;
                }
            }
            if let Some(sym) = extract_undefined_symbol(line) {
                let e = acc.entry(name).or_default();
                e.is_link = true;
                if !e.undefined_symbols.contains(&sym) {
                    e.undefined_symbols.push(sym);
                }
            }
        }
    }
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for t in failed {
        if !seen.insert(t) {
            continue;
        }
        // The progress line names an object by its path from the build
        // directory and an artifact by its path from the target's directory.
        let rec = acc.get(t).or_else(|| {
            acc.iter().find(|(name, _)| t.ends_with(&format!("/{name}"))).map(|(_, r)| r)
        });
        out.push(BuildFailure {
            target: t.to_owned(),
            first_error: rec.and_then(|r| r.first_error).map(str::to_owned),
            is_link: rec.is_some_and(|r| r.is_link),
            undefined_symbols: rec.map_or_else(Vec::new, |r| r.undefined_symbols.clone()),
        });
    }
    out
}

/// What `/usr/bin/time -v` reports that a record keeps.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Usage {
    pub max_rss_kb: Option<u64>,
    pub cpu_s: Option<f64>,
}

/// Reads the report `time -v -o <file>` writes.
pub fn parse_time_v(text: &str) -> Usage {
    let field = |key: &str| {
        text.lines().find_map(|l| l.trim().strip_prefix(key)).map(|v| v.trim().to_owned())
    };
    let secs = |key: &str| field(key).and_then(|v| v.parse::<f64>().ok());
    let cpu_s = match (secs("User time (seconds):"), secs("System time (seconds):")) {
        (Some(u), Some(s)) => Some(u + s),
        _ => None,
    };
    Usage {
        max_rss_kb: field("Maximum resident set size (kbytes):").and_then(|v| v.parse().ok()),
        cpu_s,
    }
}

// ---------------------------------------------------------------------------
// The pieces of a run

/// The tools a run needs, resolved on `PATH`.
#[derive(Debug, Clone)]
pub(crate) struct Tools {
    pub(crate) cmake: PathBuf,
    pub(crate) make: PathBuf,
    pub(crate) patch: PathBuf,
    pub(crate) cp: PathBuf,
    pub(crate) chmod: PathBuf,
    pub(crate) time: PathBuf,
    pub(crate) cc: PathBuf,
    pub(crate) cxx: PathBuf,
}

impl Tools {
    pub(crate) fn find(c: &Corpus, path: Option<&std::ffi::OsStr>) -> Result<Self, String> {
        let t = |name: &str| find_tool(name, path);
        Ok(Self {
            cmake: t("cmake")?,
            make: t("make")?,
            patch: t("patch")?,
            cp: t("cp")?,
            chmod: t("chmod")?,
            time: t("time")?,
            cc: t(&c.c_compiler)?,
            cxx: t(&c.cxx_compiler)?,
        })
    }
}

/// One side's directory: `<work>/<side>/{src,build,tmp}` and its logs.
#[derive(Debug, Clone)]
pub(crate) struct Side {
    pub(crate) dir: PathBuf,
}

impl Side {
    pub(crate) fn layout(&self) -> Layout {
        Layout { dir: self.dir.clone(), src: self.dir.join("src"), build: self.dir.join("build") }
    }
    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

/// A measured step.
#[derive(Debug, Clone, Default)]
pub(crate) struct Measured {
    pub(crate) wall_ns: u64,
    pub(crate) usage: Usage,
}

impl Measured {
    fn json(&self) -> Value {
        obj(vec![
            ("wall_s", Value::Float(secs(self.wall_ns))),
            ("max_rss_kb", self.usage.max_rss_kb.map_or(Value::Null, u64_val)),
            ("cpu_s", self.usage.cpu_s.map_or(Value::Null, Value::Float)),
        ])
    }
}

/// A build of one test binary.
#[derive(Debug, Clone, Default)]
pub(crate) struct Built {
    pub(crate) ok: bool,
    pub(crate) measured: Measured,
    /// Each failed recipe, with the translation unit of an object file.
    pub(crate) failures: Vec<(BuildFailure, Option<String>)>,
    /// The closure's units with no object file after the build: `make -k`
    /// skips every target that depends on a failed one, so these were not
    /// compiled (or failed), not compiled cleanly.
    pub(crate) not_compiled: Vec<String>,
}

/// One run of a binary.
#[derive(Debug, Clone, Default)]
pub(crate) struct TestRun {
    pub(crate) exit: Option<i32>,
    pub(crate) timed_out: bool,
    pub(crate) measured: Measured,
    /// `None` when the binary wrote no report (it crashed or timed out).
    pub(crate) tests: Option<BTreeMap<String, TestOutcome>>,
    /// The last test the binary started and did not finish, from its output.
    pub(crate) unfinished: Option<String>,
}

impl TestRun {
    pub(crate) fn json(&self) -> Value {
        let count = |o: TestOutcome| {
            self.tests.as_ref().map_or(0, |t| t.values().filter(|v| **v == o).count() as u64)
        };
        obj(vec![
            ("exit", self.exit.map_or(Value::Null, |e| Value::Int(i128::from(e)))),
            ("timed_out", Value::Bool(self.timed_out)),
            ("report", Value::Bool(self.tests.is_some())),
            ("tests", u64_val(self.tests.as_ref().map_or(0, |t| t.len() as u64))),
            ("pass", u64_val(count(TestOutcome::Passed))),
            ("fail", u64_val(count(TestOutcome::Failed))),
            ("skip", u64_val(count(TestOutcome::Skipped))),
            ("notrun", u64_val(count(TestOutcome::NotRun))),
            ("unfinished", self.unfinished.clone().map_or(Value::Null, Value::Str)),
            ("measure", self.measured.json()),
        ])
    }
}

/// The last `[ RUN      ] X` of gtest's output with no `[       OK ] X`,
/// `[  FAILED  ] X` or `[  SKIPPED ] X` after it.
pub fn unfinished_test(stdout: &str) -> Option<String> {
    let mut open: Option<&str> = None;
    for line in stdout.lines() {
        if let Some(name) = line.strip_prefix("[ RUN      ] ") {
            open = Some(name.trim());
        } else if ["[       OK ] ", "[  FAILED  ] ", "[  SKIPPED ] "].iter().any(|p| {
            line.strip_prefix(p).is_some_and(|rest| open.is_some_and(|o| rest.starts_with(o)))
        }) {
            open = None;
        }
    }
    open.map(str::to_owned)
}

/// Writes whole lines to a shared writer, so the two threads of a run do
/// not interleave within a line.
pub(crate) struct Lines<'a, 'w> {
    pub(crate) out: &'a Mutex<&'w mut (dyn Write + Send)>,
    pub(crate) buf: Vec<u8>,
}

impl Write for Lines<'_, '_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(bytes);
        if let Some(end) = self.buf.iter().rposition(|b| *b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=end).collect();
            let mut out = self.out.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            out.write_all(&line)?;
            out.flush()?;
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(crate) fn obj(entries: Vec<(&str, Value)>) -> Value {
    Value::Object(entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

pub(crate) fn u64_val(v: u64) -> Value {
    Value::Int(i128::from(v))
}

pub(crate) fn secs(ns: u64) -> f64 {
    Duration::from_nanos(ns).as_secs_f64()
}

pub(crate) fn elapsed_ns(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Runs `cmd` with its output to `log`; returns its status.
pub(crate) fn run_to_log(
    cmd: &mut Command,
    what: &str,
    log: &Path,
) -> Result<std::process::ExitStatus, String> {
    let file =
        fs::File::create(log).map_err(|e| format!("cannot create {}: {e}", log.display()))?;
    let err = file.try_clone().map_err(|e| format!("cannot open {}: {e}", log.display()))?;
    let mut child = slip_exec::process::Child::spawn_command(
        cmd,
        slip_exec::process::Io {
            stdin: Stdio::null(),
            stdout: Stdio::from(file),
            stderr: Stdio::from(err),
        },
        &slip_exec::process::Limits::default(),
    )
    .map_err(|e| format!("cannot run {what}: {e}"))?;
    child.wait().map_err(|e| format!("cannot run {what}: {e}"))
}

pub(crate) fn checked(
    status: std::process::ExitStatus,
    what: &str,
    log: &Path,
) -> Result<(), String> {
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} failed ({status}); the log is {}", log.display()))
    }
}

/// A file name part for a test binary's logs and reports.
fn file_part(target: &str) -> String {
    target.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// Everything a run shares.
pub(crate) struct Run<'a> {
    pub(crate) corpus: &'a Corpus,
    /// The corpus's own files: read, never written.
    pub(crate) shared: Layout,
    pub(crate) tools: Tools,
    pub(crate) jobs: Jobserver,
    pub(crate) path: OsString,
    pub(crate) work: PathBuf,
    pub(crate) test_timeout: Duration,
}

impl Run<'_> {
    pub(crate) fn env(&self, tmp: &Path) -> Result<BuildEnv, String> {
        fs::create_dir_all(tmp).map_err(|e| format!("cannot create {}: {e}", tmp.display()))?;
        BuildEnv::new(&self.path, tmp, &self.jobs)
    }

    /// A fresh copy of the corpus sources (every top-level entry but
    /// `.git`), still writable.
    pub(crate) fn copy(&self, side: &Side) -> Result<(), String> {
        slip_run::remove_tree(&self.work, &side.dir)?;
        let src = side.layout().src;
        fs::create_dir_all(&src).map_err(|e| format!("cannot create {}: {e}", src.display()))?;
        let mut entries: Vec<PathBuf> = Vec::new();
        for entry in fs::read_dir(&self.shared.src)
            .map_err(|e| format!("cannot read {}: {e}", self.shared.src.display()))?
        {
            let entry = entry.map_err(|e| format!("{}: {e}", self.shared.src.display()))?;
            if entry.file_name() != ".git" {
                entries.push(entry.path());
            }
        }
        entries.sort();
        let log = side.file("copy.log");
        let status = run_to_log(
            Command::new(&self.tools.cp).arg("-a").args(&entries).arg(&src),
            "cp",
            &log,
        )?;
        checked(status, "copying the corpus sources", &log)
    }

    /// Applies `patch` (paths relative to the sources, `-p0`) to `side`'s
    /// copy; `n` numbers its log, `what` names it in an error.
    pub(crate) fn apply(
        &self,
        side: &Side,
        patch: &Path,
        n: usize,
        what: &str,
    ) -> Result<(), String> {
        let log = side.file(&format!("patch{n}.log"));
        let status = run_to_log(
            Command::new(&self.tools.patch)
                .args(["-p0", "--forward", "--batch", "--no-backup-if-mismatch", "-d"])
                .arg(side.layout().src)
                .arg("-i")
                .arg(patch),
            "patch",
            &log,
        )?;
        checked(status, &format!("applying {what}"), &log)
    }

    /// Makes `side`'s copy read-only.
    pub(crate) fn seal(&self, side: &Side) -> Result<(), String> {
        let log = side.file("chmod.log");
        let status = run_to_log(
            Command::new(&self.tools.chmod).arg("-R").arg("a-w").arg(side.layout().src),
            "chmod",
            &log,
        )?;
        checked(status, "making the copy read-only", &log)
    }

    /// Configures `side` as the corpus row says, with a file API query, and
    /// reads its codemodel.
    pub(crate) fn configure(&self, side: &Side) -> Result<BTreeMap<String, TargetInfo>, String> {
        self.configure_with(side, &[], &self.env(&side.file("tmp"))?)
    }

    /// [`Run::configure`] with further cmake arguments after the row's, in the
    /// environment `env`.
    pub(crate) fn configure_with(
        &self,
        side: &Side,
        more: &[String],
        env: &BuildEnv,
    ) -> Result<BTreeMap<String, TargetInfo>, String> {
        let layout = side.layout();
        closure::write_query(&layout.build)?;
        let args = corpus::cmake_args(self.corpus, &layout, &self.tools.cc, &self.tools.cxx);
        let log = side.file("configure.log");
        let status = run_to_log(
            env.command(&self.tools.cmake).args(&args).args(more).current_dir(&layout.build),
            "cmake",
            &log,
        )?;
        checked(status, "cmake", &log)?;
        read_codemodel(&layout.build)
    }

    /// `make -k --output-sync=target <target>`, measured; `units` are the
    /// target's closure units.
    pub(crate) fn build(
        &self,
        side: &Side,
        target: &str,
        units: &BTreeSet<String>,
    ) -> Result<Built, String> {
        self.build_with(side, target, units, &self.env(&side.file("tmp"))?)
    }

    /// [`Run::build`] in the environment `env`.
    pub(crate) fn build_with(
        &self,
        side: &Side,
        target: &str,
        units: &BTreeSet<String>,
        env: &BuildEnv,
    ) -> Result<Built, String> {
        let layout = side.layout();
        let part = file_part(target);
        let log = side.file(&format!("{part}.build.log"));
        let usage = side.file(&format!("{part}.build.time"));
        let start = Instant::now();
        // No `-j`: make takes its jobs from the MAKEFLAGS jobserver FIFO.
        let status = run_to_log(
            env.command(&self.tools.time)
                .arg("-v")
                .arg("-o")
                .arg(&usage)
                .arg(&self.tools.make)
                .args(["-k", "--output-sync=target", target])
                .current_dir(&layout.build),
            "make",
            &log,
        )?;
        let measured = Measured {
            wall_ns: elapsed_ns(start),
            usage: parse_time_v(&fs::read_to_string(&usage).unwrap_or_default()),
        };
        let text =
            fs::read_to_string(&log).map_err(|e| format!("cannot read {}: {e}", log.display()))?;
        let mut failures: Vec<BuildFailure> = parse_build_log(&text);
        if !status.success() && failures.is_empty() {
            let last = text.lines().rev().find(|l| l.contains("***")).map(str::to_owned);
            failures.push(BuildFailure {
                target: target.to_owned(),
                first_error: last,
                is_link: false,
                undefined_symbols: Vec::new(),
            });
        }
        let objects = object_sources(&layout)?;
        let failures = failures
            .into_iter()
            .map(|f| {
                let unit = objects.get(&f.target).cloned();
                (f, unit)
            })
            .collect();
        let not_compiled =
            not_compiled(&objects, units, |output| object_path(&layout.build, output).is_file());
        Ok(Built { ok: status.success(), measured, failures, not_compiled })
    }

    /// Links a `STATIC_LIBRARY` target `--whole-archive` with its closure's
    /// static archives and external libraries into a scratch shared object with
    /// `-Wl,--no-undefined`, merging the link's timing/usage and any link
    /// failure into `built` (`spec/harness.md` §6.6.3) and returning the link
    /// step's own wall time in nanoseconds.
    pub(crate) fn link_static_target(
        &self,
        side: &Side,
        spec: &closure::StaticLinkSpec,
        built: &mut Built,
    ) -> Result<u64, String> {
        let layout = side.layout();
        let part = file_part(&spec.target);
        let log = side.file(&format!("{part}.link.log"));
        let usage_path = side.file(&format!("{part}.link.time"));
        let tmp = side.file("tmp");
        let env = self.env(&tmp)?;
        let out_so = tmp.join(format!("{part}.check.so"));
        let mut cmd = env.command(&self.tools.time);
        cmd.arg("-v")
            .arg("-o")
            .arg(&usage_path)
            .arg(&self.tools.cxx)
            .arg("-shared")
            .arg("-Wl,--no-undefined")
            .arg("-Wl,--whole-archive")
            .arg(layout.build.join(&spec.archive))
            .arg("-Wl,--no-whole-archive");
        if !spec.dep_archives.is_empty() {
            cmd.arg("-Wl,--start-group");
            for dep in &spec.dep_archives {
                cmd.arg(layout.build.join(dep));
            }
            cmd.arg("-Wl,--end-group");
        }
        cmd.args(&spec.external_libs).arg("-o").arg(&out_so).current_dir(&layout.build);
        let start = Instant::now();
        let status = run_to_log(&mut cmd, "cxx link", &log)?;
        let wall_ns = elapsed_ns(start);
        let _ = fs::remove_file(&out_so);
        let link_usage = parse_time_v(&fs::read_to_string(&usage_path).unwrap_or_default());
        built.measured.wall_ns = built.measured.wall_ns.saturating_add(wall_ns);
        if let Some(cpu) = link_usage.cpu_s {
            built.measured.usage.cpu_s = Some(built.measured.usage.cpu_s.unwrap_or(0.0) + cpu);
        }
        if let Some(rss) = link_usage.max_rss_kb {
            built.measured.usage.max_rss_kb =
                Some(built.measured.usage.max_rss_kb.map_or(rss, |cur| cur.max(rss)));
        }
        if !status.success() {
            let text = fs::read_to_string(&log)
                .map_err(|e| format!("cannot read {}: {e}", log.display()))?;
            let mut first_error = None;
            let mut undefined_symbols = Vec::new();
            for line in text.lines() {
                if first_error.is_none() && (is_linker_error_line(line) || line.contains("error:"))
                {
                    first_error = Some(line.trim().to_owned());
                }
                if let Some(sym) = extract_undefined_symbol(line)
                    && !undefined_symbols.contains(&sym)
                {
                    undefined_symbols.push(sym);
                }
            }
            if first_error.is_none() {
                first_error =
                    text.lines().find(|l| !l.trim().is_empty()).map(|l| l.trim().to_owned());
            }
            built.ok = false;
            built.failures.push((
                BuildFailure {
                    target: spec.archive.clone(),
                    first_error,
                    is_link: true,
                    undefined_symbols,
                },
                None,
            ));
        }
        Ok(wall_ns)
    }

    /// Runs `target`'s `binary` once with a JSON report, measured; `n`
    /// numbers the run.
    pub(crate) fn run_tests(
        &self,
        side: &Side,
        target: &str,
        binary: &Path,
        n: usize,
    ) -> Result<TestRun, String> {
        let part = format!("{}.run{n}", file_part(target));
        let report = side.file(&format!("{part}.json"));
        let usage = side.file(&format!("{part}.time"));
        let _ = fs::remove_file(&report);
        let home = side.file("tmp").join(format!("{part}-home"));
        let tmp = side.file("tmp").join(format!("{part}-tmp"));
        for d in [&home, &tmp] {
            fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
        }
        let dir = binary.parent().unwrap_or(binary);
        let mut cmd = Command::new(&self.tools.time);
        cmd.env_clear()
            .env("PATH", &self.path)
            .env("TMPDIR", &tmp)
            .env("HOME", &home)
            .arg("-v")
            .arg("-o")
            .arg(&usage)
            .arg(binary)
            .arg(format!("--gtest_output=json:{}", report.display()))
            .arg("--gtest_color=no")
            .current_dir(dir);
        let start = Instant::now();
        let ran = run_measured(cmd, Some(self.test_timeout));
        let wall_ns = elapsed_ns(start);
        let usage = parse_time_v(&fs::read_to_string(&usage).unwrap_or_default());
        let measured = Measured { wall_ns, usage };
        let log = side.file(&format!("{part}.log"));
        let (exit, timed_out, stdout) = match ran {
            Ok(f) => {
                let mut text = f.stdout;
                text.extend_from_slice(&f.stderr);
                (f.status.code(), false, text)
            }
            Err(Bounded::TimedOut { .. }) => (None, true, Vec::new()),
            Err(Bounded::Spawn(e)) => return Err(format!("cannot run {}: {e}", binary.display())),
        };
        fs::write(&log, &stdout).map_err(|e| format!("cannot write {}: {e}", log.display()))?;
        let tests = match fs::read(&report) {
            Ok(bytes) => Some(parse_gtest_json(&bytes)?),
            Err(_) => None,
        };
        let unfinished = unfinished_test(&String::from_utf8_lossy(&stdout));
        Ok(TestRun { exit, timed_out, measured, tests, unfinished })
    }
}

/// Removes a side's copy, build tree and scratch (the runs' homes and
/// temporary directories are in it); its logs stay. A side that was never
/// prepared has nothing to reap.
pub(crate) fn reap_side(chmod: &Path, side: &Side) -> Result<(), String> {
    if !side.dir.exists() {
        return Ok(());
    }
    let src = side.layout().src;
    if src.exists() {
        let log = side.file("chmod.log");
        let status = run_to_log(Command::new(chmod).arg("-R").arg("u+w").arg(&src), "chmod", &log)?;
        checked(status, "making the copy writable", &log)?;
    }
    for d in [src, side.layout().build, side.file("tmp")] {
        slip_run::remove_tree(&side.dir, &d)?;
    }
    Ok(())
}

/// The object files of a build's compilation database, mapped to their
/// sources relative to the side's source root.
fn object_sources(layout: &Layout) -> Result<BTreeMap<String, String>, String> {
    let db = read_json(&layout.database())?;
    let mut map = BTreeMap::new();
    for e in db.as_array().unwrap_or_default() {
        let (Some(output), Some(file)) =
            (e.get("output").and_then(Value::as_str), e.get("file").and_then(Value::as_str))
        else {
            continue;
        };
        if let Ok(rel) = root_relative(file, &layout.src, &layout.src) {
            map.insert(output.to_owned(), rel);
        }
    }
    Ok(map)
}

/// An object file's path: a compilation database's `output` is relative to
/// the build tree's root.
fn object_path(build: &Path, output: &str) -> PathBuf {
    build.join(output)
}

/// The units with no object file: every unit none of whose objects
/// `exists`, including a unit the compilation database does not list.
pub fn not_compiled(
    objects: &BTreeMap<String, String>,
    units: &BTreeSet<String>,
    exists: impl Fn(&str) -> bool,
) -> Vec<String> {
    let built: BTreeSet<&str> =
        objects.iter().filter(|(o, _)| exists(o)).map(|(_, u)| u.as_str()).collect();
    units.iter().filter(|u| !built.contains(u.as_str())).cloned().collect()
}

/// Whether a binary's baseline built and ran twice, each run with a report
/// of at least one test and within its time.
pub(crate) fn baseline_clean(built: &Built, runs: &[TestRun]) -> bool {
    built.ok
        && runs.len() == 2
        && runs.iter().all(|r| r.tests.as_ref().is_some_and(|t| !t.is_empty()) && !r.timed_out)
}

/// What the migration changed: the units its fold blocked, and whether its
/// final patch has any bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub blocked: u64,
    pub changed: bool,
}

impl Change {
    /// Reads a `corpus migrate` result and its kept final patch.
    pub fn of(mdoc: &Value, final_patch: Option<&Path>) -> Change {
        Change {
            blocked: mdoc.get("blocked_by_fold").and_then(Value::as_u64).unwrap_or(0),
            changed: final_patch.is_some_and(|p| fs::metadata(p).is_ok_and(|m| m.len() > 0)),
        }
    }

    /// A migration whose fold blocked units, or whose patch is empty (a plan
    /// refused for `pin_none` blocks nothing and writes nothing), leaves the
    /// sources the baseline's: there is no migrated side.
    pub fn migrated_anything(self) -> bool {
        self.blocked == 0 && self.changed
    }
}

/// Reaps both sides and the migration's kept work directory on every way
/// out of a run, unless the caller asked to keep them (`--keep`). Keeping is
/// that request, never a side effect of an error.
pub(crate) struct Reaper {
    pub(crate) chmod: PathBuf,
    pub(crate) sides: Vec<Side>,
    pub(crate) kept: Option<(PathBuf, PathBuf)>,
    pub(crate) keep: bool,
    pub(crate) done: bool,
}

impl Reaper {
    pub(crate) fn reap(&mut self) -> Result<(), String> {
        self.done = true;
        if self.keep {
            return Ok(());
        }
        let mut first = Ok(());
        for side in &self.sides {
            if let Err(e) = reap_side(&self.chmod, side) {
                first = first.and(Err(e));
            }
        }
        if let Some((dir, parent)) = self.kept.take()
            && dir.exists()
            && let Err(e) = slip_run::remove_tree(&parent, &dir)
        {
            first = first.and(Err(e));
        }
        first
    }
}

impl Drop for Reaper {
    fn drop(&mut self) {
        if !self.done
            && let Err(e) = self.reap()
        {
            eprintln!("xtask corpus target: {e}");
        }
    }
}

/// A unit of the migration's result: its source and its outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigratedUnit {
    pub main: String,
    pub outcome: String,
    pub cause: Option<String>,
    pub frozen: bool,
}

/// The units of a `corpus migrate` result file.
pub fn migrate_units(doc: &Value) -> Result<Vec<MigratedUnit>, String> {
    let units =
        doc.get("units").and_then(Value::as_array).ok_or("migration result has no units")?;
    units
        .iter()
        .map(|u| {
            let field = |k: &str| u.get(k).and_then(Value::as_str).map(str::to_owned);
            Ok(MigratedUnit {
                main: field("main").ok_or("a migration unit has no main")?,
                outcome: field("outcome").ok_or("a migration unit has no outcome")?,
                cause: field("cause"),
                frozen: u.get("frozen") == Some(&Value::Bool(true)),
            })
        })
        .collect()
}

pub(crate) fn failures_json(failures: &[(BuildFailure, Option<String>)]) -> Value {
    Value::Array(
        failures
            .iter()
            .map(|(f, unit)| {
                obj(vec![
                    ("target", Value::Str(f.target.clone())),
                    ("unit", unit.clone().map_or(Value::Null, Value::Str)),
                    ("is_link", Value::Bool(f.is_link)),
                    ("first_error", f.first_error.clone().map_or(Value::Null, Value::Str)),
                    (
                        "undefined_symbols",
                        Value::Array(f.undefined_symbols.iter().cloned().map(Value::Str).collect()),
                    ),
                ])
            })
            .collect(),
    )
}

pub(crate) fn built_json(b: &Built) -> Value {
    let compile_ok = b.ok || b.failures.iter().all(|(f, _)| f.is_link);
    obj(vec![
        ("ok", Value::Bool(b.ok)),
        ("compile_ok", Value::Bool(compile_ok)),
        ("link_ok", Value::Bool(b.ok)),
        ("measure", b.measured.json()),
        ("failures", failures_json(&b.failures)),
        ("not_compiled_count", u64_val(b.not_compiled.len() as u64)),
        ("not_compiled", Value::Array(b.not_compiled.iter().cloned().map(Value::Str).collect())),
    ])
}

/// With no migrated side: the baseline's flakes, and nothing compared.
pub fn baseline_only(
    first: &BTreeMap<String, TestOutcome>,
    second: &BTreeMap<String, TestOutcome>,
) -> Comparison {
    Comparison {
        flakes: compare(first, second, first).flakes,
        identical: Vec::new(),
        differ: Vec::new(),
    }
}

/// The `target run` options of `support-tests <args>`: the `support` row
/// with the old command's overrides. `from` and `to` must be the row's.
pub fn alias_options(repo: &Path, args: &[String]) -> Result<RunOptions, String> {
    let (_, o) = parse_args(args)?;
    let registry = targets::load(repo)?;
    let t = targets::find(&registry, TARGET)?;
    if (o.from.as_str(), o.to.as_str()) != (t.from.as_str(), t.to.as_str()) {
        return Err(format!(
            "`support-tests` runs the registry target `{TARGET}` ({} -> {}): for another \
             migration add a target to {}",
            t.from,
            t.to,
            targets::REGISTRY
        ));
    }
    Ok(RunOptions {
        target: TARGET.to_owned(),
        jobs: o.jobs,
        slip: o.slip,
        verify_timeout: o.verify_timeout.map(Duration::from_secs),
        keep: o.keep,
        test_timeout: Some(o.test_timeout),
        max_rounds: o.max_rounds,
        work: o.work,
        ..RunOptions::default()
    })
}

/// Entry point for `cargo xtask corpus support-tests`: `corpus target run
/// support`.
pub fn main(repo: &Path, args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let opts = match alias_options(repo, args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("xtask corpus support-tests: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    targets::run_main(repo, &opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn wp364_args() {
        let (c, o) = parse_args(&args("llvm --from llvm --to mason")).unwrap();
        assert_eq!(c, "llvm");
        assert_eq!((o.from.as_str(), o.to.as_str(), o.keep), ("llvm", "mason", false));
        assert_eq!(o.max_rounds, None);
        assert_eq!(o.test_timeout, DEFAULT_TEST_TIMEOUT);
        let (_, o) =
            parse_args(&args("llvm --from a --to b -j 4 --keep --test-timeout 60")).unwrap();
        assert_eq!((o.jobs, o.keep, o.test_timeout), (Some(4), true, Duration::from_mins(1)));
        for bad in [
            "zlib --from a --to b",
            "llvm --from a",
            "llvm --from a --to a",
            "llvm --from a --to b -j 0",
            "llvm --from a --to b --work relative",
            "llvm --from a --to b --keep --keep",
            "llvm --from a --to b --bogus",
        ] {
            assert!(parse_args(&args(bad)).is_err(), "{bad}");
        }
    }

    /// H-2: `support-tests` is `target run support`: the old flags map to
    /// the run's options, and another migration is refused.
    #[test]
    fn support_tests_is_an_alias_of_target_run_support() {
        let repo = crate::repo_root();
        let o = alias_options(
            &repo,
            &args("llvm --from llvm --to mason -j 4 --keep --test-timeout 60 --max-rounds 3"),
        )
        .unwrap();
        assert_eq!(o.target, "support");
        assert_eq!((o.jobs, o.keep, o.max_rounds), (Some(4), true, Some(3)));
        assert_eq!(o.test_timeout, Some(Duration::from_mins(1)));
        assert!(!o.no_tests && !o.plan_only);
        let e = alias_options(&repo, &args("llvm --from llvm --to acme")).unwrap_err();
        assert!(e.contains("registry target `support`"), "{e}");
    }

    /// H-2 review round 1 F5: without `--max-rounds` the alias leaves the
    /// row's `max_rounds` (here 6) alone; with it, the flag wins.
    #[test]
    fn the_alias_keeps_the_row_s_max_rounds_without_the_flag() {
        let dir =
            crate::case_scratch::Scratch::in_absolute_test_root_or_temp("h2-alias", "").unwrap();
        let repo = dir.path();
        fs::create_dir_all(repo.join("bench")).unwrap();
        fs::write(repo.join("bench/corpora.toml"), "[llvm]\nkiln = \"llvm\"\n").unwrap();
        fs::write(
            repo.join(targets::REGISTRY),
            "[support]\ncorpus = \"llvm\"\nfrom = \"llvm\"\nto = \"mason\"\n\
             tests = [\"SupportTests\"]\ntier = \"landing\"\nstate = \"met\"\nmax_rounds = 6\n",
        )
        .unwrap();
        let registry = targets::load(repo).unwrap();
        let t = targets::find(&registry, TARGET).unwrap();
        let o = alias_options(repo, &args("llvm --from llvm --to mason")).unwrap();
        assert_eq!(o.max_rounds, None);
        assert_eq!(targets::migrate_options(repo, t, &o).max_rounds, 6);
        let o = alias_options(repo, &args("llvm --from llvm --to mason --max-rounds 3")).unwrap();
        assert_eq!(targets::migrate_options(repo, t, &o).max_rounds, 3);
    }

    fn report(cases: &str) -> Vec<u8> {
        format!(r#"{{"tests": 3, "testsuites": [{{"name": "S", "testsuite": [{cases}]}}]}}"#)
            .into_bytes()
    }

    #[test]
    fn wp364_gtest_report_outcomes() {
        let bytes = report(
            r#"{"name": "ok", "status": "RUN", "result": "COMPLETED"},
               {"name": "bad", "status": "RUN", "result": "COMPLETED", "failures": [{"failure": "x"}]},
               {"name": "skip", "status": "RUN", "result": "SKIPPED"},
               {"name": "DISABLED_off", "status": "NOTRUN", "result": "SUPPRESSED"}"#,
        );
        let t = parse_gtest_json(&bytes).unwrap();
        assert_eq!(t["S.ok"], TestOutcome::Passed);
        assert_eq!(t["S.bad"], TestOutcome::Failed);
        assert_eq!(t["S.skip"], TestOutcome::Skipped);
        assert_eq!(t["S.DISABLED_off"], TestOutcome::NotRun);
        // A test listed twice, or with a status gtest does not write, is an error.
        let twice = report(
            r#"{"name": "a", "status": "RUN", "result": "COMPLETED"},
               {"name": "a", "status": "RUN", "result": "COMPLETED"}"#,
        );
        assert!(parse_gtest_json(&twice).unwrap_err().contains("listed twice"));
        let odd = report(r#"{"name": "a", "status": "RUN", "result": "WHAT"}"#);
        assert!(parse_gtest_json(&odd).is_err());
        assert!(parse_gtest_json(b"{}").is_err());
    }

    fn map(entries: &[(&str, TestOutcome)]) -> BTreeMap<String, TestOutcome> {
        entries.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
    }

    #[test]
    fn wp364_compare_is_per_test() {
        use TestOutcome::{Failed, Passed, Skipped};
        let a = map(&[
            ("t.same", Passed),
            ("t.flaky", Passed),
            ("t.fails", Failed),
            ("t.gone", Passed),
        ]);
        let b = map(&[
            ("t.same", Passed),
            ("t.flaky", Failed),
            ("t.fails", Failed),
            ("t.gone", Passed),
        ]);
        // The counts agree (two passes, one fail) but two tests changed, one
        // test vanished and one appeared.
        let m = map(&[
            ("t.same", Failed),
            ("t.flaky", Passed),
            ("t.fails", Passed),
            ("t.new", Skipped),
        ]);
        let c = compare(&a, &b, &m);
        assert_eq!(c.flakes, ["t.flaky"]);
        assert!(c.identical.is_empty());
        let differ: Vec<(&str, Option<TestOutcome>, Option<TestOutcome>)> =
            c.differ.iter().map(|d| (d.test.as_str(), d.baseline, d.migrated)).collect();
        assert_eq!(
            differ,
            [
                ("t.fails", Some(Failed), Some(Passed)),
                ("t.gone", Some(Passed), None),
                ("t.new", None, Some(Skipped)),
                ("t.same", Some(Passed), Some(Failed)),
            ]
        );
        // A test in one baseline run only is a flake, not a difference.
        let c = compare(&map(&[("x.y", Passed)]), &map(&[]), &map(&[("x.y", Passed)]));
        assert_eq!((c.flakes.len(), c.identical.len(), c.differ.len()), (1, 0, 0));
        // Identical runs.
        let c = compare(&a, &a, &a);
        assert_eq!((c.flakes.len(), c.identical.len(), c.differ.len()), (0, 4, 0));
    }

    #[test]
    fn wp364_reap_skips_an_unprepared_side() {
        // Never created: the side was not prepared.
        let side = Side { dir: PathBuf::from("wp364-never-prepared/migrated") };
        assert!(!side.dir.exists());
        assert_eq!(reap_side(Path::new("chmod"), &side), Ok(()));
    }

    fn scratch(label: &str) -> crate::case_scratch::Scratch {
        crate::case_scratch::Scratch::in_absolute_test_root_or_temp(label, "").unwrap()
    }

    fn ran(tests: Option<&[(&str, TestOutcome)]>, timed_out: bool) -> TestRun {
        TestRun { tests: tests.map(map), timed_out, ..TestRun::default() }
    }

    #[test]
    fn wp364_baseline_clean_needs_two_reported_runs() {
        use TestOutcome::Passed;
        let ok = Built { ok: true, ..Built::default() };
        let good = || ran(Some(&[("a.b", Passed)]), false);
        assert!(baseline_clean(&ok, &[good(), good()]));
        // A run that wrote no report (it crashed) is not clean, though it
        // did not time out.
        assert!(!baseline_clean(&ok, &[good(), ran(None, false)]));
        assert!(!baseline_clean(&ok, &[good(), ran(Some(&[("a.b", Passed)]), true)]));
        assert!(!baseline_clean(&ok, &[good()]));
        assert!(!baseline_clean(&Built::default(), &[good(), good()]));
        // H-2: a report of no test proves nothing.
        assert!(!baseline_clean(&ok, &[good(), ran(Some(&[]), false)]));
    }

    #[test]
    fn wp364_migrated_anything_needs_bytes_and_no_fold_block() {
        let dir = scratch("wp364-change");
        let empty = dir.path().join("empty.patch");
        let full = dir.path().join("final.patch");
        fs::write(&empty, "").unwrap();
        fs::write(&full, "--- a/x.cpp\n+++ b/x.cpp\n").unwrap();
        let doc = |text: &str| json::parse(text.as_bytes()).unwrap();
        // The plan was refused for pin_none: nothing blocked, nothing written.
        let pin_none = doc(r#"{"stop_reason": "pin_none", "blocked_by_fold": 0}"#);
        let change = Change::of(&pin_none, Some(&empty));
        assert_eq!(change, Change { blocked: 0, changed: false });
        assert!(!change.migrated_anything());
        assert!(!Change::of(&pin_none, None).migrated_anything());
        assert!(!Change::of(&pin_none, Some(&dir.path().join("absent.patch"))).migrated_anything());
        assert!(Change::of(&pin_none, Some(&full)).migrated_anything());
        // A fold error blocks units: their edits are not in the patch.
        let folded = doc(r#"{"stop_reason": "fold_error", "blocked_by_fold": 3}"#);
        assert_eq!(Change::of(&folded, Some(&full)), Change { blocked: 3, changed: true });
        assert!(!Change::of(&folded, Some(&full)).migrated_anything());
    }

    #[test]
    fn wp364_object_sources_maps_every_entry() {
        let dir = scratch("wp364-objects");
        let layout = Layout::new(dir.path(), "llvm");
        fs::create_dir_all(&layout.build).unwrap();
        let src = layout.src.display().to_string();
        let db = format!(
            r#"[
  {{"directory": "x", "file": "{src}/llvm/lib/Support/A.cpp", "output": "lib/Support/A.cpp.o"}},
  {{"directory": "x", "file": "{src}/llvm/unittests/Support/B.cpp", "output": "unittests/B.cpp.o"}},
  {{"directory": "x", "file": "/elsewhere/C.cpp", "output": "C.cpp.o"}}
]"#
        );
        fs::write(layout.database(), db).unwrap();
        let objects = object_sources(&layout).unwrap();
        let expected: BTreeMap<String, String> = [
            ("lib/Support/A.cpp.o", "llvm/lib/Support/A.cpp"),
            ("unittests/B.cpp.o", "llvm/unittests/Support/B.cpp"),
        ]
        .into_iter()
        .map(|(o, u)| (o.to_owned(), u.to_owned()))
        .collect();
        assert_eq!(objects, expected);
    }

    #[test]
    fn wp364_not_compiled_lists_units_without_objects() {
        let objects: BTreeMap<String, String> =
            [("a.o", "u/A.cpp"), ("b.o", "u/B.cpp"), ("b2.o", "u/B.cpp"), ("c.o", "u/C.cpp")]
                .into_iter()
                .map(|(o, u)| (o.to_owned(), u.to_owned()))
                .collect();
        let units: BTreeSet<String> =
            ["u/A.cpp", "u/B.cpp", "u/C.cpp", "u/D.cpp"].into_iter().map(str::to_owned).collect();
        // `make -k` skipped C (it depends on a failed target); D has no
        // database entry; B has one of its two objects.
        let built = ["a.o", "b2.o"];
        assert_eq!(
            not_compiled(&objects, &units, |o| built.contains(&o)),
            vec!["u/C.cpp".to_owned(), "u/D.cpp".to_owned()]
        );
        assert!(not_compiled(&objects, &units, |_| true) == vec!["u/D.cpp".to_owned()]);
        let b = Built { not_compiled: vec!["u/C.cpp".to_owned()], ..Built::default() };
        let j = built_json(&b);
        assert_eq!(j.get("not_compiled_count").and_then(Value::as_u64), Some(1));
        assert_eq!(j.get("not_compiled").and_then(Value::as_array).map(<[Value]>::len), Some(1));
    }

    /// The trees a prepared side holds, and the logs that outlive a reap.
    fn prepared(dir: &Path) -> (Side, Vec<PathBuf>, PathBuf) {
        let side = Side { dir: dir.to_owned() };
        let trees = vec![
            side.layout().src.join("llvm"),
            side.layout().build.join("lib"),
            side.file("tmp").join("SupportTests.run1-home"),
            side.file("tmp").join("SupportTests.run2-tmp"),
        ];
        for t in &trees {
            fs::create_dir_all(t).unwrap();
        }
        let log = side.file("SupportTests.build.log");
        fs::write(&log, "log").unwrap();
        (side, trees, log)
    }

    fn reaper(sides: Vec<Side>, kept: Option<(PathBuf, PathBuf)>, keep: bool) -> Reaper {
        Reaper { chmod: PathBuf::from("chmod"), sides, kept, keep, done: false }
    }

    #[test]
    fn wp364_an_error_reaps_unless_kept() {
        let dir = scratch("wp364-reaper");
        let migrate = dir.path().join("migrate");
        let work = migrate.join("tag");
        fs::create_dir_all(&work).unwrap();
        let (side, trees, log) = prepared(&dir.path().join("baseline"));
        // A run that returns an error after both were made.
        let failing = |keep: bool| -> Result<(), String> {
            let _reaper = reaper(vec![side.clone()], Some((work.clone(), migrate.clone())), keep);
            Err("the migration selected units outside the closure".to_owned())?;
            Ok(())
        };
        assert!(failing(true).is_err());
        assert!(trees.iter().all(|t| t.is_dir()) && work.is_dir());
        assert!(failing(false).is_err());
        assert!(trees.iter().all(|t| !t.exists()) && !work.exists());
        assert!(log.is_file());

        // A run that ends: reaping once is the whole job.
        let (side, trees, _) = prepared(&dir.path().join("again"));
        let mut r = reaper(vec![side], None, false);
        assert_eq!(r.reap(), Ok(()));
        assert!(r.done && trees.iter().all(|t| !t.exists()));
    }

    #[test]
    fn wp364_build_log_failures() {
        let log = "\
[  1%] Building CXX object lib/Support/CMakeFiles/LLVMSupport.dir/APInt.cpp.o
[  1%] Building CXX object lib/Support/CMakeFiles/LLVMSupport.dir/Bad.cpp.o
/src/llvm/lib/Support/Bad.cpp:10:3: error: use of undeclared identifier 'llvm'
   10 |   llvm::foo();
/src/llvm/lib/Support/Bad.cpp:12:3: error: second
make[2]: *** [lib/Support/CMakeFiles/LLVMSupport.dir/build.make:76: lib/Support/CMakeFiles/LLVMSupport.dir/Bad.cpp.o] Error 1
[ 90%] Linking CXX executable SupportTests
ld.lld: error: undefined symbol: mason::foo()
make[2]: *** [unittests/Support/CMakeFiles/SupportTests.dir/build.make:900: unittests/Support/SupportTests] Error 1
make[1]: *** [CMakeFiles/Makefile2:1234: unittests/Support/CMakeFiles/SupportTests.dir/all] Error 2
make: *** [Makefile:156: SupportTests] Error 2
";
        let f = parse_build_log(log);
        assert_eq!(
            f,
            [
                BuildFailure {
                    target: "lib/Support/CMakeFiles/LLVMSupport.dir/Bad.cpp.o".to_owned(),
                    first_error: Some(
                        "/src/llvm/lib/Support/Bad.cpp:10:3: error: use of undeclared identifier 'llvm'"
                            .to_owned()
                    ),
                    is_link: false,
                    undefined_symbols: Vec::new(),
                },
                BuildFailure {
                    target: "unittests/Support/SupportTests".to_owned(),
                    first_error: Some("ld.lld: error: undefined symbol: mason::foo()".to_owned()),
                    is_link: true,
                    undefined_symbols: vec!["mason::foo()".to_owned()],
                },
            ]
        );
        assert!(
            parse_build_log("[ 1%] Building CXX object a.o\n[100%] Built target X\n").is_empty()
        );
        // A recipe killed by a signal, with no `error:` line, is still a failure.
        let quiet = "[  5%] Building ARMTargetParserDef.inc...\n\
                     make[2]: *** [include/llvm/TargetParser/CMakeFiles/A.dir/build.make:7: \
                     include/llvm/TargetParser/ARMTargetParserDef.inc] Segmentation fault\n";
        assert_eq!(
            parse_build_log(quiet),
            [BuildFailure {
                target: "include/llvm/TargetParser/ARMTargetParserDef.inc".to_owned(),
                first_error: None,
                is_link: false,
                undefined_symbols: Vec::new(),
            }]
        );
    }

    #[test]
    fn wp364_unfinished_test() {
        let out = "[ RUN      ] A.b\n[       OK ] A.b (0 ms)\n[ RUN      ] A.c\n";
        assert_eq!(unfinished_test(out).as_deref(), Some("A.c"));
        assert_eq!(unfinished_test("[ RUN      ] A.b\n[  FAILED  ] A.b (1 ms)\n"), None);
    }

    #[test]
    fn wp364_time_v() {
        let u = parse_time_v(
            "\tUser time (seconds): 1.50\n\tSystem time (seconds): 0.25\n\
             \tMaximum resident set size (kbytes): 123456\n",
        );
        assert_eq!(u, Usage { max_rss_kb: Some(123_456), cpu_s: Some(1.75) });
        assert_eq!(parse_time_v(""), Usage::default());
    }

    #[test]
    fn wp524_run_to_log_keeps_build_env_hermetic() {
        let env_bin = Path::new("/usr/bin/env");
        if !env_bin.is_file() {
            return;
        }
        let dir = scratch("wp524-run-to-log-env");
        let tmp = dir.path().join("tmp");
        fs::create_dir_all(&tmp).unwrap();
        let jobs = Jobserver::of_caller(None).unwrap();
        let build_env = BuildEnv::new(std::ffi::OsStr::new("/usr/bin:/bin"), &tmp, &jobs).unwrap();
        let mut cmd = build_env.command(env_bin);
        let log = dir.path().join("env.log");
        let status = run_to_log(&mut cmd, "env", &log).unwrap();
        assert!(status.success(), "env failed: {status}");
        let mut actual: Vec<String> =
            fs::read_to_string(&log).unwrap().lines().map(str::to_owned).collect();
        actual.sort();
        let mut expected: Vec<String> = build_env
            .vars()
            .iter()
            .map(|(k, v)| format!("{}={}", k.to_string_lossy(), v.to_string_lossy()))
            .collect();
        expected.sort();
        assert!(
            actual == expected,
            "run_to_log dropped env_clear(): child saw {} variable(s), expected {} (names: {:?})",
            actual.len(),
            expected.len(),
            actual.iter().map(|l| l.split('=').next().unwrap_or("")).collect::<Vec<_>>()
        );
    }
}
