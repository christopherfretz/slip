//! The identity of the corpus judges' clang (`corpus rename --accept`,
//! `corpus rename --build` and `corpus migrate`; `spec/harness.md` §2
//! "Oracle identity", Design 257r D3, WP-278 FU-2, WP-283): one rule for
//! every judge, and the gate's own check.
//!
//! - Only the drivers some judged unit uses are resolved and identified (an
//!   unused driver absent from `PATH` decides nothing; WP-283 FU-3); a build
//!   identifies both `CMake` drivers, since it compiles with both.
//! - Kiln is asked once (`slip toolchain --json`, with `PATH` set to the one
//!   the drivers were looked up in; N-A). Each distinct driver must first be
//!   the same real file as Kiln's `clangxx` (nothing else is ever run), then,
//!   probed as the gate probes `clang++-19` ([`crate::ci::probe_oracle`]),
//!   pass [`crate::ci::oracle_identity_failures`], the check every gate step
//!   runs: LLVM majors, `InstalledDir:` and the search lists (fix round 1,
//!   WA-1).
//! - Each verdict run adds [`VERBOSE`] and, before its verdict counts, must
//!   report as `InstalledDir:` the directory of `realpath(kiln.clangxx)`
//!   ([`Identified::check_run`]), so a `-no-canonical-prefixes` in the unit's
//!   flags cannot make an identified driver read another installation (FU-1).
//!   A `Configuration file:` line also refuses that run. Both checks use the
//!   report of the very process whose verdict is used.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The argument each judge's verdict run adds so the run reports its own
/// installation (`InstalledDir:`) on standard error.
pub const VERBOSE: &str = "-v";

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
/// its `clangxx` and then to pass [`crate::ci::oracle_identity_failures`]
/// when probed in a scratch directory under `work` (each driver checked: a
/// wrapper or another installation on any one refuses).
pub fn identify(
    slip: &Path,
    drivers: &[&Path],
    path: Option<&OsStr>,
    work: &Path,
    context: &str,
) -> Result<Identified, String> {
    identify_with_probe_cache(slip, drivers, path, work, context, None)
}

pub(crate) fn identify_with_probe_cache(
    slip: &Path,
    drivers: &[&Path],
    path: Option<&OsStr>,
    work: &Path,
    context: &str,
    probe_cache: Option<&crate::ci::ProbeCache>,
) -> Result<Identified, String> {
    let tc = crate::ci::query_kiln_toolchain(slip, path).map_err(|e| format!("{context}: {e}"))?;
    let kiln_clangxx = tc.clangxx.as_deref().ok_or_else(|| {
        format!(
            "{context}: Kiln's selected toolchain (`slip toolchain --json`) reports no \
             `clangxx` binary (no LLVM installation); cannot verify the clang judge's identity"
        )
    })?;
    std::fs::create_dir_all(work).map_err(|e| format!("cannot create {}: {e}", work.display()))?;
    for &driver in drivers {
        let desc = driver.display().to_string();
        // Before the driver runs at all: a program that is not Kiln's
        // `clang++` is never started.
        crate::ci::verify_clang_identity(driver, kiln_clangxx, &desc, context)?;
        let info = crate::ci::probe_oracle_with_cache(driver, &tc, work, probe_cache);
        let failures = crate::ci::oracle_identity_failures(context, &info);
        if !failures.is_empty() {
            return Err(failures.join("\n"));
        }
    }
    let installed_dir = crate::ci::kiln_installed_dir(kiln_clangxx, context)?;
    Ok(Identified { installed_dir, context: context.to_owned() })
}

impl Identified {
    /// Requires a verdict run of `driver` (with [`VERBOSE`]) on `unit` to
    /// report the identified `InstalledDir:` and no `Configuration file:`
    /// on `stderr`, whatever its exit status.
    pub fn check_run(&self, driver: &Path, stderr: &str, unit: &str) -> Result<(), String> {
        let desc = driver.display().to_string();
        let flags = format!("the arguments of {unit}");
        let reported = crate::ci::parse_clang_installed_dir(stderr);
        crate::ci::verify_installed_dir(
            reported.as_deref(),
            &self.installed_dir,
            &desc,
            &flags,
            &self.context,
        )?;
        crate::ci::verify_no_clang_config_files(
            &crate::ci::parse_clang_config_files(stderr),
            &desc,
            &flags,
            &self.context,
        )
    }
}

/// Whether `line` is part of what clang's `-v` reports before compiling
/// after its version banner (target, `InstalledDir:`, GCC and multilib
/// selection, the cc1 command line, the search lists).
fn verbose_report_line(line: &str) -> bool {
    const PREFIXES: [&str; 15] = [
        "Target: ",
        "Thread model: ",
        "InstalledDir: ",
        "Configuration file: ",
        "Found candidate GCC installation: ",
        "Selected GCC installation: ",
        "Candidate multilib: ",
        "Selected multilib: ",
        " (in-process)",
        " \"",
        "clang -cc1 version ",
        "ignoring nonexistent directory ",
        "ignoring duplicate directory ",
        "#include ",
        "End of search list.",
    ];
    PREFIXES.iter().any(|p| line.starts_with(p))
        || (line.starts_with(' ') && line.trim_start().starts_with('/'))
}

/// The diagnostics of a [`VERBOSE`] verdict run: its standard error after
/// clang's last `End of search list.` (where `-v`'s report ends and the
/// compile begins), or all of it when the run ended before that (a driver
/// error), without `-v`'s report lines.
fn diagnostics(stderr: &str) -> impl Iterator<Item = &str> {
    let lines: Vec<&str> = stderr.lines().collect();
    // The banner is the first line (`[vendor] clang version N…`).
    let banner = usize::from(lines.first().is_some_and(|l| l.contains("clang version ")));
    let start = lines.iter().rposition(|l| *l == "End of search list.").map_or(banner, |i| i + 1);
    lines.into_iter().skip(start).filter(|l| !verbose_report_line(l))
}

/// The line that says why a verdict run failed: clang's crash text, else the
/// first diagnostic with `error:`, else with `error`, else the first
/// diagnostic line; `-v`'s report (banner, cc1 command line, search lists)
/// is never it.
pub fn first_error_line(stderr: &str) -> String {
    let crash =
        stderr.lines().find(|l| crate::corpus::rename::CRASH_MARKERS.iter().any(|m| l.contains(m)));
    let diag: Vec<&str> = diagnostics(stderr).collect();
    crash
        .or_else(|| diag.iter().copied().find(|l| l.contains("error:")))
        .or_else(|| diag.iter().copied().find(|l| l.contains("error")))
        .or_else(|| diag.first().copied())
        .unwrap_or("")
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_error_line_skips_the_verbose_report() {
        let run = "Debian clang version 19.1.7 (3+b1)\n\
                   Target: aarch64-unknown-linux-gnu\n\
                   Thread model: posix\n\
                   InstalledDir: /usr/lib/llvm-19/bin\n\
                   Selected GCC installation: /usr/lib/gcc/aarch64-linux-gnu/14\n\
                   \x20(in-process)\n\
                   \x20\"/usr/lib/llvm-19/bin/clang\" -cc1 -v -main-file-name error_tu.cpp -x c++ error_tu.cpp\n\
                   clang -cc1 version 19.1.7 based upon LLVM 19.1.7\n\
                   ignoring nonexistent directory \"/include\"\n\
                   #include \"...\" search starts here:\n\
                   #include <...> search starts here:\n\
                   \x20/usr/include\n\
                   End of search list.\n\
                   error_tu.cpp:1:9: error: expected expression\n\
                   1 error generated.\n";
        assert_eq!(first_error_line(run), "error_tu.cpp:1:9: error: expected expression");
        // A driver error before the compile: no search list.
        let driver = "Debian clang version 19.1.7 (3+b1)\nTarget: x\nInstalledDir: /usr/lib/llvm-19/bin\n\
                      clang++-19: error: no such file or directory: 'error.cpp'\n";
        assert_eq!(
            first_error_line(driver),
            "clang++-19: error: no such file or directory: 'error.cpp'"
        );
        // No diagnostic at all: nothing from the report.
        assert_eq!(first_error_line("clang version 19\nInstalledDir: /a\n"), "");
        // Without the report, as before.
        assert_eq!(
            first_error_line("a.cpp:1:1: warning: w\na.cpp:2:1: error: e\n"),
            "a.cpp:2:1: error: e"
        );
        assert_eq!(
            first_error_line("x\nPLEASE submit a bug report to y\n"),
            "PLEASE submit a bug report to y"
        );
    }
}

/// GCC's version and installation, probed once for a resolved driver.
#[derive(Debug)]
pub(super) struct GccIdentity {
    pub(super) driver: PathBuf,
    pub(super) version: String,
    pub(super) installation: PathBuf,
}

impl GccIdentity {
    pub(super) fn probe(driver: &Path) -> Result<Self, String> {
        let driver = driver.canonicalize().map_err(|err| format!("{}: {err}", driver.display()))?;
        let query = |args: &[&str]| {
            let mut command = std::process::Command::new(&driver);
            command.env_clear().env("LC_ALL", "C").args(args);
            crate::transform::run::run_bounded(command, std::time::Duration::from_secs(10))
                .map_err(|err| format!("GCC identity query {} {args:?}: {err:?}", driver.display()))
        };
        let info = query(&["-dumpfullversion", "-dumpversion"])?;
        let version = String::from_utf8_lossy(&info.stdout).trim().to_owned();
        if !info.status.success() || version.is_empty() {
            return Err(format!("{} did not report its GCC version", driver.display()));
        }
        let search_dirs = query(&["-print-search-dirs"])?;
        let installation = String::from_utf8_lossy(&search_dirs.stdout)
            .lines()
            .find_map(|line| line.strip_prefix("install: "))
            .map(PathBuf::from)
            .filter(|dir| search_dirs.status.success() && dir.is_absolute())
            .ok_or_else(|| format!("{} did not report its GCC installation", driver.display()))?;
        Ok(Self { driver, version, installation })
    }

    pub(super) fn check_run(&self, stderr: &str) -> Result<(), String> {
        let driver = stderr
            .lines()
            .find_map(|line| line.strip_prefix("COLLECT_GCC="))
            .and_then(|path| Path::new(path).canonicalize().ok());
        let version = stderr
            .lines()
            .find_map(|line| line.strip_prefix("gcc version "))
            .and_then(|rest| rest.split_whitespace().next());
        if driver.as_deref() == Some(&self.driver) && version == Some(&self.version) {
            Ok(())
        } else {
            Err(format!(
                "GCC verdict has unexpected identity {driver:?} version {version:?}; expected {} {}",
                self.driver.display(),
                self.version
            ))
        }
    }
}
