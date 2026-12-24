//! `cargo xtask transform`: the transform test runner (`spec/harness.md`
//! §6.2 to §6.4).
//!
//! ```text
//! cargo xtask transform [--only <substring>]… [--bless] [-j <n>] [--no-clang] [--slip <path>]
//!         [--verbose]
//! ```
//!
//! The runner drives the `slip` executable from outside and judges it by
//! files: the exit status, the state, the standard output against
//! `expect.txt`, the tree against the expected post-image, then the
//! oracles. It knows nothing of C++ beyond handing files to a compiler.
//!
//! - [`test_file`]: a test's directory and `test.txt` ([`parse_test`]);
//! - [`tree`]: trees of files, compared byte for byte; the work directory;
//! - [`run`]: one test run and judged ([`run_one`]), and every `slip`
//!   command line ([`run::cmdline`]);
//! - [`oracles`]: the five oracles;
//! - [`mutate`]: the mutated edit sets ([`mutate::mutations`]).
//!
//! Each test works in `<base>/<area>/<name>/`, removed and made again by
//! explicit path for each run, with `tree/`, `store/`, `cdb.json`, `back/`
//! and `determinism/`; it is removed when the test passes and kept, its
//! path printed, when it does not (`spec/landed/harness/WP-077.md`). The
//! base is `$SLIP_TEST_ROOT/transform/<checkout>` when that variable is
//! set and not empty, else `<target>/transform` ([`work_base`],
//! `spec/harness.md` §11.5).

pub mod mutate;
pub mod oracles;
pub mod run;
pub mod test_file;
pub mod tree;

pub use test_file::{Allow, Capability, Expected, Oracle, Symlink, Test, parse_test};

use slip_exec::jobserver::Pool;
use slip_exec::signals;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// The outcome of one test (§6). `Fail`, `Error`, `XPass` and `Killed` fail
/// the gate; `XFail` and `Skip` do not (`Skip` becomes `Error` under
/// `SLIP_REQUIRE_ALL=1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    /// The message names every difference found (the first of each kind).
    Fail(String),
    /// A test whose declared `require:` capability is unavailable.
    Skip(String),
    /// An `xfail` test failed.
    XFail,
    /// An `xfail` test passed.
    XPass,
    /// The test could not be judged; never masked by `xfail`, never blessed.
    Error(String),
    /// A `slip` was killed by a signal or by its timeout; never masked by
    /// `xfail`.
    Killed(String),
}

impl Outcome {
    /// The tag printed for it.
    pub fn tag(&self) -> &'static str {
        match self {
            Outcome::Pass => "PASS",
            Outcome::Fail(_) => "FAIL",
            Outcome::Skip(_) => "SKIP",
            Outcome::XFail => "XFAIL",
            Outcome::XPass => "XPASS",
            Outcome::Error(_) => "ERROR",
            Outcome::Killed(_) => "KILLED",
        }
    }

    /// Whether it fails the gate.
    pub fn fails_gate(&self) -> bool {
        matches!(self, Outcome::Fail(_) | Outcome::Error(_) | Outcome::XPass | Outcome::Killed(_))
    }
}

/// An oracle that did not run for a test: turned off by `oracle:
/// no-<name>` (`off`), or skipped, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub oracle: Oracle,
    pub off: bool,
    pub reason: String,
}

/// A test's outcome, whether its clang oracle was skipped for want of a
/// compiler (or `--no-clang`), and every oracle that did not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub outcome: Outcome,
    pub clang_skipped: bool,
    pub notes: Vec<Note>,
}

/// Runs `test` with the executable `slip` in the work directory `work`
/// (`<base>/<area>/<name>`, [`work_base`]; refused with `Error` otherwise)
/// and judges it; `clang` is the compiler of the clang oracle, `None` to
/// skip it; `bless` rewrites `expect.txt` and `post/` (§6.3).
pub fn run_one(
    test: &Test,
    slip: &Path,
    work: &Path,
    clang: Option<&Path>,
    bless: bool,
) -> Outcome {
    run::run_test(test, slip, work, clang, bless).outcome
}

/// [`run_one`] with the clang oracle's skip.
pub fn run_test(
    test: &Test,
    slip: &Path,
    work: &Path,
    clang: Option<&Path>,
    bless: bool,
) -> Report {
    run::run_test(test, slip, work, clang, bless)
}

/// Checks a fixture's `pre/` and expected `post/` under `clang`, without
/// running `slip` (`spec/harness.md` §6.4).
pub fn clang_lint_one(test: &Test, work: &Path, clang: &Path) -> Outcome {
    run::clang_lint_one(test, work, clang)
}

/// The test directories under `<root>/tests/transform/`: every directory
/// `<area>/<name>`, in byte order of paths. None if the directory does
/// not exist. Every entry of `tests/transform/` and of an area must be a
/// directory (not a symbolic link), except a regular `INDEX.md` inside an
/// area directory: anything else is an error, not ignored.
pub fn discover(root: &Path) -> Result<Vec<PathBuf>, String> {
    let base = root.join("tests").join("transform");
    match std::fs::symlink_metadata(&base) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", base.display())),
        Ok(m) if !m.is_dir() => {
            return Err(format!("{}: not a directory", base.display()));
        }
        Ok(_) => {}
    }
    let dirs = |d: &Path, allow_index: bool| -> Result<Vec<PathBuf>, String> {
        let mut v = Vec::new();
        for e in std::fs::read_dir(d).map_err(|e| format!("{}: {e}", d.display()))? {
            let e = e.map_err(|e| format!("{}: {e}", d.display()))?;
            let kind = e.file_type().map_err(|err| format!("{}: {err}", e.path().display()))?;
            let rel = e.path();
            let rel = rel.strip_prefix(root).unwrap_or(&rel).display().to_string();
            if kind.is_symlink() {
                return Err(format!("{rel}: a symbolic link, not a test or an area directory"));
            }
            if allow_index && kind.is_file() && e.file_name() == "INDEX.md" {
                continue;
            }
            if !kind.is_dir() {
                return Err(format!(
                    "{rel}: not a directory (tests are tests/transform/<area>/<name>/)"
                ));
            }
            v.push(e.path());
        }
        v.sort();
        Ok(v)
    };
    let mut out = Vec::new();
    for area in dirs(&base, false)? {
        out.extend(dirs(&area, true)?);
    }
    Ok(out)
}

/// The clang oracle's compiler (§6.4): `$SLIP_CLANG` if set and not empty,
/// else `clang++-19`, else `clang++` on `PATH`.
pub fn find_clang(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(c) = env("SLIP_CLANG").filter(|c| !c.is_empty()) {
        return Some(PathBuf::from(c));
    }
    let cwd = std::env::current_dir().ok()?;
    let path_env = env("PATH");
    ["clang++-19", "clang++"]
        .into_iter()
        .find_map(|name| find_executable_on_path(Path::new(name), &cwd, path_env.as_deref()))
}

pub(crate) fn find_executable_on_path(
    prog: &Path,
    cwd: &Path,
    path_env: Option<&OsStr>,
) -> Option<PathBuf> {
    std::env::split_paths(path_env?)
        .map(|dir| cwd.join(dir).join(prog))
        .find(|path| crate::test_runner::is_executable_file(path))
}

/// Resolves `prog` to an absolute path: a bare name (one component) is looked
/// up on `path_env`, a relative path is joined against `cwd`, and the parent
/// directory is canonicalized while keeping the final file name intact (so
/// symlinks like `/usr/bin/clang++-19 -> ../lib/llvm-19/bin/clang++` keep
/// their `clang++-19` name and remain distinct from `/usr/bin/clang-19` or a
/// wrapper script).
pub fn resolve_clang_path(prog: &Path, cwd: &Path, path_env: Option<&OsStr>) -> PathBuf {
    let candidate = if prog.components().count() == 1 {
        find_executable_on_path(prog, cwd, path_env)
            .or_else(|| {
                std::env::split_paths(path_env?)
                    .map(|dir| cwd.join(dir).join(prog))
                    .find(|p| p.is_file())
            })
            .unwrap_or_else(|| prog.to_path_buf())
    } else {
        prog.to_path_buf()
    };
    let abs = if candidate.is_absolute() { candidate } else { cwd.join(candidate) };
    if let (Some(parent), Some(name)) = (abs.parent(), abs.file_name())
        && let Ok(canon_parent) = std::fs::canonicalize(parent)
    {
        return canon_parent.join(name);
    }
    abs
}

/// Queries the oracle's version through the same spawn as its verdict runs.
pub fn probe_clang_version(prog: &Path, cwd: &Path, tmp: &Path) -> Option<String> {
    let mut cmd = oracles::clang_command(prog, &["--version"], cwd, tmp, None);
    cmd.stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned)
}

/// Formats the deterministic clang oracle line printed by `xtask transform`
/// and `xtask transform --clang-lint` and verified by `xtask ci`:
/// `clang: <resolved-abs-path> (<--version first line>)`.
pub fn format_clang_oracle(path: &Path, version: &str) -> String {
    format!("clang: {} ({version})", path.display())
}

/// Parses a `clang: <path> (<version>)` oracle line into `(path, version)`.
pub fn parse_clang_oracle(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("clang: ")?;
    let inner = rest.strip_suffix(')')?;
    let (path, version) = inner.split_once(" (")?;
    if path.is_empty() || version.is_empty() {
        return None;
    }
    Some((path, version))
}

/// The default base of the work directories: `$CARGO_TARGET_DIR`
/// (relative to `root`) if set and not empty, else `<root>/target`. It
/// names where scratch goes, never where cargo put an executable: the
/// `slip` the runner builds is the one cargo reports ([`slip_from_cargo_messages`],
/// `spec/landed/harness/WP-256.md`).
pub fn target_dir(root: &Path) -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR").filter(|d| !d.is_empty()) {
        Some(d) => root.join(d),
        None => root.join("target"),
    }
}

/// The directory the tests' work directories are made in (§6.3, §11.5):
/// `<test_root>/transform/<checkout>` when `test_root` (the value of
/// `$SLIP_TEST_ROOT`) is given and not empty, `<checkout>` the last
/// component of `root`; else `<target>/transform` ([`target_dir`]). A
/// `test_root` that is not absolute is an error.
pub fn work_base(root: &Path, test_root: Option<&OsStr>) -> Result<PathBuf, String> {
    let Some(test_root) = test_root.filter(|v| !v.is_empty()) else {
        return Ok(target_dir(root).join("transform"));
    };
    let test_root = Path::new(test_root);
    if !test_root.is_absolute() {
        return Err(format!("SLIP_TEST_ROOT={}: not an absolute path", test_root.display()));
    }
    let checkout = root.file_name().unwrap_or(OsStr::new("root"));
    Ok(test_root.join("transform").join(checkout))
}

const USAGE: &str = "usage: cargo xtask transform [--only <substring>]… [--bless] [-j <n>] \
                     [--no-clang] [--slip <path>] [--verbose] [--clang-lint]";

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[allow(clippy::struct_excessive_bools, reason = "independent CLI flags of `xtask transform`")]
pub struct Options {
    pub only: Vec<String>,
    pub bless: bool,
    pub jobs: Option<usize>,
    pub no_clang: bool,
    pub slip: Option<PathBuf>,
    /// Print, per test, each oracle that did not run and why.
    pub verbose: bool,
    /// Check fixture `pre/` and expected `post/` under clang without running `slip`.
    pub clang_lint: bool,
}

/// Parses the arguments after `transform`; `Err` is the usage error.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or(format!("`{name}` needs a value"));
        match a.as_str() {
            "--only" => o.only.push(value("--only")?),
            "--bless" => o.bless = true,
            "--no-clang" => o.no_clang = true,
            "--verbose" => o.verbose = true,
            "--clang-lint" => o.clang_lint = true,
            "--slip" => {
                let v = value("--slip")?;
                if v.is_empty() || o.slip.is_some() {
                    return Err("`--slip` given twice or empty".into());
                }
                o.slip = Some(PathBuf::from(v));
            }
            "-j" => {
                let v = value("-j")?;
                let n = v
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0 && v.bytes().all(|b| b.is_ascii_digit()));
                let Some(n) = n else { return Err(format!("-j: `{v}` is not a positive integer")) };
                if o.jobs.replace(n).is_some() {
                    return Err("`-j` given twice".into());
                }
            }
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    if o.clang_lint && (o.bless || o.no_clang || o.slip.is_some()) {
        return Err(
            "`--clang-lint` cannot be combined with `--bless`, `--no-clang` or `--slip`".into()
        );
    }
    Ok(o)
}

/// `cargo xtask transform …`.
pub fn main(root: &Path, args: &[String]) -> ExitCode {
    let opts = match parse_args(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("xtask transform: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    // Forwarded, not `SIGKILL` for the children: a `slip` that is running a
    // case holds slots of the jobserver too, and gives them back if it can.
    signals::install_forwarding(crate::corpus::STOP_GRACE, "xtask transform", Box::new(|_| {}));
    let ok = if opts.clang_lint { run_clang_lint(root, &opts) } else { run_all(root, &opts) };
    signals::finish(if ok { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

/// Runs `case` on every test of `selected`, at most `-j` at once and each
/// with a slot of the jobserver. Does not return once a signal has come:
/// no other case starts, and the signal path ends the process when every
/// slot is back (`spec/exec.md` §7).
fn on_each<T: Send>(
    selected: &[PathBuf],
    jobs: Option<usize>,
    case: impl Fn(&Path) -> T + Sync,
) -> Vec<Option<T>> {
    let pool = Pool::from_env();
    let jobs = jobs.unwrap_or_else(|| pool.jobs()).min(selected.len()).max(1);
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<T>>> = Mutex::new(selected.iter().map(|_| None).collect());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(dir) = selected.get(i) else { break };
                    let token = pool.acquire();
                    if signals::interrupted().is_some() {
                        break;
                    }
                    let r = case(dir);
                    drop(token);
                    results.lock().unwrap_or_else(PoisonError::into_inner)[i] = Some(r);
                }
            });
        }
    });
    if signals::interrupted().is_some() {
        signals::exit_interrupted();
    }
    results.into_inner().unwrap_or_else(PoisonError::into_inner)
}

/// One clang-lint outcome and the work directory it created, if any.
type LintRan = (Outcome, Option<PathBuf>);

/// Runs the clang fixture lint over every `migrate` test (or every test
/// matching `--only`), compiling `pre/` and expected `post/` without `slip`.
pub fn run_clang_lint(root: &Path, opts: &Options) -> bool {
    let tests = match discover(root) {
        Ok(t) => t,
        Err(e) => {
            println!("clang-lint: {e}");
            return false;
        }
    };
    let selected: Vec<PathBuf> = tests
        .into_iter()
        .filter(|t| {
            let rel = t.strip_prefix(root.join("tests").join("transform")).unwrap_or(t);
            let rel = rel.to_string_lossy();
            if opts.only.is_empty() {
                t.parent().and_then(Path::file_name) == Some(OsStr::new("migrate"))
            } else {
                opts.only.iter().any(|o| rel.contains(o.as_str()))
            }
        })
        .collect();
    if selected.is_empty() {
        if opts.only.is_empty() {
            println!("clang-lint: no migrate tests found");
        } else {
            println!("clang-lint: --only {} matches no test", opts.only.join(" --only "));
        }
        return false;
    }
    let Some(clang) = find_clang(&|n| std::env::var_os(n)) else {
        println!("clang-lint: no compiler: $SLIP_CLANG, clang++-19 and clang++ not found");
        return false;
    };
    let base = match work_base(root, std::env::var_os("SLIP_TEST_ROOT").as_deref()) {
        Ok(b) => b,
        Err(e) => {
            println!("clang-lint: {e}");
            return false;
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| root.to_path_buf());
    let path_env = std::env::var_os("PATH");
    let clang = resolve_clang_path(&clang, &cwd, path_env.as_deref());
    let version = probe_clang_version(&clang, &cwd, &base);
    println!("{}", format_clang_oracle(&clang, version.as_deref().unwrap_or("unknown")));
    if let Err(msg) = oracles::check_clang_canary("clang-lint", &clang, &base) {
        println!("{msg}");
        return false;
    }
    let results = on_each(&selected, opts.jobs, |dir| clang_lint_dir(dir, &base, &clang));
    print_clang_lint_outcomes(root, opts, &selected, results)
}

fn clang_lint_dir(dir: &Path, base: &Path, clang: &Path) -> LintRan {
    match parse_test(dir) {
        Ok(test) => {
            let work = base.join(&test.area).join(&test.name);
            let outcome = run::clang_lint_one(&test, &work, clang);
            let made = tree::check_work_dir(&work, &test.area, &test.name, &test.dir).is_ok();
            (outcome, made.then_some(work))
        }
        Err(e) => (Outcome::Error(e), None),
    }
}

fn print_clang_lint_outcomes(
    root: &Path,
    opts: &Options,
    selected: &[PathBuf],
    results: Vec<Option<LintRan>>,
) -> bool {
    let (mut passed, mut failed, mut skipped, mut errors) = (0usize, 0usize, 0usize, 0usize);
    for (dir, r) in selected.iter().zip(results) {
        let Some((o, work)) = r else { continue };
        let id = dir
            .strip_prefix(root.join("tests").join("transform"))
            .unwrap_or(dir)
            .to_string_lossy()
            .into_owned();
        match &o {
            Outcome::Pass => passed += 1,
            Outcome::Fail(m) => {
                failed += 1;
                println!("FAIL {id}: {m}");
            }
            Outcome::Skip(m) => {
                skipped += 1;
                if opts.verbose {
                    println!("SKIP {id}: {m}");
                }
            }
            Outcome::Error(m) => {
                errors += 1;
                println!("ERROR {id}: {m}");
            }
            Outcome::XFail | Outcome::XPass | Outcome::Killed(_) => {}
        }
        if let Some(w) = work {
            let keep = matches!(o, Outcome::Fail(_) | Outcome::Error(_));
            if keep {
                println!("  kept {}", w.display());
            } else if let Err(e) = tree::remove(&w) {
                println!("  cannot remove {}: {e}", w.display());
            }
        }
    }
    let mut parts = vec![format!("{passed} passed"), format!("{failed} failed")];
    if skipped > 0 {
        parts.push(format!("{skipped} skipped"));
    }
    if errors > 0 {
        parts.push(format!("{errors} error"));
    }
    println!("clang-lint: {}", parts.join(", "));
    failed == 0 && errors == 0
}

/// Runs every selected test and prints the outcomes; whether the gate
/// passes.
pub fn run_all(root: &Path, opts: &Options) -> bool {
    let tests = match discover(root) {
        Ok(t) => t,
        Err(e) => {
            println!("transform: {e}");
            return false;
        }
    };
    let selected: Vec<PathBuf> = tests
        .into_iter()
        .filter(|t| {
            let rel = t.strip_prefix(root.join("tests").join("transform")).unwrap_or(t);
            let rel = rel.to_string_lossy();
            opts.only.is_empty() || opts.only.iter().any(|o| rel.contains(o.as_str()))
        })
        .collect();
    if !opts.only.is_empty() && selected.is_empty() {
        println!("transform: --only {} matches no test", opts.only.join(" --only "));
        return false;
    }
    let slip = match (&opts.slip, selected.is_empty()) {
        (Some(s), _) => s.clone(),
        (None, true) => PathBuf::new(),
        (None, false) => match build_slip(root) {
            Ok(s) => s,
            Err(e) => {
                println!("transform: {e}");
                return false;
            }
        },
    };
    let path_env = std::env::var_os("PATH");
    let cwd = std::env::current_dir().unwrap_or_else(|_| root.to_path_buf());
    let clang = if opts.no_clang {
        None
    } else {
        find_clang(&|n| std::env::var_os(n))
            .map(|c| resolve_clang_path(&c, &cwd, path_env.as_deref()))
    };
    let base = match work_base(root, std::env::var_os("SLIP_TEST_ROOT").as_deref()) {
        Ok(b) => b,
        Err(e) => {
            println!("transform: {e}");
            return false;
        }
    };
    if let Some(ref c) = clang
        && !selected.is_empty()
    {
        let version = probe_clang_version(c, &cwd, &base);
        println!("{}", format_clang_oracle(c, version.as_deref().unwrap_or("unknown")));
        if let Err(msg) = oracles::check_clang_canary("transform", c, &base) {
            println!("{msg}");
            return false;
        }
    }

    let reports =
        on_each(&selected, opts.jobs, |dir| one(dir, &slip, &base, clang.as_deref(), opts.bless));
    print_outcomes(root, opts, &selected, reports)
}

/// A test's report and the work directory it made, if any.
type Ran = (Report, Option<PathBuf>);

/// Prints one line per outcome that is not `PASS` (and the kept work
/// directories), the summary and the clang skips; whether the gate passes.
fn print_outcomes(
    root: &Path,
    opts: &Options,
    selected: &[PathBuf],
    reports: Vec<Option<Ran>>,
) -> bool {
    let require_all = std::env::var_os("SLIP_REQUIRE_ALL").is_some_and(|v| v == "1");
    let mut counts = [0usize; 7];
    let mut clang_skipped = 0;
    let (mut off, mut skipped) = (0usize, 0usize);
    let mut gate = true;
    for (dir, r) in selected.iter().zip(reports) {
        let Some((mut report, work)) = r else { continue };
        // spec/harness.md §1 principle 3: a skip for want of a capability
        // (a `require:` capability or the clang oracle's compiler, not
        // `--no-clang`) is an ERROR under SLIP_REQUIRE_ALL=1.
        if require_all && let Outcome::Skip(reason) = &report.outcome {
            report.outcome = Outcome::Error(format!("{reason} (SLIP_REQUIRE_ALL=1)"));
        }
        if require_all && report.clang_skipped && !opts.no_clang && report.outcome == Outcome::Pass
        {
            report.outcome = Outcome::Error(
                "the clang oracle was skipped: no compiler (SLIP_REQUIRE_ALL=1)".into(),
            );
        }
        let id = dir
            .strip_prefix(root.join("tests").join("transform"))
            .unwrap_or(dir)
            .to_string_lossy()
            .into_owned();
        let o = &report.outcome;
        counts[match o {
            Outcome::Pass => 0,
            Outcome::Fail(_) => 1,
            Outcome::Skip(_) => 2,
            Outcome::XFail => 3,
            Outcome::XPass => 4,
            Outcome::Error(_) => 5,
            Outcome::Killed(_) => 6,
        }] += 1;
        clang_skipped += usize::from(report.clang_skipped);
        gate &= !o.fails_gate();
        let message = match o {
            Outcome::Pass => None,
            Outcome::Fail(m) | Outcome::Skip(m) | Outcome::Error(m) | Outcome::Killed(m) => {
                Some(m.clone())
            }
            Outcome::XFail | Outcome::XPass => Some(format!(
                "xfail: {}",
                parse_test(dir).ok().and_then(|t| t.xfail).unwrap_or_default()
            )),
        };
        if let Some(m) = message {
            println!("{} {id}: {m}", o.tag());
        }
        for n in &report.notes {
            if n.off {
                off += 1;
            } else {
                skipped += 1;
            }
            if opts.verbose {
                let what = if n.off { "off" } else { "skipped" };
                println!("  {id}: oracle {} {what}: {}", n.oracle.name(), n.reason);
            }
        }
        if let Some(w) = work {
            let keep = !matches!(o, Outcome::Pass | Outcome::Skip(_) | Outcome::XFail);
            if keep {
                println!("  kept {}", w.display());
            } else if let Err(e) = tree::remove(&w) {
                println!("  cannot remove {}: {e}", w.display());
            }
        }
    }
    let names = ["passed", "failed", "skipped", "xfail", "xpass", "error", "killed"];
    let mut parts = Vec::new();
    for (k, (n, name)) in counts.iter().zip(names).enumerate() {
        if k < 2 || *n > 0 {
            parts.push(format!("{n} {name}"));
        }
    }
    println!("transform: {}", parts.join(", "));
    if off + skipped > 0 {
        println!("oracles: {off} off, {skipped} skipped (--verbose names them)");
    }
    if clang_skipped > 0 {
        let why = if opts.no_clang {
            "--no-clang"
        } else {
            "no compiler: $SLIP_CLANG, clang++-19 and clang++ not found"
        };
        println!("clang oracle skipped: {clang_skipped} ({why})");
        gate &= opts.no_clang;
    }
    gate
}

/// One test: parse it, work out its work directory under `base`, run it.
fn one(
    dir: &Path,
    slip: &Path,
    base: &Path,
    clang: Option<&Path>,
    bless: bool,
) -> (Report, Option<PathBuf>) {
    let test = match parse_test(dir) {
        Ok(t) => t,
        Err(e) => {
            let report =
                Report { outcome: Outcome::Error(e), clang_skipped: false, notes: Vec::new() };
            return (report, None);
        }
    };
    let work = base.join(&test.area).join(&test.name);
    let report = run::run_test(&test, slip, &work, clang, bless);
    // A work directory refused by the runner (or never created, e.g. refused
    // `--bless`) was never made: keep nothing.
    let made =
        tree::check_work_dir(&work, &test.area, &test.name, &test.dir).is_ok() && work.exists();
    (report, made.then_some(work))
}

/// The arguments of the build of `slip` (`spec/landed/harness/WP-256.md`).
pub const BUILD_SLIP_ARGS: [&str; 4] =
    ["build", "-p", "slip_cli", "--message-format=json-render-diagnostics"];

/// The `slip` executable cargo reports in `stream`, the standard output of
/// `cargo` [`BUILD_SLIP_ARGS`] (`spec/landed/harness/WP-256.md`): the
/// `executable` of the one `compiler-artifact` message for a `bin` target
/// named `slip`. The path is cargo's, never derived from the target
/// directory. A malformed stream, a failed build, no such artifact or more
/// than one is an error.
pub fn slip_from_cargo_messages(stream: &str) -> Result<PathBuf, String> {
    let parsed = crate::test_runner::parse_cargo_messages(stream)?;
    slip_from_parsed_build(&parsed)
}

pub(crate) fn slip_from_parsed_build(
    parsed: &crate::test_runner::ParsedBuild,
) -> Result<PathBuf, String> {
    let mut slips =
        parsed.bin_exes.iter().filter(|((_, name), _)| name == "slip").map(|(_, exe)| exe);
    match (slips.next(), slips.next()) {
        (Some(exe), None) => Ok(exe.clone()),
        (None, _) => Err("`cargo build -p slip_cli` reported no `slip` executable".into()),
        (Some(_), Some(_)) => {
            Err("`cargo build -p slip_cli` reported more than one `slip` executable".into())
        }
    }
}

/// `cargo build -p slip_cli` under the jobserver; the path of `slip` as
/// cargo reports it ([`slip_from_cargo_messages`]), wherever the cargo
/// configuration put the build.
fn build_slip(root: &Path) -> Result<PathBuf, String> {
    let cargo = crate::ci::cargo();
    let shown = || format!("{} {}", cargo.to_string_lossy(), BUILD_SLIP_ARGS.join(" "));
    let out = std::process::Command::new(&cargo)
        .args(BUILD_SLIP_ARGS)
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|e| format!("cannot run `{}`: {e}", shown()))?;
    if !out.status.success() {
        return Err("`cargo build -p slip_cli` failed".into());
    }
    let stream = String::from_utf8(out.stdout)
        .map_err(|_| format!("`{}`: standard output is not UTF-8", shown()))?;
    slip_from_cargo_messages(&stream)
}
