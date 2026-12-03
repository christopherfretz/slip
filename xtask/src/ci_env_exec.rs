//! Hidden target-runner helpers for `cargo xtask ci` (`spec/harness.md` §2):
//! - `xtask ci-env-exec`: pass-through target runner for `ci`'s entry probe
//!   (`spec/landed/harness/WP-256.md`), keeping the environment Cargo gave it.
//! - `xtask ci-capture-test`: capture target runner for the `test` and `kiln`
//!   steps (`docs/wp/WP-258.md` Ruling A), recording the exact `(argv, cwd,
//!   env)` Cargo passes to each test binary and exiting 0 without executing it.

use crate::ci::{CI_CAPTURE_DIR_ENV, CI_CAPTURE_TEST, CI_ENV_EXEC};
use crate::test_runner::{CapturedInvocation, write_capture_record};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Hidden `xtask ci-env-exec <program> [<arg>…]` (WP-256 N-a): replaces this
/// process with `<program>` and its arguments, every one passed unchanged
/// and none interpreted, in this process's environment. It is the entry
/// probe's target runner ([`crate::ci::ci_env_passthrough_runner`]). Status 2 without
/// a program, 127 when the program cannot be started.
pub fn main(args: &[OsString]) -> ExitCode {
    let Some((program, rest)) = args.split_first() else {
        eprintln!("xtask {CI_ENV_EXEC}: missing program");
        return ExitCode::from(2);
    };
    let mut cmd = Command::new(program);
    cmd.args(rest);
    #[cfg(unix)]
    let err = {
        use std::os::unix::process::CommandExt as _;
        cmd.exec()
    };
    #[cfg(not(unix))]
    let err = match cmd.status() {
        Ok(s) => return ExitCode::from(u8::try_from(s.code().unwrap_or(1)).unwrap_or(1)),
        Err(e) => e,
    };
    eprintln!("xtask {CI_ENV_EXEC}: cannot run {}: {err}", program.to_string_lossy());
    ExitCode::from(127)
}

/// Hidden `xtask ci-capture-test <program> [<arg>…]` (WP-258 Ruling A):
/// records Cargo's exact `(executable, args, cwd, env)` into a uniquely named
/// record file under `$SLIP_CI_CAPTURE_DIR` and exits 0 without running
/// `<program>`. Status 2 on missing dir or program, 1 on capture I/O error.
pub fn capture_main(args: &[OsString]) -> ExitCode {
    let Some((program, rest)) = args.split_first() else {
        eprintln!("xtask {CI_CAPTURE_TEST}: missing program");
        return ExitCode::from(2);
    };
    let Some(dir) = std::env::var_os(CI_CAPTURE_DIR_ENV).filter(|v| !v.is_empty()) else {
        eprintln!("xtask {CI_CAPTURE_TEST}: {CI_CAPTURE_DIR_ENV} is not set");
        return ExitCode::from(2);
    };
    let cwd = match std::env::current_dir() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("xtask {CI_CAPTURE_TEST}: cannot read current directory: {e}");
            return ExitCode::from(1);
        }
    };
    let inv = CapturedInvocation {
        executable: PathBuf::from(program),
        args: rest.to_vec(),
        cwd,
        env: std::env::vars_os().collect(),
    };
    if let Err(e) = write_capture_record(Path::new(&dir), &inv) {
        eprintln!("xtask {CI_CAPTURE_TEST}: {e}");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
