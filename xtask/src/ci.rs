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
//! host: rustc=…; clang++-19=…; clang++-19.path=…; clang-19=…; clang-19.path=…; kiln=…[; kiln.clang_compat=…; kiln.llvm_dir=…; kiln.llvm_major=…; kiln.libcxx=…; kiln.gcc=…; kiln.resource_dir=…; kiln.clangxx=…]
//! [ci: note: not in the gate environment: <names>]
//! ==> <name>
//! <name>: ok (<seconds>s)                                          seconds with one decimal
//! <name>: ok (<seconds>s; <n> binaries, longest <name> <seconds>s) for `test` and `kiln`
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
//! same set. The gate itself sets `SLIP_REQUIRE_ALL=1` on test binaries and
//! doc tests (absent on `transform` and `clang-lint`), the per-binary
//! `CARGO_*` and `OUT_DIR` values `build_specs` computes, and
//! `CARGO_MANIFEST_DIR=<root>/xtask` on the directly spawned `xtask` for
//! `transform` and `clang-lint` (started directly, not through cargo). Before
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

mod probe_cache;
pub use probe_cache::ProbeCache;

use crate::ci_shard;
use crate::lint;
use crate::test_runner::{self, WorkspaceMeta};
use slip_exec::jobserver;
use slip_exec::process::{Child, Io, Killed, Limits};
use slip_exec::signals;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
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
    expected: &mut BTreeSet<test_runner::TargetKey>,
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

const USAGE: &str = "usage: cargo xtask ci [--quick] [--step <name>]… [--shard K/N] [--keep-going] [--require-no-skips <reason>]…\n\
                     \x20      cargo xtask ci --list-binaries test|kiln\n\
                     steps: preflight, lint, fmt, clippy, test, kiln, transform, clang-lint, release";

/// Environment variable asserting that missing gate prerequisites are errors
/// rather than skips (`spec/harness.md` §1 principle 3); set to `1` by `test`
/// and `kiln` steps (both test binaries and `cargo test --doc`, WP-240).
pub const REQUIRE_ALL: &str = "SLIP_REQUIRE_ALL";

/// Environment variable specifying forbidden skip reason substrings (`;`- or
/// newline-separated), equivalent to repeating `--require-no-skips <reason>`.
pub const REQUIRE_NO_SKIPS_ENV: &str = "SLIP_CI_REQUIRE_NO_SKIPS";

/// A parsed command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// The steps to run, in gate order.
    pub steps: Vec<&'static str>,
    pub keep_going: bool,
    /// Skip reason substrings that must not occur during this gate run (WP-240).
    pub require_no_skips: Vec<String>,
    /// `--shard K/N`: the `test` and `kiln` steps run slice `K` of `N`
    /// ([`ci_shard`]); `None` (or `1/1`) runs them whole.
    pub shard: Option<ci_shard::Shard>,
    /// `--quick`: no Kiln toolchain query, so the `test` step's clang oracle
    /// is not identified (`spec/harness.md` §2, WP-283).
    pub quick: bool,
}

/// Parses the arguments after `ci`; `Err` is the usage error's message.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut quick = false;
    let mut keep_going = false;
    let mut named: Vec<&str> = Vec::new();
    let mut require_no_skips: Vec<String> = Vec::new();
    let mut shard = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => quick = true,
            "--keep-going" => keep_going = true,
            "--step" => {
                let Some(name) = it.next() else { return Err("`--step` needs a name".into()) };
                named.push(name);
            }
            "--shard" => {
                let Some(s) = it.next() else { return Err("`--shard` needs K/N".into()) };
                if shard.replace(ci_shard::Shard::parse(s)?).is_some() {
                    return Err("`--shard` given twice".into());
                }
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
        .collect::<Vec<_>>();
    if shard.is_some() && !steps.iter().any(|s| matches!(*s, "test" | "kiln")) {
        return Err("`--shard` slices the `test` and `kiln` steps; neither is selected".into());
    }
    let shard = shard.filter(|s| s.n > 1);
    Ok(Options { steps, keep_going, require_no_skips, shard, quick })
}

/// Exact environment variable names passed unchanged from the caller into the
/// gate environment when set (`spec/harness.md` §2, Design 246r §2.1).
pub const GATE_ENV_EXACT: &[&str] = &[
    // Recorded on the `host:` line
    "PATH",
    "RUSTC",
    "SLIP_KILN_PIN",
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

/// Variables the gate sets in its environment when the caller does not
/// (`spec/harness.md` §2 "Build settings"). Debug info made the heaviest
/// tests about ten times slower on a hosted runner (WP-275: one test over
/// 82 minutes against 460 s), and no run reuses incremental state. A
/// caller's value passes through unchanged (WP-246 R2).
pub const GATE_BUILD_DEFAULTS: &[(&str, &str)] =
    &[("CARGO_PROFILE_DEV_DEBUG", "0"), ("CARGO_INCREMENTAL", "0")];

/// An explicit empty flag value shadows Cargo's config-file flags.
const GATE_FLAG_DEFAULTS: [&str; 2] = ["RUSTFLAGS", "RUSTDOCFLAGS"];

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
    /// The allow-listed gate environment passed to every process the gate
    /// starts and consulted by runner resolution and host probes (Design 246r
    /// §2.1).
    pub gate_env: Vec<(OsString, OsString)>,
    /// Sorted `SLIP_*` / `KILN_*` variable names from the caller's environment
    /// that were excluded from `gate_env` (reported on the informational
    /// `ci: note: not in the gate environment:` line).
    pub dropped_slip_kiln_vars: Vec<String>,
    /// Skip reason substrings forbidden via [`REQUIRE_NO_SKIPS_ENV`].
    pub require_no_skips: Vec<String>,
    /// The `xtask` executable whose `ci-env-exec` command is the entry
    /// probe's target runner ([`ci_env_passthrough_runner`]); `ci`'s own
    /// executable in [`main`], `None` in tests that drive [`run`] with a
    /// fake `xtask`.
    pub probe_runner: Option<PathBuf>,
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

        // The gate's own build settings, unless the caller set them
        // (spec/harness.md §2: "Build settings"): no debug info and no
        // incremental state, so a run without scripts/env.sh (a hosted
        // runner) builds what the development host builds.
        for (k, v) in GATE_BUILD_DEFAULTS {
            allowed.entry(OsString::from(k)).or_insert_with(|| OsString::from(v));
        }
        for key in GATE_FLAG_DEFAULTS {
            allowed.entry(OsString::from(key)).or_default();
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
    /// `CARGO_TARGET_*_RUNNER`, `CARGO_HOME`, or cgroup limits, carrying
    /// `path` (for locating `rustc` / runners), the empty flag defaults and
    /// `available_cores = 4`.
    pub fn isolated(path: Option<OsString>) -> Self {
        let mut gate_env: Vec<_> =
            GATE_FLAG_DEFAULTS.into_iter().map(|key| (key.into(), OsString::new())).collect();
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

/// The four C++ probe flag sets compared between Kiln and the clang oracle
/// (Design 257r §2 D4, §3).
pub const PROBE_FLAG_SETS: &[&[&str]] =
    &[&[], &["-nobuiltininc"], &["-stdlib=libc++"], &["-stdlib=libc++", "-nobuiltininc"]];

/// GCC installation reported by `slip toolchain --json` (`kiln_driver::toolchain::GccInstall`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KilnGccInstall {
    pub path: PathBuf,
    pub triple: String,
    pub version: String,
}

/// Realized header search list for one probe flag set (Design 257r §2 D4, §3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchListReport {
    pub flags: Vec<String>,
    pub quote: Vec<PathBuf>,
    pub angled: Vec<PathBuf>,
}

/// Host toolchain selection reported by `slip toolchain --json`
/// (`kiln_driver::toolchain::Toolchain` + lookup-log probe parses, WP-257,
/// Design 257r §3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KilnToolchain {
    pub target: String,
    pub kiln_pin: String,
    pub clang_compat: u32,
    pub llvm_dir: Option<PathBuf>,
    pub llvm_major: Option<u32>,
    pub clangxx: Option<PathBuf>,
    pub libcxx_include_base: Option<PathBuf>,
    pub libcxx_include_dirs: Vec<PathBuf>,
    pub gcc: Option<KilnGccInstall>,
    pub libstdcxx_include_dirs: Vec<PathBuf>,
    pub resource_dir: PathBuf,
    pub search: Vec<SearchListReport>,
}

/// Outcome of querying Kiln's host toolchain via `slip toolchain --json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum KilnToolchainProbe {
    /// The gate steps did not require Kiln's toolchain (e.g. `--quick` or `--step lint`).
    #[default]
    NotQueried,
    /// `slip toolchain --json` succeeded and parsed cleanly.
    Ok(Box<KilnToolchain>),
    /// `slip toolchain --json` failed to run, exited non-zero, or emitted malformed JSON.
    Failed(String),
}

/// Host toolchain and repository identity reported at the top of every `ci`
/// log and verified by the `preflight` step (WP-240, WP-246 FR2, WP-257,
/// Design 257r).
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
    /// Oracle `clang++-19`'s realized search lists for the probe commands
    /// (observed exclusively through [`crate::transform::oracles::clang_command`],
    /// Design 257r §2 D2, D4).
    pub oracle_search: Option<Vec<SearchListReport>>,
    /// Oracle `clang++-19`'s `Selected GCC installation:` path from its default
    /// probe invocation, if reported.
    pub oracle_gcc: Option<PathBuf>,
    /// When `clang++-19` was found on `PATH` but one of its `-v` probes failed
    /// to spawn, exited non-zero, or could not set up scratch, records that
    /// exact failure (naming the probe, its flags, and its status) so
    /// preflight and oracle steps report it instead of claiming `clang++-19`
    /// is missing (WP-278 SF-1).
    pub oracle_probe_error: Option<String>,
    /// The oracle's `InstalledDir:` line from each `-v` probe, by the
    /// probe's flags (`None`: the probe printed no single such line). Each
    /// must be the directory of `realpath(kiln.clangxx)` (WP-283).
    pub oracle_installed_dirs: Vec<(Vec<String>, Option<PathBuf>)>,
    /// Configuration files reported by the probes that read any, by flags.
    pub oracle_config_files: Vec<(Vec<String>, Vec<PathBuf>)>,
    pub kiln_pin: Option<String>,
    /// Exact `slip` executable path built via [`crate::transform::BUILD_SLIP_ARGS`]
    /// and directly spawned for `slip toolchain --json` (WP-257 MF-1 / N-e).
    pub slip_exe: Option<PathBuf>,
    /// Kiln's own host toolchain selection (`slip toolchain --json`).
    pub kiln_toolchain: KilnToolchainProbe,
    /// This process's `/proc/self/status`, where readable: `preflight`
    /// requires its `VmRSS` line when the memory cap is on
    /// ([`rss_cap_preflight`]).
    pub own_status: Option<String>,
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

/// Probes the host's toolchain versions (`rustc`, `clang++-19`, `clang-19`),
/// resolved clang paths, and pinned `kiln` commit without invoking `cargo`
/// (every probe subprocess runs with `env.gate_env` via
/// [`test_runner::command_with_env`]).
pub fn probe_host(root: &Path, env: &StepEnv) -> HostInfo {
    probe_host_inner(root, None, env)
}

/// Probes the host's toolchain versions, resolved clang paths, Kiln's own host
/// toolchain (including its compiled-in `kiln_pin`, `clang_compat`, `clangxx`,
/// and lookup-log search lists) by building `slip` with
/// [`crate::transform::BUILD_SLIP_ARGS`] and spawning the reported executable
/// directly with `toolchain --json`, and the `clang++-19` oracle via
/// [`crate::transform::oracles::clang_command`] (WP-257, Design 257r).
pub fn probe_host_with_cargo(root: &Path, cargo: &OsStr, env: &StepEnv) -> HostInfo {
    probe_host_inner(root, Some(cargo), env)
}

fn preflight_scratch_base(root: &Path, env: &StepEnv) -> PathBuf {
    env.test_root
        .clone()
        .or_else(|| env.cargo_target_dir.clone())
        .unwrap_or_else(|| root.join("target"))
}

fn default_probe_flag_vecs() -> Vec<Vec<String>> {
    PROBE_FLAG_SETS.iter().map(|fs| fs.iter().map(|s| (*s).to_owned()).collect()).collect()
}

fn search_table_matches_expected(search: &[SearchListReport]) -> bool {
    search.len() == PROBE_FLAG_SETS.len()
        && search.iter().zip(PROBE_FLAG_SETS).all(|(entry, want)| {
            entry.flags.len() == want.len() && entry.flags.iter().zip(*want).all(|(a, b)| a == b)
        })
}

fn probe_host_inner(root: &Path, cargo: Option<&OsStr>, env: &StepEnv) -> HostInfo {
    let rustc = probe_rustc(env.lookup_env("RUSTC").as_deref(), env);
    let clang_pp_19_resolved = resolve_on_path("clang++-19", root, env);
    let (clang_19_path, clang_19) = probe_on_path_with_resolved("clang-19", root, env);
    let work_base = preflight_scratch_base(root, env);
    let (oracle, slip_exe, kiln_pin, kiln_toolchain) = if let Some(cargo) = cargo {
        let (slip_exe, ktc) = probe_kiln_toolchain(cargo, root, env);
        let pin = match &ktc {
            KilnToolchainProbe::Ok(tc) => Some(tc.kiln_pin.clone()),
            KilnToolchainProbe::Failed(_) | KilnToolchainProbe::NotQueried => None,
        };
        // Design 257r §3: give the oracle the exact flags reported by the
        // JSON when the search table matches the expected four flag sets.
        let probe_flags = match &ktc {
            KilnToolchainProbe::Ok(tc) if search_table_matches_expected(&tc.search) => {
                tc.search.iter().map(|s| s.flags.clone()).collect()
            }
            _ => default_probe_flag_vecs(),
        };
        let oracle = clang_pp_19_resolved.as_deref().map_or_else(OracleToolchain::default, |p| {
            probe_clang_oracle_toolchain(p, &probe_flags, &work_base, None)
        });
        (oracle, slip_exe, pin, ktc)
    } else {
        // When the caller supplies no cargo, observe `clang++-19`
        // only through `oracles::clang_command` (Design 257r §2 D2).
        let oracle = clang_pp_19_resolved.as_deref().map_or_else(OracleToolchain::default, |p| {
            probe_clang_oracle_toolchain(p, &[Vec::new()], &work_base, None)
        });
        (
            OracleToolchain {
                version: oracle.version,
                search: None,
                gcc: oracle.gcc,
                probe_error: oracle.probe_error,
                installed_dirs: oracle.installed_dirs,
                config_files: oracle.config_files,
            },
            None,
            probe_kiln_pin(root, env.lookup_env("SLIP_KILN_PIN").as_deref(), env),
            KilnToolchainProbe::NotQueried,
        )
    };
    HostInfo {
        rustc,
        clang_pp_19: oracle.version,
        clang_pp_19_path: clang_pp_19_resolved,
        clang_19,
        clang_19_path,
        oracle_search: oracle.search,
        oracle_gcc: oracle.gcc,
        oracle_probe_error: oracle.probe_error,
        oracle_installed_dirs: oracle.installed_dirs,
        oracle_config_files: oracle.config_files,
        kiln_pin,
        slip_exe,
        kiln_toolchain,
        own_status: std::fs::read_to_string("/proc/self/status").ok(),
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
/// (`spec/harness.md` §2, Design 246r §3, WP-257).
pub fn format_host_line(info: &HostInfo) -> String {
    let opt_str = |v: Option<&str>, fallback: &str| format_host_str(v.unwrap_or(fallback));
    let opt_path = |v: Option<&Path>, fallback: &str| match v {
        Some(p) => format_host_os(p.as_os_str()),
        None => format_host_str(fallback),
    };
    let kiln_pin = match &info.kiln_toolchain {
        KilnToolchainProbe::Ok(tc) => Some(tc.kiln_pin.as_str()),
        KilnToolchainProbe::NotQueried => info.kiln_pin.as_deref(),
        KilnToolchainProbe::Failed(_) => None,
    };
    let mut line = format!(
        "host: rustc={}; clang++-19={}; clang++-19.path={}; clang-19={}; clang-19.path={}; kiln={}",
        opt_str(info.rustc.as_deref(), "missing"),
        opt_str(info.clang_pp_19.as_deref(), "missing"),
        opt_path(info.clang_pp_19_path.as_deref(), "missing"),
        opt_str(info.clang_19.as_deref(), "missing"),
        opt_path(info.clang_19_path.as_deref(), "missing"),
        opt_str(kiln_pin, "unknown"),
    );
    match &info.kiln_toolchain {
        KilnToolchainProbe::NotQueried => {}
        KilnToolchainProbe::Ok(tc) => {
            use std::fmt::Write as _;
            let major = tc.llvm_major.map(|m| m.to_string());
            let _ = write!(
                line,
                "; kiln.clang_compat={}; kiln.llvm_dir={}; kiln.llvm_major={}; kiln.libcxx={}; kiln.gcc={}; kiln.resource_dir={}; kiln.clangxx={}",
                tc.clang_compat,
                opt_path(tc.llvm_dir.as_deref(), "none"),
                opt_str(major.as_deref(), "none"),
                opt_path(tc.libcxx_include_base.as_deref(), "none"),
                opt_path(tc.gcc.as_ref().map(|g| g.path.as_path()), "none"),
                format_host_os(tc.resource_dir.as_os_str()),
                opt_path(tc.clangxx.as_deref(), "none"),
            );
        }
        KilnToolchainProbe::Failed(_) => {
            line.push_str(
                "; kiln.clang_compat=missing; kiln.llvm_dir=missing; kiln.llvm_major=missing; \
                 kiln.libcxx=missing; kiln.gcc=missing; kiln.resource_dir=missing; \
                 kiln.clangxx=missing",
            );
        }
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

/// The LLVM major version required of both the clang oracle (`clang++-19`) and
/// Kiln's selected LLVM installation (`docs/wp/WP-257.md`).
pub const EXPECTED_ORACLE_LLVM_MAJOR: u32 = 19;

fn canonical_or_owned(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Parses the major version from a clang `--version` first line (e.g.
/// `Debian clang version 19.1.7 (3+b1)` -> `Some(19)`).
pub fn parse_clang_major(version_line: &str) -> Option<u32> {
    let idx = version_line.find("clang version ")?;
    let rest = &version_line[idx + "clang version ".len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() { None } else { digits.parse().ok() }
}

/// The per-binary memory cap can be measured here: with
/// `SLIP_TEST_RSS_CAP_KB` above 0, this process's own `/proc/self/status`
/// (`own_status`) must have a `VmRSS` line, or the cap would read every
/// binary as 0 bytes and never fire (WP-275 re-check FU). `None` when the
/// cap is off or measurable.
pub fn rss_cap_preflight(cap_kb: Option<&str>, own_status: Option<&str>) -> Option<String> {
    let cap = cap_kb?.trim().parse::<u64>().ok()?;
    if cap == 0 {
        return None;
    }
    let measurable = own_status.is_some_and(|t| {
        t.lines().any(|l| l.strip_prefix("VmRSS:").is_some_and(|v| v.trim().ends_with("kB")))
    });
    (!measurable).then(|| {
        format!(
            "preflight: SLIP_TEST_RSS_CAP_KB={cap} is set, but this host's /proc/self/status has \
             no VmRSS line, so the cap cannot measure a test binary; unset it or run where /proc \
             is mounted"
        )
    })
}

/// Cargo profile settings a caller may pass to the gate: they change how
/// long a build takes or how large it is, not what the tests check.
pub const CARGO_PROFILE_SPEED_ONLY: &[&str] =
    &["_DEBUG", "_INCREMENTAL", "_CODEGEN_UNITS", "_SPLIT_DEBUGINFO", "_STRIP"];

/// Refuses the other `CARGO_PROFILE_*` settings in the gate environment
/// (`gate_env`): an opt-level, debug assertions, overflow checks or a panic
/// strategy change what the tests check, and the `host:` line does not
/// record them, so a verdict under one would not be the gate's (WP-275
/// re-check N). One message per variable, sorted.
pub fn cargo_profile_preflight(gate_env: &[(OsString, OsString)]) -> Vec<String> {
    let mut refused: Vec<String> = gate_env
        .iter()
        .filter_map(|(k, _)| k.to_str())
        .filter(|k| k.starts_with("CARGO_PROFILE_"))
        .filter(|k| !CARGO_PROFILE_SPEED_ONLY.iter().any(|s| k.ends_with(s)))
        .map(|k| {
            format!(
                "preflight: {k} is set: a cargo profile setting that can change what the tests \
                 check, which the gate does not take from its caller (only {}); unset it",
                CARGO_PROFILE_SPEED_ONLY
                    .iter()
                    .map(|s| format!("CARGO_PROFILE_*{s}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
        .collect();
    refused.sort();
    refused
}

/// Reports verdict-changing rustc and rustdoc switches passed through
/// Cargo's flags environment variables. Linker arguments remain usable.
fn rustflags_preflight(gate_env: &[(OsString, OsString)]) -> Vec<String> {
    let mut refused = Vec::new();
    for (name, value) in gate_env {
        let Some(name) = name.to_str() else { continue };
        let encoded = matches!(name, "CARGO_ENCODED_RUSTFLAGS" | "CARGO_ENCODED_RUSTDOCFLAGS");
        let target = name
            .strip_prefix("CARGO_TARGET_")
            .and_then(|name| name.strip_suffix("_RUSTFLAGS"))
            .is_some_and(|target| !target.is_empty());
        if !encoded
            && !target
            && !matches!(
                name,
                "RUSTFLAGS" | "CARGO_BUILD_RUSTFLAGS" | "RUSTDOCFLAGS" | "CARGO_BUILD_RUSTDOCFLAGS"
            )
        {
            continue;
        }

        let value = value.to_string_lossy();
        let mut args = value
            .split(|c: char| if encoded { c == '\x1f' } else { c.is_ascii_whitespace() })
            .filter(|arg| !arg.is_empty());
        let mut keys = BTreeSet::new();
        while let Some(arg) = args.next() {
            if arg == "--" {
                break;
            }
            // rustc accepts combined valueless short switches, including
            // `-gO` and `-gCopt-level=3`. Stop at a switch that takes a value.
            let short = arg
                .strip_prefix('-')
                .filter(|arg| !arg.starts_with('-'))
                .map(|arg| arg.trim_start_matches(['g', 'v', 'V', 'h']));
            let option = match (arg, short) {
                (_, Some(short)) if short.starts_with('O') => {
                    keys.insert("opt-level".to_owned());
                    continue;
                }
                ("--codegen", _) | (_, Some("C")) => args.next(),
                (_, Some("L" | "l" | "o" | "A" | "W" | "D" | "F" | "Z")) => {
                    args.next();
                    None
                }
                (arg, short) => arg.strip_prefix("--codegen=").or_else(|| short?.strip_prefix('C')),
            };
            if let Some(option) = option {
                let name = option.split('=').next().unwrap_or_default().replace('_', "-");
                if matches!(
                    name.as_str(),
                    "debug-assertions" | "overflow-checks" | "opt-level" | "panic"
                ) {
                    keys.insert(name);
                }
            }
        }
        if !keys.is_empty() {
            let keys: Vec<_> = keys.into_iter().collect();
            refused.push(format!(
                "preflight: {name} sets codegen options that can change what the tests check: {}; unset them",
                keys.join(", ")
            ));
        }
    }
    refused.sort();
    refused
}

/// Checks every gate prerequisite (WP-240, WP-257) and returns one actionable
/// failure message per missing or mismatched prerequisite.
pub fn check_preflight(info: &HostInfo, env: &StepEnv) -> Vec<String> {
    let path_env = env.lookup_env("PATH");
    let mut missing = Vec::new();

    check_preflight_path_entries(path_env.as_deref(), &mut missing);
    missing.extend(rss_cap_preflight(env.rss_cap_kb.as_deref(), info.own_status.as_deref()));
    missing.extend(cargo_profile_preflight(&env.gate_env));
    missing.extend(rustflags_preflight(&env.gate_env));

    if let Some(err) = &info.oracle_probe_error {
        missing.push(format!("preflight: {err}"));
    } else if info.clang_pp_19.is_none() {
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

    missing.extend(oracle_major_failure(info, "preflight"));

    match &info.kiln_toolchain {
        KilnToolchainProbe::NotQueried => {
            missing.push(
                "preflight: Kiln toolchain was not queried via `slip toolchain --json`".to_owned(),
            );
        }
        KilnToolchainProbe::Failed(err) => {
            missing.push(format!(
                "preflight: failed to query Kiln toolchain via `slip toolchain --json`: {err}"
            ));
        }
        KilnToolchainProbe::Ok(tc) => {
            check_preflight_kiln_toolchain(info, tc, &mut missing);
        }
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

fn format_path_list(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
}

fn canonicalize_paths(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths.iter().map(|p| canonical_or_owned(p)).collect()
}

fn format_marked_list(entries: &[Option<PathBuf>]) -> String {
    entries
        .iter()
        .map(|e| match e {
            Some(p) => p.display().to_string(),
            None => "<builtins>".to_owned(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn is_subsequence(needle: &[PathBuf], haystack: &[PathBuf]) -> bool {
    let mut i = 0usize;
    for item in haystack {
        if i < needle.len() && item == &needle[i] {
            i += 1;
        }
    }
    i == needle.len()
}

/// Checks Design 257r §2 D4 checks 2–3 on one side for one library pair
/// `(with_builtins, without_builtins)`:
/// 1. `without_builtins` must be a pure removal from `with_builtins` (subsequence
///    with nothing added and nothing reordered);
/// 2. the removed entries must be non-empty and form a single contiguous run;
/// 3. returns the real-path list with that single builtin run replaced by `None`.
fn extract_builtin_marked_list(
    side: &str,
    label: &str,
    with_builtins: &[PathBuf],
    without_builtins: &[PathBuf],
) -> Result<Vec<Option<PathBuf>>, String> {
    let with = canonicalize_paths(with_builtins);
    let without = canonicalize_paths(without_builtins);
    if !is_subsequence(&without, &with) {
        return Err(format!(
            "preflight: {side} {label} `-nobuiltininc` search list [{}] is not a pure removal \
             from [{}]",
            format_path_list(&without),
            format_path_list(&with),
        ));
    }
    if with.len() == without.len() {
        return Err(format!(
            "preflight: {side} {label} search list [{}] has no builtin directories removed by \
             `-nobuiltininc` (empty builtin slot)",
            format_path_list(&with),
        ));
    }
    let prefix = with.iter().zip(&without).take_while(|(a, b)| a == b).count();
    let suffix = with[prefix..]
        .iter()
        .rev()
        .zip(without[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    if prefix + suffix != without.len() {
        return Err(format!(
            "preflight: {side} {label} builtin directories removed by `-nobuiltininc` do not \
             form a single contiguous run (with=[{}], without=[{}])",
            format_path_list(&with),
            format_path_list(&without),
        ));
    }
    let mut marked = Vec::with_capacity(without.len() + 1);
    marked.extend(with[..prefix].iter().cloned().map(Some));
    marked.push(None);
    marked.extend(with[with.len() - suffix..].iter().cloned().map(Some));
    Ok(marked)
}

/// Verifies that `oracle_path` resolves to the exact same canonical executable
/// as Kiln's selected `kiln_clangxx` (`realpath(oracle) == realpath(kiln.clangxx)`,
/// Design 257r §2 D3). Refuses wrappers, copies, and other drivers.
pub fn verify_clang_identity(
    oracle_path: &Path,
    kiln_clangxx: &Path,
    oracle_desc: &str,
    context: &str,
) -> Result<(), String> {
    let oracle_real = std::fs::canonicalize(oracle_path);
    let kiln_real = std::fs::canonicalize(kiln_clangxx);
    match (oracle_real, kiln_real) {
        (Ok(o), Ok(k)) if o == k => Ok(()),
        (Ok(o), Ok(k)) => Err(format!(
            "{context}: clang oracle ({oracle_desc} -> {}) is not the clang++ of Kiln's \
             selected LLVM ({} -> {}); wrappers, copies, and other drivers are refused",
            o.display(),
            kiln_clangxx.display(),
            k.display(),
        )),
        (Err(e), _) => {
            Err(format!("{context}: cannot resolve real path of clang oracle ({oracle_desc}): {e}"))
        }
        (_, Err(e)) => Err(format!(
            "{context}: cannot resolve real path of Kiln's selected clang++ ({}): {e}",
            kiln_clangxx.display(),
        )),
    }
}

/// Runs `slip toolchain --json` on an existing `slip` executable for a corpus
/// judge and parses Kiln's resolved host toolchain (`spec/exec.md` §8.15,
/// Design 257r §3): the caller's environment and current directory, with
/// `PATH` set to `judge_path`, the `PATH` the judge's compilers are looked up
/// in (both judges pass it, WP-283 N-A), when given.
pub fn query_kiln_toolchain(
    slip: &Path,
    judge_path: Option<&OsStr>,
) -> Result<KilnToolchain, String> {
    let caller_env: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    let mut cmd = test_runner::command_with_env(slip, &caller_env);
    if let Some(path) = judge_path {
        cmd.env("PATH", path);
    }
    run_kiln_toolchain_query(cmd, slip)
}

/// Runs `cmd` (`slip` in the caller's environment and directory) with
/// `toolchain --json` and parses its report: the one spawn-and-parse path of
/// the gate's probe and the corpus judges (WP-283 N-B).
fn run_kiln_toolchain_query(mut cmd: Command, slip: &Path) -> Result<KilnToolchain, String> {
    let desc = format!("{} toolchain --json", slip.display());
    cmd.args(["toolchain", "--json"]);
    let (stdout, stderr_bytes, status) = run_cmd_capture(&cmd, &desc)?;
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let detail =
            if stderr.trim().is_empty() { String::new() } else { format!(": {}", stderr.trim()) };
        return Err(format!("`{desc}` failed ({status}){detail}"));
    }
    parse_kiln_toolchain_json(&stdout).map_err(|e| format!("malformed toolchain JSON: {e}"))
}

fn check_preflight_oracle_identity(
    info: &HostInfo,
    tc: &KilnToolchain,
    clang_desc: &str,
    missing: &mut Vec<String>,
) {
    let (Some(oracle_path), Some(kiln_clangxx)) =
        (info.clang_pp_19_path.as_deref(), tc.clangxx.as_deref())
    else {
        return;
    };
    if let Err(e) = verify_clang_identity(oracle_path, kiln_clangxx, clang_desc, "preflight") {
        missing.push(e);
        return;
    }
    if info.oracle_probe_error.is_none() && info.clang_pp_19.is_some() {
        missing.extend(installed_dir_failures(info, kiln_clangxx, "preflight"));
    }
}

fn check_preflight_host_label_membership(tc: &KilnToolchain, missing: &mut Vec<String>) {
    // Host-label membership (Design 257r §3): every entry of `libcxx_include_dirs`
    // must appear in Kiln's `-stdlib=libc++` search list, and every entry of
    // `libstdcxx_include_dirs` in Kiln's default search list.
    let kiln_default_angled = canonicalize_paths(&tc.search[0].angled);
    for dir in canonicalize_paths(&tc.libstdcxx_include_dirs) {
        if !kiln_default_angled.contains(&dir) {
            missing.push(format!(
                "preflight: Kiln `libstdcxx_include_dirs` label ({}) is absent from Kiln's \
                 default search list [{}]",
                dir.display(),
                format_path_list(&kiln_default_angled),
            ));
        }
    }
    let kiln_libcxx_angled = canonicalize_paths(&tc.search[2].angled);
    for dir in canonicalize_paths(&tc.libcxx_include_dirs) {
        if !kiln_libcxx_angled.contains(&dir) {
            missing.push(format!(
                "preflight: Kiln `libcxx_include_dirs` label ({}) is absent from Kiln's \
                 `-stdlib=libc++` search list [{}]",
                dir.display(),
                format_path_list(&kiln_libcxx_angled),
            ));
        }
    }
}

fn check_preflight_search_lists(
    info: &HostInfo,
    tc: &KilnToolchain,
    clang_desc: &str,
    missing: &mut Vec<String>,
) {
    if !search_table_matches_expected(&tc.search) {
        let got: Vec<String> = tc.search.iter().map(|s| format!("{:?}", s.flags)).collect();
        missing.push(format!(
            "preflight: Kiln search table [{}] does not match the expected four probe flag sets \
             [[], [\"-nobuiltininc\"], [\"-stdlib=libc++\"], [\"-stdlib=libc++\", \"-nobuiltininc\"]]",
            got.join(", "),
        ));
        return;
    }

    // Check 1 (Kiln side): quote lists must be empty for every probe command.
    for entry in &tc.search {
        if !entry.quote.is_empty() {
            missing.push(format!(
                "preflight: Kiln probe {:?} reported non-empty `#include \"...\"` quote \
                 directories [{}]",
                entry.flags,
                format_path_list(&canonicalize_paths(&entry.quote)),
            ));
        }
    }

    check_preflight_host_label_membership(tc, missing);

    // Check 2–3 on Kiln's side (always checked, even when oracle is missing).
    let kiln_default_marked =
        extract_builtin_marked_list("Kiln", "default", &tc.search[0].angled, &tc.search[1].angled);
    let kiln_libcxx_marked = extract_builtin_marked_list(
        "Kiln",
        "-stdlib=libc++",
        &tc.search[2].angled,
        &tc.search[3].angled,
    );
    if let Err(e) = &kiln_default_marked {
        missing.push(e.clone());
    }
    if let Err(e) = &kiln_libcxx_marked {
        missing.push(e.clone());
    }

    if info.clang_pp_19.is_none() || info.oracle_probe_error.is_some() {
        return;
    }

    let Some(oracle_search) = &info.oracle_search else {
        missing.push(format!(
            "preflight: clang oracle ({clang_desc}) search lists could not be probed or parsed"
        ));
        return;
    };
    if !search_table_matches_expected(oracle_search) {
        missing.push(format!(
            "preflight: clang oracle ({clang_desc}) did not produce all four search lists"
        ));
        return;
    }

    // Check 1 (oracle side): quote lists must be empty for every probe command.
    for entry in oracle_search {
        if !entry.quote.is_empty() {
            missing.push(format!(
                "preflight: clang oracle ({clang_desc}) probe {:?} searches `#include \"...\"` \
                 quote directories [{}] that Kiln does not search",
                entry.flags,
                format_path_list(&canonicalize_paths(&entry.quote)),
            ));
        }
    }

    // Checks 2–3 on both library pairs: default (0, 1) and -stdlib=libc++ (2, 3).
    let oracle_side = format!("clang oracle ({clang_desc})");
    for (label, with_i, without_i, kiln_marked) in [
        ("default", 0usize, 1usize, &kiln_default_marked),
        ("-stdlib=libc++", 2usize, 3usize, &kiln_libcxx_marked),
    ] {
        let oracle_marked = extract_builtin_marked_list(
            &oracle_side,
            label,
            &oracle_search[with_i].angled,
            &oracle_search[without_i].angled,
        );
        match (kiln_marked, oracle_marked) {
            (_, Err(e)) => missing.push(e),
            (Ok(km), Ok(om)) if *km != om => {
                missing.push(format!(
                    "preflight: Kiln {label} search list [{}] differs from clang oracle \
                     ({clang_desc}) {label} search list [{}]; Slip and the oracle must search \
                     the same directories in the same order",
                    format_marked_list(km),
                    format_marked_list(&om),
                ));
            }
            _ => {}
        }
    }
}

fn check_preflight_kiln_libcxx_presence(tc: &KilnToolchain, missing: &mut Vec<String>) {
    match &tc.libcxx_include_base {
        None => {
            missing.push(
                "preflight: Kiln found no libc++ headers; install apt packages: \
                 libc++-19-dev libc++abi-19-dev (or run scripts/provision.sh --full)"
                    .to_owned(),
            );
        }
        Some(kiln_libcxx) => {
            if !kiln_libcxx.join("ranges").is_file() {
                missing.push(format!(
                    "preflight: Kiln libc++ include base ({}) is missing <ranges>; install apt \
                     packages: libc++-19-dev libc++abi-19-dev (or run scripts/provision.sh --full)",
                    kiln_libcxx.display()
                ));
            }
        }
    }
}

fn check_preflight_kiln_gcc(
    info: &HostInfo,
    tc: &KilnToolchain,
    clang_desc: &str,
    missing: &mut Vec<String>,
) {
    match &tc.gcc {
        None => {
            if info.clang_pp_19.is_some()
                && let Some(oracle_gcc) = &info.oracle_gcc
            {
                missing.push(format!(
                    "preflight: Kiln found no GCC installation for libstdc++ while the clang \
                     oracle ({clang_desc}) selected {}; install apt packages: build-essential \
                     libstdc++-dev (or run scripts/provision.sh --full)",
                    canonical_or_owned(oracle_gcc).display(),
                ));
            } else {
                missing.push(
                    "preflight: Kiln found no GCC installation for libstdc++; install apt \
                     packages: build-essential libstdc++-dev (or run scripts/provision.sh --full)"
                        .to_owned(),
                );
            }
        }
        Some(kiln_gcc) => {
            if tc.libstdcxx_include_dirs.is_empty() {
                missing.push(format!(
                    "preflight: Kiln GCC installation ({}) has no libstdc++ C++ standard library \
                     headers; install apt packages: build-essential libstdc++-dev \
                     (or run scripts/provision.sh --full)",
                    kiln_gcc.path.display()
                ));
            }
            if info.clang_pp_19.is_some() {
                let k_canon = canonical_or_owned(&kiln_gcc.path);
                match &info.oracle_gcc {
                    None => {
                        missing.push(format!(
                            "preflight: Kiln selected GCC installation ({}) while the clang \
                             oracle ({clang_desc}) reported no GCC installation; Slip and the \
                             oracle must parse against the same libstdc++",
                            k_canon.display(),
                        ));
                    }
                    Some(oracle_gcc) => {
                        let o_canon = canonical_or_owned(oracle_gcc);
                        if k_canon != o_canon {
                            missing.push(format!(
                                "preflight: Kiln GCC installation ({}) differs from the clang \
                                 oracle ({clang_desc}) GCC installation ({}); Slip and the oracle \
                                 must parse against the same libstdc++",
                                k_canon.display(),
                                o_canon.display()
                            ));
                        }
                    }
                }
            }
        }
    }
}

fn check_preflight_path_entries(path_env: Option<&OsStr>, missing: &mut Vec<String>) {
    let Some(raw) = path_env else {
        return;
    };
    let bad: Vec<String> =
        std::env::split_paths(raw)
            .filter(|p| !p.is_absolute())
            .map(|p| {
                if p.as_os_str().is_empty() {
                    "<empty>".to_owned()
                } else {
                    p.display().to_string()
                }
            })
            .collect();
    if !bad.is_empty() {
        missing.push(format!(
            "preflight: PATH contains relative or empty entries [{}]; every PATH entry must be \
             an absolute path so Kiln's toolchain selection does not depend on working directory",
            bad.join(", ")
        ));
    }
}

fn check_preflight_kiln_toolchain(info: &HostInfo, tc: &KilnToolchain, missing: &mut Vec<String>) {
    let clang_desc = info
        .clang_pp_19_path
        .as_deref()
        .map_or_else(|| "clang++-19".to_owned(), |p| p.display().to_string());

    // 1. Kiln MUST select an LLVM installation (requires `opt`, `llc`, and
    //    `clang++` in `bin/`) whose major matches the clang oracle (19), and
    //    whose `clang++` is the same real file as `clang++-19` on PATH (D3).
    if tc.llvm_dir.is_none() || tc.clangxx.is_none() {
        missing.push(
            "preflight: Kiln selected no LLVM installation (looked for opt, llc, and clang++ \
             in bin/); install apt package: llvm-19 (or run scripts/provision.sh --full)"
                .to_owned(),
        );
    }
    missing.extend(kiln_major_failure(info, tc, "preflight"));
    check_preflight_oracle_identity(info, tc, &clang_desc, missing);

    // 2. Design 257r §2 D4 checks 1–3 + host-label membership (§3).
    check_preflight_search_lists(info, tc, &clang_desc, missing);
    // 3. libc++ presence & `<ranges>`.
    check_preflight_kiln_libcxx_presence(tc, missing);
    // 4. Kiln's GCC installation & libstdc++ headers (V-2).
    check_preflight_kiln_gcc(info, tc, &clang_desc, missing);

    // 5. Kiln's resource directory must be non-empty.
    if tc.resource_dir.as_os_str().is_empty() {
        missing.push("preflight: Kiln reported an empty resource directory".to_owned());
    }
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

fn resolve_on_path(name: &str, root: &Path, env: &StepEnv) -> Option<PathBuf> {
    let path_env = env.lookup_env("PATH");
    let prog =
        crate::transform::find_executable_on_path(Path::new(name), root, path_env.as_deref())?;
    Some(crate::transform::resolve_clang_path(&prog, root, path_env.as_deref()))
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
    let Some(resolved) = resolve_on_path(name, root, env) else {
        return (None, None);
    };
    let version = first_version_line(&resolved, env);
    if version.is_some() { (Some(resolved), version) } else { (None, None) }
}

/// Strictly parses clang `-v` stderr's search-list block (Design 257r §4):
/// The quote, angled and end markers appear in order. Clang omits the angled
/// marker for an empty angled list. A directory line begins with one ASCII
/// space and has a non-empty path without a `(framework directory)` suffix.
/// Ordinary diagnostics outside the block are allowed.
pub fn parse_clang_v_search_lists(stderr: &str) -> Option<(Vec<PathBuf>, Vec<PathBuf>)> {
    enum State {
        Before,
        InQuote,
        InAngled,
        Done,
    }
    const QUOTE: &str = r#"#include "..." search starts here:"#;
    const ANGLED: &str = "#include <...> search starts here:";
    const END: &str = "End of search list.";
    let parse_entry = |line: &str| -> Option<PathBuf> {
        let rest = line.strip_prefix(' ')?;
        if rest.is_empty()
            || rest.starts_with(char::is_whitespace)
            || rest.ends_with(" (framework directory)")
        {
            return None;
        }
        Some(PathBuf::from(rest))
    };

    let mut state = State::Before;
    let mut quote = Vec::new();
    let mut angled = Vec::new();
    for raw_line in stderr.lines() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        match state {
            State::Before => {
                if line == QUOTE {
                    state = State::InQuote;
                } else if matches!(line, ANGLED | END) {
                    return None;
                }
            }
            State::InQuote => {
                if line == ANGLED {
                    state = State::InAngled;
                } else if line == END {
                    // Clang omits `#include <...> search starts here:` when the
                    // angled search list is completely empty (e.g. `--sysroot=<empty>
                    // -nobuiltininc`).
                    state = State::Done;
                } else {
                    quote.push(parse_entry(line)?);
                }
            }
            State::InAngled => {
                if line == END {
                    state = State::Done;
                } else {
                    angled.push(parse_entry(line)?);
                }
            }
            State::Done => {
                if matches!(line, QUOTE | ANGLED | END) {
                    return None;
                }
            }
        }
    }
    matches!(state, State::Done).then_some((quote, angled))
}

/// Parses `Selected GCC installation: <path>` from clang `-v` stderr output.
fn parse_clang_selected_gcc(stderr: &str) -> Option<PathBuf> {
    for line in stderr.lines() {
        if let Some(rest) = line.trim().strip_prefix("Selected GCC installation:") {
            let path = rest.trim();
            if !path.is_empty() {
                return Some(canonical_or_owned(Path::new(path)));
            }
        }
    }
    None
}

/// The path of clang's one `InstalledDir: <path>` line in `-v` or `-###`
/// standard error (a trailing `\r` dropped); `None` when there is no such
/// line, more than one, or its path is empty. Clang derives it from the real
/// path of its executable, or, with `-no-canonical-prefixes`, from the path
/// it was run by; it finds its headers and resource directory from it.
pub fn parse_clang_installed_dir(stderr: &str) -> Option<PathBuf> {
    let mut found = None;
    for raw in stderr.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix("InstalledDir: ") {
            if rest.is_empty() || found.is_some() {
                return None;
            }
            found = Some(PathBuf::from(rest));
        }
    }
    found
}

/// Configuration files clang says it read, in the order reported.
pub fn parse_clang_config_files(stderr: &str) -> Vec<PathBuf> {
    stderr
        .lines()
        .filter_map(|line| line.strip_prefix("Configuration file: "))
        .map(PathBuf::from)
        .collect()
}

pub(crate) fn verify_no_clang_config_files(
    files: &[PathBuf],
    oracle_desc: &str,
    flags: &str,
    context: &str,
) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let paths = files.iter().map(|path| path.display().to_string()).collect::<Vec<_>>().join(", ");
    Err(format!(
        "{context}: clang oracle ({oracle_desc}) run with {flags} reported `Configuration file:` for {paths}"
    ))
}

#[cfg(test)]
mod config_file_tests {
    use super::*;

    #[test]
    fn wp283_config_file_line_shapes() {
        assert!(parse_clang_config_files("clang version 19\nInstalledDir: /a\n").is_empty());
        assert_eq!(
            parse_clang_config_files("Configuration file: /a.cfg\n"),
            [PathBuf::from("/a.cfg")]
        );
        assert_eq!(
            parse_clang_config_files(
                "Configuration file: /a b.cfg\r\n Configuration file: /lookalike.cfg\nConfiguration file: /b.cfg\n",
            ),
            [PathBuf::from("/a b.cfg"), PathBuf::from("/b.cfg")]
        );
    }
}

/// The `InstalledDir:` every clang oracle must report: the directory of
/// `realpath(kiln_clangxx)` (WP-283).
pub fn kiln_installed_dir(kiln_clangxx: &Path, context: &str) -> Result<PathBuf, String> {
    let real = std::fs::canonicalize(kiln_clangxx).map_err(|e| {
        format!(
            "{context}: cannot resolve real path of Kiln's selected clang++ ({}): {e}",
            kiln_clangxx.display()
        )
    })?;
    real.parent().map(Path::to_path_buf).ok_or_else(|| {
        format!("{context}: Kiln's selected clang++ ({}) has no directory", real.display())
    })
}

/// Verifies that a clang oracle run with `flags` reported `InstalledDir:`
/// `expected` exactly (WP-283, one check for FU-1 and FU-2): a wrapper that
/// runs another clang reports that clang's directory, and a driver run by a
/// path in another directory with `-no-canonical-prefixes` reports that
/// directory, from which it would read other headers. No canonicalization:
/// clang reports the canonical directory unless told not to.
pub fn verify_installed_dir(
    reported: Option<&Path>,
    expected: &Path,
    oracle_desc: &str,
    flags: &str,
    context: &str,
) -> Result<(), String> {
    match reported {
        Some(dir) if dir == expected => Ok(()),
        Some(dir) => Err(format!(
            "{context}: clang oracle ({oracle_desc}) run with {flags} reports InstalledDir {}, \
             not {}, the directory of Kiln's selected clang++; it is another clang or \
             reads another installation",
            dir.display(),
            expected.display(),
        )),
        None => Err(format!(
            "{context}: clang oracle ({oracle_desc}) run with {flags} reported no single \
             `InstalledDir:` line; its installation cannot be identified"
        )),
    }
}

/// The oracle's own LLVM major check (`clang++-19 --version` against
/// [`EXPECTED_ORACLE_LLVM_MAJOR`]), shared by `preflight` and every step that
/// runs the oracle (WP-283 N-1).
fn oracle_major_failure(info: &HostInfo, context: &str) -> Option<String> {
    let parsed = parse_clang_major(info.clang_pp_19.as_deref()?)?;
    if parsed == EXPECTED_ORACLE_LLVM_MAJOR {
        return None;
    }
    let clang_path = info
        .clang_pp_19_path
        .as_deref()
        .map_or_else(|| "clang++-19".to_owned(), |p| p.display().to_string());
    Some(format!(
        "{context}: `clang++-19` oracle at {clang_path} reports LLVM major {parsed}, \
         expected {EXPECTED_ORACLE_LLVM_MAJOR}"
    ))
}

/// The oracle's LLVM major ([`EXPECTED_ORACLE_LLVM_MAJOR`] when it cannot be
/// read).
fn oracle_major(info: &HostInfo) -> u32 {
    info.clang_pp_19.as_deref().and_then(parse_clang_major).unwrap_or(EXPECTED_ORACLE_LLVM_MAJOR)
}

/// Kiln's selected LLVM major against the oracle's, shared by `preflight`
/// and every step that runs the oracle (WP-283 N-1).
fn kiln_major_failure(info: &HostInfo, tc: &KilnToolchain, context: &str) -> Option<String> {
    let oracle_major = oracle_major(info);
    let (Some(dir), Some(major)) = (&tc.llvm_dir, tc.llvm_major) else { return None };
    if major == oracle_major {
        return None;
    }
    let clang_desc = info
        .clang_pp_19_path
        .as_deref()
        .map_or_else(|| "clang++-19".to_owned(), |p| p.display().to_string());
    Some(format!(
        "{context}: Kiln selected LLVM {major} ({}) while the clang oracle \
         ({clang_desc}) is LLVM {oracle_major}; Slip and the oracle must parse \
         against the same LLVM toolchain (put LLVM {oracle_major}'s bin directory \
         first on PATH, remove LLVM {major} from PATH, or align the oracle with \
         LLVM {major})",
        dir.display()
    ))
}

/// Every probe's `InstalledDir:` against Kiln's `clangxx` (WP-283).
fn installed_dir_failures(info: &HostInfo, kiln_clangxx: &Path, context: &str) -> Vec<String> {
    let oracle_desc = info
        .clang_pp_19_path
        .as_deref()
        .map_or_else(|| "clang++-19".to_owned(), |p| p.display().to_string());
    let expected = match kiln_installed_dir(kiln_clangxx, context) {
        Ok(dir) => dir,
        Err(e) => return vec![e],
    };
    if info.oracle_installed_dirs.is_empty() {
        return vec![format!(
            "{context}: clang oracle ({oracle_desc}) was not probed for `InstalledDir:`"
        )];
    }
    info.oracle_installed_dirs
        .iter()
        .filter_map(|(flags, dir)| {
            let flags = format!("the probe flags {flags:?}");
            verify_installed_dir(dir.as_deref(), &expected, &oracle_desc, &flags, context).err()
        })
        .chain(info.oracle_config_files.iter().filter_map(|(flags, files)| {
            let flags = format!("the probe flags {flags:?}");
            verify_no_clang_config_files(files, &oracle_desc, &flags, context).err()
        }))
        .collect()
}

#[derive(Default)]
struct OracleToolchain {
    version: Option<String>,
    search: Option<Vec<SearchListReport>>,
    gcc: Option<PathBuf>,
    probe_error: Option<String>,
    installed_dirs: Vec<(Vec<String>, Option<PathBuf>)>,
    config_files: Vec<(Vec<String>, Vec<PathBuf>)>,
}

static PREFLIGHT_ORACLE_SEQ: AtomicU64 = AtomicU64::new(0);

struct PreflightScratchGuard(PathBuf);

impl Drop for PreflightScratchGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Queries the `clang++-19` oracle ONLY through
/// [`crate::transform::oracles::clang_command`] (Design 257r §2 D1–D2, §4) in a
/// fresh scratch directory under `work_base` (removed on return).
///
/// Captures the version banner and `Selected GCC installation:` from the first
/// probe's stderr and parses the `#include "..."` and `#include <...>` search
/// lists from every probe in `probe_flags`. Records the failing probe, its
/// flags, and its exit status/error in `probe_error` when setup or execution
/// fails, or a successful probe has missing or malformed data (WP-278 SF-1).
fn probe_clang_oracle_toolchain(
    clang_pp_19: &Path,
    probe_flags: &[Vec<String>],
    work_base: &Path,
    probe_cache: Option<&ProbeCache>,
) -> OracleToolchain {
    let Some(first_flags) = probe_flags.first() else { return OracleToolchain::default() };
    let probe_name = |flags: &[String]| {
        format!("`clang++-19` oracle ({}) `-v` probe {flags:?}", clang_pp_19.display())
    };
    let seq = PREFLIGHT_ORACLE_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = work_base.join(format!(".preflight-oracle-{}-{seq}", std::process::id()));
    let tmp = dir.join("tmp");
    let _guard = PreflightScratchGuard(dir.clone());
    let src = dir.join("empty.cpp");
    let scratch = std::fs::create_dir_all(&tmp).and_then(|()| {
        std::fs::OpenOptions::new().create_new(true).write(true).open(&src).map(drop)
    });
    if let Err(e) = scratch {
        return OracleToolchain {
            probe_error: Some(format!("{} scratch setup failed: {e}", probe_name(first_flags))),
            ..OracleToolchain::default()
        };
    }

    let cached =
        probe_cache.and_then(|cache| cache.key(clang_pp_19, probe_flags).map(|key| (cache, key)));
    let mut oracle = OracleToolchain::default();
    let mut reports = Vec::with_capacity(probe_flags.len());
    for (idx, flags) in probe_flags.iter().enumerate() {
        let mut args: Vec<&OsStr> = flags.iter().map(OsStr::new).collect();
        args.extend([OsStr::new("-x"), OsStr::new("c++"), OsStr::new("-v"), src.as_os_str()]);
        let mut cmd =
            crate::transform::oracles::clang_command(clang_pp_19, &args, &dir, &tmp, None);
        cmd.stdin(Stdio::null());
        let raw = match &cached {
            Some((cache, key)) => cache.output(key, idx, || cmd.output()),
            None => cmd.output(),
        };
        let out = match raw {
            Ok(out) => out,
            Err(e) => {
                oracle.probe_error = Some(format!("{} failed to run: {e}", probe_name(flags)));
                return oracle;
            }
        };
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !out.status.success() {
            let detail = stderr
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map_or_else(String::new, |l| format!(": {l}"));
            oracle.probe_error =
                Some(format!("{} failed ({}){detail}", probe_name(flags), out.status));
            return oracle;
        }
        if idx == 0 {
            oracle.version = stderr
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .filter(|l| parse_clang_major(l).is_some())
                .map(str::to_owned);
            if oracle.version.is_none() {
                oracle.probe_error = Some(format!(
                    "{} did not report a clang version ({})",
                    probe_name(flags),
                    out.status
                ));
                return oracle;
            }
            oracle.gcc = parse_clang_selected_gcc(&stderr);
        }
        oracle.installed_dirs.push((flags.clone(), parse_clang_installed_dir(&stderr)));
        let config_files = parse_clang_config_files(&stderr);
        if !config_files.is_empty() {
            oracle.config_files.push((flags.clone(), config_files));
        }
        let Some((quote, angled)) = parse_clang_v_search_lists(&stderr) else {
            oracle.probe_error = Some(format!(
                "{} search lists could not be probed or parsed ({})",
                probe_name(flags),
                out.status
            ));
            return oracle;
        };
        reports.push(SearchListReport { flags: flags.clone(), quote, angled });
    }
    oracle.search = Some(reports);
    oracle
}

fn json_req_str(obj: &slip_model::json::Value, key: &str) -> Result<String, String> {
    let Some(v) = obj.get(key) else {
        return Err(format!("missing required field `{key}`"));
    };
    let Some(s) = v.as_str() else {
        return Err(format!("field `{key}` must be a string"));
    };
    if s.is_empty() {
        return Err(format!("field `{key}` must not be empty"));
    }
    Ok(s.to_owned())
}

fn json_opt_path(obj: &slip_model::json::Value, key: &str) -> Result<Option<PathBuf>, String> {
    use slip_model::json::Value;
    let Some(v) = obj.get(key) else {
        return Err(format!("missing required field `{key}`"));
    };
    match v {
        Value::Null => Ok(None),
        Value::Str(s) if !s.is_empty() => Ok(Some(PathBuf::from(s))),
        Value::Str(_) => Err(format!("field `{key}` must be null or a non-empty string")),
        _ => Err(format!("field `{key}` must be null or a string")),
    }
}

fn json_req_path_array(obj: &slip_model::json::Value, key: &str) -> Result<Vec<PathBuf>, String> {
    let Some(v) = obj.get(key) else {
        return Err(format!("missing required field `{key}`"));
    };
    let Some(arr) = v.as_array() else {
        return Err(format!("field `{key}` must be an array"));
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(s) = item.as_str().filter(|s| !s.is_empty()) else {
            return Err(format!("each entry in `{key}` must be a non-empty string"));
        };
        out.push(PathBuf::from(s));
    }
    Ok(out)
}

fn json_req_str_array(obj: &slip_model::json::Value, key: &str) -> Result<Vec<String>, String> {
    let Some(v) = obj.get(key) else {
        return Err(format!("missing required field `{key}`"));
    };
    let Some(arr) = v.as_array() else {
        return Err(format!("field `{key}` must be an array"));
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(s) = item.as_str().filter(|s| !s.is_empty()) else {
            return Err(format!("each entry in `{key}` must be a non-empty string"));
        };
        out.push(s.to_owned());
    }
    Ok(out)
}

fn json_req_search_array(
    obj: &slip_model::json::Value,
    key: &str,
) -> Result<Vec<SearchListReport>, String> {
    let Some(v) = obj.get(key) else {
        return Err(format!("missing required field `{key}`"));
    };
    let Some(arr) = v.as_array() else {
        return Err(format!("field `{key}` must be an array"));
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if item.as_object().is_none() {
            return Err(format!("each entry in `{key}` must be an object"));
        }
        out.push(SearchListReport {
            flags: json_req_str_array(item, "flags")?,
            quote: json_req_path_array(item, "quote")?,
            angled: json_req_path_array(item, "angled")?,
        });
    }
    Ok(out)
}

/// Parses the JSON output of `slip toolchain --json`, failing closed on any
/// malformed JSON, missing field, wrong type, or inconsistent `llvm_dir` /
/// `llvm_major` or `libcxx_include_base` / `libcxx_include_dirs` pair (WP-257,
/// Design 257r §3).
pub fn parse_kiln_toolchain_json(bytes: &[u8]) -> Result<KilnToolchain, String> {
    use slip_model::json::{self, Value};
    let val = json::parse(bytes).map_err(|e| format!("invalid JSON: {e}"))?;
    if val.as_object().is_none() {
        return Err("expected a JSON object".into());
    }
    let target = json_req_str(&val, "target")?;
    let kiln_pin_raw = json_req_str(&val, "kiln_pin")?;
    let kiln_pin =
        short_hex_pin(&kiln_pin_raw).filter(|_| kiln_pin_raw.len() == 9).ok_or_else(|| {
            format!("field `kiln_pin` must be a 9-hex-digit pin, got `{kiln_pin_raw}`")
        })?;
    let clang_compat = match val.get("clang_compat") {
        None => return Err("missing required field `clang_compat`".into()),
        Some(v) => {
            v.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|&n| n > 0).ok_or_else(|| {
                "field `clang_compat` must be a positive 32-bit integer".to_owned()
            })?
        }
    };
    let llvm_dir = json_opt_path(&val, "llvm_dir")?;
    let llvm_major = match val.get("llvm_major") {
        None => return Err("missing required field `llvm_major`".into()),
        Some(Value::Null) => None,
        Some(v) => {
            let Some(n) = v.as_u64().and_then(|n| u32::try_from(n).ok()) else {
                return Err("field `llvm_major` must be null or an unsigned 32-bit integer".into());
            };
            Some(n)
        }
    };
    if llvm_dir.is_some() != llvm_major.is_some() {
        return Err("fields `llvm_dir` and `llvm_major` must both be null or both be set".into());
    }
    let clangxx = json_opt_path(&val, "clangxx")?;
    let libcxx_include_base = json_opt_path(&val, "libcxx_include_base")?;
    let libcxx_include_dirs = json_req_path_array(&val, "libcxx_include_dirs")?;
    if libcxx_include_base.is_some() == libcxx_include_dirs.is_empty() {
        return Err(
            "fields `libcxx_include_base` and `libcxx_include_dirs` must agree on presence".into(),
        );
    }
    let gcc = match val.get("gcc") {
        None => return Err("missing required field `gcc`".into()),
        Some(Value::Null) => None,
        Some(obj @ Value::Object(_)) => Some(KilnGccInstall {
            path: PathBuf::from(json_req_str(obj, "path")?),
            triple: json_req_str(obj, "triple")?,
            version: json_req_str(obj, "version")?,
        }),
        Some(_) => return Err("field `gcc` must be null or an object".into()),
    };
    let libstdcxx_include_dirs = json_req_path_array(&val, "libstdcxx_include_dirs")?;
    let resource_dir = PathBuf::from(json_req_str(&val, "resource_dir")?);
    let search = json_req_search_array(&val, "search")?;
    Ok(KilnToolchain {
        target,
        kiln_pin,
        clang_compat,
        llvm_dir,
        llvm_major,
        clangxx,
        libcxx_include_base,
        libcxx_include_dirs,
        gcc,
        libstdcxx_include_dirs,
        resource_dir,
        search,
    })
}

/// Spawns `cmd`, drains stdout and stderr concurrently, and waits for exit.
fn run_cmd_capture(
    cmd: &Command,
    desc: &str,
) -> Result<(Vec<u8>, Vec<u8>, std::process::ExitStatus), String> {
    let io = Io { stdin: Stdio::null(), stdout: Stdio::piped(), stderr: Stdio::piped() };
    let mut child = Child::spawn(cmd, io, &Limits::default())
        .map_err(|e| format!("cannot run `{desc}`: {e}"))?;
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
    let status = child.wait().map_err(|e| format!("cannot wait for `{desc}`: {e}"))?;
    let stdout = out_res.map_err(|e| format!("error reading stdout from `{desc}`: {e}"))?;
    let stderr = err_res.unwrap_or_default();
    Ok((stdout, stderr, status))
}

/// Builds `slip` with the exact [`crate::transform::BUILD_SLIP_ARGS`] command
/// `xtask transform` uses, verifies its effective build profiles, and
/// returns the executable path Cargo reports (WP-256 / WP-257 MF-1).
fn build_slip_for_probe(cargo: &OsStr, root: &Path, env: &StepEnv) -> Result<PathBuf, String> {
    let args = crate::transform::BUILD_SLIP_ARGS;
    let desc = format!("{} {}", cargo.to_string_lossy(), args.join(" "));
    let cmd = cargo_command(cargo, root, &args, env);
    let (stdout, stderr_bytes, status) = run_cmd_capture(&cmd, &desc)?;
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let detail =
            if stderr.trim().is_empty() { String::new() } else { format!(": {}", stderr.trim()) };
        return Err(format!("`{desc}` failed ({status}){detail}"));
    }
    let stream =
        String::from_utf8(stdout).map_err(|_| format!("`{desc}`: standard output is not UTF-8"))?;
    let parsed = test_runner::parse_cargo_messages(&stream)?;
    let meta = query_metadata(cargo, root, env)?;
    parsed.verify_gate_profiles(&meta)?;
    crate::transform::slip_from_parsed_build(&parsed)
}

/// Builds `slip` with [`crate::transform::BUILD_SLIP_ARGS`] and spawns the
/// reported executable directly in `env.gate_env` (no `cargo run`, no target
/// runner — matching how `transform` spawns `slip`, WP-257 MF-1) with
/// `toolchain --json`, parsing Kiln's resolved host toolchain.
fn probe_kiln_toolchain(
    cargo: &OsStr,
    root: &Path,
    env: &StepEnv,
) -> (Option<PathBuf>, KilnToolchainProbe) {
    let slip_exe = match build_slip_for_probe(cargo, root, env) {
        Ok(p) => p,
        Err(e) => return (None, KilnToolchainProbe::Failed(e)),
    };
    let mut cmd = test_runner::command_with_env(&slip_exe, &env.gate_env);
    cmd.current_dir(root);
    let probe = match run_kiln_toolchain_query(cmd, &slip_exe) {
        Ok(tc) => KilnToolchainProbe::Ok(Box::new(tc)),
        Err(e) => KilnToolchainProbe::Failed(e),
    };
    (Some(slip_exe), probe)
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
    if let Some(message) = crate::ci_profile::refusal() {
        let _ = writeln!(out, "error: {message}");
        let _ = writeln!(out, "ci: FAILED (xtask-profile)");
        let _ = out.flush();
        return false;
    }
    if let Some(msg) = bless_refusal(env.bless.as_deref()) {
        let _ = writeln!(out, "{msg}");
        let _ = writeln!(out, "ci: FAILED ({BLESS} is set)");
        let _ = out.flush();
        return false;
    }
    // The `test` step's binaries spawn clang too (WP-283), so it is
    // identified like `kiln`, except under `--quick`, which builds no `slip`.
    let needs_kiln_toolchain = opts.steps.iter().any(|&s| {
        matches!(s, "preflight" | "kiln" | "transform" | "clang-lint")
            || (s == "test" && !opts.quick)
    });
    let needs_cargo_probe = opts.steps.iter().any(|&s| s != "lint");

    // Check cargo `[env]` BEFORE building and spawning `slip toolchain --json`
    // so a poisoned `[env]` (such as `KILN_LLVM_DIR` or `KILN_DEFAULT_GCC`)
    // never runs or rebuilds `slip_cli` and fails fast with `cargo-env`.
    let mut cargo_env_buf = Vec::new();
    let cargo_env_ok = !needs_cargo_probe || probe_cargo_env(cargo, root, env, &mut cargo_env_buf);

    let host_info = if cargo_env_ok && needs_kiln_toolchain {
        probe_host_with_cargo(root, cargo, env)
    } else {
        probe_host(root, env)
    };
    let host_line = format_host_line(&host_info);
    let _ = writeln!(out, "{host_line}");
    if !env.dropped_slip_kiln_vars.is_empty() {
        let _ = writeln!(
            out,
            "ci: note: not in the gate environment: {}",
            env.dropped_slip_kiln_vars.join(", ")
        );
    }
    if !cargo_env_buf.is_empty() {
        let _ = out.write_all(&cargo_env_buf);
    }
    let _ = out.flush();

    if !cargo_env_ok {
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
        let outcome = run_step(
            name, opts.shard, opts.quick, root, cargo, xtask, env, &host_info, &host_line, out,
        );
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

#[allow(clippy::too_many_arguments, reason = "explicit gate step inputs with no ambient env reads")]
fn run_step(
    name: &str,
    shard: Option<ci_shard::Shard>,
    quick: bool,
    root: &Path,
    cargo: &OsStr,
    xtask: &Path,
    env: &StepEnv,
    host_info: &HostInfo,
    host_line: &str,
    out: &mut dyn Write,
) -> StepOutcome {
    let clippy_tail =
        ["--all-targets", "--message-format=json-render-diagnostics", "--", "-D", "warnings"];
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
        "clippy" => {
            run_clippy_step(cargo, root, &[&["clippy"][..], &clippy_tail].concat(), env, out)
        }
        // Both test steps run binaries that spawn the clang oracle through
        // `tests/common/oracle.rs`: it is identified before any of them runs
        // (Design 257r D1, WP-283), except under `--quick` (no Kiln query).
        "test" => {
            if !test_step_oracle(quick, host_info, out) {
                return StepOutcome::failed();
            }
            run_test_step("test", shard, root, cargo, &[], env, out)
        }
        // Sliced, the clippy runs in slice 1 only (spec/harness.md §2.1).
        "kiln" => {
            if !verify_step_oracle_identity("kiln", host_info, out) {
                return StepOutcome::failed();
            }
            let clippy = [&["clippy"][..], &kiln_packages, &clippy_tail].concat();
            if shard.is_none_or(|s| s.k == 1) && !run_clippy_step(cargo, root, &clippy, env, out).ok
            {
                return StepOutcome::failed();
            }
            run_test_step("kiln", shard, root, cargo, KILN_CRATES, env, out)
        }
        // spec/harness.md §2: direct spawn of `<xtask> transform` over the
        // tests of `tests/transform/`, and today's line while there are none.
        "transform" => match crate::transform::discover(root) {
            Ok(tests) if tests.is_empty() => {
                let _ = writeln!(out, "transform: no transform tests yet (spec/harness.md §6)");
                StepOutcome::plain(true)
            }
            Ok(_) => {
                if !verify_step_oracle_identity("transform", host_info, out) {
                    return StepOutcome::failed();
                }
                let Some(slip) = host_info.slip_exe.as_deref().and_then(Path::to_str) else {
                    return step_error(out, "transform requires the gate's build of slip");
                };
                let (ok, skips) = xtask_ok_collect_skips(
                    "transform",
                    xtask,
                    root,
                    &["transform", "--slip", slip],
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
            if !verify_step_oracle_identity("clang-lint", host_info, out) {
                return StepOutcome::failed();
            }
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

/// The `test` step's oracle check: [`verify_step_oracle_identity`], or under
/// `--quick` (which queries no Kiln toolchain) a note that it is not done.
fn test_step_oracle(quick: bool, host_info: &HostInfo, out: &mut dyn Write) -> bool {
    if quick {
        let _ = writeln!(
            out,
            "test: note: the clang oracle is not identified under `--quick` (spec/harness.md §2)"
        );
        return true;
    }
    verify_step_oracle_identity("test", host_info, out)
}

/// Prints `error: <e>` and fails the step.
fn run_clippy_step(
    cargo: &OsStr,
    root: &Path,
    args: &[&str],
    env: &StepEnv,
    out: &mut dyn Write,
) -> StepOutcome {
    let Some(stream) = cargo_stdout(cargo, root, args, env, out) else {
        return StepOutcome::failed();
    };
    let checked = test_runner::parse_cargo_check_messages(&stream)
        .and_then(|build| build.verify_gate_profiles(&query_metadata(cargo, root, env)?));
    match checked {
        Ok(()) => StepOutcome::plain(true),
        Err(error) => step_error(out, &error),
    }
}

fn step_error(out: &mut dyn Write, e: &str) -> StepOutcome {
    let _ = writeln!(out, "error: {e}");
    let _ = out.flush();
    StepOutcome::failed()
}

/// The binaries of slice `shard` of a step (spec/harness.md §2.1), after
/// printing the selection's notes.
fn slice_of(
    specs: Vec<test_runner::BinarySpec>,
    shard: ci_shard::Shard,
    step_name: &str,
    root: &Path,
    runner: Option<&[OsString]>,
    env: &StepEnv,
    out: &mut dyn Write,
) -> Result<Vec<test_runner::BinarySpec>, String> {
    let table = ci_shard::CostTable::load(root)?;
    let selection = ci_shard::select(specs, shard, step_name, &table, runner, &env.gate_env)?;
    for note in &selection.notes {
        let _ = writeln!(out, "{note}");
    }
    Ok(selection.specs)
}

/// Runs the step's (or slice's) binaries and checks the results against the
/// expected set: the summary and whether the check passed. An empty slice
/// runs nothing and passes; a whole step never is empty (the cross-check
/// refuses 0 binaries).
fn run_and_count(
    specs: Vec<test_runner::BinarySpec>,
    sliced: bool,
    step_name: &str,
    (pool, run_opts): (&jobserver::Pool, &test_runner::RunOptions<'_>),
    expected: &BTreeSet<test_runner::TargetKey>,
    out: &mut dyn Write,
) -> (test_runner::RunSummary, bool) {
    if sliced && specs.is_empty() {
        let _ = writeln!(out, "{step_name}: note: this slice holds no binary");
        let summary = test_runner::RunSummary {
            ok: true,
            binaries_run: 0,
            longest: None,
            results: Vec::new(),
            failures: Vec::new(),
            skips: Vec::new(),
        };
        return (summary, true);
    }
    let summary = test_runner::run_binaries_with_options(specs, pool, run_opts, out);
    match test_runner::verify_results_match_expected(&summary, expected) {
        Ok(()) => (summary, true),
        Err(e) => {
            let _ = writeln!(out, "error: {e}");
            let _ = out.flush();
            (summary, false)
        }
    }
}

/// Builds the test binaries with `cargo test --no-run --message-format=json-render-diagnostics`,
/// verifies them against `cargo metadata`, runs the collected executables
/// concurrently, writes `<target>/slip-ci-times.json`, and runs doc tests via
/// `cargo test --doc`.
fn run_test_step(
    step_name: &str,
    shard: Option<ci_shard::Shard>,
    root: &Path,
    cargo: &OsStr,
    selected_packages: &[&str],
    env: &StepEnv,
    out: &mut dyn Write,
) -> StepOutcome {
    let pkg_args: Vec<&str> = selected_packages.iter().flat_map(|c| ["-p", c]).collect();
    let build_args =
        [&["test", "--no-run", "--message-format=json-render-diagnostics"][..], &pkg_args].concat();
    let Some(json_stdout) = cargo_stdout(cargo, root, &build_args, env, out) else {
        return StepOutcome::failed();
    };

    let parsed = match test_runner::parse_cargo_messages(&json_stdout) {
        Ok(p) => p,
        Err(e) => return step_error(out, &e),
    };

    let meta = match query_metadata(cargo, root, env) {
        Ok(m) => m,
        Err(e) => return step_error(out, &e),
    };

    if let Err(error) = parsed.verify_gate_profiles(&meta) {
        return step_error(out, &error);
    }

    let target_dir = meta
        .target_directory
        .clone()
        .or_else(|| env.cargo_target_dir.clone())
        .unwrap_or_else(|| root.join("target"));
    let times_path = target_dir.join(test_runner::TIMES_FILE);

    let mut specs = match test_runner::build_specs(&parsed, &meta, cargo, root) {
        Ok(s) => s,
        Err(e) => return step_error(out, &e),
    };
    for spec in &mut specs {
        spec.args.push(OsString::from("--show-output"));
        spec.env.push((OsString::from(REQUIRE_ALL), OsString::from("1")));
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
        Err(e) => return step_error(out, &e),
    };

    // A slice runs its binaries (spec/harness.md §2.1): the cross-check
    // above covered the whole step; the expected set becomes the slice's.
    if let Some(shard) = shard {
        specs = match slice_of(specs, shard, step_name, root, runner.as_deref(), env, out) {
            Ok(s) => s,
            Err(e) => return step_error(out, &e),
        };
        expected_targets.expected = specs.iter().filter_map(|s| s.target_key.clone()).collect();
    }
    let doc_tests = shard.is_none_or(|s| s.k == 1);

    let header =
        test_runner::format_step_header(step_name, specs.len(), limit, &pool, runner.as_deref());
    let _ = writeln!(out, "{header}");
    let _ = out.flush();

    let scratch_base = env.test_root.clone().unwrap_or_else(|| target_dir.clone());
    let mut run_opts = test_runner::RunOptions::new(max_parallel, runner.as_deref());
    run_opts.scratch_base = Some(&scratch_base);
    run_opts.filter_show_output = true;
    run_opts.base_env = &env.gate_env;
    // Validated by `resolve_concurrency` above; 0 is no cap.
    run_opts.rss_cap_kb = env.rss_cap_kb.as_deref().and_then(|v| v.trim().parse::<u64>().ok());
    let (summary, count_ok) = run_and_count(
        specs,
        shard.is_some(),
        step_name,
        (&pool, &run_opts),
        &expected_targets.expected,
        out,
    );

    save_step_times(&summary, &target_dir, &times_path);

    // Sliced, the doc tests run in slice 1 only (spec/harness.md §2.1).
    let doc_args = [&["test", "--doc"][..], &pkg_args].concat();
    let doc_ok =
        !doc_tests || cargo_ok_with_env(cargo, root, &doc_args, env, &[(REQUIRE_ALL, "1")], out);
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
    let runner = test_runner::resolve_runner(root, env.cargo_home.as_deref(), &env.gate_env)?;
    Ok((pool, max_parallel, limit, runner))
}

fn query_metadata(cargo: &OsStr, root: &Path, env: &StepEnv) -> Result<WorkspaceMeta, String> {
    let args = ["metadata", "--no-deps", "--format-version", "1"];
    let cmd = cargo_command(cargo, root, &args, env);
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
    gate_cargo_args(&mut cmd, &args);
    cmd.current_dir(root);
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
    gate_cargo_args(&mut cmd, args);
    cmd.current_dir(root);
    cmd
}

fn gate_cargo_args(cmd: &mut Command, args: &[&str]) {
    let separator = args.iter().position(|arg| *arg == "--").unwrap_or(args.len());
    cmd.args(&args[..separator]);
    if matches!(args.first(), Some(&("build" | "check" | "clippy" | "run" | "test"))) {
        for profile in ["dev", "test"] {
            for (key, value) in [
                ("debug-assertions", "true"),
                ("overflow-checks", "true"),
                ("opt-level", "0"),
                ("panic", "\"unwind\""),
            ] {
                cmd.arg("--config").arg(format!("profile.{profile}.{key}={value}"));
            }
        }
    }
    cmd.args(&args[separator..]);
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

/// Verifies the oracle from the run's probed [`HostInfo`] before any step
/// that spawns it (`test` and `kiln`, whose binaries spawn it through
/// `tests/common/oracle.rs`, `transform` and `clang-lint`), so step-selected
/// runs never pass with an unidentified wrapper or mismatched toolchain even
/// when `preflight` was not selected (WP-278 FU-1, WP-283): prints each of
/// [`oracle_identity_failures`] and passes when there is none.
fn verify_step_oracle_identity(step_name: &str, host_info: &HostInfo, out: &mut dyn Write) -> bool {
    let failures = oracle_identity_failures(step_name, host_info);
    for msg in &failures {
        let _ = writeln!(out, "{msg}");
    }
    failures.is_empty()
}

/// The one identity check of a clang oracle against Kiln's selection, shared
/// by every gate step that runs the oracle and both corpus judges
/// (`corpus::judge`; WP-283 and its fix round 1, WA-1): from `info` (the
/// gate's [`probe_host`], or a judge's [`probe_oracle`] of its driver) the
/// oracle's LLVM major and Kiln's (N-1), `realpath` identity with
/// `kiln.clangxx` (D3), each probe's `InstalledDir:` (FU-1, FU-2) and the
/// search lists (D4 checks 1-3 and the host labels). Each failure is one
/// message prefixed with `context`; none: identified.
pub fn oracle_identity_failures(context: &str, info: &HostInfo) -> Vec<String> {
    if let Some(err) = &info.oracle_probe_error {
        return vec![format!("{context}: {err}")];
    }
    let (Some(oracle_path), Some(_)) =
        (info.clang_pp_19_path.as_deref(), info.clang_pp_19.as_deref())
    else {
        return vec![format!(
            "{context}: cannot verify clang oracle: `clang++-19` is missing from PATH"
        )];
    };
    let tc = match &info.kiln_toolchain {
        KilnToolchainProbe::NotQueried => {
            return vec![format!(
                "{context}: cannot verify clang oracle identity: Kiln toolchain was not \
                 queried via `slip toolchain --json`"
            )];
        }
        KilnToolchainProbe::Failed(err) => {
            return vec![format!(
                "{context}: cannot verify clang oracle identity: failed to query Kiln \
                 toolchain via `slip toolchain --json`: {err}"
            )];
        }
        KilnToolchainProbe::Ok(tc) => tc,
    };
    let Some(kiln_clangxx) = tc.clangxx.as_deref() else {
        return vec![format!(
            "{context}: cannot verify clang oracle identity: Kiln selected no LLVM \
             installation (no clang++ driver)"
        )];
    };
    let mut failures = Vec::new();
    let clang_desc = oracle_path.display().to_string();
    failures.extend(oracle_major_failure(info, context));
    failures.extend(kiln_major_failure(info, tc, context));
    if let Err(msg) = verify_clang_identity(oracle_path, kiln_clangxx, &clang_desc, context) {
        failures.push(msg);
    } else {
        failures.extend(installed_dir_failures(info, kiln_clangxx, context));
    }
    let mut list_failures = Vec::new();
    check_preflight_search_lists(info, tc, &clang_desc, &mut list_failures);
    for msg in list_failures {
        let body = msg.strip_prefix("preflight: ").unwrap_or(&msg);
        failures.push(format!("{context}: {body}"));
    }
    failures
}

/// A corpus judge's driver probed as the gate probes `clang++-19`
/// ([`probe_host`]): its `-v` probes through
/// [`crate::transform::oracles::clang_command`] with the flags of Kiln's
/// search table `tc` (the four expected sets when it has other ones), in a
/// scratch directory under `work_base`, and `tc` as Kiln's selection; the
/// input of [`oracle_identity_failures`] (WP-283 fix round 1, WA-1).
pub fn probe_oracle(driver: &Path, tc: &KilnToolchain, work_base: &Path) -> HostInfo {
    probe_oracle_with_cache(driver, tc, work_base, None)
}

pub(crate) fn probe_oracle_with_cache(
    driver: &Path,
    tc: &KilnToolchain,
    work_base: &Path,
    probe_cache: Option<&ProbeCache>,
) -> HostInfo {
    let probe_flags = if search_table_matches_expected(&tc.search) {
        tc.search.iter().map(|s| s.flags.clone()).collect()
    } else {
        default_probe_flag_vecs()
    };
    let oracle = probe_clang_oracle_toolchain(driver, &probe_flags, work_base, probe_cache);
    HostInfo {
        clang_pp_19: oracle.version,
        clang_pp_19_path: Some(driver.to_path_buf()),
        oracle_search: oracle.search,
        oracle_gcc: oracle.gcc,
        oracle_probe_error: oracle.probe_error,
        oracle_installed_dirs: oracle.installed_dirs,
        oracle_config_files: oracle.config_files,
        kiln_toolchain: KilnToolchainProbe::Ok(Box::new(tc.clone())),
        ..HostInfo::default()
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

/// Runs `cargo` through [`slip_exec::process::Child`] with inherited stderr
/// (so compiler progress and rendered diagnostics stream normally) and
/// captures stdout, returning `Some(stdout)` only on exit status 0 with valid
/// UTF-8 and no pipe-read error.
fn cargo_stdout(
    cargo: &OsStr,
    root: &Path,
    args: &[&str],
    env: &StepEnv,
    out: &mut dyn Write,
) -> Option<String> {
    let _ = out.flush();
    let cmd = cargo_command(cargo, root, args, env);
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
/// `ci --list-binaries <step>`: the keys (`<package>::<kind>::<target>`)
/// of the binaries the `test` or `kiln` step runs, sorted, from `cargo
/// metadata` (without [`NOT_IN_GATE`]): what `--shard` partitions.
pub fn list_binaries(
    step: &str,
    root: &Path,
    cargo: &OsStr,
    env: &StepEnv,
) -> Result<Vec<String>, String> {
    let selected: &[&str] = match step {
        "test" => &[],
        "kiln" => KILN_CRATES,
        _ => return Err(format!("`--list-binaries` takes `test` or `kiln`, not `{step}`")),
    };
    let meta = query_metadata(cargo, root, env)?;
    let expected = test_runner::expected_test_targets(&meta, selected)?.expected;
    let mut keys: Vec<String> = expected
        .iter()
        .filter_map(|k| {
            let pkg = meta.packages.get(&k.package_id)?.name.as_str();
            let skipped = NOT_IN_GATE.iter().any(|(p, t)| *p == pkg && *t == k.name);
            let kind = k.kind.first().map_or("test", String::as_str);
            (!skipped).then(|| format!("{pkg}::{kind}::{}", k.name))
        })
        .collect();
    keys.sort();
    Ok(keys)
}

pub fn main(root: &Path, args: &[String]) -> ExitCode {
    test_runner::install_signal_handlers();
    if args.first().is_some_and(|a| a == "--list-binaries") {
        let [_, step] = args else {
            eprintln!("xtask ci: `--list-binaries` takes one step and nothing else\n{USAGE}");
            return signals::finish(ExitCode::from(2));
        };
        let env = StepEnv::from_process();
        return match list_binaries(step, root, &env.cargo(), &env) {
            Ok(keys) => {
                for k in keys {
                    println!("{k}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("xtask ci: {e}");
                ExitCode::from(1)
            }
        };
    }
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
