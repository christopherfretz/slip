//! Hidden target-runner helpers for `cargo xtask ci` (`spec/harness.md` §2):
//! - `xtask ci-env-exec`: pass-through target runner for `ci`'s entry probe
//!   (`spec/landed/harness/WP-256.md`), keeping the environment Cargo gave it.
//! - `xtask ci-run-test`: the wrapper of the `test` and `kiln` steps
//!   (`docs/design/notes/258r2-test-step-accounting.md` §4.2). It sends the
//!   invocation cargo gave it to the gate's session ([`crate::ci_session`])
//!   and does what the gate answers; it decides nothing itself.

use crate::ci::{CI_ENV_EXEC, CI_RUN_TEST, CI_TEST_PLAN_ENV};
use crate::ci_session::{Reply, encode_request};
use crate::test_runner::{CapturedInvocation, bytes_to_os, command_with_env, os_to_bytes};
use std::ffi::{OsStr, OsString};
use std::io::{Read as _, Write as _};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::Duration;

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

/// How long the wrapper waits for the gate, writing and reading.
const WRAPPER_TIMEOUT: Duration = Duration::from_mins(5);

/// The longest reply the wrapper reads (the gate's restore list is a few
/// variables).
const MAX_REPLY: u64 = 16 << 20;

/// Hidden `xtask ci-run-test <arg>…` (note §4.2):
/// 1. reads `SLIP_CI_TEST_PLAN` and splits it at the last `:` into the
///    socket path and the token (missing or malformed: exit 2);
/// 2. connects and sends one request ([`encode_request`]: the token, then
///    cargo's argv, the current directory and the whole environment), then
///    shuts down its write half (any error: exit 2);
/// 3. reads the reply to end of file: exactly `P`, exit 0; `R` with a
///    well-formed restore list, removes `SLIP_CI_TEST_PLAN`, sets each
///    listed variable back and `exec`s `<arg 1>` with `<arg 2…>` (a failed
///    `exec`: 127); `F`, exit 3; anything else, an empty reply or a
///    timeout, exit 2.
///
/// It reads no file, holds no list of executables and no restore values,
/// and cannot exit 0 without the gate's `P`.
pub fn run_test_main(args: &[OsString]) -> ExitCode {
    let reply = match ask_gate(args) {
        Ok(reply) => reply,
        Err(e) => {
            eprintln!("xtask {CI_RUN_TEST}: {e}");
            return ExitCode::from(2);
        }
    };
    match reply {
        Some(Reply::Pass) => ExitCode::SUCCESS,
        Some(Reply::Fail) => ExitCode::from(3),
        Some(Reply::Restore(restore)) => exec_in_place(args, &restore),
        None => {
            eprintln!("xtask {CI_RUN_TEST}: a malformed reply from the gate");
            ExitCode::from(2)
        }
    }
}

/// Steps 1 and 2 and the reading of step 3: the reply, `None` when it is
/// none of the three.
fn ask_gate(args: &[OsString]) -> Result<Option<Reply>, String> {
    let Some((program, rest)) = args.split_first() else {
        return Err("missing program".to_owned());
    };
    let plan = std::env::var_os(CI_TEST_PLAN_ENV)
        .ok_or_else(|| format!("{CI_TEST_PLAN_ENV} is not set"))?;
    let plan = os_to_bytes(&plan);
    let colon = plan
        .iter()
        .rposition(|&b| b == b':')
        .ok_or_else(|| format!("{CI_TEST_PLAN_ENV} is not `<socket>:<token>`"))?;
    let (socket, token) = (&plan[..colon], &plan[colon + 1..]);
    if socket.is_empty() || token.is_empty() {
        return Err(format!("{CI_TEST_PLAN_ENV} is not `<socket>:<token>`"));
    }
    let cwd =
        std::env::current_dir().map_err(|e| format!("cannot read the current directory: {e}"))?;
    let invocation = CapturedInvocation {
        executable: PathBuf::from(program),
        args: rest.to_vec(),
        cwd,
        env: std::env::vars_os().collect(),
    };
    let request = encode_request(token, &invocation)?;
    let socket = PathBuf::from(bytes_to_os(socket.to_vec()));
    let talk = || -> std::io::Result<Vec<u8>> {
        let mut stream = UnixStream::connect(&socket)?;
        stream.set_read_timeout(Some(WRAPPER_TIMEOUT))?;
        stream.set_write_timeout(Some(WRAPPER_TIMEOUT))?;
        stream.write_all(&request)?;
        stream.shutdown(Shutdown::Write)?;
        let mut reply = Vec::new();
        (&stream).take(MAX_REPLY).read_to_end(&mut reply)?;
        Ok(reply)
    };
    let reply =
        talk().map_err(|e| format!("cannot reach the gate at `{}`: {e}", socket.display()))?;
    Ok(Reply::parse(&reply))
}

/// The `R` arm: `<arg 1>` with `<arg 2…>` in this environment with
/// `SLIP_CI_TEST_PLAN` removed and every variable of `restore` set back.
fn exec_in_place(args: &[OsString], restore: &[(OsString, OsString)]) -> ExitCode {
    let Some((program, rest)) = args.split_first() else {
        return ExitCode::from(2);
    };
    let plan_key = OsStr::new(CI_TEST_PLAN_ENV);
    let mut env: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(k, _)| k != plan_key && !restore.iter().any(|(rk, _)| rk == k))
        .collect();
    env.extend(restore.iter().cloned());
    let mut cmd = command_with_env(program, &env);
    cmd.args(rest);
    let err = {
        use std::os::unix::process::CommandExt as _;
        cmd.exec()
    };
    eprintln!("xtask {CI_RUN_TEST}: cannot run {}: {err}", program.to_string_lossy());
    ExitCode::from(127)
}
