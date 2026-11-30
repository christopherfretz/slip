//! `cargo xtask ci [--quick] [--step <name>]… [--keep-going] [--shard <i>/<n>] [--record-durations <file>] [--parallel-steps] [--gate-files-unchanged <base>]`:
//! the gate (`spec/harness.md` §2, `docs/wp/WP-213.md`).
//!
//! Steps run in gate order ([`STEPS`]). `--quick` keeps the quick steps;
//! `--step` keeps the named ones (a name may be given more than once; the
//! order on the command line does not matter). Both together keep the named
//! steps and require each to be quick: `--quick --step kiln` is a usage
//! error rather than a gate that silently runs nothing. A failing step
//! stops the gate unless `--keep-going`.
//!
//! Output, on the writer given to [`run`] (the commands' own output goes
//! to the inherited stdout and stderr):
//!
//! ```text
//! ==> <name>
//! <name>: ok (<seconds>s)                                          seconds with one decimal
//! <name>: ok (<seconds>s; <n> binaries, longest <name> <seconds>s) for `test` and `kiln`
//! <name>: FAILED
//! ci: ok | ci: FAILED (<step>, <step>)
//! ```
//!
//! Exit status: 0 if every step that ran passed, 1 if one failed, 2 for a
//! usage error. Cargo is the `CARGO` environment variable (cargo sets it
//! for `cargo run`), else `cargo` on `PATH`; each cargo command runs in
//! the repository root, without `SLIP_DIGEST_ONLY`, `SLIP_TEST_THREADS`,
//! `SLIP_DIGEST_DERIVED` or `SLIP_DIGEST_TIMES` in its environment. With
//! `SLIP_BLESS` set (the script tests would write their `expect.txt`) no
//! step runs and the gate fails.

use crate::lint;
use crate::test_runner::{self, ShardConfig, ShardSpec, WorkspaceMeta};
use slip_exec::jobserver;
use slip_exec::process::{Child, Io, Killed, Limits};
use slip_exec::signals;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The crates that link Kiln, which the `kiln` step checks (the same list
/// the `kiln-boundary` lint enforces).
pub const KILN_CRATES: &[&str] = lint::KILN_LINKING;

/// Repository paths that define the CI gate (`docs/wp/WP-213.md`).
/// A PR that changes any of these relative to `main` must be gated locally and
/// reviewed like trusted base rather than relying on Actions alone.
pub const GATE_FILES: &[&str] =
    &[".github", "xtask/ci-shards.toml", "xtask/src/ci.rs", "xtask/src/test_runner.rs"];

/// Returns whether a repository-relative path belongs to [`GATE_FILES`].
pub fn is_gate_file(path: &str) -> bool {
    let norm = path.strip_prefix("./").unwrap_or(path);
    norm == ".github"
        || norm.starts_with(".github/")
        || norm == "xtask/ci-shards.toml"
        || norm == "xtask/src/ci.rs"
        || norm == "xtask/src/test_runner.rs"
}

/// One step of the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub name: &'static str,
    /// Part of `--quick`.
    pub quick: bool,
}

/// The steps, in gate order.
pub const STEPS: &[Step] = &[
    Step { name: "lint", quick: true },
    Step { name: "fmt", quick: true },
    Step { name: "clippy", quick: true },
    Step { name: "test", quick: true },
    Step { name: "kiln", quick: false },
    Step { name: "transform", quick: false },
    Step { name: "clang-lint", quick: false },
    Step { name: "release", quick: false },
];

const USAGE: &str = "usage: cargo xtask ci [--quick] [--step <name>]… [--keep-going] \
                     [--shard <i>/<n>] [--record-durations <file>] [--parallel-steps] \
                     [--gate-files-unchanged <base>]\n\
                     steps: lint, fmt, clippy, test, kiln, transform, clang-lint, release";

/// A parsed command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// The steps to run, in gate order.
    pub steps: Vec<&'static str>,
    pub keep_going: bool,
    /// Optional 1-based shard for `test` and `kiln` (`--shard <i>/<n>`).
    pub shard: Option<ShardSpec>,
    /// Optional TOML path to write recorded per-binary durations
    /// (`--record-durations <file>`).
    pub record_durations: Option<PathBuf>,
    /// Overlap `transform` and `clang-lint` concurrently with `test`/`kiln`
    /// (`--parallel-steps`). Off by default.
    pub parallel_steps: bool,
    /// Standalone check that [`GATE_FILES`] are unchanged relative to `<base>`
    /// (`--gate-files-unchanged <base>`).
    pub gate_files_unchanged: Option<String>,
}

/// Parses the arguments after `ci`; `Err` is the usage error's message.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut quick = false;
    let mut keep_going = false;
    let mut parallel_steps = false;
    let mut shard: Option<ShardSpec> = None;
    let mut record_durations: Option<PathBuf> = None;
    let mut gate_files_unchanged: Option<String> = None;
    let mut named: Vec<&str> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => quick = true,
            "--keep-going" => keep_going = true,
            "--parallel-steps" => parallel_steps = true,
            "--step" => {
                let Some(name) = it.next() else { return Err("`--step` needs a name".into()) };
                named.push(name);
            }
            "--shard" => {
                let Some(val) = it.next() else {
                    return Err("`--shard` needs a value (`<i>/<n>`)".into());
                };
                if shard.is_some() {
                    return Err("`--shard` given more than once".into());
                }
                shard = Some(ShardSpec::parse(val)?);
            }
            "--record-durations" => {
                let Some(val) = it.next() else {
                    return Err("`--record-durations` needs a file path".into());
                };
                if val.is_empty() {
                    return Err("`--record-durations` path must not be empty".into());
                }
                if record_durations.is_some() {
                    return Err("`--record-durations` given more than once".into());
                }
                record_durations = Some(PathBuf::from(val));
            }
            "--gate-files-unchanged" => {
                let Some(val) = it.next() else {
                    return Err("`--gate-files-unchanged` needs a base revision".into());
                };
                if val.is_empty() || val.starts_with('-') {
                    return Err(format!("invalid `--gate-files-unchanged` base `{val}`"));
                }
                if gate_files_unchanged.is_some() {
                    return Err("`--gate-files-unchanged` given more than once".into());
                }
                gate_files_unchanged = Some(val.clone());
            }
            other => return Err(format!("unexpected argument `{other}`")),
        }
    }
    if gate_files_unchanged.is_some() {
        if quick
            || keep_going
            || parallel_steps
            || shard.is_some()
            || record_durations.is_some()
            || !named.is_empty()
        {
            return Err("`--gate-files-unchanged` cannot be combined with other options".into());
        }
        return Ok(Options { gate_files_unchanged, ..Options::default() });
    }
    if record_durations.is_some() && shard.is_some_and(|s| s.total > 1) {
        return Err(
            "`--record-durations` cannot be combined with `--shard <i>/<n>` for n > 1".into()
        );
    }
    for name in &named {
        let Some(step) = STEPS.iter().find(|s| s.name == *name) else {
            return Err(format!("unknown step `{name}`"));
        };
        if quick && !step.quick {
            return Err(format!("step `{name}` is not part of `--quick`"));
        }
    }
    let steps = STEPS
        .iter()
        .filter(|s| if named.is_empty() { !quick || s.quick } else { named.contains(&s.name) })
        .map(|s| s.name)
        .collect();
    Ok(Options {
        steps,
        keep_going,
        shard,
        record_durations,
        parallel_steps,
        gate_files_unchanged: None,
    })
}

/// Explicit process environment inputs for [`run`], isolating the gate and
/// its tests from ambient process state (environment variables, cgroup limits,
/// `CARGO_TARGET_*_RUNNER`, `MAKEFLAGS`, `SLIP_TEST_ROOT`, `HOME`/`CARGO_HOME`).
#[derive(Debug, Clone, Default)]
pub struct StepEnv {
    /// `SLIP_BLESS` value, if set.
    pub bless: Option<OsString>,
    /// `SLIP_CI_JOBS` value, if set.
    pub ci_jobs: Option<String>,
    /// `SLIP_CI_EST_RSS_KB` value, if set (scheduling RSS estimate in KiB; `0` = unbounded).
    pub est_rss_kb: Option<String>,
    /// `SLIP_TEST_RSS_CAP_KB` value, if set (per-binary kill cap in KiB; `0` = no cap).
    pub rss_cap_kb: Option<String>,
    /// Effective cgroup memory limit in bytes (`memory.max`), if capped.
    pub cgroup_memory_max: Option<u64>,
    /// Available logical CPU cores.
    pub available_cores: usize,
    /// `MAKEFLAGS` value, if set.
    pub makeflags: Option<String>,
    /// `SLIP_TEST_ROOT` directory for per-run scratch files, if set and non-empty.
    pub test_root: Option<PathBuf>,
    /// `CARGO_TARGET_DIR` fallback when `cargo metadata` has no `target_directory`.
    pub cargo_target_dir: Option<PathBuf>,
    /// `CARGO_HOME` (or `$HOME/.cargo`) searched for `.cargo/config.toml`.
    pub cargo_home: Option<PathBuf>,
    /// Environment entries consulted by runner resolution (`CARGO_TARGET_*_RUNNER`,
    /// `CARGO_BUILD_TARGET`, `RUSTC`, `PATH`).
    pub runner_env: Vec<(OsString, OsString)>,
}

impl StepEnv {
    /// Captures all gate inputs from the current process environment and host
    /// cgroup / CPU configuration.
    pub fn from_process() -> Self {
        let cargo_home = std::env::var_os("CARGO_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join(".cargo"))
            });
        Self {
            bless: std::env::var_os(BLESS),
            ci_jobs: std::env::var("SLIP_CI_JOBS").ok(),
            est_rss_kb: std::env::var("SLIP_CI_EST_RSS_KB").ok(),
            rss_cap_kb: std::env::var("SLIP_TEST_RSS_CAP_KB").ok(),
            cgroup_memory_max: test_runner::read_cgroup_memory_max(),
            available_cores: jobserver::available_cores(),
            makeflags: std::env::var("MAKEFLAGS").ok(),
            test_root: std::env::var_os("SLIP_TEST_ROOT")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            cargo_target_dir: std::env::var_os("CARGO_TARGET_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            cargo_home,
            runner_env: std::env::vars_os().collect(),
        }
    }

    /// Constructs a clean environment with no ambient `SLIP_*`, `MAKEFLAGS`,
    /// `CARGO_TARGET_*_RUNNER`, `CARGO_HOME`, or cgroup limits, carrying only
    /// `path` (for locating `rustc` / runners) and `available_cores = 4`.
    pub fn isolated(path: Option<OsString>) -> Self {
        let mut runner_env = Vec::new();
        if let Some(p) = path {
            runner_env.push((OsString::from("PATH"), p));
        }
        Self { available_cores: 4, runner_env, ..Self::default() }
    }
}

/// The cargo to run: `$CARGO`, else `cargo`.
pub fn cargo() -> OsString {
    std::env::var_os("CARGO").filter(|c| !c.is_empty()).unwrap_or_else(|| "cargo".into())
}

/// Lists any paths in [`GATE_FILES`] that differ between `base` and the
/// working tree at `root` (including committed changes, staged/unstaged edits,
/// and untracked files under `.github/`).
pub fn changed_gate_files(root: &Path, base: &str) -> Result<Vec<String>, String> {
    if base.is_empty() || base.starts_with('-') {
        return Err(format!("invalid base revision `{base}`"));
    }
    let rev_spec = format!("{base}^{{commit}}");
    let _ = git_stdout(root, &["rev-parse", "--verify", "--quiet", &rev_spec])
        .map_err(|e| format!("cannot resolve base `{base}`: {e}"))?;

    let diff_out = git_stdout(root, &["diff", "--name-only", "--no-renames", "-z", base, "--"])?;
    let mut untracked_args = vec!["ls-files", "--others", "--exclude-standard", "-z", "--"];
    untracked_args.extend_from_slice(GATE_FILES);
    let untracked_out = git_stdout(root, &untracked_args)?;

    let mut changed = BTreeSet::new();
    for raw in diff_out.split('\0').chain(untracked_out.split('\0')) {
        if !raw.is_empty() && is_gate_file(raw) {
            changed.insert(raw.to_owned());
        }
    }
    Ok(changed.into_iter().collect())
}

fn git_stdout(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(root);
    let io = Io { stdin: Stdio::null(), stdout: Stdio::piped(), stderr: Stdio::piped() };
    let mut child = Child::spawn(&cmd, io, &Limits::default())
        .map_err(|e| format!("cannot run `git {}`: {e}", args.join(" ")))?;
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
    let status =
        child.wait().map_err(|e| format!("cannot wait for `git {}`: {e}", args.join(" ")))?;
    let stdout =
        out_res.map_err(|e| format!("error reading stdout from `git {}`: {e}", args.join(" ")))?;
    let stderr_bytes = err_res.unwrap_or_default();
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let detail =
            if stderr.trim().is_empty() { String::new() } else { format!(": {}", stderr.trim()) };
        return Err(format!("`git {}` failed ({status}){detail}", args.join(" ")));
    }
    String::from_utf8(stdout)
        .map_err(|e| format!("non-UTF-8 stdout from `git {}`: {e}", args.join(" ")))
}

fn run_gate_files_unchanged(root: &Path, base: &str, out: &mut dyn Write) -> bool {
    let ok = match changed_gate_files(root, base) {
        Ok(changed) if changed.is_empty() => {
            let _ = writeln!(out, "gate-files-unchanged: ok (base {base})");
            true
        }
        Ok(changed) => {
            for path in &changed {
                let _ = writeln!(out, "gate-files-unchanged: changed: {path}");
            }
            let _ = writeln!(
                out,
                "gate-files-unchanged: FAILED ({} gate file(s) changed relative to {base})",
                changed.len()
            );
            false
        }
        Err(e) => {
            let _ = writeln!(out, "gate-files-unchanged: error: {e}");
            false
        }
    };
    let _ = out.flush();
    ok
}

/// Runs the gate over the repository at `root` with `cargo` and explicit
/// [`StepEnv`], writing the gate's lines to `out`; returns whether every step
/// passed.
pub fn run(opts: &Options, root: &Path, cargo: &OsStr, env: &StepEnv, out: &mut dyn Write) -> bool {
    if let Some(base) = &opts.gate_files_unchanged {
        return run_gate_files_unchanged(root, base, out);
    }
    if let Some(refusal) = bless_refusal(env.bless.as_deref()) {
        let _ = writeln!(out, "{refusal}");
        let _ = writeln!(out, "ci: FAILED ({BLESS} is set)");
        let _ = out.flush();
        return false;
    }
    let failed = if opts.parallel_steps {
        run_steps_parallel(opts, root, cargo, env, out)
    } else {
        run_steps_sequential(opts, root, cargo, env, out)
    };
    if failed.is_empty() {
        let _ = writeln!(out, "ci: ok");
    } else {
        let _ = writeln!(out, "ci: FAILED ({})", failed.join(", "));
    }
    let _ = out.flush();
    failed.is_empty()
}

fn run_single_step_logged(
    name: &'static str,
    opts: &Options,
    root: &Path,
    cargo: &OsStr,
    env: &StepEnv,
    out: &mut dyn Write,
) -> bool {
    let _ = writeln!(out, "==> {name}");
    let _ = out.flush();
    let start = Instant::now();
    let outcome = run_step(name, opts, root, cargo, env, out);
    if outcome.ok {
        let secs = start.elapsed().as_secs_f64();
        match outcome.test_stats {
            Some((count, Some((longest_name, longest_dur)))) => {
                let word = if count == 1 { "binary" } else { "binaries" };
                let _ = writeln!(
                    out,
                    "{name}: ok ({secs:.1}s; {count} {word}, longest {longest_name} {:.1}s)",
                    longest_dur.as_secs_f64()
                );
            }
            Some((count, None)) => {
                let word = if count == 1 { "binary" } else { "binaries" };
                let _ = writeln!(out, "{name}: ok ({secs:.1}s; {count} {word})");
            }
            None => {
                let _ = writeln!(out, "{name}: ok ({secs:.1}s)");
            }
        }
    } else {
        let _ = writeln!(out, "{name}: FAILED");
    }
    let _ = out.flush();
    outcome.ok
}

fn run_steps_sequential(
    opts: &Options,
    root: &Path,
    cargo: &OsStr,
    env: &StepEnv,
    out: &mut dyn Write,
) -> Vec<&'static str> {
    let mut failed = Vec::new();
    for &name in &opts.steps {
        let ok = run_single_step_logged(name, opts, root, cargo, env, out);
        if !ok {
            failed.push(name);
            if !opts.keep_going {
                break;
            }
        }
    }
    failed
}

/// Runs `lint`, `fmt`, and `clippy` sequentially first, then overlaps the
/// `[transform, clang-lint]` lane concurrently with the `[test, kiln]` lane.
/// (`transform` and `clang-lint` stay sequential relative to each other so
/// they never collide on shared transform work directories.)
fn run_steps_parallel(
    opts: &Options,
    root: &Path,
    cargo: &OsStr,
    env: &StepEnv,
    out: &mut dyn Write,
) -> Vec<&'static str> {
    let mut failed_set: BTreeSet<&'static str> = BTreeSet::new();

    for &name in &opts.steps {
        if !matches!(name, "lint" | "fmt" | "clippy") {
            continue;
        }
        let ok = run_single_step_logged(name, opts, root, cargo, env, out);
        if !ok {
            failed_set.insert(name);
            if !opts.keep_going {
                return ordered_failures(&failed_set);
            }
        }
    }

    let lane_a: Vec<&'static str> =
        opts.steps.iter().copied().filter(|&s| matches!(s, "test" | "kiln")).collect();
    let lane_b: Vec<&'static str> =
        opts.steps.iter().copied().filter(|&s| matches!(s, "transform" | "clang-lint")).collect();
    let post: Vec<&'static str> = opts
        .steps
        .iter()
        .copied()
        .filter(|&s| {
            !matches!(s, "lint" | "fmt" | "clippy" | "test" | "kiln" | "transform" | "clang-lint")
        })
        .collect();

    if lane_a.is_empty() || lane_b.is_empty() {
        for name in lane_a.into_iter().chain(lane_b) {
            let ok = run_single_step_logged(name, opts, root, cargo, env, out);
            if !ok {
                failed_set.insert(name);
                if !opts.keep_going {
                    return ordered_failures(&failed_set);
                }
            }
        }
    } else {
        let any_failed = AtomicBool::new(false);
        let keep_going = opts.keep_going;
        let ((buf_a, fail_a), (buf_b, fail_b)) = std::thread::scope(|scope| {
            let h_b = scope.spawn(|| {
                let mut buf = Vec::new();
                let mut fails = Vec::new();
                for &name in &lane_b {
                    if !keep_going && any_failed.load(Ordering::Acquire) {
                        break;
                    }
                    let ok = run_single_step_logged(name, opts, root, cargo, env, &mut buf);
                    if !ok {
                        fails.push(name);
                        any_failed.store(true, Ordering::Release);
                        if !keep_going {
                            break;
                        }
                    }
                }
                (buf, fails)
            });
            let mut buf_a = Vec::new();
            let mut fail_a = Vec::new();
            for &name in &lane_a {
                if !keep_going && any_failed.load(Ordering::Acquire) {
                    break;
                }
                let ok = run_single_step_logged(name, opts, root, cargo, env, &mut buf_a);
                if !ok {
                    fail_a.push(name);
                    any_failed.store(true, Ordering::Release);
                    if !keep_going {
                        break;
                    }
                }
            }
            let res_b = h_b.join().unwrap_or_else(|_| {
                let mut msg = Vec::new();
                let _ = writeln!(msg, "error: parallel step lane panicked");
                (msg, lane_b.clone())
            });
            ((buf_a, fail_a), res_b)
        });

        let _ = out.write_all(&buf_a);
        let _ = out.write_all(&buf_b);
        let _ = out.flush();
        for f in fail_a.into_iter().chain(fail_b) {
            failed_set.insert(f);
        }
    }

    if !failed_set.is_empty() && !opts.keep_going {
        return ordered_failures(&failed_set);
    }

    for name in post {
        let ok = run_single_step_logged(name, opts, root, cargo, env, out);
        if !ok {
            failed_set.insert(name);
            if !opts.keep_going {
                break;
            }
        }
    }
    ordered_failures(&failed_set)
}

fn ordered_failures(failed_set: &BTreeSet<&'static str>) -> Vec<&'static str> {
    STEPS.iter().map(|s| s.name).filter(|name| failed_set.contains(name)).collect()
}

struct StepOutcome {
    ok: bool,
    test_stats: Option<(usize, Option<(String, Duration)>)>,
}

impl StepOutcome {
    fn plain(ok: bool) -> Self {
        Self { ok, test_stats: None }
    }

    fn failed() -> Self {
        Self { ok: false, test_stats: None }
    }
}

fn run_step(
    name: &str,
    opts: &Options,
    root: &Path,
    cargo: &OsStr,
    env: &StepEnv,
    out: &mut dyn Write,
) -> StepOutcome {
    let clippy_tail = ["--all-targets", "--", "-D", "warnings"];
    let kiln_packages: Vec<&str> = KILN_CRATES.iter().flat_map(|c| ["-p", c]).collect();
    match name {
        "lint" => StepOutcome::plain(match lint::run(root) {
            Ok(v) => {
                for v in &v {
                    let _ = writeln!(out, "{v}");
                }
                v.is_empty()
            }
            Err(e) => {
                let _ = writeln!(out, "lint: {e}");
                false
            }
        }),
        "fmt" => StepOutcome::plain(cargo_ok(cargo, root, &["fmt", "--all", "--check"], out)),
        // Without `-p`, cargo uses the workspace's default members: the
        // crates that do not link Kiln. The `kiln` step runs the same clippy
        // over `KILN_CRATES` (including `slip_cli`).
        "clippy" => StepOutcome::plain(cargo_ok(
            cargo,
            root,
            &[&["clippy"][..], &clippy_tail].concat(),
            out,
        )),
        "test" => run_test_step("test", opts, root, cargo, &[], env, out),
        "kiln" => {
            if opts.shard.is_none_or(|s| s.index == 1) {
                let clippy = [&["clippy"][..], &kiln_packages, &clippy_tail].concat();
                if !cargo_ok(cargo, root, &clippy, out) {
                    return StepOutcome::failed();
                }
            }
            run_test_step("kiln", opts, root, cargo, KILN_CRATES, env, out)
        }
        // spec/harness.md §2: `cargo xtask transform` over the tests of
        // `tests/transform/`, and today's line while there are none.
        "transform" => StepOutcome::plain(match crate::transform::discover(root) {
            Ok(tests) if tests.is_empty() => {
                let _ = writeln!(out, "transform: no transform tests yet (spec/harness.md §6)");
                true
            }
            Ok(_) => cargo_ok(cargo, root, &["xtask", "transform"], out),
            Err(e) => {
                let _ = writeln!(out, "transform: {e}");
                false
            }
        }),
        "clang-lint" => {
            StepOutcome::plain(cargo_ok(cargo, root, &["xtask", "transform", "--clang-lint"], out))
        }
        "release" => StepOutcome::plain(cargo_ok(
            cargo,
            root,
            &["check", "--workspace", "--release", "--all-targets"],
            out,
        )),
        _ => unreachable!("parse_args admits only the steps of STEPS, not `{name}`"),
    }
}

fn prepare_step_specs(
    opts: &Options,
    root: &Path,
    specs: &mut [test_runner::BinarySpec],
    prev_times: &BTreeMap<String, f64>,
    runner: Option<&[OsString]>,
) -> Result<(ShardConfig, Vec<test_runner::BinarySpec>), String> {
    let shard_cfg = if opts.shard.is_some() {
        ShardConfig::load(&root.join(test_runner::SHARDS_CONFIG_FILE))?
    } else {
        ShardConfig::default()
    };
    let runnable_specs = match opts.shard {
        None => {
            test_runner::order_longest_first(specs, prev_times);
            specs.to_vec()
        }
        Some(shard) => test_runner::materialize_shard_specs(
            specs,
            &shard_cfg,
            shard,
            prev_times,
            &mut |spec| test_runner::list_binary_tests(spec, runner),
        )?,
    };
    Ok((shard_cfg, runnable_specs))
}

/// Builds the test binaries with `cargo test --no-run --message-format=json-render-diagnostics`,
/// verifies them against `cargo metadata`, optionally partitions them by
/// `opts.shard`, runs the collected executables concurrently, writes
/// `<target>/slip-ci-times.json` (and `opts.record_durations` if set), and
/// runs doc tests via `cargo test --doc` (shard 1 only when sharded).
fn run_test_step(
    step_name: &str,
    opts: &Options,
    root: &Path,
    cargo: &OsStr,
    selected_packages: &[&str],
    env: &StepEnv,
    out: &mut dyn Write,
) -> StepOutcome {
    let pkg_args: Vec<&str> = selected_packages.iter().flat_map(|c| ["-p", c]).collect();
    let build_args =
        [&["test", "--no-run", "--message-format=json-render-diagnostics"][..], &pkg_args].concat();
    let Some(json_stdout) = cargo_stdout(cargo, root, &build_args, out) else {
        return StepOutcome::failed();
    };

    let parsed = match test_runner::parse_cargo_messages(&json_stdout) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(out, "error: {e}");
            let _ = out.flush();
            return StepOutcome::failed();
        }
    };

    let meta = match query_metadata(cargo, root) {
        Ok(m) => m,
        Err(e) => {
            let _ = writeln!(out, "error: {e}");
            let _ = out.flush();
            return StepOutcome::failed();
        }
    };

    let target_dir = meta
        .target_directory
        .clone()
        .or_else(|| env.cargo_target_dir.clone())
        .unwrap_or_else(|| root.join("target"));
    let times_path = target_dir.join(test_runner::TIMES_FILE);

    let mut specs = test_runner::build_specs(&parsed, &meta, cargo, root, &PAIR_TEST_VARS);
    let prev_times = test_runner::load_times(&times_path);

    let expected_targets =
        match test_runner::verify_specs_match_metadata(&specs, &meta, selected_packages) {
            Ok(exp) => exp,
            Err(e) => {
                let _ = writeln!(out, "error: {e}");
                let _ = out.flush();
                return StepOutcome::failed();
            }
        };

    if let Some(note) =
        test_runner::format_skipped_features_note(step_name, &expected_targets.skipped_by_features)
    {
        let _ = writeln!(out, "{note}");
        let _ = out.flush();
    }

    let (pool, max_parallel, limit, runner) = match resolve_step_runtime(root, env) {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(out, "error: {e}");
            let _ = out.flush();
            return StepOutcome::failed();
        }
    };

    let (shard_cfg, runnable_specs) =
        match prepare_step_specs(opts, root, &mut specs, &prev_times, runner.as_deref()) {
            Ok(pair) => pair,
            Err(e) => {
                let _ = writeln!(out, "error: {e}");
                let _ = out.flush();
                return StepOutcome::failed();
            }
        };

    let (mut run_ok, binaries_run, longest) = execute_step_binaries(
        step_name,
        opts,
        root,
        &target_dir,
        &times_path,
        &shard_cfg,
        &runnable_specs,
        &expected_targets.expected,
        &pool,
        max_parallel,
        limit,
        runner.as_deref(),
        env,
        out,
    );

    let doc_ok = if opts.shard.is_none_or(|s| s.index == 1) {
        let doc_args = [&["test", "--doc"][..], &pkg_args].concat();
        let ok = cargo_ok(cargo, root, &doc_args, out);
        if !ok {
            let _ = writeln!(out, "error: doc tests failed");
            let _ = out.flush();
        }
        ok
    } else {
        true
    };
    run_ok = run_ok && doc_ok;

    StepOutcome { ok: run_ok, test_stats: Some((binaries_run, longest)) }
}

#[allow(clippy::too_many_arguments)]
fn execute_step_binaries(
    step_name: &str,
    opts: &Options,
    root: &Path,
    target_dir: &Path,
    times_path: &Path,
    shard_cfg: &ShardConfig,
    runnable_specs: &[test_runner::BinarySpec],
    expected: &BTreeSet<test_runner::TargetKey>,
    pool: &jobserver::Pool,
    max_parallel: usize,
    limit: test_runner::ConcurrencyLimit,
    runner: Option<&[OsString]>,
    env: &StepEnv,
    out: &mut dyn Write,
) -> (bool, usize, Option<(String, Duration)>) {
    if runnable_specs.is_empty() {
        if let Some(shard) = opts.shard {
            let _ = writeln!(out, "{step_name}: shard {shard}: 0 binaries assigned; skipping");
            let _ = out.flush();
            return (true, 0, None);
        }
        let _ = writeln!(out, "error: 0 test binaries to run");
        let _ = out.flush();
        return (false, 0, None);
    }

    let header = test_runner::format_step_header_with_shard(
        step_name,
        runnable_specs.len(),
        opts.shard,
        limit,
        pool,
        runner,
    );
    let _ = writeln!(out, "{header}");
    let _ = out.flush();

    let scratch_base = env.test_root.clone().unwrap_or_else(|| target_dir.to_path_buf());
    let mut run_opts = test_runner::RunOptions::new(max_parallel, runner);
    run_opts.scratch_base = Some(&scratch_base);
    let summary =
        test_runner::run_binaries_with_options(runnable_specs.to_owned(), pool, &run_opts, out);

    let mut count_ok = true;
    let verify_res = if opts.shard.is_none_or(|s| s.total == 1) {
        test_runner::verify_results_match_expected(&summary, expected)
    } else {
        test_runner::verify_shard_results_match_assigned(&summary, runnable_specs)
    };
    if let Err(e) = verify_res {
        let _ = writeln!(out, "error: {e}");
        let _ = out.flush();
        count_ok = false;
    }

    let unsplit_updates: BTreeMap<String, f64> = summary
        .results
        .iter()
        .filter(|r| {
            opts.shard.is_none_or(|s| s.total == 1) || shard_cfg.split_parts(&r.timing_key) <= 1
        })
        .map(|r| (r.timing_key.clone(), r.duration.as_secs_f64()))
        .collect();
    if !unsplit_updates.is_empty() && target_dir.is_dir() {
        test_runner::save_times(times_path, &unsplit_updates);
    }

    let mut record_ok = true;
    if let Some(record_path) = &opts.record_durations
        && !unsplit_updates.is_empty()
    {
        let target_path = root.join(record_path);
        if let Err(e) = ShardConfig::save_durations(&target_path, &unsplit_updates) {
            let _ = writeln!(out, "error: {e}");
            let _ = out.flush();
            record_ok = false;
        }
    }

    (summary.ok && count_ok && record_ok, summary.binaries_run, summary.longest)
}

type StepRuntime = (jobserver::Pool, usize, test_runner::ConcurrencyLimit, Option<Vec<OsString>>);

fn resolve_step_runtime(root: &Path, env: &StepEnv) -> Result<StepRuntime, String> {
    let limit = test_runner::resolve_concurrency(
        env.ci_jobs.as_deref(),
        env.est_rss_kb.as_deref(),
        env.rss_cap_kb.as_deref(),
        env.cgroup_memory_max,
        env.available_cores.max(1),
    )?;
    let (pool, max_parallel) =
        test_runner::resolve_pool(env.makeflags.as_deref(), limit.max_parallel);
    let runner = test_runner::resolve_runner(root, env.cargo_home.as_deref(), &env.runner_env)?;
    Ok((pool, max_parallel, limit, runner))
}

fn query_metadata(cargo: &OsStr, root: &Path) -> Result<WorkspaceMeta, String> {
    let args = ["metadata", "--no-deps", "--format-version", "1"];
    let cmd = cargo_command(cargo, root, &args);
    let io = Io { stdin: Stdio::null(), stdout: Stdio::piped(), stderr: Stdio::piped() };
    let mut child = Child::spawn(&cmd, io, &Limits::default())
        .map_err(|e| format!("cannot run `{} {}`: {e}", cargo.to_string_lossy(), args.join(" ")))?;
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
    let status = child.wait().map_err(|e| {
        format!("cannot wait for `{} {}`: {e}", cargo.to_string_lossy(), args.join(" "))
    })?;
    let stdout = out_res.map_err(|e| {
        format!("error reading stdout from `{} {}`: {e}", cargo.to_string_lossy(), args.join(" "))
    })?;
    let stderr_bytes = err_res.unwrap_or_default();
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let detail =
            if stderr.trim().is_empty() { String::new() } else { format!(": {}", stderr.trim()) };
        return Err(format!(
            "`{} {}` failed ({}){detail}",
            cargo.to_string_lossy(),
            args.join(" "),
            status
        ));
    }
    let text = String::from_utf8(stdout)
        .map_err(|e| format!("non-UTF-8 stdout from cargo metadata: {e}"))?;
    test_runner::parse_metadata(&text)
}

/// The variable that makes the script tests write their `expect.txt`
/// (`spec/landed/api/WP-090.md`).
pub const BLESS: &str = "SLIP_BLESS";

/// Why the gate refuses to run with `SLIP_BLESS` set to `value` (`None`:
/// unset): a gate that blessed would pass whatever the host renders.
/// Any value, the empty one too, is refused: nothing runs.
pub fn bless_refusal(value: Option<&OsStr>) -> Option<String> {
    value.map(|v| {
        format!(
            "ci: {BLESS}={} is set; the gate never blesses (spec/landed/api/WP-090.md): \
             unset it, bless with `cargo test -p slip_script --test api`, review the files",
            v.to_string_lossy()
        )
    })
}

/// The variables of the digest's pair tests the gate removes from the
/// environment of what it runs.
const PAIR_TEST_VARS: [&str; 4] =
    ["SLIP_DIGEST_ONLY", "SLIP_TEST_THREADS", "SLIP_DIGEST_DERIVED", "SLIP_DIGEST_TIMES"];

fn cargo_command(cargo: &OsStr, root: &Path, args: &[&str]) -> Command {
    // A setting of the digest's pair tests left in the shell is never the
    // gate's (spec/harness.md §6.1, spec/landed/harness/WP-047.md): a
    // narrowed run, a pool size, the report of unnamed derived units, the
    // times.
    let mut cmd = Command::new(cargo);
    cmd.args(args).current_dir(root);
    for var in PAIR_TEST_VARS {
        cmd.env_remove(var);
    }
    cmd
}

fn cargo_ok(cargo: &OsStr, root: &Path, args: &[&str], out: &mut dyn Write) -> bool {
    let _ = out.flush();
    let cmd = cargo_command(cargo, root, args);
    let io = Io { stdin: Stdio::inherit(), stdout: Stdio::inherit(), stderr: Stdio::inherit() };
    let mut child = match Child::spawn(&cmd, io, &Limits::default()) {
        Ok(c) => c,
        Err(e) => {
            let _ =
                writeln!(out, "cannot run `{} {}`: {e}", cargo.to_string_lossy(), args.join(" "));
            return false;
        }
    };
    match child.wait() {
        Ok(status) => status.success(),
        Err(e) => {
            let _ = writeln!(
                out,
                "cannot wait for `{} {}`: {e}",
                cargo.to_string_lossy(),
                args.join(" ")
            );
            false
        }
    }
}

/// Runs `cargo` through [`slip_exec::process::Child`] with inherited stderr
/// (so compiler progress and rendered diagnostics stream normally) and
/// captures stdout, returning `Some(stdout)` only on exit status 0 with valid
/// UTF-8 and no pipe-read error.
fn cargo_stdout(cargo: &OsStr, root: &Path, args: &[&str], out: &mut dyn Write) -> Option<String> {
    let _ = out.flush();
    let cmd = cargo_command(cargo, root, args);
    let io = Io { stdin: Stdio::inherit(), stdout: Stdio::piped(), stderr: Stdio::inherit() };
    let mut child = match Child::spawn(&cmd, io, &Limits::default()) {
        Ok(c) => c,
        Err(e) => {
            let _ =
                writeln!(out, "cannot run `{} {}`: {e}", cargo.to_string_lossy(), args.join(" "));
            return None;
        }
    };
    let mut buf = Vec::new();
    let read_err = child.take_stdout().and_then(|mut stdout| stdout.read_to_end(&mut buf).err());
    if let Some(e) = read_err {
        child.kill(Killed::Signal);
        let _ = child.wait();
        let _ = writeln!(
            out,
            "error reading stdout from `{} {}`: {e}",
            cargo.to_string_lossy(),
            args.join(" ")
        );
        return None;
    }
    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(
                out,
                "cannot wait for `{} {}`: {e}",
                cargo.to_string_lossy(),
                args.join(" ")
            );
            return None;
        }
    };
    if !status.success() {
        return None;
    }
    match String::from_utf8(buf) {
        Ok(text) => Some(text),
        Err(e) => {
            let _ = writeln!(
                out,
                "non-UTF-8 stdout from `{} {}`: {e}",
                cargo.to_string_lossy(),
                args.join(" ")
            );
            None
        }
    }
}

/// `cargo xtask ci …`.
pub fn main(root: &Path, args: &[String]) -> ExitCode {
    test_runner::install_signal_handlers();
    let opts = match parse_args(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("xtask ci: {e}\n{USAGE}");
            return signals::finish(ExitCode::from(2));
        }
    };
    let env = StepEnv::from_process();
    let mut stdout = std::io::stdout();
    let code = if run(&opts, root, &cargo(), &env, &mut stdout) {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    };
    signals::finish(code)
}
