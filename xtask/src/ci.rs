//! `cargo xtask ci [--quick] [--step <name>]… [--keep-going] [--require-no-skips <reason>]…`:
//! the gate (`spec/harness.md` §2).
//!
//! Steps run in gate order ([`STEPS`]). `--quick` keeps the quick steps (and
//! does not run `preflight`); `--step` keeps the named ones (a name may be
//! given more than once; the order on the command line does not matter). Both
//! together keep the named steps and require each to be quick:
//! `--quick --step kiln` and `--quick --step preflight` are usage errors rather
//! than a gate that silently runs nothing. A failing step stops the gate unless
//! `--keep-going`.
//!
//! Output, on the writer given to [`run`] (the commands' own output goes
//! to the inherited stdout and stderr):
//!
//! ```text
//! host: rustc=…; clang++-19=…; clang-19=…; libc++=…; libstdc++=…; kiln=…[; host_root=…][; CPATH=…]
//! ==> <name>
//! <name>: ok (<seconds>s)                                          seconds with one decimal
//! <name>: ok (<seconds>s; <n> binaries, longest <name> <seconds>s) for `test` and `kiln`
//! <name>: FAILED
//! skips: none | skips: <n> total
//! ci: ok | ci: FAILED (<step>, <step>)
//! ```
//!
//! Exit status: 0 if every step that ran passed, 1 if one failed, 2 for a
//! usage error. Cargo is the `CARGO` environment variable (cargo sets it
//! for `cargo run`), else `cargo` on `PATH`; each cargo command runs in
//! the repository root, without `SLIP_DIGEST_ONLY`, `SLIP_TEST_THREADS`,
//! `SLIP_DIGEST_DERIVED` or `SLIP_DIGEST_TIMES` in its environment; the
//! `transform` and `clang-lint` steps also without `SLIP_REQUIRE_ALL`, and
//! test binaries and doc tests with `SLIP_REQUIRE_ALL=1`. Every cargo
//! command and test binary runs without the tool overrides
//! ([`TOOL_OVERRIDE_VARS`]: `SLIP_CLANG`, `SLIP_CLANGXX`, `SLIP_BIN`,
//! `KILN_RESOURCE_DIR`, `CCC_OVERRIDE_OPTIONS`; WP-246). Because cargo's
//! `[env]` configuration can still re-inject `SLIP_CLANG` into `cargo xtask
//! transform`, `transform` and `clang-lint` print a deterministic
//! `clang: <abs-path> (<version>)` oracle line, and `ci` fails the step if
//! that line is missing or does not match `preflight`'s `clang++-19`
//! resolved path and `--version`. Non-default `SLIP_CI_HOST_ROOT` and any
//! set `CPATH`/`CPLUS_INCLUDE_PATH`/`C_INCLUDE_PATH` are recorded on the
//! `host:` line. With any variable of [`FORBIDDEN_GATE_VARS`] set (even
//! empty) — `SLIP_BLESS`, `SLIP_P1_LIST`, `SLIP_CASE`, `SLIP_PITFALLS_ONLY`,
//! `WP172_INSPECT_ITEM9`, or `SLIP_WP086_DUMP_LIMIT` — no step runs and the
//! gate fails.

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
    Step { name: "preflight", quick: false },
    Step { name: "lint", quick: true },
    Step { name: "fmt", quick: true },
    Step { name: "clippy", quick: true },
    Step { name: "test", quick: true },
    Step { name: "kiln", quick: false },
    Step { name: "transform", quick: false },
    Step { name: "clang-lint", quick: false },
    Step { name: "release", quick: false },
];

const USAGE: &str = "usage: cargo xtask ci [--quick] [--step <name>]… [--keep-going] [--require-no-skips <reason>]…\n\
                     steps: preflight, lint, fmt, clippy, test, kiln, transform, clang-lint, release";

/// Environment variable asserting that missing gate prerequisites are errors
/// rather than skips (`spec/harness.md` §1 principle 3); set to `1` by `test`
/// and `kiln` steps (both test binaries and `cargo test --doc`, WP-240).
pub const REQUIRE_ALL: &str = "SLIP_REQUIRE_ALL";

/// Environment variable specifying forbidden skip reason substrings (`;`- or
/// newline-separated), equivalent to repeating `--require-no-skips <reason>`.
pub const REQUIRE_NO_SKIPS_ENV: &str = "SLIP_CI_REQUIRE_NO_SKIPS";

/// Environment variable overriding the root prefix for host filesystem probes
/// (default `/`), for testing preflight against a fake root.
pub const HOST_ROOT_ENV: &str = "SLIP_CI_HOST_ROOT";

/// A parsed command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// The steps to run, in gate order.
    pub steps: Vec<&'static str>,
    pub keep_going: bool,
    /// Skip reason substrings that must not occur during this gate run (WP-240).
    pub require_no_skips: Vec<String>,
}

/// Parses the arguments after `ci`; `Err` is the usage error's message.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut quick = false;
    let mut keep_going = false;
    let mut named: Vec<&str> = Vec::new();
    let mut require_no_skips: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => quick = true,
            "--keep-going" => keep_going = true,
            "--step" => {
                let Some(name) = it.next() else { return Err("`--step` needs a name".into()) };
                named.push(name);
            }
            "--require-no-skips" => {
                let Some(reason) = it.next() else {
                    return Err("`--require-no-skips` needs a reason".into());
                };
                let trimmed = reason.trim();
                if trimmed.is_empty() {
                    return Err("`--require-no-skips` needs a non-empty reason".into());
                }
                require_no_skips.push(trimmed.to_owned());
            }
            other => {
                if let Some(reason) = other.strip_prefix("--require-no-skips=") {
                    let trimmed = reason.trim();
                    if trimmed.is_empty() {
                        return Err("`--require-no-skips` needs a non-empty reason".into());
                    }
                    require_no_skips.push(trimmed.to_owned());
                } else {
                    return Err(format!("unexpected argument `{other}`"));
                }
            }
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
    Ok(Options { steps, keep_going, require_no_skips })
}

/// Explicit process environment inputs for [`run`], isolating the gate and
/// its tests from ambient process state (environment variables, cgroup limits,
/// `CARGO_TARGET_*_RUNNER`, `MAKEFLAGS`, `SLIP_TEST_ROOT`, `HOME`/`CARGO_HOME`,
/// and host toolchain roots).
#[derive(Debug, Clone)]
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
    /// Environment entries consulted by runner resolution and host probes
    /// (`CARGO_TARGET_*_RUNNER`, `CARGO_BUILD_TARGET`, `RUSTC`, `PATH`,
    /// `SLIP_KILN_PIN`).
    pub runner_env: Vec<(OsString, OsString)>,
    /// Root prefix for host filesystem probes (`/usr/lib/llvm-19/...`,
    /// `/usr/include/c++/...`), defaulting to `/`.
    pub host_root: PathBuf,
    /// Skip reason substrings forbidden via [`REQUIRE_NO_SKIPS_ENV`].
    pub require_no_skips: Vec<String>,
}

impl Default for StepEnv {
    fn default() -> Self {
        Self {
            bless: None,
            ci_jobs: None,
            est_rss_kb: None,
            rss_cap_kb: None,
            cgroup_memory_max: None,
            available_cores: 0,
            makeflags: None,
            test_root: None,
            cargo_target_dir: None,
            cargo_home: None,
            runner_env: Vec::new(),
            host_root: PathBuf::from("/"),
            require_no_skips: Vec::new(),
        }
    }
}

/// Parses [`REQUIRE_NO_SKIPS_ENV`] (`;`- or newline-separated reason substrings).
pub fn parse_require_no_skips_env(raw: Option<&str>) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    raw.split([';', '\n']).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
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
        let host_root = std::env::var_os(HOST_ROOT_ENV)
            .filter(|v| !v.is_empty())
            .map_or_else(|| PathBuf::from("/"), PathBuf::from);
        let require_no_skips =
            parse_require_no_skips_env(std::env::var(REQUIRE_NO_SKIPS_ENV).ok().as_deref());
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
            host_root,
            require_no_skips,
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

    fn lookup_env(&self, name: &str) -> Option<OsString> {
        self.runner_env.iter().rev().find(|(k, _)| k == OsStr::new(name)).map(|(_, v)| v.clone())
    }
}

/// Include-path environment variables that clang reads when compiling,
/// recorded on the `host:` line in deterministic order whenever set
/// (WP-246 FR1).
pub const INCLUDE_PATH_ENV_VARS: [&str; 3] = ["CPATH", "CPLUS_INCLUDE_PATH", "C_INCLUDE_PATH"];

/// Host toolchain and repository identity reported at the top of every `ci`
/// log and verified by the `preflight` step (WP-240).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostInfo {
    pub rustc: Option<String>,
    /// `clang++-19 --version`'s first line (`clang++-19` on `PATH`).
    pub clang_pp_19: Option<String>,
    /// Resolved absolute path of `clang++-19` on `PATH`, used to verify the
    /// `transform` and `clang-lint` steps' oracle line (WP-246 FR1 F0).
    pub clang_pp_19_path: Option<PathBuf>,
    /// `clang-19 --version`'s first line (`clang-19` on `PATH`).
    pub clang_19: Option<String>,
    pub libcxx_19: Option<String>,
    pub libstdcxx: Option<String>,
    pub kiln_pin: Option<String>,
    /// Non-default `SLIP_CI_HOST_ROOT` (present when `env.host_root != "/"`).
    pub host_root: Option<PathBuf>,
    /// Any of [`INCLUDE_PATH_ENV_VARS`] set in the gate's environment, in
    /// deterministic order.
    pub include_env: Vec<(String, String)>,
}

impl HostInfo {
    /// The expected `clang: <abs-path> (<version>)` oracle line for the
    /// `transform` and `clang-lint` steps when `clang++-19` is present.
    pub fn clang_oracle_line(&self) -> Option<String> {
        let path = self.clang_pp_19_path.as_deref()?;
        let ver = self.clang_pp_19.as_deref()?;
        Some(crate::transform::format_clang_oracle(path, ver))
    }
}

/// Probes the host's toolchain versions (`rustc`, `clang++-19`, `clang-19`, `libc++`,
/// `libstdc++`) and pinned `kiln` commit using only `root` and `env`.
pub fn probe_host(root: &Path, env: &StepEnv) -> HostInfo {
    let path_env = env.lookup_env("PATH");
    let rustc = probe_rustc(env.lookup_env("RUSTC").as_deref(), path_env.as_deref());
    let (clang_pp_19_path, clang_pp_19) =
        probe_on_path_with_resolved("clang++-19", root, path_env.as_deref());
    let clang_19 = probe_on_path("clang-19", path_env.as_deref());
    let libcxx_19 = probe_libcxx_19(&env.host_root);
    let libstdcxx = probe_libstdcxx(&env.host_root);
    let kiln_pin =
        probe_kiln_pin(root, env.lookup_env("SLIP_KILN_PIN").as_deref(), path_env.as_deref());
    let host_root = (env.host_root != Path::new("/")).then(|| env.host_root.clone());
    let include_env = INCLUDE_PATH_ENV_VARS
        .iter()
        .filter_map(|&name| {
            env.lookup_env(name).map(|v| (name.to_owned(), v.to_string_lossy().into_owned()))
        })
        .collect();
    HostInfo {
        rustc,
        clang_pp_19,
        clang_pp_19_path,
        clang_19,
        libcxx_19,
        libstdcxx,
        kiln_pin,
        host_root,
        include_env,
    }
}

/// Formats the `host: …` banner line printed at the start of every `ci` run.
pub fn format_host_line(info: &HostInfo) -> String {
    let mut line = format!(
        "host: rustc={}; clang++-19={}; clang-19={}; libc++={}; libstdc++={}; kiln={}",
        info.rustc.as_deref().unwrap_or("missing"),
        info.clang_pp_19.as_deref().unwrap_or("missing"),
        info.clang_19.as_deref().unwrap_or("missing"),
        info.libcxx_19.as_deref().unwrap_or("missing"),
        info.libstdcxx.as_deref().unwrap_or("missing"),
        info.kiln_pin.as_deref().unwrap_or("unknown"),
    );
    if let Some(root) = &info.host_root {
        use std::fmt::Write as _;
        let _ = write!(line, "; host_root={}", root.display());
    }
    for (name, val) in &info.include_env {
        use std::fmt::Write as _;
        let _ = write!(line, "; {name}={val}");
    }
    line
}

/// Checks every gate prerequisite (WP-240) and returns one actionable failure
/// message per missing prerequisite, naming the apt package(s) to install.
pub fn check_preflight(info: &HostInfo, env: &StepEnv) -> Vec<String> {
    let path_env = env.lookup_env("PATH");
    let mut missing = Vec::new();

    if info.clang_pp_19.is_none() {
        missing.push(
            "preflight: missing `clang++-19` on PATH; install apt packages: clang-19 lld-19 \
             (or run scripts/provision.sh --full)"
                .to_owned(),
        );
    }

    if info.clang_19.is_none() {
        missing.push(
            "preflight: missing `clang-19` on PATH; install apt packages: clang-19 lld-19 \
             (or run scripts/provision.sh --full)"
                .to_owned(),
        );
    }

    if info.libcxx_19.is_none() {
        missing.push(
            "preflight: missing libc++ 19 headers (/usr/lib/llvm-19/include/c++/v1/ranges); \
             install apt packages: libc++-19-dev libc++abi-19-dev \
             (or run scripts/provision.sh --full)"
                .to_owned(),
        );
    }

    if info.libstdcxx.is_none() {
        missing.push(
            "preflight: missing libstdc++ C++ standard library headers \
             (/usr/include/c++/<version>/cstddef); install apt packages: build-essential \
             libstdc++-dev (or run scripts/provision.sh --full)"
                .to_owned(),
        );
    }

    if find_on_path("patch", path_env.as_deref()).is_none() {
        missing.push(
            "preflight: missing `patch` on PATH; install apt package: patch \
             (or run scripts/provision.sh --full)"
                .to_owned(),
        );
    }

    if find_on_path("df", path_env.as_deref()).is_none() {
        missing.push("preflight: missing `df` on PATH; install apt package: coreutils".to_owned());
    }

    if find_on_path("git", path_env.as_deref()).is_none() {
        missing.push("preflight: missing `git` on PATH; install apt package: git".to_owned());
    }

    if find_on_path("python3", path_env.as_deref()).is_none() {
        missing
            .push("preflight: missing `python3` on PATH; install apt package: python3".to_owned());
    }

    if find_on_path("cmake", path_env.as_deref()).is_none() {
        missing.push(
            "preflight: missing `cmake` on PATH; install apt package: cmake \
             (or run scripts/provision.sh --full)"
                .to_owned(),
        );
    }

    if find_on_path("make", path_env.as_deref()).is_none() {
        missing.push(
            "preflight: missing `make` on PATH; install apt packages: make build-essential \
             (or run scripts/provision.sh --full)"
                .to_owned(),
        );
    }

    missing
}

fn find_on_path(name: &str, path_env: Option<&OsStr>) -> Option<PathBuf> {
    let paths = path_env?;
    std::env::split_paths(paths).map(|d| d.join(name)).find(|p| test_runner::is_executable_file(p))
}

fn first_version_line(prog: &Path, path_env: Option<&OsStr>) -> Option<String> {
    let mut cmd = Command::new(prog);
    cmd.arg("--version").stdin(Stdio::null());
    if let Some(p) = path_env {
        cmd.env("PATH", p);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned)
}

fn probe_rustc(rustc_env: Option<&OsStr>, path_env: Option<&OsStr>) -> Option<String> {
    let raw = rustc_env.filter(|v| !v.is_empty()).unwrap_or_else(|| OsStr::new("rustc"));
    let p = Path::new(raw);
    let resolved = if p.components().count() == 1 {
        find_on_path(p.to_str()?, path_env)?
    } else if test_runner::is_executable_file(p) {
        p.to_path_buf()
    } else {
        return None;
    };
    first_version_line(&resolved, path_env)
}

/// Resolves `name` on `PATH` and returns the first line of a successful
/// `--version`. C++ tests look up `clang++-19` (or `clang++`) on `PATH` —
/// never `/usr/lib/llvm-19/bin` directly — so `preflight` requires
/// `clang++-19` on `PATH` (WP-240 SF-1), and `clang-19` on `PATH` for
/// `xtask/tests/corpus.rs` (WP-240 N-B); each has its own probe and its own
/// field of the `host:` line (WP-240 N-F).
fn probe_on_path(name: &str, path_env: Option<&OsStr>) -> Option<String> {
    let prog = find_on_path(name, path_env)?;
    first_version_line(&prog, path_env)
}

fn probe_on_path_with_resolved(
    name: &str,
    root: &Path,
    path_env: Option<&OsStr>,
) -> (Option<PathBuf>, Option<String>) {
    let Some(prog) = find_on_path(name, path_env) else {
        return (None, None);
    };
    let resolved = crate::transform::resolve_clang_path(&prog, root, path_env);
    let version = first_version_line(&resolved, path_env);
    if version.is_some() { (Some(resolved), version) } else { (None, None) }
}

fn probe_libcxx_19(host_root: &Path) -> Option<String> {
    let inc = host_root.join("usr/lib/llvm-19/include/c++/v1");
    if !inc.join("ranges").is_file() {
        return None;
    }
    for rel in ["__config", "__configuration/abi.h", "version"] {
        if let Ok(text) = std::fs::read_to_string(inc.join(rel))
            && let Some(ver) = parse_libcpp_version(&text)
        {
            return Some(ver);
        }
    }
    Some("present".to_owned())
}

fn parse_libcpp_version(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(after_hash) = trimmed.strip_prefix('#') else {
            continue;
        };
        let after_hash = after_hash.trim_start();
        let Some(after_define) = after_hash.strip_prefix("define") else {
            continue;
        };
        if !after_define.starts_with(char::is_whitespace) {
            continue;
        }
        let mut parts = after_define.split_whitespace();
        if parts.next() != Some("_LIBCPP_VERSION") {
            continue;
        }
        let Some(num_str) = parts.next() else {
            continue;
        };
        let digits: String = num_str.chars().take_while(char::is_ascii_digit).collect();
        let Ok(v) = digits.parse::<u32>() else {
            continue;
        };
        if digits.len() >= 6 {
            let major = v / 10_000;
            let minor = (v / 100) % 100;
            let patch = v % 100;
            return Some(format!("{major}.{minor}.{patch}"));
        }
        if !digits.is_empty() {
            return Some(digits);
        }
    }
    None
}

fn probe_libstdcxx(host_root: &Path) -> Option<String> {
    let mut best: Option<(Vec<u32>, String)> = None;
    for rel in ["usr/include/c++", "usr/local/include/c++"] {
        let dir = host_root.join(rel);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(s) = name.to_str() else {
                continue;
            };
            if !s.starts_with(|c: char| c.is_ascii_digit()) {
                continue;
            }
            if !entry.path().join("cstddef").is_file() {
                continue;
            }
            let key: Vec<u32> = s.split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect();
            if best.as_ref().is_none_or(|(bk, _)| key > *bk) {
                best = Some((key, s.to_owned()));
            }
        }
    }
    best.map(|(_, ver)| ver)
}

fn short_hex_pin(raw: &str) -> Option<String> {
    const PIN_LEN: usize = 9;
    let trimmed = raw.trim();
    if trimmed.len() >= PIN_LEN && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(trimmed[..PIN_LEN].to_ascii_lowercase())
    } else {
        None
    }
}

fn probe_kiln_pin(
    root: &Path,
    env_pin: Option<&OsStr>,
    path_env: Option<&OsStr>,
) -> Option<String> {
    if let Some(raw) = env_pin.and_then(OsStr::to_str)
        && let Some(pin) = short_hex_pin(raw)
    {
        return Some(pin);
    }
    let kiln = root.join("kiln");
    if let Some(pin) = pin_via_git_files(&kiln) {
        return Some(pin);
    }
    let git_prog = find_on_path("git", path_env)?;
    let run_git = |dir: &Path, args: &[&str]| -> Option<String> {
        let out = Command::new(&git_prog)
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8(out.stdout).ok()?;
        let t = s.trim();
        (!t.is_empty()).then(|| t.to_owned())
    };
    if kiln.is_dir()
        && let Some(top) = run_git(&kiln, &["rev-parse", "--show-toplevel"])
        && std::fs::canonicalize(&top).ok() == std::fs::canonicalize(&kiln).ok()
        && let Some(head) = run_git(&kiln, &["rev-parse", "HEAD"])
        && let Some(pin) = short_hex_pin(&head)
    {
        return Some(pin);
    }
    if let Some(tree_oid) = run_git(root, &["rev-parse", "HEAD:kiln"])
        && let Some(pin) = short_hex_pin(&tree_oid)
    {
        return Some(pin);
    }
    None
}

fn pin_via_git_files(kiln: &Path) -> Option<String> {
    let dot_git = kiln.join(".git");
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else if dot_git.is_file() {
        let text = std::fs::read_to_string(&dot_git).ok()?;
        let rel = text.lines().next()?.strip_prefix("gitdir:")?.trim();
        let p = Path::new(rel);
        if p.is_absolute() { p.to_path_buf() } else { kiln.join(p) }
    } else {
        return None;
    };
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    let Some(ref_name) = head.strip_prefix("ref:") else {
        return short_hex_pin(head);
    };
    let ref_name = ref_name.trim();
    if let Ok(oid) = std::fs::read_to_string(git_dir.join(ref_name))
        && let Some(pin) = short_hex_pin(&oid)
    {
        return Some(pin);
    }
    if let Ok(text) = std::fs::read_to_string(git_dir.join("packed-refs")) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('^') {
                continue;
            }
            if let Some((oid, name)) = line.split_once(' ')
                && name.trim() == ref_name
            {
                return short_hex_pin(oid);
            }
        }
    }
    None
}

/// The cargo to run: `$CARGO`, else `cargo`.
pub fn cargo() -> OsString {
    std::env::var_os("CARGO").filter(|c| !c.is_empty()).unwrap_or_else(|| "cargo".into())
}

/// Runs the gate over the repository at `root` with `cargo` and explicit
/// [`StepEnv`], writing the gate's lines to `out`; returns whether every step
/// passed.
pub fn run(opts: &Options, root: &Path, cargo: &OsStr, env: &StepEnv, out: &mut dyn Write) -> bool {
    let refusals = gate_entry_refusals(env);
    if !refusals.is_empty() {
        for (_, msg) in &refusals {
            let _ = writeln!(out, "{msg}");
        }
        let names: Vec<&str> = refusals.iter().map(|(n, _)| *n).collect();
        let verb = if names.len() == 1 { "is" } else { "are" };
        let _ = writeln!(out, "ci: FAILED ({} {verb} set)", names.join(", "));
        let _ = out.flush();
        return false;
    }
    let host_info = probe_host(root, env);
    let _ = writeln!(out, "{}", format_host_line(&host_info));
    let _ = out.flush();

    let mut failed: Vec<&str> = Vec::new();
    let mut all_skips: Vec<test_runner::SkipEvent> = Vec::new();
    for &name in &opts.steps {
        let _ = writeln!(out, "==> {name}");
        let _ = out.flush();
        let start = Instant::now();
        let outcome = run_step(name, root, cargo, env, &host_info, out);
        all_skips.extend(outcome.skips);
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

    write_skips_summary(&all_skips, out);
    let mut forbidden: Vec<&str> = Vec::new();
    for pat in opts.require_no_skips.iter().chain(&env.require_no_skips) {
        if !forbidden.contains(&pat.as_str()) {
            forbidden.push(pat.as_str());
        }
    }
    if !check_require_no_skips(&all_skips, &forbidden, out) {
        failed.push("skips");
    }

    if failed.is_empty() {
        let _ = writeln!(out, "ci: ok");
    } else {
        let _ = writeln!(out, "ci: FAILED ({})", failed.join(", "));
    }
    let _ = out.flush();
    failed.is_empty()
}

fn write_skips_summary(skips: &[test_runner::SkipEvent], out: &mut dyn Write) {
    if skips.is_empty() {
        let _ = writeln!(out, "skips: none");
        return;
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for ev in skips {
        *counts.entry(ev.reason.as_str()).or_insert(0) += 1;
    }
    let mut rows: Vec<(&str, usize)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let _ = writeln!(out, "skips: {} total", skips.len());
    for (reason, count) in rows {
        let _ = writeln!(out, "  {count}x {reason}");
    }
}

fn check_require_no_skips(
    skips: &[test_runner::SkipEvent],
    forbidden: &[&str],
    out: &mut dyn Write,
) -> bool {
    let mut ok = true;
    for &pat in forbidden {
        let mut matched: BTreeMap<&str, usize> = BTreeMap::new();
        let mut total = 0usize;
        for ev in skips {
            if ev.reason.contains(pat) || ev.line.contains(pat) {
                *matched.entry(ev.reason.as_str()).or_insert(0) += 1;
                total += 1;
            }
        }
        if total > 0 {
            ok = false;
            let detail: Vec<String> =
                matched.into_iter().map(|(r, c)| format!("{c}x {r}")).collect();
            let _ = writeln!(
                out,
                "ci: --require-no-skips `{pat}` matched {total} skip(s): {}",
                detail.join("; ")
            );
        }
    }
    ok
}

struct StepOutcome {
    ok: bool,
    test_stats: Option<(usize, Option<(String, Duration)>)>,
    skips: Vec<test_runner::SkipEvent>,
}

impl StepOutcome {
    fn plain(ok: bool) -> Self {
        Self { ok, test_stats: None, skips: Vec::new() }
    }

    fn failed() -> Self {
        Self { ok: false, test_stats: None, skips: Vec::new() }
    }
}

fn run_step(
    name: &str,
    root: &Path,
    cargo: &OsStr,
    env: &StepEnv,
    host_info: &HostInfo,
    out: &mut dyn Write,
) -> StepOutcome {
    let clippy_tail = ["--all-targets", "--", "-D", "warnings"];
    let kiln_packages: Vec<&str> = KILN_CRATES.iter().flat_map(|c| ["-p", c]).collect();
    match name {
        "preflight" => {
            let failures = check_preflight(host_info, env);
            for msg in &failures {
                let _ = writeln!(out, "{msg}");
            }
            StepOutcome::plain(failures.is_empty())
        }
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
        "transform" => match crate::transform::discover(root) {
            Ok(tests) if tests.is_empty() => {
                let _ = writeln!(out, "transform: no transform tests yet (spec/harness.md §6)");
                StepOutcome::plain(true)
            }
            Ok(_) => {
                let (ok, skips) = cargo_ok_collect_skips(
                    "transform",
                    cargo,
                    root,
                    &["xtask", "transform"],
                    host_info,
                    out,
                );
                StepOutcome { ok, test_stats: None, skips }
            }
            Err(e) => {
                let _ = writeln!(out, "transform: {e}");
                StepOutcome::plain(false)
            }
        },
        "clang-lint" => {
            let (ok, skips) = cargo_ok_collect_skips(
                "clang-lint",
                cargo,
                root,
                &["xtask", "transform", "--clang-lint"],
                host_info,
                out,
            );
            StepOutcome { ok, test_stats: None, skips }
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
    for spec in &mut specs {
        spec.args.push(OsString::from("--show-output"));
        spec.env.push((OsString::from(REQUIRE_ALL), OsString::from("1")));
        spec.env_remove.extend(TOOL_OVERRIDE_VARS.map(OsString::from));
    }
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
    run_opts.filter_show_output = true;
    let summary = test_runner::run_binaries_with_options(specs, &pool, &run_opts, out);

    let mut count_ok = true;
    if let Err(e) = test_runner::verify_results_match_expected(&summary, &expected_targets.expected)
    {
        let _ = writeln!(out, "error: {e}");
        let _ = out.flush();
        count_ok = false;
    }

    save_step_times(&summary, &target_dir, &times_path);

    let doc_args = [&["test", "--doc"][..], &pkg_args].concat();
    let doc_ok = cargo_ok_with_env(cargo, root, &doc_args, &[(REQUIRE_ALL, "1")], out);
    if !doc_ok {
        let _ = writeln!(out, "error: doc tests failed");
        let _ = out.flush();
    }

    StepOutcome {
        ok: summary.ok && count_ok && doc_ok,
        test_stats: Some((summary.binaries_run, summary.longest)),
        skips: summary.skips,
    }
}

fn save_step_times(summary: &test_runner::RunSummary, target_dir: &Path, times_path: &Path) {
    if !summary.results.is_empty() && target_dir.is_dir() {
        let updates: BTreeMap<String, f64> = summary
            .results
            .iter()
            .map(|r| (r.timing_key.clone(), r.duration.as_secs_f64()))
            .collect();
        test_runner::save_times(times_path, &updates);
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

/// Environment variables that narrow the gate or soften its verdicts and are
/// refused at gate entry before any step runs (any value, including empty, is
/// refused — WP-246 FR1 F1).
pub const FORBIDDEN_GATE_VARS: &[(&str, &str)] = &[
    (
        BLESS,
        "the gate never blesses (spec/landed/api/WP-090.md): \
         unset it, bless with `cargo test -p slip_script --test api`, review the files",
    ),
    (
        "SLIP_P1_LIST",
        "the gate never softens verify rejections into a P1 survey list \
         (crates/slip_refactor/tests/common/verify_cli.rs): unset it before running `ci`",
    ),
    (
        "SLIP_CASE",
        "the gate never narrows `slip_refactor` rename tests to one case \
         (crates/slip_refactor/tests/rename.rs): unset it before running `ci`",
    ),
    (
        "SLIP_PITFALLS_ONLY",
        "the gate never narrows the pitfalls catalogue \
         (crates/slip_cli/tests/pitfalls.rs): unset it before running `ci`",
    ),
    (
        "WP172_INSPECT_ITEM9",
        "the gate never bypasses item-9 assertions in `slip_digest` \
         (crates/slip_digest/tests/rules.rs): unset it before running `ci`",
    ),
    (
        "SLIP_WP086_DUMP_LIMIT",
        "the gate never overrides the item-7 clang AST dump-size limit \
         (crates/slip_script/tests/subject_calls.rs): unset it before running `ci`",
    ),
];

/// Returns `(var_name, refusal_message)` for every variable of
/// [`FORBIDDEN_GATE_VARS`] that is set in `env` (including empty string `""`).
pub fn gate_entry_refusals(env: &StepEnv) -> Vec<(&'static str, String)> {
    let mut refused = Vec::new();
    for &(name, why) in FORBIDDEN_GATE_VARS {
        let val = if name == BLESS {
            env.bless.clone().or_else(|| env.lookup_env(BLESS))
        } else {
            env.lookup_env(name)
        };
        if let Some(v) = val {
            let msg = if name == BLESS {
                bless_refusal(Some(&v)).unwrap()
            } else {
                format!("ci: {name}={} is set; {why}", v.to_string_lossy())
            };
            refused.push((name, msg));
        }
    }
    refused
}

/// The variables of the digest's pair tests the gate removes from the
/// environment of what it runs.
const PAIR_TEST_VARS: [&str; 4] =
    ["SLIP_DIGEST_ONLY", "SLIP_TEST_THREADS", "SLIP_DIGEST_DERIVED", "SLIP_DIGEST_TIMES"];

/// The tool overrides the gate removes from the environment of every cargo
/// command and every test binary (spec/harness.md §2, WP-246), so the tools
/// and compiler oracles a green gate used are the ones `preflight` checked and
/// the `host:` line names: `SLIP_CLANG` (the clang oracle's compiler, §6.4:
/// `transform`, `clang-lint` and `xtask`'s tests), `SLIP_CLANGXX`
/// (`slip_refactor`'s `relocate_survey`), `SLIP_BIN` (the `slip` that
/// `slip_refactor`'s verify tests run), `KILN_RESOURCE_DIR` (Kiln's built-in
/// header resource directory), and `CCC_OVERRIDE_OPTIONS` (clang driver flag
/// rewrite). Each still works when a step or test is run directly.
pub const TOOL_OVERRIDE_VARS: [&str; 5] =
    ["SLIP_CLANG", "SLIP_CLANGXX", "SLIP_BIN", "KILN_RESOURCE_DIR", "CCC_OVERRIDE_OPTIONS"];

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
    // Nor is a tool override: the gate's compiler is the one `preflight`
    // checked, and its `slip` the one it built (WP-246).
    for var in TOOL_OVERRIDE_VARS {
        cmd.env_remove(var);
    }
    cmd
}

fn cargo_ok(cargo: &OsStr, root: &Path, args: &[&str], out: &mut dyn Write) -> bool {
    cargo_ok_with_env(cargo, root, args, &[], out)
}

fn cargo_ok_with_env(
    cargo: &OsStr,
    root: &Path,
    args: &[&str],
    extra_env: &[(&str, &str)],
    out: &mut dyn Write,
) -> bool {
    let _ = out.flush();
    let mut cmd = cargo_command(cargo, root, args);
    for &(k, v) in extra_env {
        cmd.env(k, v);
    }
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

/// Verifies that `transform` or `clang-lint` printed a single
/// `clang: <resolved-abs-path> (<--version first line>)` oracle line whose
/// path and version match `host_info`'s `clang++-19` (WP-246 FR1 F0).
pub fn verify_clang_oracle(
    step_name: &str,
    stdout: &str,
    host_info: &HostInfo,
    out: &mut dyn Write,
) -> bool {
    let (Some(exp_path), Some(exp_ver)) =
        (host_info.clang_pp_19_path.as_deref(), host_info.clang_pp_19.as_deref())
    else {
        let _ = writeln!(
            out,
            "{step_name}: cannot verify clang oracle: `clang++-19` is missing from PATH"
        );
        return false;
    };
    let exp_path_str = exp_path.to_string_lossy();
    let expected_line = crate::transform::format_clang_oracle(exp_path, exp_ver);
    let oracle_lines: Vec<&str> =
        stdout.lines().map(str::trim).filter(|l| l.starts_with("clang: ")).collect();
    let Some(&line) = oracle_lines.first() else {
        let _ =
            writeln!(out, "{step_name}: missing clang oracle line (expected `{expected_line}`)");
        return false;
    };
    if oracle_lines.len() > 1 {
        let _ = writeln!(
            out,
            "{step_name}: multiple clang oracle lines ({}); expected single `{expected_line}`",
            oracle_lines.len()
        );
        return false;
    }
    let Some((got_path, got_ver)) = crate::transform::parse_clang_oracle(line) else {
        let _ = writeln!(
            out,
            "{step_name}: malformed clang oracle line `{line}` (expected `{expected_line}`)"
        );
        return false;
    };
    if got_path != exp_path_str || got_ver != exp_ver {
        let _ = writeln!(
            out,
            "{step_name}: clang oracle mismatch: expected `{expected_line}`, got `{line}`"
        );
        return false;
    }
    true
}

/// Runs `cargo` through [`slip_exec::process::Child`] while forwarding its
/// stdout to `out` (stderr inherited so cargo progress streams live),
/// verifying the `clang: <abs-path> (<version>)` oracle line against
/// `host_info` (WP-246 FR1 F0), and extracting any skip lines (`SKIP …` /
/// `skipped: …`) for the gate's `skips:` summary and `--require-no-skips`
/// (WP-240 N-1). Only the `transform` and `clang-lint` steps use it, and it
/// removes `SLIP_REQUIRE_ALL` from the command's environment.
fn cargo_ok_collect_skips(
    step_name: &str,
    cargo: &OsStr,
    root: &Path,
    args: &[&str],
    host_info: &HostInfo,
    out: &mut dyn Write,
) -> (bool, Vec<test_runner::SkipEvent>) {
    let _ = out.flush();
    let mut cmd = cargo_command(cargo, root, args);
    // spec/harness.md §1 principle 3, §2, §6.3: `transform` and `clang-lint`
    // run without `SLIP_REQUIRE_ALL`, whatever the caller exports, so a
    // `require:` host-capability skip stays a skip in the gate (WP-240 SF-B).
    cmd.env_remove(REQUIRE_ALL);
    let io = Io { stdin: Stdio::inherit(), stdout: Stdio::piped(), stderr: Stdio::inherit() };
    let mut child = match Child::spawn(&cmd, io, &Limits::default()) {
        Ok(c) => c,
        Err(e) => {
            let _ =
                writeln!(out, "cannot run `{} {}`: {e}", cargo.to_string_lossy(), args.join(" "));
            return (false, Vec::new());
        }
    };
    let mut buf = Vec::new();
    let read_err = child.take_stdout().and_then(|mut stdout| stdout.read_to_end(&mut buf).err());
    if !buf.is_empty() {
        let _ = out.write_all(&buf);
        let _ = out.flush();
    }
    if let Some(e) = read_err {
        child.kill(Killed::Signal);
        let _ = child.wait();
        let _ = writeln!(
            out,
            "error reading stdout from `{} {}`: {e}",
            cargo.to_string_lossy(),
            args.join(" ")
        );
        return (false, Vec::new());
    }
    let mut ok = match child.wait() {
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
    };
    let mut skips = Vec::new();
    let text = String::from_utf8_lossy(&buf);
    for line in text.lines() {
        if let Some(reason) = test_runner::parse_skip_reason(line) {
            skips.push(test_runner::SkipEvent {
                binary: step_name.to_owned(),
                line: line.trim().to_owned(),
                reason,
            });
        }
    }
    if ok && !verify_clang_oracle(step_name, &text, host_info, out) {
        ok = false;
    }
    (ok, skips)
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
