//! A test that cannot run for want of an installed tool (`spec/harness.md`
//! §1 principle 3): the one rule, and the one probe.
//!
//! A missing tool (clang 19, libc++ 19, a C++26 compiler, `patch`, `git`,
//! `python3`, `df`) is a visible skip, `SKIP <test>: <reason>` on standard
//! error, unless `SLIP_REQUIRE_ALL=1` or `SLIP_CI=1` is set; then it fails
//! the test (`<test>: required by <VAR>=1 but cannot run: <reason>`).
//! Capabilities of the file system and the corpora are not tools: their
//! rule is `SLIP_REQUIRE_ALL` alone, and they do not come here.
//!
//! One file: xtask's module `tools` (the transform runner's clang
//! oracle) and, by `#[path]`, a module of the tests of every crate that
//! needs a tool, so that the rule is the same in each and is a gate file
//! (`xtask/`). The `tool-guards` lint (§3) refuses the ad-hoc forms
//! outside it: the variables' names, reading them, `which`, a
//! `--version` probe tested in place.

use std::ffi::OsString;
use std::process::{Command, Stdio};

/// Hosted CI's switch (`docs/ci.md`): a missing tool the jobs install
/// fails the test.
pub const CI: &str = "SLIP_CI";

/// A release candidate's switch: every skip for a missing capability is an
/// error.
pub const REQUIRE_ALL: &str = "SLIP_REQUIRE_ALL";

/// The process's environment, as the rule reads it.
pub fn process_env(var: &str) -> Option<OsString> {
    std::env::var_os(var)
}

/// Whether `var` is set to `1` in `env`.
pub fn on_in(env: &dyn Fn(&str) -> Option<OsString>, var: &str) -> bool {
    env(var).is_some_and(|v| v == "1")
}

/// Whether `var` is set to `1` in the process's environment.
pub fn on(var: &str) -> bool {
    on_in(&process_env, var)
}

/// The variable of `env` that makes a missing tool a failure:
/// `SLIP_REQUIRE_ALL`, else `SLIP_CI`, when set to `1`; `None` when a
/// missing tool is a skip.
pub fn required_by(env: &dyn Fn(&str) -> Option<OsString>) -> Option<&'static str> {
    [REQUIRE_ALL, CI].into_iter().find(|var| on_in(env, var))
}

/// [`required_by`] of the process's environment.
pub fn required() -> Option<&'static str> {
    required_by(&process_env)
}

/// The rule: `Ok(<the skip line>)` when `test` may skip for `reason`,
/// `Err(<the failure>)` when `env` requires the tool.
pub fn missing_in(
    env: &dyn Fn(&str) -> Option<OsString>,
    test: &str,
    reason: &str,
) -> Result<String, String> {
    match required_by(env) {
        Some(var) => Err(format!("{test}: required by {var}=1 but cannot run: {reason}")),
        None => Ok(format!("SKIP {test}: {reason}")),
    }
}

/// `test` (or a part of it) cannot run for `reason`, a missing tool:
/// prints the skip line, or panics when the environment requires the tool.
/// The caller then skips what needs the tool.
pub fn missing(test: &str, reason: &str) {
    match missing_in(&process_env, test, reason) {
        Ok(line) => eprintln!("{line}"),
        Err(failure) => panic!("{failure}"),
    }
}

/// Whether `program --version` runs and exits 0 (looked up on `PATH`, or
/// a path).
pub fn installed(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Whether `program` is installed; if not, [`missing`] (`no <program>`)
/// and `false`.
pub fn require(test: &str, program: &str) -> bool {
    if installed(program) {
        return true;
    }
    missing(test, &format!("no {program}"));
    false
}
