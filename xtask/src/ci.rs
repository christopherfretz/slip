//! `cargo xtask ci [--quick] [--step <name>]… [--keep-going] [--shard <i>/<n>] [--record-durations <file>] [--parallel-steps] [--gate-files-unchanged <base> [--head <rev>]]`:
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

mod pins;

use crate::lint;
use crate::test_runner::{self, ShardConfig, ShardSpec, WorkspaceMeta};
use pins::Pins;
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

/// Repository paths that define the CI gate (`docs/ci.md`, `docs/wp/WP-213.md`).
/// A PR that changes any of these relative to `main` must be gated locally and
/// reviewed like trusted base rather than relying on Actions alone.
///
/// A pattern ending in `/` is a directory: the path itself and everything
/// under it. A pattern starting with `**/` is a file name anywhere (rustfmt,
/// clippy and rustup look for their configuration in every parent
/// directory). A pattern ending in `*` is a prefix. Any other pattern is one
/// exact path. Paths match with ASCII case folded: on a case-insensitive
/// checkout `.CARGO/config` is `.cargo/config` (the `case-collisions`
/// lint refuses two tracked paths that fold to one).
pub const GATE_FILES: &[&str] = &[
    // The workflow itself.
    ".github/",
    // The `xtask` alias, a test runner, `[env]`, rustflags.
    ".cargo/",
    // The gate's code, its dispatch, the lint, transform and clang-lint
    // steps, the shard table, the manifest-lint allow-list.
    "xtask/",
    // Members, default members, workspace lints, profiles, `[patch]`.
    "Cargo.toml",
    // The rustc, clippy and rustfmt versions, wherever rustup finds them
    // (the legacy `rust-toolchain` before `rust-toolchain.toml`).
    "**/rust-toolchain.toml",
    "**/rust-toolchain",
    // fmt and clippy configuration, by name, wherever it is.
    "**/rustfmt.toml",
    "**/.rustfmt.toml",
    "**/clippy.toml",
    "**/.clippy.toml",
    // Not `xtask`'s dependencies (`slip_model`, `slip_exec`, `slip_verify`):
    // on Actions the judge is built from the base commit (`docs/ci.md`), so
    // the tree under test's copies of them are code under test, never the
    // judge's.
];

/// Returns whether a repository-relative path belongs to [`GATE_FILES`].
///
/// A path that is not ASCII is one, whatever it names (fail closed; WP-213
/// fix round 3, WC2): a case-insensitive file system folds Unicode case
/// and normalization, so `xta\u{17f}k/` (long s), `xtas\u{212a}/` (Kelvin
/// sign) or a decomposed spelling can be `xtask/` on disk, and folding
/// ASCII case here would not see it. The `ascii-paths` lint refuses such a
/// tracked path.
pub fn is_gate_file(path: &str) -> bool {
    if !path.is_ascii() {
        return true;
    }
    let folded = path.to_ascii_lowercase();
    let norm = folded.strip_prefix("./").unwrap_or(&folded);
    GATE_FILES.iter().any(|pattern| gate_pattern_matches(&pattern.to_ascii_lowercase(), norm))
}

fn gate_pattern_matches(pattern: &str, path: &str) -> bool {
    if let Some(name) = pattern.strip_prefix("**/") {
        return path == name || path.ends_with(&format!("/{name}"));
    }
    if let Some(dir) = pattern.strip_suffix('/') {
        return path == dir || path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'));
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return path.starts_with(prefix);
    }
    path == pattern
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
                     [--gate-files-unchanged <base> [--head <rev>]]\n\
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
    /// Standalone check that [`GATE_FILES`] are unchanged between `<base>`
    /// and the commit `--head` names (`--gate-files-unchanged <base>`).
    pub gate_files_unchanged: Option<String>,
    /// The commit `--gate-files-unchanged` judges (`--head <rev>`; `None`
    /// is `HEAD`).
    pub gate_head: Option<String>,
}

/// Parses the arguments after `ci`; `Err` is the usage error's message.
pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut quick = false;
    let mut keep_going = false;
    let mut parallel_steps = false;
    let mut shard: Option<ShardSpec> = None;
    let mut record_durations: Option<PathBuf> = None;
    let mut gate_files_unchanged: Option<String> = None;
    let mut gate_head: Option<String> = None;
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
                take_revision(a, "base", it.next(), &mut gate_files_unchanged)?;
            }
            "--head" => take_revision(a, "revision", it.next(), &mut gate_head)?,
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
        return Ok(Options { gate_files_unchanged, gate_head, ..Options::default() });
    }
    if gate_head.is_some() {
        return Err("`--head` is only for `--gate-files-unchanged`".into());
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
    let shard = no_shard_if_one(shard);
    Ok(Options {
        steps,
        keep_going,
        shard,
        record_durations,
        parallel_steps,
        gate_files_unchanged: None,
        gate_head: None,
    })
}

/// The revision after `flag` (`what` names it in messages) into `slot`.
fn take_revision(
    flag: &str,
    what: &str,
    val: Option<&String>,
    slot: &mut Option<String>,
) -> Result<(), String> {
    let Some(val) = val else {
        let article = if what == "base" { "a base revision" } else { "a revision" };
        return Err(format!("`{flag}` needs {article}"));
    };
    if val.is_empty() || val.starts_with('-') {
        return Err(format!("invalid `{flag}` {what} `{val}`"));
    }
    if slot.is_some() {
        return Err(format!("`{flag}` given more than once"));
    }
    *slot = Some(val.clone());
    Ok(())
}

/// `--shard 1/1` is no shard: the same code path as plain ci (one
/// partition of everything is everything).
fn no_shard_if_one(shard: Option<ShardSpec>) -> Option<ShardSpec> {
    shard.filter(|s| s.total > 1)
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
    /// The command (program, then leading arguments) the `transform` and
    /// `clang-lint` steps run `transform` with: this process's own
    /// executable, so the judge that runs the gate is the judge that runs
    /// them, never an `xtask` built from the tree under test (`docs/ci.md`,
    /// the judge). Empty: those steps fail.
    pub xtask: Vec<OsString>,
    /// `SLIP_CI=1`: the gate refuses to start on a cargo config outside the
    /// repository's `.cargo/` or on gate files that are not clean
    /// ([`pins`]).
    pub slip_ci: bool,
    /// `RUSTUP_HOME` (or `$HOME/.rustup`), whose `settings.toml` is pinned.
    pub rustup_home: Option<PathBuf>,
    /// `XDG_CONFIG_HOME` (or `$HOME/.config`), whose `git/attributes` and
    /// `rustfmt/` configuration are pinned.
    pub config_home: Option<PathBuf>,
}

impl StepEnv {
    /// Captures all gate inputs from the current process environment and host
    /// cgroup / CPU configuration.
    pub fn from_process() -> Self {
        let home_dir = |var: &str, dot: &str| {
            std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join(dot))
            })
        };
        let cargo_home = home_dir("CARGO_HOME", ".cargo");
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
            xtask: std::env::current_exe().map(|p| vec![p.into_os_string()]).unwrap_or_default(),
            slip_ci: crate::tools::on(crate::tools::CI),
            rustup_home: home_dir("RUSTUP_HOME", ".rustup"),
            config_home: home_dir("XDG_CONFIG_HOME", ".config"),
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

/// What `--gate-files-unchanged` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateFilesReport {
    /// The base commit, resolved.
    pub base_sha: String,
    /// The judged commit, resolved.
    pub head_sha: String,
    /// Whether `head` contains `base` (`git merge-base --is-ancestor`): if
    /// not, the verdict is about `head` alone, not about `head` merged with
    /// `base` (re-check b, N-B2). Printed, never part of the verdict.
    pub head_contains_base: bool,
    /// The paths of [`GATE_FILES`] that differ between the two commits
    /// (content, mode, type, added or deleted; renames are a deletion and an
    /// addition).
    pub changed: Vec<String>,
}

/// Compares [`GATE_FILES`] between the commits `base` and `head` (a commit,
/// not the working tree: what Actions ran is a commit). `Err` when either
/// does not resolve to a commit, when git fails, or when the commits agree
/// but the index or the working tree at `root` differs from `head` under
/// [`GATE_FILES`] (staged, unstaged, untracked or ignored files): the answer
/// would then be about a tree nobody committed. (When the commits disagree,
/// the answer is "changed" whatever the tree holds.)
pub fn changed_gate_files(root: &Path, base: &str, head: &str) -> Result<GateFilesReport, String> {
    let base_sha = resolve_commit(root, base, "base")?;
    let head_sha = resolve_commit(root, head, "head")?;

    let diff_out = git_stdout(
        root,
        &["diff", "--name-only", "--no-renames", "-z", &base_sha, &head_sha, "--"],
    )?;
    let mut changed: BTreeSet<String> = diff_out
        .split('\0')
        .filter(|raw| !raw.is_empty() && is_gate_file(raw))
        .map(str::to_owned)
        .collect();
    // `Cargo.lock` is not a gate file (every dependency bump changes it),
    // but the entries of `xtask`'s own closure are what a local gate's
    // judge is built from (fix round 2's variants).
    if diff_out.split('\0').any(|p| p == "Cargo.lock") {
        let lock = |sha: &str| git_stdout(root, &["show", &format!("{sha}:Cargo.lock")]);
        let before = judge_closure(&lock(&base_sha).unwrap_or_default());
        let after = judge_closure(&lock(&head_sha).unwrap_or_default());
        if before != after {
            changed.insert(JUDGE_LOCK.to_owned());
        }
    }
    if changed.is_empty() {
        let dirty = dirty_gate_files(root, &head_sha)?;
        if !dirty.is_empty() {
            return Err(format!(
                "the index or working tree differs from head {head_sha} under the gate files \
                 (commit or clean them, or judge the commit from a clean checkout): {}",
                dirty.join(", ")
            ));
        }
    }
    let head_contains_base = is_ancestor(root, &base_sha, &head_sha)?;
    Ok(GateFilesReport {
        base_sha,
        head_sha,
        head_contains_base,
        changed: changed.into_iter().collect(),
    })
}

/// How `--gate-files-unchanged` names a change to `xtask`'s closure in
/// `Cargo.lock`.
pub const JUDGE_LOCK: &str = "Cargo.lock (xtask's dependencies)";

/// The `[[package]]` entries of `Cargo.lock` text `lock` in the closure of
/// the package `xtask` under `dependencies`, by `<name> <version>`, each
/// with its entry's text. A dependency is `"<name>"`, `"<name> <version>"`
/// or `"<name> <version> (<source>)"`; one that names no entry is kept as
/// itself.
pub fn judge_closure(lock: &str) -> BTreeMap<String, String> {
    let field = |block: &str, key: &str| -> String {
        let start = format!("{key} = \"");
        block
            .lines()
            .find_map(|l| l.trim().strip_prefix(&start).and_then(|r| r.strip_suffix('"')))
            .unwrap_or_default()
            .to_owned()
    };
    let blocks: Vec<&str> = lock.split("[[package]]").skip(1).map(str::trim).collect();
    let find = |name: &str, version: Option<&str>| {
        blocks
            .iter()
            .copied()
            .find(|b| field(b, "name") == name && version.is_none_or(|v| field(b, "version") == v))
    };
    let mut out = BTreeMap::new();
    let mut todo = vec![("xtask".to_owned(), None::<String>)];
    while let Some((name, version)) = todo.pop() {
        let Some(block) = find(&name, version.as_deref()) else {
            out.insert(format!("{name} {}", version.unwrap_or_default()), String::new());
            continue;
        };
        let key = format!("{name} {}", field(block, "version"));
        if out.insert(key, block.to_owned()).is_some() {
            continue;
        }
        let deps = block.split_once("dependencies = [").map_or("", |(_, r)| r);
        let deps = deps.split_once(']').map_or(deps, |(d, _)| d);
        for dep in deps.split(',') {
            let dep = dep.trim().trim_matches('"');
            let mut words = dep.split_whitespace();
            if let Some(n) = words.next() {
                todo.push((n.to_owned(), words.next().map(str::to_owned)));
            }
        }
    }
    out
}

/// The git every git call of the gate (and of the lints) runs: `git` on
/// this process's `PATH`, resolved to an absolute path once (fix round 4,
/// N-C1's class). A build script that puts a `git` into a directory
/// earlier on `PATH` (`$CARGO_HOME/bin` comes before `/usr/bin` on the
/// runners) would otherwise answer the gate's own `git status`; the pins
/// check that `git` still resolves to this file, unchanged.
pub fn git_program() -> &'static OsStr {
    static GIT: std::sync::OnceLock<OsString> = std::sync::OnceLock::new();
    GIT.get_or_init(|| {
        let path = std::env::var_os("PATH");
        test_runner::resolve_executable(OsStr::new("git"), Path::new("/"), path.as_deref())
            .unwrap_or_else(|| "git".into())
    })
}

/// `git merge-base --is-ancestor <ancestor> <of>`: exit 0 is yes, 1 is no,
/// anything else an error.
fn is_ancestor(root: &Path, ancestor: &str, of: &str) -> Result<bool, String> {
    let args = ["merge-base", "--is-ancestor", ancestor, of];
    let out = Command::new(git_program())
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run `git {}`: {e}", args.join(" ")))?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(format!(
            "`git {}` failed ({}): {}",
            args.join(" "),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

fn resolve_commit(root: &Path, rev: &str, what: &str) -> Result<String, String> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(format!("invalid {what} revision `{rev}`"));
    }
    let spec = format!("{rev}^{{commit}}");
    let out = git_stdout(root, &["rev-parse", "--verify", "--quiet", &spec])
        .map_err(|e| format!("cannot resolve {what} `{rev}`: {e}"))?;
    let sha = out.trim();
    if sha.is_empty() {
        return Err(format!("cannot resolve {what} `{rev}`"));
    }
    Ok(sha.to_owned())
}

/// The paths under [`GATE_FILES`] where the index or the working tree at
/// `root` differs from the commit `head_sha`, or that are untracked or
/// ignored there.
fn dirty_gate_files(root: &Path, head_sha: &str) -> Result<Vec<String>, String> {
    let staged = git_stdout(
        root,
        &["diff", "--cached", "--name-only", "--no-renames", "-z", head_sha, "--"],
    )?;
    let unstaged =
        git_stdout(root, &["diff", "--name-only", "--no-renames", "-z", head_sha, "--"])?;
    let untracked = git_stdout(root, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    // Ignored files only under the gate files' own paths; the names that may
    // lie at any depth (`**/`) are looked for everywhere, the target
    // directory included.
    let mut ignored_args =
        vec!["ls-files", "--others", "--ignored", "--exclude-standard", "-z", "--"];
    let plain = pins::gate_pathspecs();
    ignored_args.extend(plain.iter().map(String::as_str));
    let ignored = git_stdout(root, &ignored_args)?;
    let mut dirty = BTreeSet::new();
    for out in [&staged, &unstaged, &untracked, &ignored] {
        for raw in out.split('\0') {
            if !raw.is_empty() && is_gate_file(raw) {
                dirty.insert(raw.to_owned());
            }
        }
    }
    Ok(dirty.into_iter().collect())
}

fn git_stdout(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(git_program());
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

fn run_gate_files_unchanged(root: &Path, base: &str, head: &str, out: &mut dyn Write) -> bool {
    let ok = match changed_gate_files(root, base, head) {
        Ok(report) => {
            let _ = writeln!(out, "gate-files-unchanged: base {base} = {}", report.base_sha);
            let _ = writeln!(out, "gate-files-unchanged: head {head} = {}", report.head_sha);
            let _ = if report.head_contains_base {
                writeln!(out, "gate-files-unchanged: head contains base: yes")
            } else {
                writeln!(
                    out,
                    "gate-files-unchanged: head contains base: no (the verdict is about head \
                     alone, not head merged with base)"
                )
            };
            for path in &report.changed {
                let _ = writeln!(out, "gate-files-unchanged: changed: {path}");
            }
            if report.changed.is_empty() {
                let _ = writeln!(
                    out,
                    "gate-files-unchanged: ok (head {} against base {base})",
                    report.head_sha
                );
                true
            } else {
                let _ = writeln!(
                    out,
                    "gate-files-unchanged: FAILED ({} gate file(s) changed in head {} relative to {base})",
                    report.changed.len(),
                    report.head_sha
                );
                false
            }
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
        let head = opts.gate_head.as_deref().unwrap_or("HEAD");
        return run_gate_files_unchanged(root, base, head, out);
    }
    let normalised = Options { shard: no_shard_if_one(opts.shard), ..opts.clone() };
    let opts = &normalised;
    if let Some(refusal) = bless_refusal(env.bless.as_deref()) {
        let _ = writeln!(out, "{refusal}");
        let _ = writeln!(out, "ci: FAILED ({BLESS} is set)");
        let _ = out.flush();
        return false;
    }
    // spec/harness.md §2, docs/ci.md (*Inputs pinned before the build*):
    // before any cargo call on the code under test.
    let pins = match Pins::take(opts, root, cargo, env) {
        Ok((pins, notes)) => {
            // On stderr: whether there is one depends on the host, not on
            // the tree judged.
            for note in notes {
                eprintln!("{note}");
            }
            pins
        }
        Err(e) => {
            let _ = writeln!(out, "ci: cannot pin the gate's inputs: {e}");
            let _ = writeln!(out, "ci: FAILED (inputs)");
            let _ = out.flush();
            return false;
        }
    };
    let pins = &pins;
    // Every later cargo call runs the cargo pinned, by its absolute path.
    let cargo = pins.cargo.as_os_str();
    let failed = if opts.parallel_steps {
        run_steps_parallel(opts, root, cargo, env, pins, out)
    } else {
        run_steps_sequential(opts, root, cargo, env, pins, out)
    };
    if failed.is_empty() {
        let _ = writeln!(out, "ci: ok");
    } else {
        let _ = writeln!(out, "ci: FAILED ({})", failed.join(", "));
    }
    let _ = out.flush();
    failed.is_empty()
}

/// Where the output of a step's cargo children goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Children {
    /// Written to the step's writer as it comes (never inherited: a
    /// child's output reaches only the writer).
    Live,
    /// Captured and written to the step's writer when the child ends, so it
    /// stands under the step's own header (the buffered lane of
    /// `--parallel-steps`).
    Capture,
}

#[allow(clippy::too_many_arguments)]
fn run_single_step_logged(
    name: &'static str,
    opts: &Options,
    root: &Path,
    cargo: &OsStr,
    env: &StepEnv,
    pins: &Pins,
    children: Children,
    out: &mut dyn Write,
) -> bool {
    let _ = writeln!(out, "==> {name}");
    let _ = out.flush();
    let start = Instant::now();
    let outcome = if pins.tripped() {
        let _ = writeln!(
            out,
            "error: the gate's inputs changed earlier in this run; {name} does not run"
        );
        StepOutcome::failed()
    } else {
        run_step(name, opts, root, cargo, env, pins, children, out)
    };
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
    pins: &Pins,
    out: &mut dyn Write,
) -> Vec<&'static str> {
    let mut failed = Vec::new();
    for &name in &opts.steps {
        let ok = run_single_step_logged(name, opts, root, cargo, env, pins, Children::Live, out);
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
    pins: &Pins,
    out: &mut dyn Write,
) -> Vec<&'static str> {
    let mut failed_set: BTreeSet<&'static str> = BTreeSet::new();

    for &name in &opts.steps {
        if !matches!(name, "lint" | "fmt" | "clippy") {
            continue;
        }
        let ok = run_single_step_logged(name, opts, root, cargo, env, pins, Children::Live, out);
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
            let ok =
                run_single_step_logged(name, opts, root, cargo, env, pins, Children::Live, out);
            if !ok {
                failed_set.insert(name);
                if !opts.keep_going {
                    return ordered_failures(&failed_set);
                }
            }
        }
    } else {
        failed_set
            .extend(run_overlapped_lanes(&lane_a, &lane_b, opts, root, cargo, env, pins, out));
    }

    if !failed_set.is_empty() && !opts.keep_going {
        return ordered_failures(&failed_set);
    }

    for name in post {
        let ok = run_single_step_logged(name, opts, root, cargo, env, pins, Children::Live, out);
        if !ok {
            failed_set.insert(name);
            if !opts.keep_going {
                break;
            }
        }
    }
    ordered_failures(&failed_set)
}

/// The overlap of `--parallel-steps`: `lane_a` (`test`, `kiln`) and
/// `lane_b` (`transform`, `clang-lint`) at once. Returns the failed steps.
#[allow(clippy::too_many_arguments)]
fn run_overlapped_lanes(
    lane_a: &[&'static str],
    lane_b: &[&'static str],
    opts: &Options,
    root: &Path,
    cargo: &OsStr,
    env: &StepEnv,
    pins: &Pins,
    out: &mut dyn Write,
) -> Vec<&'static str> {
    // Lane A (`test`, `kiln`) writes live, its children too; lane B
    // (`transform`, `clang-lint`) buffers its lines and its children's
    // output and is written after lane A, so every line stands under its
    // own step's header, in gate order.
    let any_failed = AtomicBool::new(false);
    let lane_a_done = AtomicBool::new(false);
    let keep_going = opts.keep_going;
    let (fail_a, (buf_b, fail_b)) = std::thread::scope(|scope| {
        let h_b = scope.spawn(|| {
            let mut buf = Vec::new();
            let mut fails = Vec::new();
            for &name in lane_b {
                if !keep_going && any_failed.load(Ordering::Acquire) {
                    break;
                }
                let slot = second_lane_slot(env, &lane_a_done);
                let ok = run_single_step_logged(
                    name,
                    opts,
                    root,
                    cargo,
                    env,
                    pins,
                    Children::Capture,
                    &mut buf,
                );
                drop(slot);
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
        let mut fail_a = Vec::new();
        for &name in lane_a {
            if !keep_going && any_failed.load(Ordering::Acquire) {
                break;
            }
            let ok =
                run_single_step_logged(name, opts, root, cargo, env, pins, Children::Live, out);
            if !ok {
                fail_a.push(name);
                any_failed.store(true, Ordering::Release);
                if !keep_going {
                    break;
                }
            }
        }
        lane_a_done.store(true, Ordering::Release);
        let res_b = h_b.join().unwrap_or_else(|_| {
            let mut msg = Vec::new();
            let _ = writeln!(msg, "error: parallel step lane panicked");
            (msg, lane_b.to_vec())
        });
        (fail_a, res_b)
    });

    let _ = out.write_all(&buf_b);
    let _ = out.flush();
    fail_a.into_iter().chain(fail_b).collect()
}

/// The jobserver slot lane B of `--parallel-steps` holds while one of its
/// steps runs. The process's implicit token is lane A's (its cargo build and
/// its first test binary run on it); lane B's child is a jobserver client
/// that also takes an implicit token, so lane B first holds one byte read
/// from the fifo for it. Once lane A has finished, the implicit token is
/// free again and lane B stops waiting for a byte. Without a jobserver
/// nothing is held (`SLIP_CI_JOBS` alone bounds the work).
fn second_lane_slot(env: &StepEnv, lane_a_done: &AtomicBool) -> Vec<jobserver::Token> {
    let Some(flags) = env.makeflags.as_deref() else { return Vec::new() };
    let pool = jobserver::Pool::from_makeflags(flags);
    if pool.is_free() {
        return Vec::new();
    }
    // This pool's own implicit token stands for nothing (lane A has the
    // process's); take it so the next acquisition is a byte of the fifo.
    let implicit = pool.acquire();
    let (tx, rx) = std::sync::mpsc::channel();
    let request = pool.request(move |token| {
        let _ = tx.send(token);
    });
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(byte) => return vec![implicit, byte],
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if lane_a_done.load(Ordering::Acquire) {
                    drop(request);
                    return vec![implicit];
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return vec![implicit],
        }
    }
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

#[allow(clippy::too_many_arguments)]
fn run_step(
    name: &str,
    opts: &Options,
    root: &Path,
    cargo: &OsStr,
    env: &StepEnv,
    pins: &Pins,
    children: Children,
    out: &mut dyn Write,
) -> StepOutcome {
    let clippy_tail = ["--all-targets", "--", "-D", "warnings"];
    let kiln_packages: Vec<&str> = KILN_CRATES.iter().flat_map(|c| ["-p", c]).collect();
    // Every cargo call is followed by the check of the pinned inputs
    // (`pins`); a call that failed is still checked, so the message says
    // what it changed.
    let checked = |ok: bool, what: &str, out: &mut dyn Write| {
        let pinned = pins.check(root, env, what, out);
        ok && pinned
    };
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
        "fmt" => {
            let ok = cargo_ok(cargo, root, &["fmt", "--all", "--check"], out);
            StepOutcome::plain(checked(ok, "cargo fmt", out))
        }
        // Without `-p`, cargo uses the workspace's default members: the
        // crates that do not link Kiln. The `kiln` step runs the same clippy
        // over `KILN_CRATES` (including `slip_cli`).
        "clippy" => {
            let ok = cargo_ok(cargo, root, &[&["clippy"][..], &clippy_tail].concat(), out);
            StepOutcome::plain(checked(ok, "cargo clippy", out))
        }
        "test" => run_test_step("test", opts, root, cargo, &[], env, pins, out),
        "kiln" => {
            if opts.shard.is_none_or(|s| s.index == 1) {
                let clippy = [&["clippy"][..], &kiln_packages, &clippy_tail].concat();
                let ok = cargo_ok(cargo, root, &clippy, out);
                if !checked(ok, "cargo clippy (kiln)", out) {
                    return StepOutcome::failed();
                }
            }
            run_test_step("kiln", opts, root, cargo, KILN_CRATES, env, pins, out)
        }
        // spec/harness.md §2: `cargo xtask transform` over the tests of
        // `tests/transform/`, and today's line while there are none.
        "transform" => StepOutcome::plain(match crate::transform::discover(root) {
            Ok(tests) if tests.is_empty() => {
                let _ = writeln!(out, "transform: no transform tests yet (spec/harness.md §6)");
                true
            }
            Ok(_) => {
                let ok = xtask_run(env, root, &["transform"], children, out);
                checked(ok, "xtask transform", out)
            }
            Err(e) => {
                let _ = writeln!(out, "transform: {e}");
                false
            }
        }),
        "clang-lint" => {
            let ok = xtask_run(env, root, &["transform", "--clang-lint"], children, out);
            StepOutcome::plain(checked(ok, "xtask transform --clang-lint", out))
        }
        "release" => {
            let args = ["check", "--workspace", "--release", "--all-targets"];
            let ok = cargo_ok(cargo, root, &args, out);
            StepOutcome::plain(checked(ok, "cargo check --release", out))
        }
        _ => unreachable!("parse_args admits only the steps of STEPS, not `{name}`"),
    }
}

fn prepare_step_specs(
    opts: &Options,
    shard_cfg: &ShardConfig,
    specs: &mut [test_runner::BinarySpec],
    prev_times: &BTreeMap<String, f64>,
    runner: Option<&[OsString]>,
) -> Result<Vec<test_runner::BinarySpec>, String> {
    let runnable_specs = match opts.shard {
        None => {
            test_runner::order_longest_first(specs, prev_times);
            specs.to_vec()
        }
        Some(shard) => test_runner::materialize_shard_specs(
            specs,
            shard_cfg,
            shard,
            prev_times,
            &mut |spec| test_runner::list_binary_tests(spec, runner),
        )?,
    };
    Ok(runnable_specs)
}

/// The test step's build (`cargo test --no-run`) and `cargo metadata`,
/// each followed by the check of the pinned inputs, with the checks of
/// what they describe: no `cargo:rustc-env` of the gate's own, no target
/// left out of `cargo test` ([`verify_target_flags`]).
fn build_and_describe(
    root: &Path,
    cargo: &OsStr,
    pkg_args: &[&str],
    env: &StepEnv,
    pins: &Pins,
    out: &mut dyn Write,
) -> Option<(test_runner::ParsedBuild, WorkspaceMeta)> {
    let build_args =
        [&["test", "--no-run", "--message-format=json-render-diagnostics"][..], pkg_args].concat();
    let built = cargo_stdout(cargo, root, &build_args, out);
    if !pins.check(root, env, "cargo test --no-run", out) {
        return None;
    }
    let json_stdout = built?;

    let parsed = match test_runner::parse_cargo_messages(&json_stdout) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(out, "error: {e}");
            let _ = out.flush();
            return None;
        }
    };

    if let Err(e) = refuse_gate_env(&parsed) {
        let _ = writeln!(out, "error: {e}");
        let _ = out.flush();
        return None;
    }

    let meta = query_metadata(cargo, root);
    if !pins.check(root, env, "cargo metadata", out) {
        return None;
    }
    let meta = match meta {
        Ok(m) => m,
        Err(e) => {
            let _ = writeln!(out, "error: {e}");
            let _ = out.flush();
            return None;
        }
    };

    if let Err(e) = verify_target_flags(&meta, root) {
        let _ = writeln!(out, "error: {e}");
        let _ = out.flush();
        return None;
    }
    Some((parsed, meta))
}

/// Builds the test binaries with `cargo test --no-run --message-format=json-render-diagnostics`,
/// verifies them against `cargo metadata`, optionally partitions them by
/// `opts.shard`, runs the collected executables concurrently, writes
/// `<target>/slip-ci-times.json` (and `opts.record_durations` if set), and
/// runs doc tests via `cargo test --doc` (shard 1 only when sharded).
#[allow(clippy::too_many_arguments)]
fn run_test_step(
    step_name: &str,
    opts: &Options,
    root: &Path,
    cargo: &OsStr,
    selected_packages: &[&str],
    env: &StepEnv,
    pins: &Pins,
    out: &mut dyn Write,
) -> StepOutcome {
    let pkg_args: Vec<&str> = selected_packages.iter().flat_map(|c| ["-p", c]).collect();
    let Some((parsed, meta)) = build_and_describe(root, cargo, &pkg_args, env, pins, out) else {
        return StepOutcome::failed();
    };

    let target_dir = meta
        .target_directory
        .clone()
        .or_else(|| env.cargo_target_dir.clone())
        .unwrap_or_else(|| root.join("target"));
    let times_path = target_dir.join(test_runner::TIMES_FILE);

    let mut specs = test_runner::build_specs(&parsed, &meta, cargo, root, &PAIR_TEST_VARS);
    for spec in &mut specs {
        spec.env.extend(TERM_ENV.iter().map(|&(k, v)| (k.into(), v.into())));
    }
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

    let (pool, max_parallel, limit) = match resolve_step_runtime(env) {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(out, "error: {e}");
            let _ = out.flush();
            return StepOutcome::failed();
        }
    };
    // The runner and the shard table were pinned before the build.
    let runner = pins.runner.as_deref();
    let shard_cfg = &pins.shards;
    mark_uncounted_harnesses(&mut specs, &meta, root);

    let prepared = prepare_step_specs(opts, shard_cfg, &mut specs, &prev_times, runner);
    if !pins.check(root, env, "listing the tests of split binaries", out) {
        return StepOutcome::failed();
    }
    let runnable_specs = match prepared {
        Ok(specs) => specs,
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
        shard_cfg,
        &runnable_specs,
        &expected_targets.expected,
        &pool,
        max_parallel,
        limit,
        runner,
        env,
        out,
    );
    if !pins.check(root, env, &format!("the {step_name} binaries"), out) {
        return StepOutcome::failed();
    }

    let doc_ok = if opts.shard.is_none_or(|s| s.index == 1) {
        let doc_args = [&["test", "--doc"][..], &pkg_args].concat();
        let ok = cargo_ok(cargo, root, &doc_args, out);
        if !pins.check(root, env, "cargo test --doc", out) {
            return StepOutcome::failed();
        }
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
    let verify_res = if opts.shard.is_none() {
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
        .filter(|r| opts.shard.is_none() || shard_cfg.split_parts(&r.timing_key) <= 1)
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

/// The variables a build script's `cargo:rustc-env` must not set: cargo
/// gives them to the test binary the gate runs, and they would change
/// what the gate's own settings mean there (a test's skip guard reads
/// `SLIP_CI`; a nested cargo reads `RUSTFLAGS` and the cargo settings).
const GATE_ENV: &[&str] = &[
    crate::tools::CI,
    crate::tools::REQUIRE_ALL,
    "SLIP_BLESS",
    "MAKEFLAGS",
    "CARGO_MAKEFLAGS",
    "MFLAGS",
    "PATH",
    "HOME",
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_ENCODED_RUSTDOCFLAGS",
    "RUSTC",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTDOC",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "RUSTUP_TOOLCHAIN",
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
];

/// Refuses a build script's `cargo:rustc-env` of a [`GATE_ENV`] variable,
/// or of any `CARGO_TARGET_*`, `CARGO_BUILD_*`, `CARGO_PROFILE_*`,
/// `CARGO_TERM_*`, `SLIP_DIGEST_*` or `SLIP_TEST_*` one (`docs/ci.md`).
fn refuse_gate_env(parsed: &test_runner::ParsedBuild) -> Result<(), String> {
    let prefixes = [
        "CARGO_TARGET_",
        "CARGO_BUILD_",
        "CARGO_PROFILE_",
        "CARGO_TERM_",
        "SLIP_DIGEST_",
        "SLIP_TEST_",
    ];
    let mut bad = Vec::new();
    for (package, vars) in &parsed.build_env {
        for (name, _) in vars {
            let upper = name.to_ascii_uppercase();
            if GATE_ENV.contains(&upper.as_str()) || prefixes.iter().any(|p| upper.starts_with(p)) {
                bad.push(format!("`{name}` ({package})"));
            }
        }
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "a build script sets a variable of the gate's own with `cargo:rustc-env`: {}",
            bad.join(", ")
        ))
    }
}

/// Refuses a workspace member target that `cargo metadata` says `cargo
/// test` leaves out (`test` or, for a library, `doctest` false, or any
/// `required-features`) unless it is on `TEST_TARGET_ALLOW`: cargo's own
/// reading of the manifest, whatever TOML form wrote it (the
/// `test-targets` lint reads the text and fails closed on forms it does
/// not read).
fn verify_target_flags(meta: &WorkspaceMeta, root: &Path) -> Result<(), String> {
    let mut bad = Vec::new();
    for pkg in meta.packages.values() {
        let manifest = pkg.manifest_path.strip_prefix(root).unwrap_or(&pkg.manifest_path);
        let manifest = manifest.to_string_lossy();
        let allowed = |name: &str, key: &str| {
            lint::TEST_TARGET_ALLOW
                .iter()
                .any(|(m, n, k)| *m == manifest && *n == name && *k == key)
        };
        for t in &pkg.targets {
            // Examples and benches are not tested by default.
            let tested_kind = t.kind.iter().any(|k| {
                matches!(
                    k.as_str(),
                    "lib"
                        | "rlib"
                        | "dylib"
                        | "cdylib"
                        | "staticlib"
                        | "proc-macro"
                        | "bin"
                        | "test"
                )
            });
            let lib = t.kind.iter().any(|k| matches!(k.as_str(), "lib" | "rlib" | "proc-macro"));
            if tested_kind && !t.test && !allowed(&t.name, "test") {
                bad.push(format!("{manifest}: `{}` has `test = false`", t.name));
            }
            if lib && !t.doctest && !allowed(&t.name, "doctest") {
                bad.push(format!("{manifest}: `{}` has `doctest = false`", t.name));
            }
            if !t.required_features.is_empty() && !allowed(&t.name, "required-features") {
                bad.push(format!(
                    "{manifest}: `{}` has `required-features = {:?}`",
                    t.name, t.required_features
                ));
            }
        }
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "cargo metadata: target(s) that `cargo test` leaves out, not on TEST_TARGET_ALLOW in \
             xtask/src/lint/crates.rs: {}",
            bad.join("; ")
        ))
    }
}

/// Every test binary is counted against its `--list` (`docs/ci.md`) but
/// the `harness = false` targets on `TEST_TARGET_ALLOW`, whose `main` is
/// not libtest's; the `test-targets` lint refuses any other.
fn mark_uncounted_harnesses(
    specs: &mut [test_runner::BinarySpec],
    meta: &WorkspaceMeta,
    root: &Path,
) {
    for spec in specs {
        let Some(key) = &spec.target_key else { continue };
        let Some(pkg) = meta.packages.get(&key.package_id) else { continue };
        let manifest = pkg.manifest_path.strip_prefix(root).unwrap_or(&pkg.manifest_path);
        let manifest = manifest.to_string_lossy();
        let exempt = lint::TEST_TARGET_ALLOW
            .iter()
            .any(|(path, name, what)| *what == "harness" && *path == manifest && *name == key.name);
        if exempt {
            spec.expected_tests = test_runner::ExpectedTests::Uncounted;
        }
    }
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

/// The terminal settings of cargo every child of the gate runs with
/// (WP-213 fix round 4, WD1): the text of cargo's output (its status lines,
/// rustc's and rustdoc's diagnostics, which cargo asks for in its own
/// colour) must not depend on the shell or the job that started the gate.
/// The workflow sets `CARGO_TERM_COLOR: always`, which a local shell does
/// not, so a check of `Compiling tiny` that passes locally failed on
/// Actions. Set on the gate's cargo calls, on the `xtask` it runs again,
/// and on every test binary (a test that runs cargo reads the same text
/// locally and on Actions); a build script's `cargo:rustc-env` of a
/// `CARGO_TERM_*` variable is refused ([`refuse_gate_env`]).
pub const TERM_ENV: [(&str, &str); 5] = [
    ("CARGO_TERM_COLOR", "never"),
    ("CARGO_TERM_QUIET", "false"),
    ("CARGO_TERM_VERBOSE", "false"),
    ("CARGO_TERM_PROGRESS_WHEN", "never"),
    ("CARGO_TERM_HYPERLINKS", "false"),
];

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
    cmd.envs(TERM_ENV);
    cmd
}

/// Runs `xtask <args>` with [`StepEnv::xtask`] (this process's executable)
/// in `root`, pointed at `root` (`CARGO_MANIFEST_DIR`, which
/// [`crate::repo_root`] reads).
fn xtask_run(
    env: &StepEnv,
    root: &Path,
    args: &[&str],
    children: Children,
    out: &mut dyn Write,
) -> bool {
    let Some((program, lead)) = env.xtask.split_first() else {
        let _ = writeln!(out, "cannot run `xtask {}`: no xtask executable", args.join(" "));
        return false;
    };
    let mut cmd = cargo_command(program, root, &[]);
    cmd.args(lead).args(args).env("CARGO_MANIFEST_DIR", root.join("xtask"));
    let shown: Vec<String> = lead
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .chain(args.iter().map(|a| (*a).to_owned()))
        .collect();
    let what = format!("{} {}", program.to_string_lossy(), shown.join(" "));
    match children {
        Children::Live => command_ok(&cmd, &what, out),
        Children::Capture => command_captured(&cmd, &what, out),
    }
}

/// Runs `cmd` with the child's stdout and stderr captured together (one
/// pipe, so their order is kept) and written to `out` when it ends.
fn command_captured(cmd: &Command, what: &str, out: &mut dyn Write) -> bool {
    command_piped(cmd, what, false, out)
}

/// Runs `cmd` with its stdout and stderr on one pipe (so their order is
/// kept) whose bytes go to `out`: as they come when `live`, else when the
/// child ends. The child inherits nothing: what it prints reaches only
/// `out`, never this process's own standard output, which a test binary
/// shares with the gate that runs it.
fn command_piped(cmd: &Command, what: &str, live: bool, out: &mut dyn Write) -> bool {
    let _ = out.flush();
    let pipe = std::io::pipe().and_then(|(r, w)| {
        let w2 = w.try_clone()?;
        Ok((r, w, w2))
    });
    let (mut reader, w_out, w_err) = match pipe {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(out, "cannot run `{what}`: cannot create a pipe: {e}");
            return false;
        }
    };
    let io = Io { stdin: Stdio::null(), stdout: Stdio::from(w_out), stderr: Stdio::from(w_err) };
    let mut child = match Child::spawn(cmd, io, &Limits::default()) {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(out, "cannot run `{what}`: {e}");
            return false;
        }
    };
    let mut captured = Vec::new();
    let mut buf = [0u8; 8192];
    let read = loop {
        match reader.read(&mut buf) {
            Ok(0) => break Ok(()),
            Ok(n) if live => {
                let _ = out.write_all(&buf[..n]);
                let _ = out.flush();
                captured.clear();
                captured.push(buf[n - 1]);
            }
            Ok(n) => captured.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => break Err(e),
        }
    };
    let status = child.wait();
    if !live {
        let _ = out.write_all(&captured);
    }
    if !captured.is_empty() && !captured.ends_with(b"\n") {
        let _ = writeln!(out);
    }
    if let Err(e) = read {
        let _ = writeln!(out, "error reading the output of `{what}`: {e}");
        return false;
    }
    match status {
        Ok(status) => status.success(),
        Err(e) => {
            let _ = writeln!(out, "cannot wait for `{what}`: {e}");
            false
        }
    }
}

fn cargo_ok(cargo: &OsStr, root: &Path, args: &[&str], out: &mut dyn Write) -> bool {
    let what = format!("{} {}", cargo.to_string_lossy(), args.join(" "));
    command_ok(&cargo_command(cargo, root, args), &what, out)
}

/// Runs `cmd` with its output streamed to `out` as it comes
/// ([`command_piped`]); `what` names it in messages.
fn command_ok(cmd: &Command, what: &str, out: &mut dyn Write) -> bool {
    command_piped(cmd, what, true, out)
}

/// Runs `cargo` through [`slip_exec::process::Child`] with its stderr
/// streamed to `out` (so compiler progress and rendered diagnostics show as
/// they come) and captures stdout, returning `Some(stdout)` only on exit status 0 with valid
/// UTF-8 and no pipe-read error.
fn cargo_stdout(cargo: &OsStr, root: &Path, args: &[&str], out: &mut dyn Write) -> Option<String> {
    let _ = out.flush();
    let cmd = cargo_command(cargo, root, args);
    let io = Io { stdin: Stdio::null(), stdout: Stdio::piped(), stderr: Stdio::piped() };
    let mut child = match Child::spawn(&cmd, io, &Limits::default()) {
        Ok(c) => c,
        Err(e) => {
            let _ =
                writeln!(out, "cannot run `{} {}`: {e}", cargo.to_string_lossy(), args.join(" "));
            return None;
        }
    };
    // Standard output is read whole on a thread; standard error (compiler
    // progress, diagnostics) goes to `out` as it comes, never to this
    // process's own output, which a test binary shares with its gate.
    let stdout = child.take_stdout();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let err = stdout.and_then(|mut s| s.read_to_end(&mut buf).err());
        (buf, err)
    });
    if let Some(mut stderr) = child.take_stderr() {
        let mut chunk = [0u8; 8192];
        loop {
            match stderr.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let _ = out.write_all(&chunk[..n]);
                    let _ = out.flush();
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    }
    let (buf, read_err) = match reader.join() {
        Ok(r) => r,
        Err(_) => (Vec::new(), Some(std::io::Error::other("the reader thread panicked"))),
    };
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
