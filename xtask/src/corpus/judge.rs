//! The identity of the corpus judges' clang (`corpus rename --accept` and
//! `corpus migrate`; `spec/harness.md` §2 "Oracle identity", Design 257r D3,
//! WP-278 FU-2, WP-283): one rule for both judges.
//!
//! - Only the drivers some judged unit uses are resolved and identified (an
//!   unused driver absent from `PATH` decides nothing; WP-283 FU-3).
//! - Kiln is asked once (`slip toolchain --json`, with `PATH` set to the one
//!   the drivers were looked up in; N-A), and each distinct driver must be
//!   the same real file as Kiln's `clangxx`.
//! - Before a unit's verdict, its driver, run with the unit's own arguments
//!   and `-###` through [`crate::transform::oracles::clang_command`], must
//!   report as `InstalledDir:` the directory of `realpath(kiln.clangxx)`, so a
//!   `-no-canonical-prefixes` in the unit's flags cannot make a correctly
//!   identified driver read another installation (FU-1).

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::transform::run::{Bounded, run_bounded};

/// The judges' drivers, identified with Kiln's selected `clang++`.
#[derive(Debug, Clone)]
pub struct Identified {
    /// The `InstalledDir:` each run must report.
    installed_dir: PathBuf,
    context: String,
}

/// Resolves each driver name in `names` (with [`crate::corpus::find_tool`] on
/// `path`, then [`crate::transform::resolve_clang_path`] against `cwd`) once,
/// in the order given; the map holds only the names given.
pub fn resolve_drivers<'a>(
    names: impl IntoIterator<Item = &'a str>,
    cwd: &Path,
    path: Option<&OsStr>,
) -> Result<BTreeMap<&'a str, PathBuf>, String> {
    let mut out = BTreeMap::new();
    for name in names {
        if out.contains_key(name) {
            continue;
        }
        let raw = crate::corpus::find_tool(name, path)?;
        out.insert(name, crate::transform::resolve_clang_path(&raw, cwd, path));
    }
    Ok(out)
}

/// Queries Kiln's toolchain (`slip toolchain --json` with `PATH` set to
/// `path`) and requires every driver in `drivers` to be the same real file as
/// its `clangxx` (each checked: a wrapper on any one refuses).
pub fn identify(
    slip: &Path,
    drivers: &[&Path],
    path: Option<&OsStr>,
    context: &str,
) -> Result<Identified, String> {
    let tc = crate::ci::query_kiln_toolchain(slip, path).map_err(|e| format!("{context}: {e}"))?;
    let kiln_clangxx = tc.clangxx.as_deref().ok_or_else(|| {
        format!(
            "{context}: Kiln's selected toolchain (`slip toolchain --json`) reports no \
             `clangxx` binary (no LLVM installation); cannot verify the clang judge's identity"
        )
    })?;
    for &driver in drivers {
        let desc = driver.display().to_string();
        crate::ci::verify_clang_identity(driver, kiln_clangxx, &desc, context)?;
    }
    let installed_dir = crate::ci::kiln_installed_dir(kiln_clangxx, context)?;
    Ok(Identified { installed_dir, context: context.to_owned() })
}

impl Identified {
    /// Runs `driver args -###` (D1, in `dir`, `TMPDIR` `tmp`, bounded by
    /// `timeout`) and requires it to exit 0 and report the identified
    /// `InstalledDir:`; `unit` names the unit in the refusal.
    pub fn check_unit(
        &self,
        driver: &Path,
        args: &[&OsStr],
        dir: &Path,
        tmp: &Path,
        timeout: Duration,
        unit: &str,
    ) -> Result<(), String> {
        let context = &self.context;
        let mut all: Vec<&OsStr> = args.to_vec();
        all.push(OsStr::new("-###"));
        let cmd = crate::transform::oracles::clang_command(driver, &all, dir, tmp, None);
        let desc = driver.display().to_string();
        let flags = format!("the arguments of {unit}");
        match run_bounded(cmd, timeout) {
            Ok(f) if f.status.success() => {
                let stderr = String::from_utf8_lossy(&f.stderr);
                let reported = crate::ci::parse_clang_installed_dir(&stderr);
                crate::ci::verify_installed_dir(
                    reported.as_deref(),
                    &self.installed_dir,
                    &desc,
                    &flags,
                    context,
                )
            }
            Ok(f) => Err(format!(
                "{context}: clang oracle ({desc}) run with {flags} and `-###` failed ({}): {}",
                f.status,
                String::from_utf8_lossy(&f.stderr)
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("")
            )),
            Err(Bounded::TimedOut { .. }) => Err(format!(
                "{context}: clang oracle ({desc}) run with {flags} and `-###` timed out after {}s",
                timeout.as_secs()
            )),
            // As each judge reports its own runs' spawn failures.
            Err(Bounded::Spawn(e)) => Err(format!("cannot run {desc}: {e}")),
        }
    }
}
