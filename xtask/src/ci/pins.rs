//! The gate's run-time inputs, pinned before the first cargo call on the
//! code under test and checked after every cargo call and every batch of
//! test binaries (`docs/ci.md`, *Inputs pinned before the build*;
//! `docs/wp/WP-213.md` fix round 2, WB3).
//!
//! A build script, a proc-macro or a test is code under test, and it can
//! write files. What it must not change is what the gate decides with:
//!
//! - the test runner, resolved once here and passed explicitly to every
//!   test binary the gate runs; cargo, resolved to an absolute path that
//!   every later call runs; and the files of cargo, of rustc (as `rustc
//!   -vV` finds it), of the runner's program and of the gate's own
//!   executable (path and identity: a build script that puts a program of
//!   the same name earlier on `PATH`, or rewrites one, is seen; fix round
//!   3, N-C1; fix round 4, SF-D1);
//! - `xtask/ci-shards.toml`, read once here;
//! - every file cargo and rustup read their settings from: `.cargo/config`
//!   and `.cargo/config.toml`, `rust-toolchain` and `rust-toolchain.toml`
//!   in the root and in each directory above it, `config` and
//!   `config.toml` in `CARGO_HOME`, `settings.toml` in `RUSTUP_HOME`, and
//!   clippy's and rustfmt's files (`clippy.toml`, `.clippy.toml`,
//!   `rustfmt.toml`, `.rustfmt.toml`) in each directory above the root and
//!   in `$XDG_CONFIG_HOME/rustfmt/` (their content, or that they are
//!   absent);
//! - in a git checkout, git's own settings that decide what `git status`
//!   reports: the values of [`GIT_STATUS_KEYS`] in every scope (a filter
//!   driver, `core.fsmonitor`, …; other keys, such as a branch's upstream,
//!   may change), and the attributes files `info/attributes` and
//!   `$XDG_CONFIG_HOME/git/attributes` (content, or absence);
//! - the gate files ([`super::GATE_FILES`]): in a git checkout, `git status
//!   --porcelain --ignored=matching --untracked-files=all` over them (the
//!   `**/` names where the tools read them, [`git_specs`]), with the
//!   content of each path it lists; the index's entries over them (`git
//!   ls-files -v -s`, flags included) with the content of each; and `HEAD`
//!   and `refs/replace` (a build script that commits a gate file, or marks
//!   one skip-worktree and rewrites it, leaves `git status` clean; fix
//!   round 3, SF-C1); elsewhere, every gate file's content.
//!
//! Under `SLIP_CI=1` the gate refuses to start when a cargo config exists
//! outside the repository's own `.cargo/`, a clippy or rustfmt config
//! above the root, or the gate files are not clean.
//! Elsewhere (a local worktree is nested in the main checkout, whose
//! `.cargo/config.toml` is a parent's config) such a config is named in a
//! note and pinned like the rest.
//!
//! A change found by [`Pins::check`] fails the step that made the call,
//! and every later check and step of the run fails too: the gate cannot
//! say what the rest of the run would have meant.

use super::{GATE_FILES, Options, StepEnv, git_stdout, is_gate_file};
use crate::test_runner::{self, ShardConfig};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The inputs the gate pinned at its start; see the module documentation.
#[derive(Debug)]
pub struct Pins {
    /// The test runner, `[program, args…]`, if one is configured.
    pub runner: Option<Vec<OsString>>,
    /// The cargo every later call runs: the one given, resolved to an
    /// absolute path (a bare name on `PATH`).
    pub cargo: OsString,
    /// The programs the gate runs, by what names them: cargo, rustc (as
    /// `rustc -vV` finds it), the runner's program and the gate's own
    /// executable, each with its resolved path and the file's identity
    /// there.
    programs: Vec<Program>,
    /// The toolchain's sysroot ([`sysroot`]), resolved once: its programs
    /// are among [`Self::programs`].
    sysroot: Option<PathBuf>,
    /// `xtask/ci-shards.toml`, read when the run is sharded (else empty).
    pub shards: ShardConfig,
    configs: Contents,
    /// Git's attributes files ([`git_attributes`]), in a git checkout.
    git_files: Contents,
    /// `git config --get-regexp` of [`GIT_STATUS_KEYS`], in a git checkout.
    git_keys: String,
    gate: GateSnapshot,
    /// The pathspecs the gate files are read through in a git checkout.
    specs: Option<Vec<String>>,
    /// The `--record-durations` file, relative to the root: the gate's own
    /// output, never compared.
    own_output: Option<String>,
    tripped: AtomicBool,
}

/// A program the gate runs, pinned (WP-213 fix round 3, N-C1): a build
/// script that puts an executable of the same name in an earlier `PATH`
/// directory, or rewrites the file, changes what a later lookup or spawn
/// runs though no settings file changed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Program {
    /// `cargo`, `rustc`, `the runner`, …
    role: String,
    /// Where it resolved (`None`: nowhere) and that file's identity.
    at: Option<(OsString, FileId)>,
}

/// A file's identity: device, size, and modification and change times (a
/// rewrite, or a rename onto the path, gives the file there a new change
/// time, which a process cannot set back); elsewhere than Unix, size and
/// modification time. Not the inode number: a FUSE mount (this host's
/// virtiofs workspace) numbers a file when it is looked up and again after
/// the kernel forgets it, so an unchanged file that sat unused through a
/// long build came back with another number.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileId(Vec<i128>);

fn file_id(path: &Path) -> Option<FileId> {
    let meta = std::fs::metadata(path).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        Some(FileId(vec![
            i128::from(meta.dev()),
            i128::from(meta.size()),
            i128::from(meta.mtime()),
            i128::from(meta.mtime_nsec()),
            i128::from(meta.ctime()),
            i128::from(meta.ctime_nsec()),
        ]))
    }
    #[cfg(not(unix))]
    {
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(-1, |d| i128::try_from(d.as_nanos()).unwrap_or(-1));
        Some(FileId(vec![i128::from(meta.len()), modified]))
    }
}

/// The programs the gate runs, resolved now: `cargo` on this process's
/// `PATH` (it spawns cargo with that `PATH`), rustc as `rustc -vV` finds it
/// (`RUSTC`, else `rustc`, on the runner environment's `PATH`), the
/// runner's program as resolved, and the gate's own executable.
fn programs(
    root: &Path,
    cargo: &OsStr,
    env: &StepEnv,
    runner: Option<&[OsString]>,
    sysroot: Option<&Path>,
) -> Vec<Program> {
    let process_path = std::env::var_os("PATH");
    let at = |found: Option<OsString>| found.and_then(|p| file_id(Path::new(&p)).map(|id| (p, id)));
    let program =
        |role: &str, found: Option<OsString>| Program { role: role.to_owned(), at: at(found) };
    let mut out = vec![
        program("cargo", test_runner::resolve_executable(cargo, root, process_path.as_deref())),
        program("rustc", resolve_rustc(root, env)),
    ];
    if let Some(first) = runner.and_then(|r| r.first()) {
        out.push(program("the runner", Some(first.clone())));
    }
    // The toolchain's own programs, which the proxies (`cargo` and `rustc`
    // above, under rustup) run, and the `cargo clippy` and `cargo fmt`
    // subcommands as cargo finds them (`$CARGO_HOME/bin`, then `PATH`):
    // a test that rewrites `cargo-clippy` before the `kiln` step's clippy
    // makes that clippy say nothing (fix round 4, N-D4).
    if let Some(sysroot) = sysroot {
        for name in TOOLCHAIN_PROGRAMS {
            let path = sysroot.join("bin").join(name);
            out.push(program(&format!("the toolchain's {name}"), Some(path.into_os_string())));
        }
    }
    // git as the gate's git calls find it ([`super::git_program`]).
    out.push(program(
        "git",
        test_runner::resolve_executable(OsStr::new("git"), root, process_path.as_deref()),
    ));
    for name in ["cargo-clippy", "cargo-fmt"] {
        let in_home = env.cargo_home.as_ref().and_then(|h| {
            test_runner::resolve_executable(h.join("bin").join(name).as_os_str(), root, None)
        });
        let found = in_home.or_else(|| {
            test_runner::resolve_executable(OsStr::new(name), root, process_path.as_deref())
        });
        out.push(program(name, found));
    }
    // The gate's own executable ([`StepEnv::xtask`]), which the `transform`
    // and `clang-lint` steps run again: locally it is `target/debug/xtask`,
    // in the target directory the tests of an earlier step write to (fix
    // round 4, SF-D1).
    if let Some(own) = env.xtask.first() {
        out.push(program(
            "the gate's own executable",
            test_runner::resolve_executable(own, root, process_path.as_deref()),
        ));
    }
    out
}

/// The programs of the toolchain's `bin/` the gate's cargo calls run
/// (fix round 4, N-D4): cargo and rustc themselves (under rustup, the
/// proxies on `PATH` run these), rustdoc (doc tests), clippy's and
/// rustfmt's.
const TOOLCHAIN_PROGRAMS: [&str; 7] =
    ["cargo", "rustc", "rustdoc", "clippy-driver", "cargo-clippy", "rustfmt", "cargo-fmt"];

/// rustc as `rustc -vV` finds it: `RUSTC`, else `rustc`, on the runner
/// environment's `PATH`.
fn resolve_rustc(root: &Path, env: &StepEnv) -> Option<OsString> {
    let lookup = |name: &str| {
        env.runner_env.iter().rev().find(|(k, _)| k == OsStr::new(name)).map(|(_, v)| v.clone())
    };
    let rustc = lookup("RUSTC").filter(|v| !v.is_empty()).unwrap_or_else(|| "rustc".into());
    test_runner::resolve_executable(&rustc, root, lookup("PATH").as_deref())
}

/// The toolchain's sysroot, as `rustc --print sysroot` says in `root`
/// (under rustup, the toolchain `root`'s `rust-toolchain` files name, which
/// are pinned); `None` if there is no rustc or it does not say.
fn sysroot(root: &Path, env: &StepEnv) -> Option<PathBuf> {
    let rustc = resolve_rustc(root, env)?;
    let mut cmd = std::process::Command::new(rustc);
    cmd.args(["--print", "sysroot"]).current_dir(root).stdin(std::process::Stdio::null());
    if let Some((_, path)) = env.runner_env.iter().rev().find(|(k, _)| k == OsStr::new("PATH")) {
        cmd.env("PATH", path);
    }
    let out = cmd.output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let line = text.trim();
    (out.status.success() && !line.is_empty()).then(|| PathBuf::from(line))
}

/// The gate files' state.
#[derive(Debug, Clone, PartialEq, Eq)]
enum GateSnapshot {
    /// In a git checkout.
    Git {
        /// `git status --porcelain` lines over the gate files, each with the
        /// content of its path (`None`: absent or not a file).
        status: Vec<(String, Option<Vec<u8>>)>,
        /// The index's entries over the gate files (`git ls-files -v -s`:
        /// tag, mode, object, stage, path), each with the content of its
        /// path: a commit, `git add`, a skip-worktree or assume-unchanged
        /// flag, or a file rewritten under one, is seen here when `git
        /// status` would not see it (WP-213 fix round 3, SF-C1).
        index: Vec<(String, Option<Vec<u8>>)>,
        /// `HEAD`'s commit and `refs/replace`'s refs.
        refs: String,
    },
    /// Every gate file under the root, by relative path, with its content.
    Tree(BTreeMap<String, Vec<u8>>),
}

impl Pins {
    /// Resolves and records the inputs for a run of `opts` at `root`.
    /// Returns the pins and the notes to print, or why the gate cannot
    /// start.
    pub fn take(
        opts: &Options,
        root: &Path,
        cargo: &OsStr,
        env: &StepEnv,
    ) -> Result<(Self, Vec<String>), String> {
        let own_output = opts.record_durations.as_ref().map(|p| {
            let p = p.strip_prefix(root).unwrap_or(p);
            p.to_string_lossy().trim_start_matches("./").to_owned()
        });
        let configs = read_configs(&config_candidates(root, env))?;
        let own_dir = root.join(".cargo");
        let outside: Vec<&Path> = configs
            .iter()
            .filter(|(path, content)| {
                content.is_some() && is_cargo_config(path) && path.parent() != Some(&own_dir)
            })
            .map(|(path, _)| path.as_path())
            .collect();
        let lint_above: Vec<&Path> = configs
            .iter()
            .filter(|(path, content)| content.is_some() && is_lint_config(path))
            .map(|(path, _)| path.as_path())
            .collect();
        let mut notes = Vec::new();
        if !lint_above.is_empty() {
            let list: Vec<String> = lint_above.iter().map(|p| p.display().to_string()).collect();
            if env.slip_ci {
                return Err(format!(
                    "SLIP_CI=1 and clippy or rustfmt would read a config outside the repository: {}",
                    list.join(", ")
                ));
            }
            notes.push(format!(
                "ci: note: clippy or rustfmt config outside the repository (refused under \
                 SLIP_CI=1; pinned here): {}",
                list.join(", ")
            ));
        }
        if !outside.is_empty() {
            let list: Vec<String> = outside.iter().map(|p| p.display().to_string()).collect();
            if env.slip_ci {
                return Err(format!(
                    "SLIP_CI=1 and cargo would read a config outside the repository's `.cargo/`: {}",
                    list.join(", ")
                ));
            }
            notes.push(format!(
                "ci: note: cargo config outside the repository's `.cargo/` (refused under \
                 SLIP_CI=1; pinned here): {}",
                list.join(", ")
            ));
        }
        let runner = test_runner::resolve_runner(root, env.cargo_home.as_deref(), &env.runner_env)?;
        let sysroot = sysroot(root, env);
        let programs = programs(root, cargo, env, runner.as_deref(), sysroot.as_deref());
        // A cargo that is not there is run as given, and its step fails
        // (spec/harness.md §2); that it is still not there is pinned.
        let cargo_at =
            programs[0].at.as_ref().map_or_else(|| cargo.to_os_string(), |(p, _)| p.clone());
        let shards = if opts.shard.is_some() {
            ShardConfig::load(&root.join(test_runner::SHARDS_CONFIG_FILE))?
        } else {
            ShardConfig::default()
        };
        let specs = git_specs(root)?;
        let (git_files, git_keys) = if specs.is_some() {
            (
                read_configs(&git_attributes(root, env.config_home.as_deref())?)?,
                git_status_keys(root)?,
            )
        } else {
            (Vec::new(), String::new())
        };
        let gate = gate_snapshot(root, own_output.as_deref(), specs.as_deref())?;
        if env.slip_ci
            && let GateSnapshot::Git { status: lines, .. } = &gate
            && !lines.is_empty()
        {
            let list: Vec<&str> = lines.iter().map(|(l, _)| l.as_str()).collect();
            return Err(format!("SLIP_CI=1 and the gate files are not clean: {}", list.join("; ")));
        }
        let pins = Self {
            runner,
            cargo: cargo_at,
            programs,
            sysroot,
            shards,
            configs,
            git_files,
            git_keys,
            gate,
            specs,
            own_output,
            tripped: AtomicBool::new(false),
        };
        Ok((pins, notes))
    }

    /// Whether an earlier check found a change.
    pub fn tripped(&self) -> bool {
        self.tripped.load(Ordering::Acquire)
    }

    /// Checks the pinned inputs against the disk after `what` (a cargo
    /// call or a batch of test binaries); writes each difference to `out`
    /// and returns `false` if there is one, or if an earlier check found
    /// one.
    pub fn check(&self, root: &Path, env: &StepEnv, what: &str, out: &mut dyn Write) -> bool {
        if self.tripped() {
            let _ = writeln!(
                out,
                "error: the gate's inputs changed earlier in this run; nothing after that counts"
            );
            let _ = out.flush();
            return false;
        }
        let mut problems = Vec::new();
        let paths: Vec<PathBuf> = self.configs.iter().map(|(p, _)| p.clone()).collect();
        let mut candidates = config_candidates(root, env);
        candidates.retain(|c| !paths.contains(c));
        let pinned = self.configs.iter().chain(&self.git_files);
        let all: Vec<PathBuf> = pinned.clone().map(|(p, _)| p.clone()).collect();
        match read_configs(&all) {
            Ok(now) => {
                for ((path, before), (_, after)) in pinned.zip(&now) {
                    if before != after {
                        problems.push(format!(
                            "{} {}",
                            path.display(),
                            change(before.as_ref(), after.as_ref())
                        ));
                    }
                }
            }
            Err(e) => problems.push(e),
        }
        // A candidate the pin did not have (`CARGO_HOME` cannot move, but
        // be sure): present now is new.
        for path in candidates {
            if path.exists() {
                problems.push(format!("{} appeared", path.display()));
            }
        }
        // The runner as it resolves now, and every program's file.
        match test_runner::resolve_runner(root, env.cargo_home.as_deref(), &env.runner_env) {
            Ok(now) if now == self.runner => {}
            Ok(now) => problems.push(format!(
                "the test runner now resolves to {} (pinned: {})",
                show_runner(now.as_deref()),
                show_runner(self.runner.as_deref())
            )),
            Err(e) => problems.push(format!("the test runner no longer resolves: {e}")),
        }
        let now = programs(root, &self.cargo, env, self.runner.as_deref(), self.sysroot.as_deref());
        for (before, after) in self.programs.iter().zip(&now) {
            if before.at != after.at {
                let shown = |p: &Program| {
                    p.at.as_ref().map_or_else(
                        || "nothing".to_owned(),
                        |(path, _)| format!("`{}`", path.to_string_lossy()),
                    )
                };
                problems.push(
                    if before.at.as_ref().map(|a| &a.0) == after.at.as_ref().map(|a| &a.0) {
                        format!("{} {} changed", before.role, shown(before))
                    } else {
                        format!(
                            "{} now resolves to {} (pinned: {})",
                            before.role,
                            shown(after),
                            shown(before)
                        )
                    },
                );
            }
        }
        if self.specs.is_some() {
            match git_status_keys(root) {
                Ok(now) if now == self.git_keys => {}
                Ok(_) => problems.push("git's settings for `git status` changed".to_owned()),
                Err(e) => problems.push(e),
            }
        }
        match gate_snapshot(root, self.own_output.as_deref(), self.specs.as_deref()) {
            Ok(now) => problems.extend(gate_differences(&self.gate, &now)),
            Err(e) => problems.push(format!("cannot read the gate files: {e}")),
        }
        if problems.is_empty() {
            return true;
        }
        self.tripped.store(true, Ordering::Release);
        for p in &problems {
            let _ = writeln!(out, "error: {p} during {what}: a gate input changed");
        }
        let _ = out.flush();
        false
    }
}

fn show_runner(runner: Option<&[OsString]>) -> String {
    runner.map_or_else(
        || "no runner".to_owned(),
        |r| format!("`{}`", r.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ")),
    )
}

fn change(before: Option<&Vec<u8>>, after: Option<&Vec<u8>>) -> &'static str {
    match (before, after) {
        (None, Some(_)) => "appeared",
        (Some(_), None) => "was removed",
        _ => "changed",
    }
}

/// Whether `path` is a cargo config file (`.cargo/config[.toml]` or
/// `CARGO_HOME`'s), as opposed to a toolchain or rustup file.
fn is_cargo_config(path: &Path) -> bool {
    matches!(path.file_name().and_then(|n| n.to_str()), Some("config" | "config.toml"))
}

/// The names clippy and rustfmt read their configuration from.
const LINT_CONFIGS: [&str; 4] = ["clippy.toml", ".clippy.toml", "rustfmt.toml", ".rustfmt.toml"];

/// Whether `path` is one of [`LINT_CONFIGS`] (every one among the
/// candidates lies outside the root: those inside are gate files).
fn is_lint_config(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| LINT_CONFIGS.contains(&n))
}

/// Every file cargo or rustup would read settings from for a cargo call
/// in `root`, and every file clippy or rustfmt would read above it (each
/// directory above the root, and rustfmt's `$XDG_CONFIG_HOME/rustfmt/`;
/// those in the root and below are gate files; fix round 3, SF-C2),
/// present or not.
fn config_candidates(root: &Path, env: &StepEnv) -> Vec<PathBuf> {
    let mut out = test_runner::cargo_config_candidates(root, env.cargo_home.as_deref());
    let mut dir = Some(root);
    while let Some(d) = dir {
        out.push(d.join("rust-toolchain"));
        out.push(d.join("rust-toolchain.toml"));
        if d != root {
            out.extend(LINT_CONFIGS.iter().map(|n| d.join(n)));
        }
        dir = d.parent();
    }
    if let Some(home) = &env.rustup_home {
        out.push(home.join("settings.toml"));
    }
    if let Some(config) = &env.config_home {
        out.extend(LINT_CONFIGS.iter().map(|n| config.join("rustfmt").join(n)));
    }
    out.dedup();
    out
}

/// The git settings (canonical names, as `git config --get-regexp` reads
/// them) that change what `git status` reports for a file: filter drivers,
/// the file-system monitor, attributes and excludes files, line endings,
/// case and Unicode folding, includes (which can bring any of these in).
pub const GIT_STATUS_KEYS: &str = "^(filter\\.|include\\.|includeif\\.|status\\.|extensions\\.|core\\.(fsmonitor|fsmonitorhookversion|attributesfile|excludesfile|autocrlf|eol|safecrlf|ignorecase|precomposeunicode|untrackedcache|checkstat|trustctime|filemode|symlinks|worktree|bare|sparsecheckout|sparsecheckoutcone))";

/// `git config --show-origin --get-regexp` of [`GIT_STATUS_KEYS`] at
/// `root`, every scope (empty when none is set).
fn git_status_keys(root: &Path) -> Result<String, String> {
    let args =
        ["-c", "safe.directory=*", "config", "--show-origin", "--get-regexp", GIT_STATUS_KEYS];
    let out = std::process::Command::new(super::git_program())
        .args(args)
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("cannot run `git config`: {e}"))?;
    match out.status.code() {
        Some(0 | 1) => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        _ => Err(format!(
            "`git config --get-regexp` failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

/// The attributes files git reads besides the tree's `.gitattributes`:
/// the repository's `info/attributes` and `<config_home>/git/attributes`
/// (`$XDG_CONFIG_HOME`, [`StepEnv::config_home`]; `core.attributesFile` is
/// among [`GIT_STATUS_KEYS`]), present or not.
fn git_attributes(root: &Path, config_home: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    let listed = git_stdout(
        root,
        &[
            "-c",
            "safe.directory=*",
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "info/attributes",
        ],
    )?;
    let mut out: Vec<PathBuf> = listed.lines().map(PathBuf::from).collect();
    if let Some(x) = config_home {
        out.push(x.join("git/attributes"));
    }
    Ok(out)
}

/// Each settings file with its content (`None`: absent).
type Contents = Vec<(PathBuf, Option<Vec<u8>>)>;

fn read_configs(paths: &[PathBuf]) -> Result<Contents, String> {
    paths.iter().map(|p| Ok((p.clone(), read_if_file(p)?))).collect()
}

/// A file's content; `None` if nothing is there. A directory where a file
/// is looked for is refused (cargo would fail on it, and it is not a
/// state the pin can compare).
fn read_if_file(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// The pathspecs [`gate_snapshot`] reads in a git checkout (`None`
/// elsewhere): the gate's directories and root files, and each `**/` name
/// of [`GATE_FILES`] where the tools read it: in the root and in every
/// directory that holds a tracked `.rs` file or `Cargo.toml`, and the
/// directories between it and the root (rustfmt reads its configuration
/// beside each file it formats and above, clippy beside each manifest and
/// above). A full walk for those names, untracked and ignored files
/// included, takes tens of seconds on the development host's workspace
/// volume; this one, under a second.
fn git_specs(root: &Path) -> Result<Option<Vec<String>>, String> {
    if !root.join(".git").exists() {
        return Ok(None);
    }
    let listed = git_stdout(
        root,
        &["-c", "safe.directory=*", "ls-files", "-z", "--", "*.rs", "*Cargo.toml"],
    )?;
    let mut dirs: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    dirs.insert(String::new());
    for path in listed.split('\0').filter(|p| !p.is_empty()) {
        let mut rest = path;
        while let Some((dir, _)) = rest.rsplit_once('/') {
            dirs.insert(dir.to_owned());
            rest = dir;
        }
    }
    let mut specs: Vec<String> = GATE_FILES
        .iter()
        .filter(|p| !p.starts_with("**/"))
        .map(|p| format!(":(icase){}", p.trim_end_matches('/')))
        .collect();
    for dir in &dirs {
        for name in GATE_FILES.iter().filter_map(|p| p.strip_prefix("**/")) {
            let path = if dir.is_empty() { (*name).to_owned() } else { format!("{dir}/{name}") };
            specs.push(format!(":(icase,literal){path}"));
        }
    }
    Ok(Some(specs))
}

/// The gate files' state at `root` (read through `specs` in a git
/// checkout), leaving out `own_output`.
fn gate_snapshot(
    root: &Path,
    own_output: Option<&str>,
    specs: Option<&[String]>,
) -> Result<GateSnapshot, String> {
    let own = |rel: &str| own_output.is_some_and(|o| o == rel);
    if let Some(specs) = specs {
        let mut args = vec![
            "--no-optional-locks",
            "-c",
            "safe.directory=*",
            "status",
            "--porcelain=v1",
            "-z",
            "--ignored=matching",
            "--untracked-files=all",
            "--no-renames",
            "--ignore-submodules=all",
            "--",
        ];
        args.extend(specs.iter().map(String::as_str));
        let text = git_stdout(root, &args)?;
        let mut status = Vec::new();
        for entry in text.split('\0').filter(|e| !e.is_empty()) {
            let Some(path) = entry.get(3..) else {
                return Err(format!("unexpected `git status` entry `{entry}`"));
            };
            if own(path) || !is_gate_file(path) {
                continue;
            }
            let content = read_if_file(&root.join(path)).unwrap_or(None);
            status.push((entry.to_owned(), content));
        }
        let mut args = vec![
            "--no-optional-locks",
            "-c",
            "safe.directory=*",
            "ls-files",
            "-v",
            "-s",
            "-z",
            "--",
        ];
        args.extend(specs.iter().map(String::as_str));
        let text = git_stdout(root, &args)?;
        let mut index = Vec::new();
        for entry in text.split('\0').filter(|e| !e.is_empty()) {
            let Some((_, path)) = entry.split_once('\t') else {
                return Err(format!("unexpected `git ls-files` entry `{entry}`"));
            };
            if own(path) || !is_gate_file(path) {
                continue;
            }
            let content = read_if_file(&root.join(path)).unwrap_or(None);
            index.push((entry.to_owned(), content));
        }
        let git = |args: &[&str]| {
            let mut all = vec!["--no-optional-locks", "-c", "safe.directory=*"];
            all.extend(args);
            git_stdout(root, &all)
        };
        // An unborn `HEAD` (no commit yet) fails `rev-parse`; it is a state
        // too, and a commit made later differs from it.
        let head = git(&["rev-parse", "--verify", "-q", "HEAD"])
            .unwrap_or_else(|_| "HEAD: no commit\n".to_owned());
        let replace = git(&["for-each-ref", "refs/replace"])?;
        return Ok(GateSnapshot::Git { status, index, refs: format!("{head}{replace}") });
    }
    let mut files = BTreeMap::new();
    walk(root, root, &mut |rel, path| {
        if is_gate_file(rel) && !own(rel) {
            let bytes =
                std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            files.insert(rel.to_owned(), bytes);
        }
        Ok(())
    })?;
    Ok(GateSnapshot::Tree(files))
}

/// The pathspecs of [`GATE_FILES`], case-insensitive.
pub(super) fn gate_pathspecs() -> Vec<String> {
    GATE_FILES
        .iter()
        .map(|p| match p.strip_prefix("**/") {
            Some(name) => format!(":(glob,icase)**/{name}"),
            None => format!(":(icase){}", p.trim_end_matches('/')),
        })
        .collect()
}

fn walk(
    root: &Path,
    dir: &Path,
    f: &mut dyn FnMut(&str, &Path) -> Result<(), String>,
) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        paths.push(entry.map_err(|e| format!("cannot list {}: {e}", dir.display()))?.path());
    }
    paths.sort();
    for path in paths {
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
        let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().into_owned();
        if meta.is_dir() {
            walk(root, &path, f)?;
        } else if meta.is_file() || meta.file_type().is_symlink() {
            f(&rel, &path)?;
        }
    }
    Ok(())
}

fn gate_differences(before: &GateSnapshot, after: &GateSnapshot) -> Vec<String> {
    let mut out = Vec::new();
    match (before, after) {
        (
            GateSnapshot::Git { status: a, index: ia, refs: ra },
            GateSnapshot::Git { status: b, index: ib, refs: rb },
        ) => {
            if ra != rb {
                out.push("`HEAD` or `refs/replace` (git)".to_owned());
            }
            for (entry, content) in ib {
                match ia.iter().find(|(e, _)| e == entry) {
                    None => out.push(format!("gate file `{entry}` (git index)")),
                    Some((_, c)) if c != content => {
                        out.push(format!("gate file `{entry}` (content)"));
                    }
                    Some(_) => {}
                }
            }
            for (entry, _) in ia {
                if !ib.iter().any(|(e, _)| e == entry) {
                    out.push(format!("gate file `{entry}` (git index, now gone)"));
                }
            }
            for (line, content) in b {
                match a.iter().find(|(l, _)| l == line) {
                    None => out.push(format!("gate file `{line}` (git status)")),
                    Some((_, c)) if c != content => {
                        out.push(format!("gate file `{line}` (content)"));
                    }
                    Some(_) => {}
                }
            }
            for (line, _) in a {
                if !b.iter().any(|(l, _)| l == line) {
                    out.push(format!("gate file `{line}` (git status, now clean)"));
                }
            }
        }
        (GateSnapshot::Tree(a), GateSnapshot::Tree(b)) => {
            for (path, content) in b {
                match a.get(path) {
                    None => out.push(format!("gate file `{path}` appeared")),
                    Some(c) if c != content => out.push(format!("gate file `{path}` changed")),
                    Some(_) => {}
                }
            }
            for path in a.keys().filter(|p| !b.contains_key(*p)) {
                out.push(format!("gate file `{path}` was removed"));
            }
        }
        _ => out.push("the root's `.git` appeared or was removed".to_owned()),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The identity leaves the inode number out (fix round 4's local gate:
    /// the toolchain's `clippy-driver` and `cargo-clippy`, unchanged since
    /// they were installed, "changed" during the `kiln` step's build on the
    /// virtiofs workspace, whose inode numbers are given at lookup).
    #[cfg(unix)]
    #[test]
    fn file_identity_is_not_the_inode_number() {
        use std::os::unix::fs::MetadataExt as _;
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let meta = std::fs::metadata(&path).expect("xtask/Cargo.toml");
        let want = FileId(vec![
            i128::from(meta.dev()),
            i128::from(meta.size()),
            i128::from(meta.mtime()),
            i128::from(meta.mtime_nsec()),
            i128::from(meta.ctime()),
            i128::from(meta.ctime_nsec()),
        ]);
        assert_eq!(file_id(&path), Some(want));
    }
}
