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
//! host: rustc=…; clang++-19=…; clang++-19.path=…; clang-19=…; clang-19.path=…; libc++=…; libstdc++=…; kiln=…[; host_root=…]
//! [ci: note: not in the gate environment: <names>]
//! ==> <name>
//! <name>: ok (<seconds>s)                                          seconds with one decimal
//! <name>: ok (<seconds>s; <n> binaries, longest <name> <seconds>s) for deferred `test` and `kiln`
//! <name>: ok (<seconds>s; cargo test)                              for plain `test` and `kiln`
//! <name>: FAILED
//! skips: none | skips: <n> total
//! ci: ok | ci: FAILED (<step>, <step>) | ci: FAILED (cargo-env) | ci: FAILED (SLIP_BLESS is set)
//! ```
//!
//! Exit status: 0 if every step that ran passed, 1 if one failed, 2 for a
//! usage error.
//!
//! **The gate environment** (`spec/harness.md` §2, WP-246 FR2): at entry, `ci`
//! builds one allow-listed environment from the caller's variables
//! ([`GATE_ENV_EXACT`] and [`GATE_ENV_PREFIXES`]). Every process the gate
//! starts (cargo, the test binaries, `xtask transform`, the host probes) goes
//! through [`test_runner::command_with_env`], which calls `env_clear()` and
//! populates only that gate environment. `ci` reads its own settings from the
//! same set. The `test` and `kiln` steps run
//! `SLIP_REQUIRE_ALL=1 cargo test --no-fail-fast [-p …] -- --show-output`
//! (`docs/design/notes/258r-test-step-from-cargo.md`), using a postpone-only
//! wrapper (`xtask ci-run-test`) to replay recorded test executables in
//! parallel with Cargo's exact `(argv, cwd, restored env)` and falling back to
//! plain `cargo test` whenever overrides cannot be set up or a relative runner
//! path is encountered. `transform` and `clang-lint` run `xtask` directly (not
//! through cargo) with `CARGO_MANIFEST_DIR=<root>/xtask` and without
//! `SLIP_REQUIRE_ALL`. Before
//! the first step that runs cargo, `ci` runs
//! `cargo run --quiet --package xtask -- ci-env` in the gate environment with
//! `CARGO_TARGET_<TRIPLE>_RUNNER` overridden for that one command to a
//! pass-through that parses no arguments (this `xtask`, `ci-env-exec`:
//! [`ci_env_passthrough_runner`], [`crate::ci_env_exec`]) so no configured target runner alters the
//! environment, and fails with `ci: FAILED (cargo-env)` if the
//! probe exits non-zero, produces malformed/empty output, or cargo injects any
//! variable outside [`CARGO_ENV_EXEMPT_EXACT`] / [`CARGO_ENV_EXEMPT_PREFIXES`]
//! (with `PATH` allowing only rustup's leading `$CARGO_HOME/bin` or
//! `$RUSTUP_HOME/toolchains/…` entries). `transform`
//! and `clang-lint` still print `clang: <abs-path> (<version>)`, verified
//! against the `host:` line's `clang++-19.path` and `clang++-19` fields.
//! With `SLIP_BLESS` set (even empty), no step runs and the gate fails.

use crate::lint;
use crate::test_runner::{self, WorkspaceMeta};
use slip_exec::jobserver;
use slip_exec::process::{Child, Io, Killed, Limits};
use slip_exec::signals;
use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::hash::BuildHasher as _;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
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

/// Removes the targets of [`NOT_IN_GATE`] from `specs` (deferred mode only);
/// returns the removed ones as `<package>/<target>`.
pub fn drop_not_in_gate(
    specs: &mut Vec<test_runner::BinarySpec>,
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

/// Exact environment variable names passed unchanged from the caller into the
/// gate environment when set (`spec/harness.md` §2, Design 246r §2.1).
pub const GATE_ENV_EXACT: &[&str] = &[
    // Recorded on the `host:` line
    "PATH",
    "RUSTC",
    "SLIP_KILN_PIN",
    "SLIP_CI_HOST_ROOT",
    // Process basics
    "HOME",
    "USER",
    "LOGNAME",
    "TMPDIR",
    "TERM",
    "NO_COLOR",
    // Cargo and rustup (plus prefixes `CARGO_` and `RUSTUP_`)
    "CARGO",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTDOC",
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "RUST_BACKTRACE",
    // Scheduling and limits
    "MAKEFLAGS",
    "SLIP_JOBSERVER_FIFO",
    "KILN_JOBSERVER_FIFO",
    "SLIP_JOBS",
    "SLIP_CI_JOBS",
    "SLIP_CI_EST_RSS_KB",
    "SLIP_TEST_RSS_CAP_KB",
    "RUST_TEST_THREADS",
    // Can only add a failure
    "SLIP_CI_REQUIRE_NO_SKIPS",
    "SLIP_TEST_VOLUME",
    // Work directories
    "SLIP_TEST_ROOT",
];

/// Environment variable name prefixes passed unchanged from the caller into
/// the gate environment when set (`spec/harness.md` §2, Design 246r §2.1).
/// Never add `SLIP_` or `KILN_` here.
pub const GATE_ENV_PREFIXES: &[&str] = &["CARGO_", "RUSTUP_"];

/// Whether `name` is on the gate environment's allow-list.
pub fn is_gate_env_var(name: &OsStr) -> bool {
    let Some(s) = name.to_str() else {
        return false;
    };
    GATE_ENV_EXACT.contains(&s) || GATE_ENV_PREFIXES.iter().any(|p| s.starts_with(p))
}

/// Exact environment variable names cargo or rustup sets itself for processes
/// it starts; exempt from the `ci-env` entry probe (`spec/harness.md` §2,
/// Design 246r §2.3).
pub const CARGO_ENV_EXEMPT_EXACT: &[&str] = &[
    "CARGO",
    "CARGO_HOME",
    "CARGO_MAKEFLAGS",
    "RUSTUP_HOME",
    "LD_LIBRARY_PATH",
    "RUST_RECURSION_COUNT",
    "SSL_CERT_DIR",
    "SSL_CERT_FILE",
];

/// Environment variable name prefixes cargo or rustup sets itself for
/// processes it starts; exempt from the `ci-env` entry probe.
pub const CARGO_ENV_EXEMPT_PREFIXES: &[&str] = &["CARGO_PKG_", "CARGO_MANIFEST_", "RUSTUP_"];

/// Whether `name` is set by cargo or rustup itself and exempt from the
/// `ci-env` entry probe.
pub fn is_cargo_runtime_env_var(name: &OsStr) -> bool {
    let Some(s) = name.to_str() else {
        return false;
    };
    CARGO_ENV_EXEMPT_EXACT.contains(&s)
        || CARGO_ENV_EXEMPT_PREFIXES.iter().any(|p| s.starts_with(p))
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
    /// Resolved `CARGO_HOME` (or `$HOME/.cargo`) from the caller environment, if set.
    pub cargo_home: Option<PathBuf>,
    /// The allow-listed gate environment passed to every process the gate
    /// starts and consulted by host probes (Design 246r §2.1).
    pub gate_env: Vec<(OsString, OsString)>,
    /// Sorted `SLIP_*` / `KILN_*` variable names from the caller's environment
    /// that were excluded from `gate_env` (reported on the informational
    /// `ci: note: not in the gate environment:` line).
    pub dropped_slip_kiln_vars: Vec<String>,
    /// Root prefix for host filesystem probes (`/usr/lib/llvm-19/...`,
    /// `/usr/include/c++/...`), defaulting to `/`.
    pub host_root: PathBuf,
    /// Skip reason substrings forbidden via [`REQUIRE_NO_SKIPS_ENV`].
    pub require_no_skips: Vec<String>,
    /// The `xtask` executable whose `ci-env-exec` command is the entry
    /// probe's target runner ([`ci_env_passthrough_runner`]); `ci`'s own
    /// executable in [`main`], `None` in tests that drive [`run`] with a
    /// fake `xtask`.
    pub probe_runner: Option<PathBuf>,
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
            gate_env: Vec::new(),
            dropped_slip_kiln_vars: Vec::new(),
            host_root: PathBuf::from("/"),
            require_no_skips: Vec::new(),
            probe_runner: None,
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
    /// Builds [`StepEnv`] from an explicit iterator of caller environment
    /// variables, applying the allow-list once and deriving every gate setting
    /// strictly from the resulting allow-listed set.
    pub fn from_vars<I>(vars: I, cgroup_memory_max: Option<u64>, available_cores: usize) -> Self
    where
        I: IntoIterator<Item = (OsString, OsString)>,
    {
        let mut bless: Option<OsString> = None;
        let mut allowed: BTreeMap<OsString, OsString> = BTreeMap::new();
        let mut dropped: BTreeSet<String> = BTreeSet::new();

        for (k, v) in vars {
            if k == OsStr::new(BLESS) {
                bless = Some(v);
                continue;
            }
            if is_gate_env_var(&k) {
                allowed.insert(k, v);
            } else if let Some(ks) = k.to_str()
                && (ks.starts_with("SLIP_") || ks.starts_with("KILN_"))
            {
                dropped.insert(ks.to_owned());
            }
        }

        let gate_env: Vec<(OsString, OsString)> = allowed.into_iter().collect();
        let lookup_os = |name: &str| -> Option<OsString> {
            gate_env.iter().rev().find(|(k, _)| k == OsStr::new(name)).map(|(_, v)| v.clone())
        };
        let lookup_str =
            |name: &str| -> Option<String> { lookup_os(name).and_then(|v| v.into_string().ok()) };

        let cargo_home =
            lookup_os("CARGO_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| {
                lookup_os("HOME").filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".cargo"))
            });
        let host_root = lookup_os(HOST_ROOT_ENV)
            .filter(|v| !v.is_empty())
            .map_or_else(|| PathBuf::from("/"), PathBuf::from);
        let require_no_skips =
            parse_require_no_skips_env(lookup_str(REQUIRE_NO_SKIPS_ENV).as_deref());

        Self {
            bless,
            ci_jobs: lookup_str("SLIP_CI_JOBS"),
            est_rss_kb: lookup_str("SLIP_CI_EST_RSS_KB"),
            rss_cap_kb: lookup_str("SLIP_TEST_RSS_CAP_KB"),
            cgroup_memory_max,
            available_cores,
            makeflags: lookup_str("MAKEFLAGS"),
            test_root: lookup_os("SLIP_TEST_ROOT").filter(|v| !v.is_empty()).map(PathBuf::from),
            cargo_target_dir: lookup_os("CARGO_TARGET_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            cargo_home,
            gate_env,
            dropped_slip_kiln_vars: dropped.into_iter().collect(),
            host_root,
            require_no_skips,
            probe_runner: None,
        }
    }

    /// Captures all gate inputs from the current process environment and host
    /// cgroup / CPU configuration. This is the single place `ci` reads
    /// `std::env::vars_os`.
    pub fn from_process() -> Self {
        Self::from_vars(
            std::env::vars_os(),
            test_runner::read_cgroup_memory_max(),
            jobserver::available_cores(),
        )
    }

    /// Constructs a clean environment with no ambient `SLIP_*`, `MAKEFLAGS`,
    /// `CARGO_TARGET_*_RUNNER`, `CARGO_HOME`, or cgroup limits, carrying only
    /// `path` (for locating `rustc` / runners) and `available_cores = 4`.
    pub fn isolated(path: Option<OsString>) -> Self {
        let mut gate_env = Vec::new();
        if let Some(p) = path {
            gate_env.push((OsString::from("PATH"), p));
        }
        Self { available_cores: 4, gate_env, ..Self::default() }
    }

    /// The cargo executable from the gate environment (`$CARGO` if set and
    /// non-empty, else `cargo`).
    pub fn cargo(&self) -> OsString {
        self.lookup_env("CARGO").filter(|c| !c.is_empty()).unwrap_or_else(|| "cargo".into())
    }

    /// Sets or replaces a variable in `gate_env` (helper for tests).
    pub fn set_gate_var(&mut self, name: impl Into<OsString>, value: impl Into<OsString>) {
        let name = name.into();
        self.gate_env.retain(|(k, _)| *k != name);
        self.gate_env.push((name, value.into()));
    }

    fn lookup_env(&self, name: &str) -> Option<OsString> {
        self.gate_env.iter().rev().find(|(k, _)| k == OsStr::new(name)).map(|(_, v)| v.clone())
    }
}

/// Host toolchain and repository identity reported at the top of every `ci`
/// log and verified by the `preflight` step (WP-240, WP-246 FR2).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostInfo {
    pub rustc: Option<String>,
    /// `clang++-19 --version`'s first line (`clang++-19` on `PATH`).
    pub clang_pp_19: Option<String>,
    /// Resolved absolute path of `clang++-19` on `PATH` (parent canonicalized,
    /// file name kept; `resolve_clang_path`), recorded as `clang++-19.path=`
    /// and used to verify the `transform` and `clang-lint` oracle line.
    pub clang_pp_19_path: Option<PathBuf>,
    /// `clang-19 --version`'s first line (`clang-19` on `PATH`).
    pub clang_19: Option<String>,
    /// Resolved absolute path of `clang-19` on `PATH` (parent canonicalized,
    /// file name kept; `resolve_clang_path`), recorded as `clang-19.path=`.
    pub clang_19_path: Option<PathBuf>,
    pub libcxx_19: Option<String>,
    pub libstdcxx: Option<String>,
    pub kiln_pin: Option<String>,
    /// Non-default `SLIP_CI_HOST_ROOT` (present when `env.host_root != "/"`).
    pub host_root: Option<PathBuf>,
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
/// `libstdc++`), resolved clang paths, and pinned `kiln` commit using only
/// `root` and `env` (every probe subprocess runs with `env.gate_env` via
/// [`test_runner::command_with_env`]).
pub fn probe_host(root: &Path, env: &StepEnv) -> HostInfo {
    let rustc = probe_rustc(env.lookup_env("RUSTC").as_deref(), env);
    let (clang_pp_19_path, clang_pp_19) = probe_on_path_with_resolved("clang++-19", root, env);
    let (clang_19_path, clang_19) = probe_on_path_with_resolved("clang-19", root, env);
    let libcxx_19 = probe_libcxx_19(&env.host_root);
    let libstdcxx = probe_libstdcxx(&env.host_root);
    let kiln_pin = probe_kiln_pin(root, env.lookup_env("SLIP_KILN_PIN").as_deref(), env);
    let host_root = (env.host_root != Path::new("/")).then(|| env.host_root.clone());
    HostInfo {
        rustc,
        clang_pp_19,
        clang_pp_19_path,
        clang_19,
        clang_19_path,
        libcxx_19,
        libstdcxx,
        kiln_pin,
        host_root,
    }
}

fn needs_host_quoting(s: &str) -> bool {
    s.is_empty()
        || s.starts_with(' ')
        || s.ends_with(' ')
        || s.chars().any(|c| matches!(c, ';' | '"' | '\\') || c.is_control())
}

fn format_host_str(s: &str) -> String {
    if needs_host_quoting(s) { format!("\"{}\"", s.escape_debug()) } else { s.to_owned() }
}

fn format_host_os(v: &OsStr) -> String {
    match v.to_str() {
        Some(s) => format_host_str(s),
        None => format!("\"{}\"", v.to_string_lossy().escape_debug()),
    }
}

/// Formats the `host: …` banner line printed at the start of every `ci` run
/// (`spec/harness.md` §2, Design 246r §3).
pub fn format_host_line(info: &HostInfo) -> String {
    let opt_str = |v: Option<&str>, fallback: &str| format_host_str(v.unwrap_or(fallback));
    let opt_path = |v: Option<&Path>, fallback: &str| match v {
        Some(p) => format_host_os(p.as_os_str()),
        None => format_host_str(fallback),
    };
    let mut line = format!(
        "host: rustc={}; clang++-19={}; clang++-19.path={}; clang-19={}; clang-19.path={}; \
         libc++={}; libstdc++={}; kiln={}",
        opt_str(info.rustc.as_deref(), "missing"),
        opt_str(info.clang_pp_19.as_deref(), "missing"),
        opt_path(info.clang_pp_19_path.as_deref(), "missing"),
        opt_str(info.clang_19.as_deref(), "missing"),
        opt_path(info.clang_19_path.as_deref(), "missing"),
        opt_str(info.libcxx_19.as_deref(), "missing"),
        opt_str(info.libstdcxx.as_deref(), "missing"),
        opt_str(info.kiln_pin.as_deref(), "unknown"),
    );
    if let Some(root) = &info.host_root {
        use std::fmt::Write as _;
        let _ = write!(line, "; host_root={}", format_host_os(root.as_os_str()));
    }
    line
}

/// Parses a `host: key=val; …` line formatted by [`format_host_line`],
/// splitting on `; ` outside double quotes and unescaping Rust debug strings
/// (`spec/harness.md` §2, Design 246r §3).
pub fn parse_host_line(line: &str) -> Result<Vec<(String, String)>, String> {
    if line.contains('\n') || line.contains('\r') {
        return Err("host line contains a raw newline".into());
    }
    let Some(mut rest) = line.strip_prefix("host: ") else {
        return Err("host line missing `host: ` prefix".into());
    };
    if rest.is_empty() {
        return Err("host line has no fields".into());
    }
    let mut fields = Vec::new();
    loop {
        let Some(eq) = rest.find('=') else {
            return Err(format!("host field missing `=`: `{rest}`"));
        };
        let key = &rest[..eq];
        if key.is_empty()
            || key.chars().any(|c| matches!(c, ';' | '"' | '\\' | ' ') || c.is_control())
        {
            return Err(format!("invalid host field key `{key}`"));
        }
        rest = &rest[eq + 1..];
        let val = if let Some(after_open) = rest.strip_prefix('"') {
            let (unescaped, after_close) = parse_debug_quoted(after_open)?;
            rest = after_close;
            unescaped
        } else {
            let end = rest.find("; ").unwrap_or(rest.len());
            let bare = &rest[..end];
            if bare.is_empty()
                || bare.starts_with(' ')
                || bare.ends_with(' ')
                || bare.chars().any(|c| matches!(c, ';' | '"' | '\\') || c.is_control())
            {
                return Err(format!("invalid bare value for `{key}`: `{bare}`"));
            }
            rest = &rest[end..];
            bare.to_owned()
        };
        fields.push((key.to_owned(), val));
        if rest.is_empty() {
            break;
        }
        let Some(next) = rest.strip_prefix("; ") else {
            return Err(format!("expected `; ` separator after `{key}`, got `{rest}`"));
        };
        if next.is_empty() {
            return Err("trailing `; ` in host line".into());
        }
        rest = next;
    }
    Ok(fields)
}

fn parse_debug_quoted(s: &str) -> Result<(String, &str), String> {
    let mut out = String::new();
    let mut chars = s.char_indices();
    while let Some((idx, c)) = chars.next() {
        match c {
            '"' => return Ok((out, &s[idx + 1..])),
            '\\' => {
                let Some((_, esc)) = chars.next() else {
                    return Err("unterminated escape in quoted host value".into());
                };
                match esc {
                    '"' => out.push('"'),
                    '\'' => out.push('\''),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '0' => out.push('\0'),
                    'u' => {
                        let Some((_, '{')) = chars.next() else {
                            return Err("expected `{` after `\\u` in quoted host value".into());
                        };
                        let mut hex = String::new();
                        let mut closed = false;
                        for (_, hc) in chars.by_ref() {
                            if hc == '}' {
                                closed = true;
                                break;
                            }
                            hex.push(hc);
                        }
                        if !closed || hex.is_empty() {
                            return Err(
                                "unterminated `\\u{...}` escape in quoted host value".into()
                            );
                        }
                        let code = u32::from_str_radix(&hex, 16)
                            .map_err(|_| format!("invalid hex in `\\u{{{hex}}}`"))?;
                        let ch = char::from_u32(code)
                            .ok_or_else(|| format!("invalid unicode scalar `\\u{{{hex}}}`"))?;
                        out.push(ch);
                    }
                    other => return Err(format!("unsupported escape `\\{other}` in host value")),
                }
            }
            other if other.is_control() => {
                return Err(format!(
                    "unescaped control character `{other:?}` in quoted host value"
                ));
            }
            other => out.push(other),
        }
    }
    Err("unterminated quoted host value".into())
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

fn first_version_line(prog: &Path, env: &StepEnv) -> Option<String> {
    let mut cmd = test_runner::command_with_env(prog, &env.gate_env);
    cmd.arg("--version").stdin(Stdio::null());
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned)
}

fn probe_rustc(rustc_env: Option<&OsStr>, env: &StepEnv) -> Option<String> {
    let path_env = env.lookup_env("PATH");
    let raw = rustc_env.filter(|v| !v.is_empty()).unwrap_or_else(|| OsStr::new("rustc"));
    let p = Path::new(raw);
    let resolved = if p.components().count() == 1 {
        find_on_path(p.to_str()?, path_env.as_deref())?
    } else if test_runner::is_executable_file(p) {
        p.to_path_buf()
    } else {
        return None;
    };
    first_version_line(&resolved, env)
}

/// Resolves `name` on `PATH` (first executable file, parent directory
/// canonicalized, file name kept via `resolve_clang_path`) and returns both
/// the resolved path and the first line of a successful `--version`.
/// If `name` is absent or `--version` fails, both fields are `None` (`missing`
/// on the `host:` line, `spec/harness.md` §2).
fn probe_on_path_with_resolved(
    name: &str,
    root: &Path,
    env: &StepEnv,
) -> (Option<PathBuf>, Option<String>) {
    let path_env = env.lookup_env("PATH");
    let Some(prog) = find_on_path(name, path_env.as_deref()) else {
        return (None, None);
    };
    let resolved = crate::transform::resolve_clang_path(&prog, root, path_env.as_deref());
    let version = first_version_line(&resolved, env);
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
        let mut parts = after_define.split([' ', '\t']).filter(|s| !s.is_empty());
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

fn probe_kiln_pin(root: &Path, env_pin: Option<&OsStr>, env: &StepEnv) -> Option<String> {
    if let Some(raw) = env_pin.and_then(OsStr::to_str)
        && let Some(pin) = short_hex_pin(raw)
    {
        return Some(pin);
    }
    let kiln = root.join("kiln");
    if let Some(pin) = pin_via_git_files(&kiln) {
        return Some(pin);
    }
    let path_env = env.lookup_env("PATH");
    let git_prog = find_on_path("git", path_env.as_deref())?;
    let run_git = |dir: &Path, args: &[&str]| -> Option<String> {
        let out = test_runner::command_with_env(&git_prog, &env.gate_env)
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

/// Runs the gate over the repository at `root` with `cargo`, `xtask` (the
/// executable started directly for `transform` and `clang-lint`), and explicit
/// [`StepEnv`], writing the gate's lines to `out`; returns whether every step
/// passed.
pub fn run(
    opts: &Options,
    root: &Path,
    cargo: &OsStr,
    xtask: &Path,
    env: &StepEnv,
    out: &mut dyn Write,
) -> bool {
    if let Some(msg) = bless_refusal(env.bless.as_deref()) {
        let _ = writeln!(out, "{msg}");
        let _ = writeln!(out, "ci: FAILED ({BLESS} is set)");
        let _ = out.flush();
        return false;
    }
    let host_info = probe_host(root, env);
    let host_line = format_host_line(&host_info);
    let _ = writeln!(out, "{host_line}");
    if !env.dropped_slip_kiln_vars.is_empty() {
        let _ = writeln!(
            out,
            "ci: note: not in the gate environment: {}",
            env.dropped_slip_kiln_vars.join(", ")
        );
    }
    let _ = out.flush();

    let needs_cargo_probe = opts.steps.iter().any(|&s| !matches!(s, "preflight" | "lint"));
    if needs_cargo_probe && !probe_cargo_env(cargo, root, env, out) {
        let _ = writeln!(out, "ci: FAILED (cargo-env)");
        let _ = out.flush();
        return false;
    }

    let mut failed: Vec<&str> = Vec::new();
    let mut all_skips: Vec<test_runner::SkipEvent> = Vec::new();
    for &name in &opts.steps {
        let _ = writeln!(out, "==> {name}");
        let _ = out.flush();
        let start = Instant::now();
        let outcome = run_step(name, root, cargo, xtask, env, &host_info, &host_line, out);
        all_skips.extend(outcome.skips);
        if outcome.ok {
            write_step_ok(name, start, outcome.test_stats, out);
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

enum TestStepStats {
    Deferred { binaries_run: usize, longest: Option<(String, Duration)> },
    PlainCargoTest,
}

fn write_step_ok(
    name: &str,
    start: Instant,
    test_stats: Option<TestStepStats>,
    out: &mut dyn Write,
) {
    let secs = start.elapsed().as_secs_f64();
    match test_stats {
        Some(TestStepStats::Deferred {
            binaries_run,
            longest: Some((longest_name, longest_dur)),
        }) => {
            let word = if binaries_run == 1 { "binary" } else { "binaries" };
            let _ = writeln!(
                out,
                "{name}: ok ({secs:.1}s; {binaries_run} {word}, longest {longest_name} {:.1}s)",
                longest_dur.as_secs_f64()
            );
        }
        Some(TestStepStats::Deferred { binaries_run, longest: None }) => {
            let word = if binaries_run == 1 { "binary" } else { "binaries" };
            let _ = writeln!(out, "{name}: ok ({secs:.1}s; {binaries_run} {word})");
        }
        Some(TestStepStats::PlainCargoTest) => {
            let _ = writeln!(out, "{name}: ok ({secs:.1}s; cargo test)");
        }
        None => {
            let _ = writeln!(out, "{name}: ok ({secs:.1}s)");
        }
    }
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
    test_stats: Option<TestStepStats>,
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

#[allow(clippy::too_many_arguments, reason = "explicit gate step inputs with no ambient env reads")]
fn run_step(
    name: &str,
    root: &Path,
    cargo: &OsStr,
    xtask: &Path,
    env: &StepEnv,
    host_info: &HostInfo,
    host_line: &str,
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
        "fmt" => StepOutcome::plain(cargo_ok(cargo, root, &["fmt", "--all", "--check"], env, out)),
        // Without `-p`, cargo uses the workspace's default members: the
        // crates that do not link Kiln. The `kiln` step runs the same clippy
        // over `KILN_CRATES` (including `slip_cli`).
        "clippy" => StepOutcome::plain(cargo_ok(
            cargo,
            root,
            &[&["clippy"][..], &clippy_tail].concat(),
            env,
            out,
        )),
        "test" => run_test_step("test", root, cargo, xtask, &[], env, out),
        "kiln" => {
            let clippy = [&["clippy"][..], &kiln_packages, &clippy_tail].concat();
            if !cargo_ok(cargo, root, &clippy, env, out) {
                return StepOutcome::failed();
            }
            run_test_step("kiln", root, cargo, xtask, KILN_CRATES, env, out)
        }
        // spec/harness.md §2: direct spawn of `<xtask> transform` over the
        // tests of `tests/transform/`, and today's line while there are none.
        "transform" => match crate::transform::discover(root) {
            Ok(tests) if tests.is_empty() => {
                let _ = writeln!(out, "transform: no transform tests yet (spec/harness.md §6)");
                StepOutcome::plain(true)
            }
            Ok(_) => {
                let (ok, skips) = xtask_ok_collect_skips(
                    "transform",
                    xtask,
                    root,
                    &["transform"],
                    env,
                    host_line,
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
            let (ok, skips) = xtask_ok_collect_skips(
                "clang-lint",
                xtask,
                root,
                &["transform", "--clang-lint"],
                env,
                host_line,
                out,
            );
            StepOutcome { ok, test_stats: None, skips }
        }
        "release" => StepOutcome::plain(cargo_ok(
            cargo,
            root,
            &["check", "--workspace", "--release", "--all-targets"],
            env,
            out,
        )),
        _ => unreachable!("parse_args admits only the steps of STEPS, not `{name}`"),
    }
}

/// Prints `error: <e>` and fails the step.
fn step_error(out: &mut dyn Write, e: &str) -> StepOutcome {
    let _ = writeln!(out, "error: {e}");
    let _ = out.flush();
    StepOutcome::failed()
}

static NONCE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Generates a 16-hex-digit per-step nonce for Cargo's sentinel `cfg` runner
/// key (`docs/design/notes/258r-test-step-from-cargo.md` §4).
pub fn generate_step_nonce() -> String {
    let seq = NONCE_SEQ.fetch_add(1, Ordering::Relaxed);
    let n = RandomState::new().hash_one(seq);
    format!("{n:016x}")
}

/// Formats Cargo's `--config` override installing `wrapper_path` (`ci-run-test`)
/// under a per-step `cfg(not(slip_ci_<nonce>))` key.
pub fn sentinel_cfg_override(wrapper_path: &str, nonce: &str) -> String {
    format!("target.'cfg(not(slip_ci_{nonce}))'.runner=['{wrapper_path}','{CI_RUN_TEST}']")
}

type EnvPairs = Vec<(OsString, OsString)>;

fn build_override_env(
    step_env: &[(OsString, OsString)],
    wrapper_path: &str,
    plan_dir: &Path,
) -> (EnvPairs, EnvPairs) {
    let mut override_env = Vec::with_capacity(step_env.len() + 1);
    let mut restore = Vec::new();
    let plan_key = OsStr::new(CI_TEST_PLAN_ENV);
    for (k, v) in step_env {
        if k.as_os_str() == plan_key {
            continue;
        }
        if let Some(ks) = k.to_str()
            && ks.starts_with("CARGO_TARGET_")
            && ks.ends_with("_RUNNER")
            && let Some(vs) = v.to_str()
            && !vs.is_empty()
        {
            restore.push((k.clone(), v.clone()));
            override_env
                .push((k.clone(), OsString::from(format!("{wrapper_path} {CI_RUN_TEST} {vs}"))));
        } else {
            override_env.push((k.clone(), v.clone()));
        }
    }
    override_env.push((OsString::from(CI_TEST_PLAN_ENV), plan_dir.as_os_str().to_os_string()));
    (override_env, restore)
}

fn cargo_dry_run_ok(
    cargo: &OsStr,
    root: &Path,
    args: &[&str],
    env_vars: &[(OsString, OsString)],
) -> Result<(), String> {
    let mut cmd = test_runner::command_with_env(cargo, env_vars);
    cmd.args(args).current_dir(root);
    let io = Io { stdin: Stdio::null(), stdout: Stdio::piped(), stderr: Stdio::piped() };
    let mut child = Child::spawn(&cmd, io, &Limits::default())
        .map_err(|e| format!("cannot run dry run: {e}"))?;
    let mut out_pipe = child.take_stdout();
    let mut err_pipe = child.take_stderr();
    let (_, err_res) = std::thread::scope(|s| {
        let h_out = s.spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut r) = out_pipe {
                let _ = r.read_to_end(&mut buf);
            }
            buf
        });
        let h_err = s.spawn(move || {
            let mut buf = Vec::new();
            if let Some(ref mut r) = err_pipe {
                let _ = r.read_to_end(&mut buf);
            }
            buf
        });
        (h_out.join().unwrap_or_default(), h_err.join().unwrap_or_default())
    });
    let status = child.wait().map_err(|e| format!("dry run wait failed: {e}"))?;
    if status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&err_res);
    let first_err = stderr
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("error"))
        .or_else(|| stderr.lines().map(str::trim).find(|l| !l.is_empty()));
    match first_err {
        Some(line) => Err(format!("cargo runner override dry run failed: {line}")),
        None => Err("cargo runner override dry run failed".to_owned()),
    }
}

fn drain_skip_lines(
    step_name: &str,
    buf: &mut Vec<u8>,
    flush_tail: bool,
    skips: &mut Vec<test_runner::SkipEvent>,
) {
    while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
        let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
        let text = String::from_utf8_lossy(&line_bytes);
        let line = text.trim_end_matches(['\r', '\n']);
        if let Some(reason) = test_runner::parse_skip_reason(line) {
            skips.push(test_runner::SkipEvent {
                binary: step_name.to_owned(),
                line: line.trim().to_owned(),
                reason,
            });
        }
    }
    if flush_tail && !buf.is_empty() {
        let line_bytes = std::mem::take(buf);
        let text = String::from_utf8_lossy(&line_bytes);
        let line = text.trim_end_matches(['\r', '\n']);
        if let Some(reason) = test_runner::parse_skip_reason(line) {
            skips.push(test_runner::SkipEvent {
                binary: step_name.to_owned(),
                line: line.trim().to_owned(),
                reason,
            });
        }
    }
}

fn pump_pipe_chunks<R: Read>(
    pipe: Option<R>,
    is_stderr: bool,
    tx: &mpsc::Sender<(bool, Result<Vec<u8>, std::io::Error>)>,
) {
    let Some(mut r) = pipe else {
        return;
    };
    let mut chunk = [0u8; 8192];
    loop {
        match r.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if tx.send((is_stderr, Ok(chunk[..n].to_vec()))).is_err() {
                    break;
                }
            }
            Err(e) => {
                let _ = tx.send((is_stderr, Err(e)));
                break;
            }
        }
    }
}

fn run_cargo_test_b(
    step_name: &str,
    cargo: &OsStr,
    root: &Path,
    args: &[&str],
    env_vars: &[(OsString, OsString)],
    out: &mut dyn Write,
) -> (bool, Vec<test_runner::SkipEvent>) {
    let _ = out.flush();
    let mut cmd = test_runner::command_with_env(cargo, env_vars);
    cmd.args(args).current_dir(root);
    let io = Io { stdin: Stdio::inherit(), stdout: Stdio::piped(), stderr: Stdio::piped() };
    let mut child = match Child::spawn(&cmd, io, &Limits::default()) {
        Ok(c) => c,
        Err(e) => {
            let _ =
                writeln!(out, "cannot run `{} {}`: {e}", cargo.to_string_lossy(), args.join(" "));
            return (false, Vec::new());
        }
    };

    let out_pipe = child.take_stdout();
    let err_pipe = child.take_stderr();
    let mut skips = Vec::new();
    let mut read_err = false;

    std::thread::scope(|s| {
        let (tx, rx) = mpsc::channel::<(bool, Result<Vec<u8>, std::io::Error>)>();
        let tx_out = tx.clone();
        s.spawn(move || pump_pipe_chunks(out_pipe, false, &tx_out));
        let tx_err = tx.clone();
        s.spawn(move || pump_pipe_chunks(err_pipe, true, &tx_err));
        drop(tx);

        let mut out_line_buf = Vec::new();
        let mut err_line_buf = Vec::new();
        for (is_stderr, res) in rx {
            match res {
                Ok(bytes) => {
                    let _ = out.write_all(&bytes);
                    let _ = out.flush();
                    let buf = if is_stderr { &mut err_line_buf } else { &mut out_line_buf };
                    buf.extend_from_slice(&bytes);
                    drain_skip_lines(step_name, buf, false, &mut skips);
                }
                Err(e) => {
                    read_err = true;
                    let _ = writeln!(
                        out,
                        "error reading output from `{} {}`: {e}",
                        cargo.to_string_lossy(),
                        args.join(" ")
                    );
                }
            }
        }
        drain_skip_lines(step_name, &mut out_line_buf, true, &mut skips);
        drain_skip_lines(step_name, &mut err_line_buf, true, &mut skips);
    });

    if read_err {
        child.kill(Killed::Signal);
        let _ = child.wait();
        return (false, skips);
    }
    let ok = match child.wait() {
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
    (ok, skips)
}

struct DeferredSetup {
    plan_guard: test_runner::CaptureDirGuard,
    override_env: Vec<(OsString, OsString)>,
    cfg_override: String,
}

fn prepare_deferred_mode(
    root: &Path,
    cargo: &OsStr,
    xtask: &Path,
    pkg_args: &[&str],
    env: &StepEnv,
    step_env: &[(OsString, OsString)],
    parsed: &test_runner::ParsedBuild,
) -> Result<DeferredSetup, String> {
    let wrapper_bin = env
        .probe_runner
        .as_deref()
        .or_else(|| (!xtask.as_os_str().is_empty()).then_some(xtask))
        .ok_or_else(|| "xtask executable path unavailable".to_owned())?;
    if !test_runner::is_safe_runner_path(wrapper_bin) {
        return Err(format!(
            "xtask path `{}` is outside the safe runner byte set",
            wrapper_bin.display()
        ));
    }
    let wrapper_str = wrapper_bin.to_str().expect("is_safe_runner_path requires UTF-8");

    let scratch_base = env
        .test_root
        .clone()
        .or_else(|| env.cargo_target_dir.clone())
        .unwrap_or_else(|| root.join("target"));
    let plan_guard = test_runner::CaptureDirGuard::create(Some(&scratch_base), &env.gate_env)
        .map_err(|e| format!("cannot create test plan directory: {e}"))?;
    let executables: Vec<PathBuf> = parsed.tests.iter().map(|t| t.executable.clone()).collect();
    let (override_env, restore) = build_override_env(step_env, wrapper_str, plan_guard.path());
    test_runner::write_test_plan(plan_guard.path(), &executables, &restore)
        .map_err(|e| format!("cannot write test plan: {e}"))?;

    let nonce = generate_step_nonce();
    let cfg_override = sentinel_cfg_override(wrapper_str, &nonce);
    let a1_args =
        [&["test", "--no-run"][..], pkg_args, &["--config", cfg_override.as_str()]].concat();
    cargo_dry_run_ok(cargo, root, &a1_args, &override_env)?;

    Ok(DeferredSetup { plan_guard, override_env, cfg_override })
}

/// Runs the `test` or `kiln` step per Design 258r §4:
/// A0 (`cargo test --no-run --message-format=json-render-diagnostics`),
/// mode choice (safe `P`, plan dir, A1 dry run), B (`cargo test --no-fail-fast … -- --show-output`),
/// fallback to plain mode when requested, and verbatim concurrent replay of
/// postponed records.
fn run_test_step(
    step_name: &str,
    root: &Path,
    cargo: &OsStr,
    xtask: &Path,
    selected_packages: &[&str],
    env: &StepEnv,
    out: &mut dyn Write,
) -> StepOutcome {
    let pkg_args: Vec<&str> = selected_packages.iter().flat_map(|c| ["-p", c]).collect();
    let mut step_env: Vec<(OsString, OsString)> = env
        .gate_env
        .iter()
        .filter(|(k, _)| k.as_os_str() != OsStr::new(REQUIRE_ALL))
        .cloned()
        .collect();
    step_env.push((OsString::from(REQUIRE_ALL), OsString::from("1")));

    // A0, build: default cargo test selection, nothing overridden.
    let a0_args =
        [&["test", "--no-run", "--message-format=json-render-diagnostics"][..], &pkg_args].concat();
    let Some(json_stdout) = cargo_stdout_with_env(cargo, root, &a0_args, &step_env, out) else {
        return StepOutcome::failed();
    };
    let parsed = match test_runner::parse_cargo_messages(&json_stdout) {
        Ok(p) => p,
        Err(e) => return step_error(out, &e),
    };
    if parsed.tests.is_empty() {
        return step_error(out, "cargo test --no-run reported 0 test executables");
    }

    let meta = match query_metadata(cargo, root, &step_env) {
        Ok(m) => m,
        Err(e) => return step_error(out, &e),
    };
    let target_dir = meta
        .target_directory
        .clone()
        .or_else(|| env.cargo_target_dir.clone())
        .unwrap_or_else(|| root.join("target"));
    let times_path = target_dir.join(test_runner::TIMES_FILE);

    let (pool, max_parallel, limit) = match resolve_step_runtime(env) {
        Ok(rt) => rt,
        Err(e) => return step_error(out, &e),
    };

    let plain_args =
        [&["test", "--no-fail-fast"][..], &pkg_args, &["--", "--show-output"]].concat();

    let deferred =
        match prepare_deferred_mode(root, cargo, xtask, &pkg_args, env, &step_env, &parsed) {
            Ok(setup) => setup,
            Err(reason) => {
                let _ =
                    writeln!(out, "{step_name}: note: running through cargo, serially ({reason})");
                let _ = out.flush();
                let (ok, skips) =
                    run_cargo_test_b(step_name, cargo, root, &plain_args, &step_env, out);
                return StepOutcome { ok, test_stats: Some(TestStepStats::PlainCargoTest), skips };
            }
        };

    // B, run (deferred).
    let b_args = [
        &["test", "--no-fail-fast"][..],
        &pkg_args,
        &["--config", deferred.cfg_override.as_str(), "--", "--show-output"],
    ]
    .concat();
    let (b_ok, b_skips) =
        run_cargo_test_b(step_name, cargo, root, &b_args, &deferred.override_env, out);

    // Fallback: if wrapper asked for plain mode, discard records and re-run plain.
    if let Some(reason) = test_runner::read_plan_fallback(deferred.plan_guard.path()) {
        drop(deferred);
        let _ = writeln!(out, "{step_name}: note: running through cargo, serially ({reason})");
        let _ = out.flush();
        let (ok, skips) = run_cargo_test_b(step_name, cargo, root, &plain_args, &step_env, out);
        return StepOutcome { ok, test_stats: Some(TestStepStats::PlainCargoTest), skips };
    }

    // Replay (deferred, no fallback).
    let captures = match test_runner::read_capture_dir(&deferred.plan_guard.path().join("records"))
    {
        Ok(c) => c,
        Err(e) => return step_error(out, &e),
    };
    drop(deferred);

    replay_deferred_records(
        step_name,
        root,
        &target_dir,
        &times_path,
        env,
        (&pool, max_parallel, limit),
        &parsed,
        &meta,
        captures,
        b_ok,
        b_skips,
        out,
    )
}

#[allow(clippy::too_many_arguments, reason = "deferred replay state from run_test_step")]
fn replay_deferred_records(
    step_name: &str,
    root: &Path,
    target_dir: &Path,
    times_path: &Path,
    env: &StepEnv,
    runtime: (&jobserver::Pool, usize, test_runner::ConcurrencyLimit),
    parsed: &test_runner::ParsedBuild,
    meta: &WorkspaceMeta,
    captures: Vec<test_runner::CapturedInvocation>,
    b_ok: bool,
    mut b_skips: Vec<test_runner::SkipEvent>,
    out: &mut dyn Write,
) -> StepOutcome {
    if captures.is_empty() {
        return StepOutcome {
            ok: b_ok,
            test_stats: Some(TestStepStats::PlainCargoTest),
            skips: b_skips,
        };
    }

    let batch = match test_runner::build_deferred_specs(parsed, captures, meta, root) {
        Ok(b) => b,
        Err(e) => return step_error(out, &e),
    };
    let mut specs = batch.specs;

    let dropped = drop_not_in_gate(&mut specs, meta);
    if !dropped.is_empty() {
        let _ = writeln!(
            out,
            "{step_name}: note: not run in the gate (NOT_IN_GATE): {}",
            dropped.join(", ")
        );
        let _ = out.flush();
    }

    if specs.is_empty() {
        return StepOutcome {
            ok: b_ok,
            test_stats: Some(TestStepStats::Deferred { binaries_run: 0, longest: None }),
            skips: b_skips,
        };
    }

    let prev_times = test_runner::load_times(times_path);
    test_runner::order_longest_first(&mut specs, &prev_times);

    let (pool, max_parallel, limit) = runtime;
    let header =
        test_runner::format_step_header(step_name, specs.len(), limit, pool, &batch.runner_desc);
    let _ = writeln!(out, "{header}");
    let _ = out.flush();

    let scratch_base = env.test_root.clone().unwrap_or_else(|| target_dir.to_path_buf());
    let mut run_opts = test_runner::RunOptions::new(max_parallel);
    run_opts.scratch_base = Some(&scratch_base);
    run_opts.filter_show_output = true;
    run_opts.base_env = &env.gate_env;
    let summary = test_runner::run_binaries_with_options(specs, pool, &run_opts, out);

    save_step_times(&summary, target_dir, times_path);
    b_skips.extend(summary.skips);

    StepOutcome {
        ok: b_ok && summary.ok,
        test_stats: Some(TestStepStats::Deferred {
            binaries_run: summary.binaries_run,
            longest: summary.longest,
        }),
        skips: b_skips,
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

type StepRuntime = (jobserver::Pool, usize, test_runner::ConcurrencyLimit);

fn resolve_step_runtime(env: &StepEnv) -> Result<StepRuntime, String> {
    let limit = test_runner::resolve_concurrency(
        env.ci_jobs.as_deref(),
        env.est_rss_kb.as_deref(),
        env.rss_cap_kb.as_deref(),
        env.cgroup_memory_max,
        env.available_cores.max(1),
    )?;
    let (pool, max_parallel) =
        test_runner::resolve_pool(env.makeflags.as_deref(), limit.max_parallel);
    Ok((pool, max_parallel, limit))
}

fn query_metadata(
    cargo: &OsStr,
    root: &Path,
    env_vars: &[(OsString, OsString)],
) -> Result<WorkspaceMeta, String> {
    let args = ["metadata", "--no-deps", "--format-version", "1"];
    let mut cmd = test_runner::command_with_env(cargo, env_vars);
    cmd.args(args).current_dir(root);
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

/// Hidden `xtask ci-env` subcommand (`spec/harness.md` §2, Design 246r §2.3):
/// prints this process's environment as NUL-terminated `NAME=VALUE\0` records.
pub fn print_env_main(args: &[String]) -> ExitCode {
    if !args.is_empty() {
        eprintln!("xtask ci-env: unexpected argument `{}`", args[0]);
        return ExitCode::from(2);
    }
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    for (k, v) in std::env::vars_os() {
        #[cfg(unix)]
        let (kb, vb) = {
            use std::os::unix::ffi::OsStrExt as _;
            (k.as_bytes(), v.as_bytes())
        };
        #[cfg(not(unix))]
        let (ks, vs) = (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned());
        #[cfg(not(unix))]
        let (kb, vb) = (ks.as_bytes(), vs.as_bytes());
        if handle.write_all(kb).is_err()
            || handle.write_all(b"=").is_err()
            || handle.write_all(vb).is_err()
            || handle.write_all(b"\0").is_err()
        {
            return ExitCode::from(1);
        }
    }
    if handle.flush().is_err() {
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

/// Parses NUL-terminated `NAME=VALUE\0` records emitted by `xtask ci-env`.
///
/// Fails closed on any non-empty stream that is not NUL-terminated, contains
/// an empty record, lacks `=`, or has an empty variable name.
pub fn parse_nul_env(bytes: &[u8]) -> Result<BTreeMap<OsString, OsString>, String> {
    let mut out = BTreeMap::new();
    if bytes.is_empty() {
        return Ok(out);
    }
    if !bytes.ends_with(&[0]) {
        return Err("malformed ci-env output (missing trailing NUL terminator)".into());
    }
    for record in bytes[..bytes.len() - 1].split(|&b| b == 0) {
        if record.is_empty() {
            return Err("malformed ci-env record (empty record)".into());
        }
        let Some(eq) = record.iter().position(|&b| b == b'=') else {
            return Err(format!(
                "malformed ci-env record (missing `=`): `{}`",
                String::from_utf8_lossy(record)
            ));
        };
        if eq == 0 {
            return Err("malformed ci-env record (empty variable name)".into());
        }
        #[cfg(unix)]
        let (k, v) = {
            use std::os::unix::ffi::OsStringExt as _;
            (
                OsString::from_vec(record[..eq].to_vec()),
                OsString::from_vec(record[eq + 1..].to_vec()),
            )
        };
        #[cfg(not(unix))]
        let (k, v) = (
            OsString::from(String::from_utf8_lossy(&record[..eq]).into_owned()),
            OsString::from(String::from_utf8_lossy(&record[eq + 1..]).into_owned()),
        );
        out.insert(k, v);
    }
    Ok(out)
}

/// Design 246r §2.3 `PATH` allowance: when `$CARGO_HOME/bin` is not already
/// first on `PATH`, rustup prepends `$CARGO_HOME/bin` (and/or a toolchain bin
/// directory under `$RUSTUP_HOME/toolchains/`). No other `PATH` mutation is
/// permitted.
fn is_allowed_rustup_path_prepend(
    gate_map: &BTreeMap<&OsStr, &OsStr>,
    gate_path: Option<&OsStr>,
    child_path: &OsStr,
) -> bool {
    let gate_entries: Vec<PathBuf> =
        gate_path.map_or_else(Vec::new, |p| std::env::split_paths(p).collect());
    let child_entries: Vec<PathBuf> = std::env::split_paths(child_path).collect();
    if child_entries.len() <= gate_entries.len() {
        return false;
    }
    let prefix_len = child_entries.len() - gate_entries.len();
    if child_entries[prefix_len..] != gate_entries[..] {
        return false;
    }

    let lookup_nonempty = |name: &str| -> Option<PathBuf> {
        gate_map.get(OsStr::new(name)).filter(|v| !v.is_empty()).map(PathBuf::from)
    };
    let home = lookup_nonempty("HOME");
    let cargo_home_bin = lookup_nonempty("CARGO_HOME")
        .or_else(|| home.as_ref().map(|h| h.join(".cargo")))
        .map(|ch| ch.join("bin"));
    let rustup_toolchains = lookup_nonempty("RUSTUP_HOME")
        .or_else(|| home.as_ref().map(|h| h.join(".rustup")))
        .map(|rh| rh.join("toolchains"));

    child_entries[..prefix_len].iter().all(|entry| {
        if entry.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            return false;
        }
        let matches_cargo_bin = cargo_home_bin.as_deref().is_some_and(|cb| entry == cb);
        let under_toolchains = rustup_toolchains
            .as_deref()
            .is_some_and(|tc| entry.starts_with(tc) && entry.as_path() != tc);
        matches_cargo_bin || under_toolchains
    })
}

/// Computes the sorted list of variable names that `cargo` added or modified
/// relative to `gate_env`, excluding only variables cargo/rustup sets itself
/// ([`is_cargo_runtime_env_var`]) and Design 246r §2.3's `PATH` allowance
/// (leading `$CARGO_HOME/bin` or `$RUSTUP_HOME/toolchains/…` entries prepended
/// by rustup).
pub fn find_cargo_env_injections(
    gate_env: &[(OsString, OsString)],
    child_env: &BTreeMap<OsString, OsString>,
) -> Vec<String> {
    let gate_map: BTreeMap<&OsStr, &OsStr> =
        gate_env.iter().map(|(k, v)| (k.as_os_str(), v.as_os_str())).collect();
    let mut injected = Vec::new();
    for (k, v) in child_env {
        if is_cargo_runtime_env_var(k) {
            continue;
        }
        match gate_map.get(k.as_os_str()) {
            Some(&gate_v) if gate_v == v.as_os_str() => {}
            gate_opt
                if k == OsStr::new("PATH")
                    && is_allowed_rustup_path_prepend(&gate_map, gate_opt.copied(), v) => {}
            _ => injected.push(k.to_string_lossy().into_owned()),
        }
    }
    injected.sort();
    injected.dedup();
    injected
}

/// The hidden command that is the entry probe's target runner
/// (`spec/harness.md` §2, WP-256 N-a).
pub const CI_ENV_EXEC: &str = "ci-env-exec";

/// The hidden command that postpones each test binary's `(argv, cwd, restored env)`
/// directly from Cargo (`docs/design/notes/258r-test-step-from-cargo.md` §4).
pub const CI_RUN_TEST: &str = "ci-run-test";

/// Private environment variable carrying the deferred test plan directory to
/// `xtask ci-run-test`; removed by the wrapper before recording or exec'ing.
pub const CI_TEST_PLAN_ENV: &str = "SLIP_CI_TEST_PLAN";

/// The target runner of the `ci-env` entry probe, as the value of
/// `CARGO_TARGET_<TRIPLE>_RUNNER` (cargo splits it at whitespace): a
/// pass-through that neither alters the environment nor parses the
/// arguments cargo gives it, so configured target runners (such as bash
/// wrappers) neither add `PWD`/`SHLVL` nor strip `[env]` injections
/// (WP-246 FR3 H1).
///
/// It is `<xtask> ci-env-exec` ([`crate::ci_env_exec::main`]) when `xtask` is given and its
/// path is UTF-8 without whitespace. `env` is not used then because it reads
/// every leading `NAME=VALUE` operand as an assignment, so a target directory
/// holding `=` turned the probed binary's path into one (WP-256 N-a). Without
/// a usable `xtask` it is `/usr/bin/env --` (or `/bin/env`, or `env` on
/// `PATH`), which works unless that path holds `=`.
pub fn ci_env_passthrough_runner(xtask: Option<&Path>, path_env: Option<&OsStr>) -> OsString {
    if let Some(s) = xtask.and_then(Path::to_str)
        && !s.is_empty()
        && !s.chars().any(char::is_whitespace)
    {
        return OsString::from(format!("{s} {CI_ENV_EXEC}"));
    }
    for candidate in ["/usr/bin/env", "/bin/env"] {
        if test_runner::is_executable_file(Path::new(candidate)) {
            return OsString::from(format!("{candidate} --"));
        }
    }
    if let Some(found) = find_on_path("env", path_env)
        && let Some(s) = found.to_str()
        && !s.chars().any(|c| c.is_ascii_whitespace())
    {
        return OsString::from(format!("{s} --"));
    }
    OsString::from("env --")
}

/// Builds the environment for the `ci-env` entry probe: `env.gate_env` with
/// `CARGO_TARGET_<TRIPLE>_RUNNER` (and any existing `CARGO_TARGET_*_RUNNER`)
/// overridden to [`ci_env_passthrough_runner`] for that single command.
fn ci_env_probe_env(env: &StepEnv) -> Vec<(OsString, OsString)> {
    let passthrough =
        ci_env_passthrough_runner(env.probe_runner.as_deref(), env.lookup_env("PATH").as_deref());
    let mut probe_env: Vec<(OsString, OsString)> = env
        .gate_env
        .iter()
        .map(|(k, v)| {
            if let Some(ks) = k.to_str()
                && ks.starts_with("CARGO_TARGET_")
                && ks.ends_with("_RUNNER")
            {
                (k.clone(), passthrough.clone())
            } else {
                (k.clone(), v.clone())
            }
        })
        .collect();
    if let Some(triple) = test_runner::target_triple_with_env(&env.gate_env) {
        let runner_var = OsString::from(test_runner::runner_env_var(&triple));
        probe_env.retain(|(k, _)| *k != runner_var);
        probe_env.push((runner_var, passthrough));
    }
    probe_env
}

/// Entry probe (`spec/harness.md` §2, Design 246r §2.3, WP-246 FR3 H1/MF1/SF1):
/// runs `$CARGO run --quiet --package xtask -- ci-env` in `root` with
/// `env.gate_env` and a pass-through runner (bypassing any configured target
/// runner), failing closed on non-zero exit, malformed/empty output, or any
/// added/modified non-exempt variable (from `[env]`).
fn probe_cargo_env(cargo: &OsStr, root: &Path, env: &StepEnv, out: &mut dyn Write) -> bool {
    let args = ["run", "--quiet", "--package", "xtask", "--", "ci-env"];
    let probe_env = ci_env_probe_env(env);
    let mut cmd = test_runner::command_with_env(cargo, &probe_env);
    cmd.args(args).current_dir(root);
    let io = Io { stdin: Stdio::null(), stdout: Stdio::piped(), stderr: Stdio::piped() };
    let mut child = match Child::spawn(&cmd, io, &Limits::default()) {
        Ok(c) => c,
        Err(e) => {
            let _ =
                writeln!(out, "cannot run `{} {}`: {e}", cargo.to_string_lossy(), args.join(" "));
            return false;
        }
    };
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
    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(
                out,
                "cannot wait for `{} {}`: {e}",
                cargo.to_string_lossy(),
                args.join(" ")
            );
            return false;
        }
    };
    let stdout = match out_res {
        Ok(b) => b,
        Err(e) => {
            let _ = writeln!(
                out,
                "error reading stdout from `{} {}`: {e}",
                cargo.to_string_lossy(),
                args.join(" ")
            );
            return false;
        }
    };
    let stderr_bytes = err_res.unwrap_or_default();
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let detail =
            if stderr.trim().is_empty() { String::new() } else { format!(": {}", stderr.trim()) };
        let _ = writeln!(
            out,
            "ci: `{} {}` failed ({status}){detail}",
            cargo.to_string_lossy(),
            args.join(" ")
        );
        return false;
    }
    let child_env = match parse_nul_env(&stdout) {
        Ok(m) => m,
        Err(e) => {
            let _ = writeln!(out, "ci: {e}");
            return false;
        }
    };
    if child_env.is_empty() {
        let _ = writeln!(out, "ci: malformed ci-env output (empty environment)");
        return false;
    }
    let injections = find_cargo_env_injections(&probe_env, &child_env);
    if !injections.is_empty() {
        for name in &injections {
            let _ = writeln!(
                out,
                "ci: cargo adds {name} to what it runs (an [env] entry of a cargo \
                 configuration file); the gate runs only in its own environment: remove the entry"
            );
        }
        return false;
    }
    true
}

fn cargo_command(cargo: &OsStr, root: &Path, args: &[&str], env: &StepEnv) -> Command {
    let mut cmd = test_runner::command_with_env(cargo, &env.gate_env);
    cmd.args(args).current_dir(root);
    cmd
}

fn xtask_command(xtask: &Path, root: &Path, args: &[&str], env: &StepEnv) -> Command {
    let mut cmd = test_runner::command_with_env(xtask, &env.gate_env);
    cmd.args(args).current_dir(root).env("CARGO_MANIFEST_DIR", root.join("xtask"));
    cmd
}

fn cargo_ok(cargo: &OsStr, root: &Path, args: &[&str], env: &StepEnv, out: &mut dyn Write) -> bool {
    cargo_ok_with_env(cargo, root, args, env, &[], out)
}

fn cargo_ok_with_env(
    cargo: &OsStr,
    root: &Path,
    args: &[&str],
    env: &StepEnv,
    extra_env: &[(&str, &str)],
    out: &mut dyn Write,
) -> bool {
    let _ = out.flush();
    let mut cmd = cargo_command(cargo, root, args, env);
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
/// path and version match the `host:` line's `clang++-19.path` and
/// `clang++-19` fields (`spec/harness.md` §6.4, Design 246r §2.6 & §3).
pub fn verify_clang_oracle(
    step_name: &str,
    stdout: &str,
    host_line: &str,
    out: &mut dyn Write,
) -> bool {
    let Ok(fields) = parse_host_line(host_line) else {
        let _ = writeln!(out, "{step_name}: cannot verify clang oracle: malformed host line");
        return false;
    };
    let field = |key: &str| {
        fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).filter(|&v| v != "missing")
    };
    let (Some(exp_path), Some(exp_ver)) = (field("clang++-19.path"), field("clang++-19")) else {
        let _ = writeln!(
            out,
            "{step_name}: cannot verify clang oracle: `clang++-19` is missing from PATH"
        );
        return false;
    };
    let expected_line = crate::transform::format_clang_oracle(Path::new(exp_path), exp_ver);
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
    if got_path != exp_path || got_ver != exp_ver {
        let _ = writeln!(
            out,
            "{step_name}: clang oracle mismatch: expected `{expected_line}`, got `{line}`"
        );
        return false;
    }
    true
}

/// Runs `xtask` directly (not through cargo, Design 246r §2.2) in the gate
/// environment with `CARGO_MANIFEST_DIR=<root>/xtask` while forwarding its
/// stdout to `out` (stderr inherited), verifying the
/// `clang: <abs-path> (<version>)` oracle line against the `host:` line's
/// `clang++-19.path` and `clang++-19` fields, and extracting any skip lines
/// for the gate's `skips:` summary and `--require-no-skips`.
fn xtask_ok_collect_skips(
    step_name: &str,
    xtask: &Path,
    root: &Path,
    args: &[&str],
    env: &StepEnv,
    host_line: &str,
    out: &mut dyn Write,
) -> (bool, Vec<test_runner::SkipEvent>) {
    let _ = out.flush();
    if xtask.as_os_str().is_empty() {
        let _ = writeln!(
            out,
            "cannot run `xtask {}`: current executable path unavailable",
            args.join(" ")
        );
        return (false, Vec::new());
    }
    let cmd = xtask_command(xtask, root, args, env);
    let io = Io { stdin: Stdio::inherit(), stdout: Stdio::piped(), stderr: Stdio::inherit() };
    let mut child = match Child::spawn(&cmd, io, &Limits::default()) {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(out, "cannot run `{} {}`: {e}", xtask.display(), args.join(" "));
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
            xtask.display(),
            args.join(" ")
        );
        return (false, Vec::new());
    }
    let mut ok = match child.wait() {
        Ok(status) => status.success(),
        Err(e) => {
            let _ = writeln!(out, "cannot wait for `{} {}`: {e}", xtask.display(), args.join(" "));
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
    if ok && !verify_clang_oracle(step_name, &text, host_line, out) {
        ok = false;
    }
    (ok, skips)
}

/// Runs `cargo` through [`slip_exec::process::Child`] with explicit `env_vars`,
/// inherited stderr (so compiler progress and rendered diagnostics stream
/// normally), and captured stdout, returning `Some(stdout)` only on exit status
/// 0 with valid UTF-8 and no pipe-read error.
fn cargo_stdout_with_env(
    cargo: &OsStr,
    root: &Path,
    args: &[&str],
    env_vars: &[(OsString, OsString)],
    out: &mut dyn Write,
) -> Option<String> {
    let _ = out.flush();
    let mut cmd = test_runner::command_with_env(cargo, env_vars);
    cmd.args(args).current_dir(root);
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
    let mut env = StepEnv::from_process();
    let cargo = env.cargo();
    let xtask = std::env::current_exe().unwrap_or_default();
    env.probe_runner = Some(xtask.clone()).filter(|x| !x.as_os_str().is_empty());
    let mut stdout = std::io::stdout();
    let code = if run(&opts, root, &cargo, &xtask, &env, &mut stdout) {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    };
    signals::finish(code)
}
