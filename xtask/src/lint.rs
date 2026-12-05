//! `cargo xtask lint` (`spec/harness.md` §3): every lint over the files of
//! one repository root, each violation reported as
//! `<path>[:<line>]: <lint>: <message>`.
//!
//! Lints run in the order of the table in §3; within a lint, violations are
//! ordered by path and line. The exit status is 0 if there is none, 1 if
//! there is any or the files cannot be listed, 2 for a usage error.

pub(crate) mod api_tests;
mod crates;
mod doc_links;
mod local_paths;
pub(crate) mod manifest;
pub mod metered;
mod real_path;
mod retired_causes;
mod rust_tokens;
mod specs;
mod swallowed_result;
mod wp_files;

pub use crates::KILN_LINKING;
pub use local_paths::local_paths;

use crate::repo::Repo;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

/// The lint names, in the order they run (§3).
pub const LINTS: &[&str] = &[
    "kiln-boundary",
    "forbid-unsafe",
    "dependencies",
    "spec-index",
    "spec-shape",
    "landed",
    "wp",
    "local-paths",
    "doc-links",
    "api-tests",
    "real-path",
    "swallowed-result",
    "metered",
    "retired-causes",
];

/// One violation of one lint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The file, relative to the repository root, `/`-separated.
    pub path: String,
    /// The 1-based line, when the violation is on one.
    pub line: Option<usize>,
    /// The lint's name, one of [`LINTS`].
    pub lint: &'static str,
    pub message: String,
}

impl Violation {
    pub fn new(
        path: impl Into<String>,
        at: Option<usize>,
        lint: &'static str,
        message: impl Into<String>,
    ) -> Violation {
        Violation { path: path.into(), line: at, lint, message: message.into() }
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}:{line}: {}: {}", self.path, self.lint, self.message),
            None => write!(f, "{}: {}: {}", self.path, self.lint, self.message),
        }
    }
}

/// Every violation of every lint in the repository at `root`; `Err` if its
/// files cannot be listed.
pub fn run(root: &Path) -> Result<Vec<Violation>, String> {
    Ok(check(&Repo::open(root)?))
}

/// [`run`], plus the part of `metered` that asks cargo and reads the
/// environment (§3.2, clauses 6 to 8), with `$CARGO` (else `cargo`) and
/// this process's environment: what `cargo xtask lint` runs.
pub fn run_gate(root: &Path) -> Result<Vec<Violation>, String> {
    let env: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    run_gate_with(root, &metered::own_cargo(), &env)
}

/// [`run_gate`] with the cargo `cargo` and the environment `env`: what the
/// gate's `lint` step runs, with its cargo and the gate environment (§2).
pub fn run_gate_with(
    root: &Path,
    cargo: &OsStr,
    env: &[(OsString, OsString)],
) -> Result<Vec<Violation>, String> {
    Ok(check_all(&Repo::open(root)?, Some((cargo, env))))
}

/// Every violation of every lint in `repo`, from its text alone.
pub fn check(repo: &Repo) -> Vec<Violation> {
    check_all(repo, None)
}

fn check_all(repo: &Repo, gate: Option<(&OsStr, &[(OsString, OsString)])>) -> Vec<Violation> {
    let mut metered = metered::check(repo);
    if let Some((cargo, env)) = gate {
        metered.extend(metered::check_build(repo, cargo, env));
    }
    let groups = [
        crates::kiln_boundary(repo),
        crates::forbid_unsafe(repo),
        crates::dependencies(repo),
        specs::spec_index(repo),
        specs::spec_shape(repo),
        specs::landed(repo),
        wp_files::wp(repo),
        local_paths::check(repo),
        doc_links::check(repo),
        api_tests::check(repo),
        real_path::check(repo),
        swallowed_result::check(repo),
        metered,
        retired_causes::check(repo),
    ];
    let mut all = Vec::new();
    for mut group in groups {
        group.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
        all.extend(group);
    }
    all
}

/// `cargo xtask lint`: prints every violation to stdout, one per line.
pub fn main(root: &Path, args: &[String]) -> ExitCode {
    main_to(root, args, &mut std::io::stdout().lock())
}

/// [`main`], printing the violations to `out` (a test reads them).
pub fn main_to(root: &Path, args: &[String], out: &mut dyn Write) -> ExitCode {
    if let Some(arg) = args.first() {
        eprintln!("xtask lint: unexpected argument `{arg}`\nusage: cargo xtask lint");
        return ExitCode::from(2);
    }
    match run_gate(root) {
        Ok(violations) if violations.is_empty() => ExitCode::SUCCESS,
        Ok(violations) => {
            for v in &violations {
                let _ = writeln!(out, "{v}");
            }
            eprintln!("xtask lint: {} violation(s)", violations.len());
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("xtask lint: {e}");
            ExitCode::from(1)
        }
    }
}

/// The lines of `text` outside fenced code blocks, each with its 1-based
/// number.
pub(crate) fn prose_lines(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut fence: Option<&str> = None;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_start();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
            continue;
        }
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = Some(&t[..3]);
            continue;
        }
        out.push((i + 1, line));
    }
    out
}
