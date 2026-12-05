//! The one constructor of a clang oracle process in a test crate
//! (`spec/harness.md` §2 "Oracle identity", §6.4; Design 257r D1, WP-283).
//!
//! A test that asks clang 19 for a verdict (a syntax check, a preprocessed
//! text, a linked program) builds the process with [`command`] or [`link`]:
//! the environment is cleared (only `TMPDIR` is set, to the test's own
//! temporary directory unless the caller sets it again), `--no-default-config`
//! comes first so no configuration file is read, `-fno-crash-diagnostics`
//! keeps reproducers out of that directory, and the program is an absolute
//! path. The gate's `test` and `kiln` steps identify the `clang++-19` that
//! [`clangxx`] finds on `PATH` with Kiln's selected LLVM before any test
//! binary runs. The `oracle-spawn` lint (`spec/harness.md` §3) holds every
//! test crate to these constructors.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The first file named `name` in an absolute directory of `path`.
#[allow(dead_code, reason = "not every test binary searches its own names")]
pub fn find_on(path: Option<&OsStr>, name: &str) -> Option<PathBuf> {
    std::env::split_paths(path?)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// The first of `names` found on the test's `PATH` (see [`find_on`]).
#[allow(dead_code, reason = "not every test binary searches its own names")]
pub fn find(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH");
    names.iter().find_map(|n| find_on(path.as_deref(), n))
}

/// `clang++-19` on the test's `PATH`, the oracle the gate identified; panics
/// if there is none (a gate prerequisite, `cargo xtask ci` preflight).
#[allow(dead_code, reason = "not every test binary uses the default oracle")]
pub fn clangxx() -> PathBuf {
    find(&["clang++-19"]).unwrap_or_else(|| {
        panic!("`clang++-19` is required on PATH (checked by `cargo xtask ci` preflight)")
    })
}

/// A D1 oracle process for `clang` (made absolute against the current
/// directory): empty environment but `TMPDIR` (the test's temporary
/// directory), `--no-default-config` first, then `-fno-crash-diagnostics`.
/// The caller adds its arguments, directory and its own `TMPDIR` if any.
#[allow(dead_code, reason = "not every test binary compiles without linking")]
pub fn command(clang: &Path) -> Command {
    let program = std::path::absolute(clang).unwrap_or_else(|_| clang.to_path_buf());
    let mut cmd = Command::new(program);
    cmd.env_clear()
        .env("TMPDIR", std::env::temp_dir())
        .arg("--no-default-config")
        .arg("-fno-crash-diagnostics");
    cmd
}

/// [`command`] without `--no-default-config`: only for a test whose subject
/// is clang's own reading of configuration files (a premise such as "clang
/// reads `<dir>/clang++.cfg` under `--config-user-dir=<dir>`"), never for a
/// verdict a test relies on.
#[allow(dead_code, reason = "only the configuration-file premises use it")]
pub fn command_reading_config(clang: &Path) -> Command {
    let program = std::path::absolute(clang).unwrap_or_else(|_| clang.to_path_buf());
    let mut cmd = Command::new(program);
    cmd.env_clear().env("TMPDIR", std::env::temp_dir()).arg("-fno-crash-diagnostics");
    cmd
}

/// [`command`] for a compile that links: also `-fuse-ld=lld`, the linker
/// clang finds in its own installation, since the environment has no
/// `PATH` in which to find `ld`.
#[allow(dead_code, reason = "not every test binary links")]
pub fn link(clang: &Path) -> Command {
    let mut cmd = command(clang);
    cmd.arg("-fuse-ld=lld");
    cmd
}
