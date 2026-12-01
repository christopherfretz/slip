//! `cargo xtask ci [--quick] [--step <name>]… [--keep-going]`: the gate
//! (`spec/harness.md` §2).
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
use crate::test_runner::{self, WorkspaceMeta};
use slip_exec::jobserver;
use slip_exec::process::{Child, Io, Killed, Limits};
use slip_exec::signals;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

/// The crates that link Kiln, which the `kiln` step checks (the same list
/// the `kiln-boundary` lint enforces).
pub const KILN_CRATES: &[&str] = lint::KILN_LINKING;

/// Test targets the gate builds and does not run, `(package, target)`: each
/// is covered whole by another target the gate runs, and stays runnable by
/// hand (`cargo test -p <package> --test <target>`).
///
/// - `slip_refactor/relocate_render`: `slip_cli`'s `relocate_render_verify`
///   mounts its file as a module and runs every case of it, with `slip
///   verify` on each converged image (WP-220 ruling 7); running both cost the
///   `kiln` step about 250 s. The verifying target is `slip_cli`'s so that
///   the `slip` it runs is `CARGO_BIN_EXE_slip` (WP-220 fix round 2).
pub const NOT_IN_GATE: &[(&str, &str)] = &[("slip_refactor", "relocate_render")];

/// Removes the targets of [`NOT_IN_GATE`] from `specs` and `expected`,
/// after the cross-check of the built targets against `cargo metadata` (so
/// a target that is no longer built still fails it); returns the removed
/// ones as `<package>/<target>`.
pub fn drop_not_in_gate(
    specs: &mut Vec<test_runner::BinarySpec>,
    expected: &mut std::collections::BTreeSet<test_runner::TargetKey>,
    meta: &WorkspaceMeta,
) -> Vec<String> {
    let skipped = |k: &test_runner::TargetKey| {
        let pkg = meta.packages.get(&k.package_id).map_or("", |p| p.name.as_str());
        NOT_IN_GATE.iter().any(|(p, t)| *p == pkg && *t == k.name)
    };
    let mut dropped: Vec<String> = specs
        .iter()
        .filter_map(|s| s.target_key.as_ref())
        .filter(|k| skipped(k))
        .map(|k| {
            let pkg = meta.packages.get(&k.package_id).map_or("", |p| p.name.as_str());
            format!("{pkg}/{}", k.name)
        })
        .collect();
    dropped.sort();
    specs.retain(|s| !s.target_key.as_ref().is_some_and(skipped));
    expected.retain(|k| !skipped(k));
    dropped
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

const USAGE: &str = "usage: cargo xtask ci [--quick] [--step <name>]… [--keep-going]\n\
                     steps: lint, fmt, clippy, test, kiln, transform, clang-lint, release";

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// The steps to run, in gate order.
    pub steps: Vec<&'static str>,
    pub keep_going: bool,
}

/// Parses the arguments after `ci`; `Err` is the usage error's message.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut quick = false;
    let mut keep_going = false;
    let mut named: Vec<&str> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => quick = true,
            "--keep-going" => keep_going = true,
            "--step" => {
                let Some(name) = it.next() else { return Err("`--step` needs a name".into()) };
                named.push(name);
            }
            other => return Err(format!("unexpected argument `{other}`")),
        }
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
    Ok(Options { steps, keep_going })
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

/// Runs the gate over the repository at `root` with `cargo` and explicit
/// [`StepEnv`], writing the gate's lines to `out`; returns whether every step
/// passed.
pub fn run(opts: &Options, root: &Path, cargo: &OsStr, env: &StepEnv, out: &mut dyn Write) -> bool {
    if let Some(refusal) = bless_refusal(env.bless.as_deref()) {
        let _ = writeln!(out, "{refusal}");
        let _ = writeln!(out, "ci: FAILED ({BLESS} is set)");
        let _ = out.flush();
        return false;
    }
    let mut failed: Vec<&str> = Vec::new();
    for &name in &opts.steps {
        let _ = writeln!(out, "==> {name}");
        let _ = out.flush();
        let start = Instant::now();
        let outcome = run_step(name, root, cargo, env, out);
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
            failed.push(name);
        }
        let _ = out.flush();
        if !outcome.ok && !opts.keep_going {
            break;
        }
    }
    if failed.is_empty() {
        let _ = writeln!(out, "ci: ok");
    } else {
        let _ = writeln!(out, "ci: FAILED ({})", failed.join(", "));
    }
    let _ = out.flush();
    failed.is_empty()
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
        "test" => run_test_step("test", root, cargo, &[], env, out),
        "kiln" => {
            let clippy = [&["clippy"][..], &kiln_packages, &clippy_tail].concat();
            if !cargo_ok(cargo, root, &clippy, out) {
                return StepOutcome::failed();
            }
            run_test_step("kiln", root, cargo, KILN_CRATES, env, out)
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

/// Builds the test binaries with `cargo test --no-run --message-format=json-render-diagnostics`,
/// verifies them against `cargo metadata`, runs the collected executables
/// concurrently, writes `<target>/slip-ci-times.json`, and runs doc tests via
/// `cargo test --doc`.
fn run_test_step(
    step_name: &str,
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
    test_runner::order_longest_first(&mut specs, &prev_times);

    let mut expected_targets =
        match test_runner::verify_specs_match_metadata(&specs, &meta, selected_packages) {
            Ok(exp) => exp,
            Err(e) => {
                let _ = writeln!(out, "error: {e}");
                let _ = out.flush();
                return StepOutcome::failed();
            }
        };

    let dropped = drop_not_in_gate(&mut specs, &mut expected_targets.expected, &meta);
    if !dropped.is_empty() {
        let _ = writeln!(
            out,
            "{step_name}: note: not run in the gate (NOT_IN_GATE): {}",
            dropped.join(", ")
        );
        let _ = out.flush();
    }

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

    let header =
        test_runner::format_step_header(step_name, specs.len(), limit, &pool, runner.as_deref());
    let _ = writeln!(out, "{header}");
    let _ = out.flush();

    let scratch_base = env.test_root.clone().unwrap_or_else(|| target_dir.clone());
    let mut run_opts = test_runner::RunOptions::new(max_parallel, runner.as_deref());
    run_opts.scratch_base = Some(&scratch_base);
    let summary = test_runner::run_binaries_with_options(specs, &pool, &run_opts, out);

    let mut count_ok = true;
    if let Err(e) = test_runner::verify_results_match_expected(&summary, &expected_targets.expected)
    {
        let _ = writeln!(out, "error: {e}");
        let _ = out.flush();
        count_ok = false;
    }

    if !summary.results.is_empty() && target_dir.is_dir() {
        let updates: BTreeMap<String, f64> = summary
            .results
            .iter()
            .map(|r| (r.timing_key.clone(), r.duration.as_secs_f64()))
            .collect();
        test_runner::save_times(&times_path, &updates);
    }

    let doc_args = [&["test", "--doc"][..], &pkg_args].concat();
    let doc_ok = cargo_ok(cargo, root, &doc_args, out);
    if !doc_ok {
        let _ = writeln!(out, "error: doc tests failed");
        let _ = out.flush();
    }

    StepOutcome {
        ok: summary.ok && count_ok && doc_ok,
        test_stats: Some((summary.binaries_run, summary.longest)),
    }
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
