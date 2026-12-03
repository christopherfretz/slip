//! `xtask ci-env-exec`: the target runner of `ci`'s entry probe
//! (`spec/harness.md` §2, `spec/landed/harness/WP-256.md`). It is not a
//! process the gate starts but the runner cargo starts for the probe, so
//! it keeps the environment it was given instead of building the gate
//! environment ([`crate::test_runner::command_with_env`]).

use crate::ci::CI_ENV_EXEC;
use std::ffi::OsString;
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
