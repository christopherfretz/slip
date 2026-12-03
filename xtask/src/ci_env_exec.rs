//! Hidden target-runner helpers for `cargo xtask ci` (`spec/harness.md` §2):
//! - `xtask ci-env-exec`: pass-through target runner for `ci`'s entry probe
//!   (`spec/landed/harness/WP-256.md`), keeping the environment Cargo gave it.
//! - `xtask ci-run-test`: postpone-only wrapper for the `test` and `kiln`
//!   steps (`docs/design/notes/258r-test-step-from-cargo.md` §4). It restores
//!   the gate's rewritten variables, requests plain mode on a relative runner
//!   path, postpones invocations matching exactly one executable from `E` into
//!   a verbatim record, and `exec`s every other invocation in place.

use crate::ci::{CI_ENV_EXEC, CI_RUN_TEST, CI_TEST_PLAN_ENV};
use crate::test_runner::{
    CapturedInvocation, command_with_env, os_to_bytes, read_test_plan, write_capture_record_atomic,
    write_plan_fallback,
};
use std::ffi::{OsStr, OsString};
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

/// Hidden `xtask ci-run-test <arg>…` (Design 258r §4):
/// 1. Reads `$SLIP_CI_TEST_PLAN` and its `executables` and `restore` files
///    (missing or unreadable: exit 2).
/// 2. Restores the environment: removes `SLIP_CI_TEST_PLAN` and restores every
///    `(name, value)` pair from `restore`.
/// 3. If `<arg 1>` contains `/` and does not start with `/`, writes `fallback`
///    (`"relative runner path"`) and exits 3.
/// 4. If exactly one `<arg>` is byte-equal to an entry of `executables`,
///    writes a verbatim record (`argv`, `cwd`, restored `env`) via temporary
///    file + rename and exits 0 (write error: exit 1).
/// 5. Otherwise `exec`s `<arg 1>` with `<arg 2…>` in the restored environment
///    (failed `exec`: exit 127).
pub fn run_test_main(args: &[OsString]) -> ExitCode {
    let Some((program, rest)) = args.split_first() else {
        eprintln!("xtask {CI_RUN_TEST}: missing program");
        return ExitCode::from(2);
    };
    let Some(plan_env) = std::env::var_os(CI_TEST_PLAN_ENV).filter(|v| !v.is_empty()) else {
        eprintln!("xtask {CI_RUN_TEST}: {CI_TEST_PLAN_ENV} is not set");
        return ExitCode::from(2);
    };
    let plan_dir = Path::new(&plan_env);
    let plan = match read_test_plan(plan_dir) {
        Ok(plan) => plan,
        Err(e) => {
            eprintln!("xtask {CI_RUN_TEST}: {e}");
            return ExitCode::from(2);
        }
    };
    let executables = plan.executables;
    let restore = plan.restore;
    let records_dir = plan.records_dir;

    // Step 2: restore environment (remove plan var, restore every rewritten var).
    let plan_key = OsStr::new(CI_TEST_PLAN_ENV);
    let mut restored_env: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(k, _)| {
            k.as_os_str() != plan_key
                && !restore.iter().any(|(rk, _)| rk.as_os_str() == k.as_os_str())
        })
        .collect();
    for (k, v) in restore {
        restored_env.push((k, v));
    }

    // Step 3: relative runner program (contains `/` and does not start with `/`)
    // asks the gate to fall back to plain mode instead of resolving paths.
    let prog_bytes = os_to_bytes(program);
    if prog_bytes.contains(&b'/') && !prog_bytes.starts_with(b"/") {
        if let Err(e) = write_plan_fallback(plan_dir, "relative runner path") {
            eprintln!("xtask {CI_RUN_TEST}: {e}");
            return ExitCode::from(1);
        }
        return ExitCode::from(3);
    }

    // Step 4: postpone if and only if exactly one argument is byte-equal to an
    // executable reported by A0 (`cargo test --no-run`).
    let mut match_count = 0usize;
    for arg in args {
        let ab = os_to_bytes(arg);
        if executables.iter().any(|e| e.as_slice() == ab.as_slice()) {
            match_count += 1;
        }
    }
    if match_count == 1 {
        let cwd = match std::env::current_dir() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("xtask {CI_RUN_TEST}: cannot read current directory: {e}");
                return ExitCode::from(1);
            }
        };
        let inv = CapturedInvocation {
            executable: PathBuf::from(program),
            args: rest.to_vec(),
            cwd,
            env: restored_env,
        };
        if let Err(e) = write_capture_record_atomic(&records_dir, &inv) {
            eprintln!("xtask {CI_RUN_TEST}: {e}");
            return ExitCode::from(1);
        }
        return ExitCode::SUCCESS;
    }

    // Step 5: in-place `exec` in the restored environment.
    let mut cmd = command_with_env(program, &restored_env);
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
    eprintln!("xtask {CI_RUN_TEST}: cannot run {}: {err}", program.to_string_lossy());
    ExitCode::from(127)
}
