//! `cargo xtask corpus support-tests` (`docs/wp/WP-364.md`): a second witness
//! beside `slip verify`. It builds LLVM's `SupportTests` gtest binary from
//! the pristine corpus sources and from the sources the curve's migration
//! pipeline (`corpus migrate`, `spec/harness.md` §6.6) rewrites, runs both,
//! and compares the outcome of every test.
//!
//! ```text
//! cargo xtask corpus support-tests llvm --from <ns> --to <ns> [--work <dir>]
//!         [--slip <path>] [-j <n>] [--max-rounds <n>] [--verify-timeout <seconds>]
//!         [--test-timeout <seconds>] [--keep]
//! ```
//!
//! 1. **Baseline.** A copy of the corpus sources (never the corpus tree
//!    itself) is made read-only, configured as the corpus row says, and
//!    `make -k SupportTests` builds the binary, which runs twice with
//!    `--gtest_output=json`. A test whose outcome differs between the two
//!    runs is a flake: listed, and left out of the comparison.
//! 2. **Migrated.** The link closure is read from the `CMake` file API: every
//!    target `SupportTests` depends on, and every source they compile. The
//!    migration runs over exactly those translation units (`--only` with
//!    each one's path), through the curve's own pipeline, into a result file
//!    of its own and with no history line. Its `final.patch` is applied to a
//!    fresh copy, which is built and run once.
//! 3. **Compare.** Per test, not per exit code or count: a test present on
//!    one side only is a difference.
//!
//! The builds use the `Unix Makefiles` generator of `CMake` and no `-j`: GNU make
//! takes its jobs from the caller's `MAKEFLAGS` jobserver FIFO
//! (`spec/harness.md` §5), so the builds share the host's pool.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use slip_model::json::{self, Value};

use crate::corpus::build_env::{BuildEnv, Jobserver};
use crate::corpus::migrate::{self, Record};
use crate::corpus::{self, Corpus, Layout, find_tool, rows};
use crate::slip_run;
use crate::transform::run::{Bounded, run_measured};

pub const USAGE: &str = "\
usage: cargo xtask corpus support-tests llvm --from <ns> --to <ns> [--work <dir>]
               [--slip <path>] [-j <n>] [--max-rounds <n>] [--verify-timeout <seconds>]
               [--test-timeout <seconds>] [--keep]";

/// The gtest binary built and compared.
pub const TARGET: &str = "SupportTests";

/// The corpus that has [`TARGET`].
pub const CORPUS: &str = "llvm";

/// What the migration owns: the curve's `src/llvm`, and LLVM's copy of
/// googletest, whose LLVM-written printers (`gtest/internal/custom/`) and
/// test main name the migrated namespace. Both are in the link closure.
pub const OWNED: [&str; 2] = ["src/llvm", "src/third-party/unittest"];

/// The curve's own selection: its translation units are reported apart
/// from the extra ones the closure adds.
pub const CURVE_ONLY: &str = "llvm/lib/Support/";

/// Closure units kept out of the migration, each with its reason. Such a
/// unit builds from unmigrated sources against the migrated headers: a
/// dependency that never migrates. Every entry names the condition that
/// removes it.
pub const EXCLUDED: [(&str, &str); 1] = [(
    "third-party/unittest/googletest/src/gtest-all.cc",
    "Kiln records no ROUTES_COMPLETE for an explicit function template \
     specialization used as a value (`Delete<TestEventListener>` in gtest.cc; \
     probe branch probes/wp364-gtest-routes), and that observer error refuses \
     the whole plan; drop this exclusion when the Kiln record lands",
)];

/// Splits the closure's units into the migration's selection and the
/// [`EXCLUDED`] ones (with their reasons).
pub fn select<'a>(
    units: impl IntoIterator<Item = &'a String>,
) -> (Vec<&'a String>, Vec<(&'a String, &'static str)>) {
    let mut selected = Vec::new();
    let mut excluded = Vec::new();
    for u in units {
        match EXCLUDED.iter().find(|(e, _)| *e == u.as_str()) {
            Some((_, why)) => excluded.push((u, *why)),
            None => selected.push(u),
        }
    }
    (selected, excluded)
}

const DEFAULT_TEST_TIMEOUT: Duration = Duration::from_mins(30);

/// Parsed options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub from: String,
    pub to: String,
    pub work: Option<PathBuf>,
    pub slip: Option<PathBuf>,
    pub jobs: Option<usize>,
    pub max_rounds: u64,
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
        return Err(format!("only `{CORPUS}` has a `{TARGET}` target, not `{corpus}`"));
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
            max_rounds: max_rounds.unwrap_or(migrate::DEFAULT_MAX_ROUNDS),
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
}

fn outcome_name(o: Option<TestOutcome>) -> &'static str {
    o.map_or("absent", TestOutcome::name)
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
// The link closure, from CMake's file API (codemodel-v2)

/// One target of the codemodel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TargetInfo {
    pub name: String,
    /// The ids of the targets it depends on (link and build order).
    pub dependencies: Vec<String>,
    /// The sources it compiles, as the codemodel spells them (relative to
    /// the top source directory, or absolute).
    pub compiled: Vec<String>,
    /// Its artifacts, relative to the build directory.
    pub artifacts: Vec<String>,
}

/// Reads one target object of the codemodel (`target-*.json`).
pub fn parse_target(doc: &Value) -> Result<TargetInfo, String> {
    let name = doc.get("name").and_then(Value::as_str).ok_or("codemodel target has no name")?;
    let ids = |key: &str, field: &str| -> Vec<String> {
        doc.get(key)
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(|d| d.get(field).and_then(Value::as_str).map(str::to_owned))
            .collect()
    };
    let compiled = doc
        .get("sources")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter(|s| s.get("compileGroupIndex").is_some())
        .filter_map(|s| s.get("path").and_then(Value::as_str).map(str::to_owned))
        .collect();
    Ok(TargetInfo {
        name: name.to_owned(),
        dependencies: ids("dependencies", "id"),
        compiled,
        artifacts: ids("artifacts", "path"),
    })
}

/// The link closure of the target named `root`: every target it depends
/// on, transitively, by id, with itself.
pub fn closure<'a>(
    targets: &'a BTreeMap<String, TargetInfo>,
    root: &str,
) -> Result<Vec<&'a TargetInfo>, String> {
    let start = targets
        .iter()
        .find(|(_, t)| t.name == root)
        .map(|(id, _)| id.clone())
        .ok_or_else(|| format!("the build has no target `{root}`"))?;
    let mut seen = BTreeSet::new();
    let mut stack = vec![start];
    while let Some(id) = stack.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let t = targets.get(&id).ok_or_else(|| format!("codemodel: unknown target id `{id}`"))?;
        stack.extend(t.dependencies.iter().cloned());
    }
    Ok(seen.iter().map(|id| &targets[id]).collect())
}

/// `path` (as the codemodel spells it, relative to `source_dir` or
/// absolute) relative to `root`, with `/` separators; `Err` if it lies
/// outside `root` or is not plain.
pub fn root_relative(path: &str, source_dir: &Path, root: &Path) -> Result<String, String> {
    let full = source_dir.join(path);
    let mut parts: Vec<&std::ffi::OsStr> = Vec::new();
    for c in full.components() {
        match c {
            Component::RootDir => parts.clear(),
            Component::Normal(p) => parts.push(p),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Prefix(_) => return Err(format!("{path}: not a Unix path")),
        }
    }
    let plain: PathBuf = std::iter::once(Component::RootDir.as_os_str()).chain(parts).collect();
    let rel = plain
        .strip_prefix(root)
        .map_err(|_| format!("{} is outside {}", plain.display(), root.display()))?;
    rel.to_str().map(str::to_owned).ok_or_else(|| format!("{}: not UTF-8", rel.display()))
}

/// What the file API says about one build tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closure {
    /// The targets of the closure, sorted.
    pub targets: Vec<String>,
    /// Every source they compile, relative to the source root.
    pub units: BTreeSet<String>,
    /// [`TARGET`]'s binary.
    pub binary: PathBuf,
}

const FILE_API_QUERY: &str = ".cmake/api/v1/query/codemodel-v2";
const FILE_API_REPLY: &str = ".cmake/api/v1/reply";

fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    json::parse(&bytes).map_err(|e| format!("{}: invalid JSON: {e}", path.display()))
}

/// Reads the closure of [`TARGET`] from the file API reply in `build`.
fn read_closure(build: &Path, source_dir: &Path, root: &Path) -> Result<Closure, String> {
    let reply = build.join(FILE_API_REPLY);
    let mut index = None;
    for entry in
        fs::read_dir(&reply).map_err(|e| format!("cannot read {}: {e}", reply.display()))?
    {
        let name = entry.map_err(|e| format!("{}: {e}", reply.display()))?.file_name();
        let name = name.to_string_lossy().into_owned();
        if name.starts_with("index-")
            && Path::new(&name).extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            index = index.max(Some(name));
        }
    }
    let index = index.ok_or_else(|| format!("{} has no index file", reply.display()))?;
    let index = read_json(&reply.join(index))?;
    let codemodel = index
        .get("reply")
        .and_then(|r| r.get("codemodel-v2"))
        .and_then(|c| c.get("jsonFile"))
        .and_then(Value::as_str)
        .ok_or("file API index has no codemodel-v2 reply")?;
    let codemodel = read_json(&reply.join(codemodel))?;
    let listed = codemodel
        .get("configurations")
        .and_then(Value::as_array)
        .and_then(<[Value]>::first)
        .and_then(|c| c.get("targets"))
        .and_then(Value::as_array)
        .ok_or("codemodel has no configuration with targets")?;
    let mut targets = BTreeMap::new();
    for t in listed {
        let (Some(id), Some(file)) =
            (t.get("id").and_then(Value::as_str), t.get("jsonFile").and_then(Value::as_str))
        else {
            return Err("codemodel target without id or jsonFile".to_owned());
        };
        targets.insert(id.to_owned(), parse_target(&read_json(&reply.join(file))?)?);
    }
    let members = closure(&targets, TARGET)?;
    let mut units = BTreeSet::new();
    for t in &members {
        for s in &t.compiled {
            units.insert(root_relative(s, source_dir, root)?);
        }
    }
    let binary = members
        .iter()
        .find(|t| t.name == TARGET)
        .and_then(|t| t.artifacts.first())
        .map(|a| build.join(a))
        .ok_or_else(|| format!("codemodel: `{TARGET}` has no artifact"))?;
    let mut names: Vec<String> = members.iter().map(|t| t.name.clone()).collect();
    names.sort();
    Ok(Closure { targets: names, units, binary })
}

// ---------------------------------------------------------------------------
// Build logs and `time -v`

/// A target `make -k` could not build, with the first error line of its
/// recipe's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildFailure {
    /// The make target (an object file, a generated file, an artifact),
    /// relative to the build directory.
    pub target: String,
    pub first_error: Option<String>,
}

/// The name a recipe's progress line (`[ 12%] Building CXX object x.o`,
/// `[ 40%] Linking CXX executable SupportTests`, `[  3%] Building foo.inc...`)
/// announces.
fn progress_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('[')?;
    let (pct, rest) = rest.split_once("%] ")?;
    if !pct.trim().bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let last = rest.split_whitespace().last()?;
    Some(last.trim_end_matches("..."))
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
    let mut first_error: BTreeMap<&str, Option<&str>> = BTreeMap::new();
    let mut current: Option<&str> = None;
    let mut failed: Vec<&str> = Vec::new();
    for line in log.lines() {
        if let Some(name) = progress_name(line) {
            current = Some(name);
            first_error.entry(name).or_insert(None);
        } else if let Some(t) = make_error_target(line) {
            failed.push(t);
        } else if line.contains("error:")
            && let Some(name) = current
        {
            first_error.entry(name).or_insert(None).get_or_insert(line.trim());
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
        let error = first_error.get(t).copied().flatten().or_else(|| {
            first_error
                .iter()
                .find(|(name, _)| t.ends_with(&format!("/{name}")))
                .and_then(|(_, e)| *e)
        });
        out.push(BuildFailure { target: t.to_owned(), first_error: error.map(str::to_owned) });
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
// The run

/// The tools a run needs, resolved on `PATH`.
#[derive(Debug)]
struct Tools {
    cmake: PathBuf,
    make: PathBuf,
    patch: PathBuf,
    cp: PathBuf,
    chmod: PathBuf,
    time: PathBuf,
    cc: PathBuf,
    cxx: PathBuf,
}

impl Tools {
    fn find(c: &Corpus, path: Option<&std::ffi::OsStr>) -> Result<Self, String> {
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

/// One side's directory: `<work>/<side>/{src,build}` and its logs.
#[derive(Debug, Clone)]
struct Side {
    name: &'static str,
    dir: PathBuf,
}

impl Side {
    fn layout(&self) -> Layout {
        Layout { dir: self.dir.clone(), src: self.dir.join("src"), build: self.dir.join("build") }
    }
    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

/// A measured step.
#[derive(Debug, Clone, Default)]
struct Measured {
    wall_ns: u64,
    usage: Usage,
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

/// A build of [`TARGET`].
#[derive(Debug, Clone, Default)]
struct Built {
    ok: bool,
    measured: Measured,
    /// Each failed recipe, with the translation unit of an object file.
    failures: Vec<(BuildFailure, Option<String>)>,
    /// The closure's units with no object file after the build: `make -k`
    /// skips every target that depends on a failed one, so these were not
    /// compiled (or failed), not compiled cleanly.
    not_compiled: Vec<String>,
}

/// One run of the binary.
#[derive(Debug, Clone, Default)]
struct TestRun {
    exit: Option<i32>,
    timed_out: bool,
    measured: Measured,
    /// `None` when the binary wrote no report (it crashed or timed out).
    tests: Option<BTreeMap<String, TestOutcome>>,
    /// The last test the binary started and did not finish, from its output.
    unfinished: Option<String>,
}

impl TestRun {
    fn json(&self) -> Value {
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
struct Lines<'a, 'w> {
    out: &'a Mutex<&'w mut (dyn Write + Send)>,
    buf: Vec<u8>,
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

fn say(out: &mut dyn Write, line: &str) {
    let _ = writeln!(out, "support-tests: {line}");
}

fn obj(entries: Vec<(&str, Value)>) -> Value {
    Value::Object(entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn u64_val(v: u64) -> Value {
    Value::Int(i128::from(v))
}

fn secs(ns: u64) -> f64 {
    Duration::from_nanos(ns).as_secs_f64()
}

fn elapsed_ns(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Runs `cmd` with its output to `log`; returns its status.
fn run_to_log(
    cmd: &mut Command,
    what: &str,
    log: &Path,
) -> Result<std::process::ExitStatus, String> {
    let file =
        fs::File::create(log).map_err(|e| format!("cannot create {}: {e}", log.display()))?;
    let err = file.try_clone().map_err(|e| format!("cannot open {}: {e}", log.display()))?;
    cmd.stdin(Stdio::null())
        .stdout(file)
        .stderr(err)
        .status()
        .map_err(|e| format!("cannot run {what}: {e}"))
}

fn checked(status: std::process::ExitStatus, what: &str, log: &Path) -> Result<(), String> {
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what} failed ({status}); the log is {}", log.display()))
    }
}

/// Everything a run shares.
struct Run<'a> {
    corpus: &'a Corpus,
    /// The corpus's own files: read, never written.
    shared: Layout,
    tools: Tools,
    jobs: Jobserver,
    path: OsString,
    work: PathBuf,
    test_timeout: Duration,
}

impl Run<'_> {
    fn env(&self, tmp: &Path) -> Result<BuildEnv, String> {
        fs::create_dir_all(tmp).map_err(|e| format!("cannot create {}: {e}", tmp.display()))?;
        BuildEnv::new(&self.path, tmp, &self.jobs)
    }

    /// A fresh copy of the corpus sources (every top-level entry but
    /// `.git`) with `patch` applied, then made read-only.
    fn prepare(&self, side: &Side, patch: Option<&Path>) -> Result<(), String> {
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
        checked(status, "copying the corpus sources", &log)?;
        if let Some(patch) = patch {
            let log = side.file("patch.log");
            let status = run_to_log(
                Command::new(&self.tools.patch)
                    .args(["-p0", "--forward", "--batch", "--no-backup-if-mismatch", "-d"])
                    .arg(&src)
                    .arg("-i")
                    .arg(patch),
                "patch",
                &log,
            )?;
            checked(status, "applying the migration's final.patch", &log)?;
        }
        let log = side.file("chmod.log");
        let status = run_to_log(
            Command::new(&self.tools.chmod).arg("-R").arg("a-w").arg(&src),
            "chmod",
            &log,
        )?;
        checked(status, "making the copy read-only", &log)
    }

    /// Configures `side` as the corpus row says, with a file API query, and
    /// reads [`TARGET`]'s closure.
    fn configure(&self, side: &Side) -> Result<Closure, String> {
        let layout = side.layout();
        let query = layout.build.join(FILE_API_QUERY);
        if let Some(parent) = query.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        fs::write(&query, b"").map_err(|e| format!("cannot write {}: {e}", query.display()))?;
        let args = corpus::cmake_args(self.corpus, &layout, &self.tools.cc, &self.tools.cxx);
        let log = side.file("configure.log");
        let env = self.env(&side.file("tmp"))?;
        let status = run_to_log(
            env.command(&self.tools.cmake).args(&args).current_dir(&layout.build),
            "cmake",
            &log,
        )?;
        checked(status, "cmake", &log)?;
        read_closure(&layout.build, &layout.source_dir(self.corpus), &layout.src)
    }

    /// `make -k --output-sync=target SupportTests`, measured.
    fn build(&self, side: &Side, units: &BTreeSet<String>) -> Result<Built, String> {
        let layout = side.layout();
        let log = side.file("build.log");
        let usage = side.file("build.time");
        let env = self.env(&side.file("tmp"))?;
        let start = Instant::now();
        // No `-j`: make takes its jobs from the MAKEFLAGS jobserver FIFO.
        let status = run_to_log(
            env.command(&self.tools.time)
                .arg("-v")
                .arg("-o")
                .arg(&usage)
                .arg(&self.tools.make)
                .args(["-k", "--output-sync=target", TARGET])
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
            failures.push(BuildFailure { target: TARGET.to_owned(), first_error: last });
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

    /// Runs `binary` once with a JSON report, measured.
    fn run_tests(&self, side: &Side, binary: &Path, n: usize) -> Result<TestRun, String> {
        let report = side.file(&format!("run{n}.json"));
        let usage = side.file(&format!("run{n}.time"));
        let _ = fs::remove_file(&report);
        let home = side.file(&format!("run{n}-home"));
        let tmp = side.file(&format!("run{n}-tmp"));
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
        let log = side.file(&format!("run{n}.log"));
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

/// Removes a side's copy, build tree and run directories (its logs stay).
/// A side that was never prepared (no migrated side) has nothing to reap.
fn reap_side(chmod: &Path, side: &Side) -> Result<(), String> {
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
    for n in 1..=2 {
        for d in [side.file(&format!("run{n}-home")), side.file(&format!("run{n}-tmp"))] {
            slip_run::remove_tree(&side.dir, &d)?;
        }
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

/// Whether the baseline built and ran twice, each run with a report and
/// within its time.
fn baseline_clean(built: &Built, runs: &[TestRun]) -> bool {
    built.ok && runs.len() == 2 && runs.iter().all(|r| r.tests.is_some() && !r.timed_out)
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
struct Reaper {
    chmod: PathBuf,
    sides: Vec<Side>,
    kept: Option<(PathBuf, PathBuf)>,
    keep: bool,
    done: bool,
}

impl Reaper {
    fn reap(&mut self) -> Result<(), String> {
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
            eprintln!("xtask corpus support-tests: {e}");
        }
    }
}

/// A unit of the migration's result: its source and its outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigratedUnit {
    pub main: String,
    pub outcome: String,
    pub cause: Option<String>,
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
            })
        })
        .collect()
}

/// Outcome totals of `units`, by outcome name.
fn totals(units: &[&MigratedUnit]) -> Value {
    let mut by: BTreeMap<&str, u64> = BTreeMap::new();
    for u in units {
        *by.entry(u.outcome.as_str()).or_default() += 1;
    }
    let mut entries = vec![("total".to_owned(), u64_val(units.len() as u64))];
    entries.extend(by.into_iter().map(|(k, v)| (k.to_owned(), u64_val(v))));
    Value::Object(entries)
}

/// Entry point for `cargo xtask corpus support-tests`.
pub fn main(repo: &Path, args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let (name, opts) = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("xtask corpus support-tests: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let env = migrate::Env {
        corpus_dir: std::env::var_os("SLIP_CORPUS_DIR"),
        target_dir: std::env::var_os("CARGO_TARGET_DIR"),
        path: std::env::var_os("PATH"),
        probe_cache: None,
    };
    let jobs = match Jobserver::of_caller(std::env::var_os("MAKEFLAGS").as_deref()) {
        Ok(j) => j,
        Err(e) => {
            eprintln!("xtask corpus support-tests: {e}");
            return ExitCode::from(2);
        }
    };
    let mut stdout = std::io::stdout();
    match run(repo, &name, &opts, &env, jobs, &mut stdout) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("xtask corpus support-tests: {e}");
            ExitCode::from(2)
        }
    }
}

/// The result file of the support-tests run.
pub fn result_path(repo: &Path, corpus: &str, from: &str, to: &str) -> PathBuf {
    repo.join("bench").join("results").join(format!(
        "{corpus}.support-tests.{}-{}.json",
        migrate::ns_slug(from),
        migrate::ns_slug(to)
    ))
}

/// The result file of the support-tests run's migration (never the curve's).
pub fn migrate_result_path(repo: &Path, corpus: &str, from: &str, to: &str) -> PathBuf {
    repo.join("bench").join("results").join(format!(
        "{corpus}.support-tests.migrate.{}-{}.json",
        migrate::ns_slug(from),
        migrate::ns_slug(to)
    ))
}

/// The baseline: build, then two runs.
fn baseline(
    run: &Run<'_>,
    side: &Side,
    closure: &Closure,
    out: &mut dyn Write,
) -> Result<(Built, Vec<TestRun>), String> {
    let binary = &closure.binary;
    say(out, &format!("baseline: building {TARGET} (log {})", side.file("build.log").display()));
    let built = run.build(side, &closure.units)?;
    say(
        out,
        &format!(
            "baseline: build {} in {:.0}s",
            if built.ok { "ok" } else { "FAILED" },
            secs(built.measured.wall_ns)
        ),
    );
    if !built.ok {
        return Ok((built, Vec::new()));
    }
    let mut runs = Vec::new();
    for n in 1..=2 {
        let r = run.run_tests(side, binary, n)?;
        say(
            out,
            &format!(
                "baseline: run {n}: exit {:?}, {} tests in {:.0}s",
                r.exit,
                r.tests.as_ref().map_or(0, BTreeMap::len),
                secs(r.measured.wall_ns)
            ),
        );
        runs.push(r);
    }
    Ok((built, runs))
}

fn failures_json(failures: &[(BuildFailure, Option<String>)]) -> Value {
    Value::Array(
        failures
            .iter()
            .map(|(f, unit)| {
                obj(vec![
                    ("target", Value::Str(f.target.clone())),
                    ("unit", unit.clone().map_or(Value::Null, Value::Str)),
                    ("first_error", f.first_error.clone().map_or(Value::Null, Value::Str)),
                ])
            })
            .collect(),
    )
}

fn built_json(b: &Built) -> Value {
    obj(vec![
        ("ok", Value::Bool(b.ok)),
        ("measure", b.measured.json()),
        ("failures", failures_json(&b.failures)),
        ("not_compiled_count", u64_val(b.not_compiled.len() as u64)),
        ("not_compiled", Value::Array(b.not_compiled.iter().cloned().map(Value::Str).collect())),
    ])
}

/// The run's status: `baseline_failed`, `not_migrated` (the migration
/// changed nothing, so nothing was compared), `same` (the migrated binary
/// built and ran, and every non-flaky test kept its outcome) or `differ`.
pub fn run_status(
    baseline_clean: bool,
    migrated_anything: bool,
    c: &Comparison,
    failures: &[(String, Option<String>)],
    migrated_ran: bool,
) -> &'static str {
    if !baseline_clean {
        "baseline_failed"
    } else if !migrated_anything {
        "not_migrated"
    } else if c.differ.is_empty() && failures.is_empty() && migrated_ran {
        "same"
    } else {
        "differ"
    }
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

/// The summary line of a migration that changed nothing: no test is
/// compared, so none is identical and none differs.
pub fn not_migrated_line(
    tests: usize,
    c: &Comparison,
    plan_state: &str,
    stop_reason: &str,
) -> String {
    format!(
        "tests {tests}, not compared: the migration changed nothing (plan {plan_state}, \
         stop {stop_reason}), flakes {}{}",
        c.flakes.len(),
        if c.flakes.is_empty() { String::new() } else { format!(" ({})", c.flakes.join(", ")) },
    )
}

/// The one summary line.
pub fn summary_line(
    c: &Comparison,
    failures: &[(String, Option<String>)],
    not_compiled: &[String],
    migrated_ran: bool,
) -> String {
    use std::fmt::Write as _;
    const SHOWN: usize = 20;
    let list = |names: &[String]| {
        let mut s = names.iter().take(SHOWN).cloned().collect::<Vec<_>>().join(", ");
        if names.len() > SHOWN {
            let _ = write!(s, ", and {} more in the result file", names.len() - SHOWN);
        }
        s
    };
    let differ: Vec<String> = c
        .differ
        .iter()
        .map(|d| format!("{} {}->{}", d.test, outcome_name(d.baseline), outcome_name(d.migrated)))
        .collect();
    let broken: Vec<String> = failures
        .iter()
        .map(|(unit, error)| format!("{unit}: {}", error.as_deref().unwrap_or("(no error line)")))
        .collect();
    format!(
        "tests {}, identical {}, differ {}{}, build failures {}{}, not compiled {}{}, flakes {}{}{}",
        c.identical.len() + c.differ.len(),
        c.identical.len(),
        c.differ.len(),
        if differ.is_empty() { String::new() } else { format!(" ({})", list(&differ)) },
        broken.len(),
        if broken.is_empty() { String::new() } else { format!(" ({})", list(&broken)) },
        not_compiled.len(),
        if not_compiled.is_empty() { String::new() } else { format!(" ({})", list(not_compiled)) },
        c.flakes.len(),
        if c.flakes.is_empty() { String::new() } else { format!(" ({})", list(&c.flakes)) },
        if migrated_ran { "" } else { "; the migrated binary did not run" },
    )
}

/// Runs the whole witness. `Ok(true)`: the migrated binary built and every
/// non-flaky test has its baseline outcome.
#[allow(clippy::too_many_lines)]
pub fn run(
    repo: &Path,
    name: &str,
    opts: &Options,
    env: &migrate::Env,
    jobs: Jobserver,
    out: &mut (dyn Write + Send),
) -> Result<bool, String> {
    let total = Instant::now();
    let corpora = rows::load(repo)?;
    let c = rows::find(&corpora, name)?;
    let root = corpus::corpus_root(repo, env.corpus_dir.as_deref())?;
    let shared = Layout::new(&root, &c.name);
    if !shared.src.is_dir() || !shared.database().is_file() {
        return Err(format!(
            "{} is not fetched and configured: run `cargo xtask corpus configure {}`",
            shared.dir.display(),
            c.name
        ));
    }
    let path = env.path.clone().unwrap_or_default();
    let tools = Tools::find(c, Some(&path))?;
    let work = match &opts.work {
        Some(w) => w.clone(),
        None => env
            .target_dir
            .as_deref()
            .filter(|v| !v.is_empty())
            .map_or_else(|| repo.join("target"), PathBuf::from)
            .join("support-tests")
            .join(&c.name),
    };
    fs::create_dir_all(&work).map_err(|e| format!("cannot create {}: {e}", work.display()))?;
    let run = Run {
        corpus: c,
        shared: shared.clone(),
        tools,
        jobs,
        path,
        work: work.clone(),
        test_timeout: opts.test_timeout,
    };
    let base = Side { name: "baseline", dir: work.join("baseline") };
    let migr = Side { name: "migrated", dir: work.join("migrated") };
    // From here every way out reaps, unless `--keep` asked to keep.
    let mut reaper = Reaper {
        chmod: run.tools.chmod.clone(),
        sides: vec![base.clone(), migr.clone()],
        kept: None,
        keep: opts.keep,
        done: false,
    };
    let out = Mutex::new(out);
    let mut main_out = Lines { out: &out, buf: Vec::new() };

    // 1. Baseline copy, configure, closure.
    say(&mut main_out, &format!("{}: copying {} (read-only)", base.name, shared.src.display()));
    run.prepare(&base, None)?;
    let closure = run.configure(&base)?;
    let curve: Vec<&String> = closure.units.iter().filter(|u| u.starts_with(CURVE_ONLY)).collect();
    say(
        &mut main_out,
        &format!(
            "closure of {TARGET}: {} targets ({}), {} units ({} of them {CURVE_ONLY})",
            closure.targets.len(),
            closure.targets.join(" "),
            closure.units.len(),
            curve.len()
        ),
    );

    let (selection, excluded) = select(&closure.units);
    for (u, why) in &excluded {
        say(&mut main_out, &format!("migration: excluded {u}: {why}"));
    }

    // 2. The baseline build and runs, beside the migration.
    let mopts = migrate::Options {
        from: opts.from.clone(),
        to: opts.to.clone(),
        owned: OWNED.iter().map(PathBuf::from).collect(),
        readonly: Vec::new(),
        rebuilt: Vec::new(),
        only: selection.iter().map(|u| shared.src.join(u).display().to_string()).collect(),
        max_rounds: opts.max_rounds,
        jobs: opts.jobs,
        slip: opts.slip.clone(),
        verify_timeout: opts
            .verify_timeout
            .map_or(migrate::DEFAULT_VERIFY_TIMEOUT, Duration::from_secs),
        // The patch is read after a run that returns; a failed run's work
        // directory is kept only on request.
        keep: true,
        keep_failed: opts.keep,
    };
    let mresult = migrate_result_path(repo, &c.name, &opts.from, &opts.to);
    let (baseline_done, migrated) = std::thread::scope(|s| {
        let worker = s.spawn(|| {
            let mut o = Lines { out: &out, buf: Vec::new() };
            baseline(&run, &base, &closure, &mut o)
        });
        say(
            &mut main_out,
            &format!("migration: {} units, result {}", mopts.only.len(), mresult.display()),
        );
        let m = migrate::run_recorded(
            repo,
            &c.name,
            &mopts,
            env,
            &Record::ResultOnly(mresult.clone()),
            &mut main_out,
        );
        let b = worker.join().unwrap_or_else(|_| Err("the baseline thread panicked".to_owned()));
        (b, m)
    });
    let migrated = migrated.map_err(|e| match e {
        migrate::Failure::Usage(e) | migrate::Failure::Error(e) => format!("migration: {e}"),
    })?;
    reaper.kept.clone_from(&migrated.kept);
    let (base_built, base_runs) = baseline_done?;

    // The migration's selection is the closure, unit for unit.
    let mdoc = read_json(&migrated.result)?;
    let units = migrate_units(&mdoc)?;
    let selected: BTreeSet<&str> = units.iter().map(|u| u.main.as_str()).collect();
    let over: Vec<&str> =
        selected.iter().copied().filter(|m| !closure.units.contains(*m)).collect();
    if !over.is_empty() {
        return Err(format!(
            "the migration selected units outside the closure: {}",
            over.join(", ")
        ));
    }
    let not_migrated: Vec<&String> =
        selection.iter().copied().filter(|u| !selected.contains(u.as_str())).collect();
    let (curve_units, extra_units): (Vec<&MigratedUnit>, Vec<&MigratedUnit>) =
        units.iter().partition(|u| u.main.starts_with(CURVE_ONLY));
    say(
        &mut main_out,
        &format!(
            "migration: status {}, {} units selected, {} excluded, {} closure units not selected",
            mdoc.get("status").and_then(Value::as_str).unwrap_or("?"),
            units.len(),
            excluded.len(),
            not_migrated.len()
        ),
    );
    let kept = migrated.kept.clone();
    let final_patch = kept.as_ref().map(|(dir, _)| dir.join("final.patch"));

    // The baseline must have built and run twice with reports.
    let baseline_clean = baseline_clean(&base_built, &base_runs);

    // A migration whose plan was refused (a fold error blocks every unit)
    // changed nothing: building its empty patch would only rebuild the
    // baseline, so there is no migrated side to compare.
    let change = Change::of(&mdoc, final_patch.as_deref());
    let (blocked, changed) = (change.blocked, change.changed);
    let migrated_anything = change.migrated_anything();
    if !migrated_anything {
        say(
            &mut main_out,
            &format!(
                "migration changed nothing (blocked_by_fold {blocked}, stop_reason {}): \
                 no migrated side",
                mdoc.get("stop_reason").and_then(Value::as_str).unwrap_or("?")
            ),
        );
    }

    let mut migr_built = Built::default();
    let mut migr_run: Option<TestRun> = None;
    let mut migr_closure_same = None;
    if baseline_clean && migrated_anything {
        let final_patch = final_patch.as_deref().ok_or("the migration kept no work directory")?;
        say(
            &mut main_out,
            &format!("{}: copying and applying {}", migr.name, final_patch.display()),
        );
        run.prepare(&migr, Some(final_patch))?;
        let mclosure = run.configure(&migr)?;
        migr_closure_same =
            Some(mclosure.units == closure.units && mclosure.targets == closure.targets);
        say(
            &mut main_out,
            &format!("{}: building {TARGET} (log {})", migr.name, migr.file("build.log").display()),
        );
        migr_built = run.build(&migr, &closure.units)?;
        say(
            &mut main_out,
            &format!(
                "{}: build {} in {:.0}s, {} failed recipe(s)",
                migr.name,
                if migr_built.ok { "ok" } else { "FAILED" },
                secs(migr_built.measured.wall_ns),
                migr_built.failures.len()
            ),
        );
        if migr_built.ok {
            let r = run.run_tests(&migr, &mclosure.binary, 1)?;
            say(
                &mut main_out,
                &format!(
                    "{}: run: exit {:?}, {} tests in {:.0}s",
                    migr.name,
                    r.exit,
                    r.tests.as_ref().map_or(0, BTreeMap::len),
                    secs(r.measured.wall_ns)
                ),
            );
            migr_run = Some(r);
        }
    }

    // 3. Compare.
    let empty = BTreeMap::new();
    let first = base_runs.first().and_then(|r| r.tests.as_ref()).unwrap_or(&empty);
    let second = base_runs.get(1).and_then(|r| r.tests.as_ref()).unwrap_or(&empty);
    let mtests = migr_run.as_ref().and_then(|r| r.tests.as_ref()).unwrap_or(&empty);
    let cmp = if migrated_anything {
        compare(first, second, mtests)
    } else {
        baseline_only(first, second)
    };
    let failures: Vec<(String, Option<String>)> = migr_built
        .failures
        .iter()
        .map(|(f, unit)| (unit.clone().unwrap_or_else(|| f.target.clone()), f.first_error.clone()))
        .collect();
    let migrated_ran = migr_run.as_ref().is_some_and(|r| r.tests.is_some());
    let status = run_status(baseline_clean, migrated_anything, &cmp, &failures, migrated_ran);
    let line = if status == "not_migrated" {
        not_migrated_line(
            first.len(),
            &cmp,
            mdoc.get("plan_state").and_then(Value::as_str).unwrap_or("?"),
            mdoc.get("stop_reason").and_then(Value::as_str).unwrap_or("?"),
        )
    } else {
        summary_line(&cmp, &failures, &migr_built.not_compiled, migrated_ran)
    };
    let unit_json = |u: &&MigratedUnit| {
        obj(vec![
            ("main", Value::Str(u.main.clone())),
            ("outcome", Value::Str(u.outcome.clone())),
            ("cause", u.cause.clone().map_or(Value::Null, Value::Str)),
        ])
    };
    let slip_digest = mdoc.get("slip_digest").cloned().unwrap_or(Value::Null);
    let doc = obj(vec![
        ("corpus", Value::Str(c.name.clone())),
        ("target", Value::Str(TARGET.to_owned())),
        ("commit", mdoc.get("commit").cloned().unwrap_or(Value::Null)),
        ("kiln_pin", mdoc.get("kiln_pin").cloned().unwrap_or(Value::Null)),
        ("slip_digest", slip_digest),
        ("from", Value::Str(opts.from.clone())),
        ("to", Value::Str(opts.to.clone())),
        ("status", Value::Str(status.to_owned())),
        ("summary", Value::Str(line.clone())),
        (
            "closure",
            obj(vec![
                (
                    "targets",
                    Value::Array(closure.targets.iter().cloned().map(Value::Str).collect()),
                ),
                ("units", u64_val(closure.units.len() as u64)),
                ("curve_units", u64_val(curve.len() as u64)),
                ("extra_units", u64_val((closure.units.len() - curve.len()) as u64)),
                (
                    "excluded",
                    Value::Array(
                        excluded
                            .iter()
                            .map(|(u, why)| {
                                obj(vec![
                                    ("unit", Value::Str((*u).clone())),
                                    ("reason", Value::Str((*why).to_owned())),
                                ])
                            })
                            .collect(),
                    ),
                ),
                (
                    "not_selected",
                    Value::Array(not_migrated.iter().map(|u| Value::Str((*u).clone())).collect()),
                ),
                ("migrated_side_same", migr_closure_same.map_or(Value::Null, Value::Bool)),
            ]),
        ),
        (
            "migration",
            obj(vec![
                (
                    "result",
                    Value::Str(
                        migrated
                            .result
                            .strip_prefix(repo)
                            .unwrap_or(&migrated.result)
                            .display()
                            .to_string(),
                    ),
                ),
                ("status", mdoc.get("status").cloned().unwrap_or(Value::Null)),
                ("plan_state", mdoc.get("plan_state").cloned().unwrap_or(Value::Null)),
                ("stop_reason", mdoc.get("stop_reason").cloned().unwrap_or(Value::Null)),
                ("blocked_by_fold", u64_val(blocked)),
                ("changed", Value::Bool(changed)),
                ("wall_ns", mdoc.get("wall_ns").cloned().unwrap_or(Value::Null)),
                ("peak_rss_max", mdoc.get("peak_rss_max").cloned().unwrap_or(Value::Null)),
                ("curve_totals", totals(&curve_units)),
                ("extra_totals", totals(&extra_units)),
                ("extra_units", Value::Array(extra_units.iter().map(unit_json).collect())),
            ]),
        ),
        (
            "baseline",
            obj(vec![
                ("build", built_json(&base_built)),
                ("runs", Value::Array(base_runs.iter().map(TestRun::json).collect())),
            ]),
        ),
        (
            "migrated",
            obj(vec![
                ("build", built_json(&migr_built)),
                ("runs", Value::Array(migr_run.iter().map(TestRun::json).collect())),
            ]),
        ),
        (
            "compare",
            obj(vec![
                ("tests", u64_val((cmp.identical.len() + cmp.differ.len()) as u64)),
                ("identical", u64_val(cmp.identical.len() as u64)),
                (
                    "differ",
                    Value::Array(
                        cmp.differ
                            .iter()
                            .map(|d| {
                                obj(vec![
                                    ("test", Value::Str(d.test.clone())),
                                    ("baseline", Value::Str(outcome_name(d.baseline).to_owned())),
                                    ("migrated", Value::Str(outcome_name(d.migrated).to_owned())),
                                ])
                            })
                            .collect(),
                    ),
                ),
                ("flakes", Value::Array(cmp.flakes.iter().cloned().map(Value::Str).collect())),
            ]),
        ),
        ("wall_s", Value::Float(secs(elapsed_ns(total)))),
    ]);
    let res = result_path(repo, &c.name, &opts.from, &opts.to);
    if let Some(parent) = res.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let text = json::write_pretty(&doc).map_err(|e| format!("cannot serialize the result: {e}"))?;
    fs::write(&res, text.as_bytes()).map_err(|e| format!("cannot write {}: {e}", res.display()))?;
    say(&mut main_out, &format!("result {}", res.strip_prefix(repo).unwrap_or(&res).display()));

    if opts.keep {
        say(&mut main_out, &format!("kept {}", work.display()));
        if let Some((dir, _)) = &kept {
            say(&mut main_out, &format!("kept {}", dir.display()));
        }
    }
    reaper.reap()?;
    say(&mut main_out, &line);
    if !baseline_clean {
        return Err(format!(
            "the baseline did not build and run cleanly; see {} and {}",
            base.file("build.log").display(),
            res.display()
        ));
    }
    Ok(status == "same")
}

#[cfg(test)]
mod zz_wp364_migrated_side;
#[cfg(test)]
mod zz_wp364_not_compiled;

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
        assert_eq!(o.max_rounds, migrate::DEFAULT_MAX_ROUNDS);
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
    fn wp364_summary_line_names_differences() {
        use TestOutcome::{Failed, Passed};
        let c = compare(
            &map(&[("a.b", Passed), ("c.d", Passed), ("f.g", Passed)]),
            &map(&[("a.b", Passed), ("c.d", Passed), ("f.g", Failed)]),
            &map(&[("a.b", Passed), ("c.d", Failed)]),
        );
        let failures =
            [("llvm/lib/Support/X.cpp".to_owned(), Some("X.cpp:1:2: error: no".to_owned()))];
        assert_eq!(
            summary_line(&c, &failures, &[], true),
            "tests 2, identical 1, differ 1 (c.d pass->fail), build failures 1 \
             (llvm/lib/Support/X.cpp: X.cpp:1:2: error: no), not compiled 0, flakes 1 (f.g)"
        );
    }

    #[test]
    fn wp364_status_never_same_without_a_migration() {
        use TestOutcome::Passed;
        let same =
            compare(&map(&[("a.b", Passed)]), &map(&[("a.b", Passed)]), &map(&[("a.b", Passed)]));
        assert_eq!(run_status(true, true, &same, &[], true), "same");
        // A refused plan leaves the sources pristine: identical tests prove nothing.
        assert_eq!(run_status(true, false, &same, &[], true), "not_migrated");
        let base = map(&[("a.b", Passed), ("a.c", Passed)]);
        let flaky = map(&[("a.b", Passed), ("a.c", TestOutcome::Failed)]);
        let c = baseline_only(&base, &flaky);
        assert!(c.identical.is_empty() && c.differ.is_empty());
        assert_eq!(c.flakes, ["a.c"]);
        assert_eq!(
            not_migrated_line(2, &c, "refused", "pin_none"),
            "tests 2, not compared: the migration changed nothing (plan refused, stop pin_none), \
             flakes 1 (a.c)"
        );
        assert_eq!(run_status(false, true, &same, &[], true), "baseline_failed");
        assert_eq!(run_status(true, true, &same, &[], false), "differ");
        let failed = [("u.cpp".to_owned(), None)];
        assert_eq!(run_status(true, true, &same, &failed, true), "differ");
    }

    #[test]
    fn wp364_exclusion_is_named() {
        let units: Vec<String> = [
            "llvm/lib/Support/APInt.cpp",
            "third-party/unittest/googletest/src/gtest-all.cc",
            "third-party/unittest/UnitTestMain/TestMain.cpp",
        ]
        .map(str::to_owned)
        .to_vec();
        let (selected, excluded) = select(&units);
        assert_eq!(selected, [&units[0], &units[2]]);
        assert_eq!(excluded.len(), 1);
        assert_eq!(excluded[0].0, &units[1]);
        // Every exclusion says why and when it goes.
        for (_, why) in EXCLUDED {
            assert!(why.contains("ROUTES_COMPLETE") && why.contains("drop this exclusion when"));
        }
    }

    #[test]
    fn wp364_reap_skips_an_unprepared_side() {
        // Never created: the side was not prepared.
        let side = Side { name: "migrated", dir: PathBuf::from("wp364-never-prepared/migrated") };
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
        let c = compare(&BTreeMap::new(), &BTreeMap::new(), &BTreeMap::new());
        let line = summary_line(&c, &[], &["u/C.cpp".to_owned(), "u/D.cpp".to_owned()], false);
        assert_eq!(
            line,
            "tests 0, identical 0, differ 0, build failures 0, not compiled 2 (u/C.cpp, u/D.cpp), \
             flakes 0; the migrated binary did not run"
        );
        let b = Built { not_compiled: vec!["u/C.cpp".to_owned()], ..Built::default() };
        let j = built_json(&b);
        assert_eq!(j.get("not_compiled_count").and_then(Value::as_u64), Some(1));
        assert_eq!(j.get("not_compiled").and_then(Value::as_array).map(<[Value]>::len), Some(1));
    }

    /// The trees a prepared side holds, and the logs that outlive a reap.
    fn prepared(dir: &Path) -> (Side, Vec<PathBuf>, PathBuf) {
        let side = Side { name: "baseline", dir: dir.to_owned() };
        let trees = vec![
            side.layout().src.join("llvm"),
            side.layout().build.join("lib"),
            side.file("tmp"),
            side.file("run1-home"),
            side.file("run2-tmp"),
        ];
        for t in &trees {
            fs::create_dir_all(t).unwrap();
        }
        let log = side.file("build.log");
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
                },
                BuildFailure {
                    target: "unittests/Support/SupportTests".to_owned(),
                    first_error: Some("ld.lld: error: undefined symbol: mason::foo()".to_owned()),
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
    fn wp364_closure_follows_dependencies() {
        let target = |name: &str, deps: &[&str], srcs: &[&str]| {
            let doc = obj(vec![
                ("name", Value::Str(name.to_owned())),
                (
                    "dependencies",
                    Value::Array(
                        deps.iter()
                            .map(|d| obj(vec![("id", Value::Str((*d).to_owned()))]))
                            .collect(),
                    ),
                ),
                (
                    "sources",
                    Value::Array(
                        srcs.iter()
                            .map(|s| {
                                let mut e = vec![("path", Value::Str((*s).to_owned()))];
                                if Path::new(s).extension().is_none_or(|e| e != "h") {
                                    e.push(("compileGroupIndex", u64_val(0)));
                                }
                                obj(e)
                            })
                            .collect(),
                    ),
                ),
            ]);
            parse_target(&doc).unwrap()
        };
        let targets: BTreeMap<String, TargetInfo> = [
            (
                "t#",
                target(
                    TARGET,
                    &["s#", "g#"],
                    &["unittests/Support/A.cpp", "unittests/Support/A.h"],
                ),
            ),
            ("s#", target("LLVMSupport", &["d#", "tg#"], &["lib/Support/B.cpp"])),
            ("d#", target("LLVMDemangle", &[], &["lib/Demangle/C.cpp"])),
            ("tg#", target("tablegen", &["s#"], &[])),
            ("g#", target("llvm_gtest", &[], &["/r/third-party/unittest/gtest-all.cc"])),
            ("x#", target("Unrelated", &[], &["lib/IR/D.cpp"])),
        ]
        .into_iter()
        .map(|(id, t)| (id.to_owned(), t))
        .collect();
        let mut names: Vec<&str> =
            closure(&targets, TARGET).unwrap().iter().map(|t| t.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["LLVMDemangle", "LLVMSupport", TARGET, "llvm_gtest", "tablegen"]);
        assert_eq!(targets["t#"].compiled, ["unittests/Support/A.cpp"]);
        assert!(closure(&targets, "Missing").is_err());
    }

    #[test]
    fn wp364_root_relative() {
        let (src, root) = (Path::new("/r/llvm"), Path::new("/r"));
        assert_eq!(
            root_relative("lib/Support/A.cpp", src, root).unwrap(),
            "llvm/lib/Support/A.cpp"
        );
        assert_eq!(
            root_relative("/r/third-party/unittest/x.cc", src, root).unwrap(),
            "third-party/unittest/x.cc"
        );
        assert_eq!(root_relative("../cmake/y.c", src, root).unwrap(), "cmake/y.c");
        assert!(root_relative("/elsewhere/z.c", src, root).is_err());
    }
}
