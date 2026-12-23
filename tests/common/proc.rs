//! Constructors for non-oracle test processes.

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use super::oracle::image::Program;
use super::oracle::refuse_oracle_program;

/// Start an ordinary test process with the test's environment.
#[allow(clippy::disallowed_methods, reason = "ordinary test process constructor")]
pub fn program(program: impl AsRef<OsStr>) -> Command {
    let program = program.as_ref();
    refuse_oracle_program(program);
    Command::new(program)
}

/// Start a non-oracle tool named on PATH.
#[allow(dead_code, reason = "test binaries do not all launch named tools")]
pub fn tool(name: &str) -> Command {
    program(name)
}

/// Start a program the oracle linked, with only TMPDIR, and those the GCCs
/// of the host linked from the same image.
#[allow(dead_code, reason = "test binaries do not all run linked programs")]
pub fn built(exe: &Path) -> Program {
    let exe = std::path::absolute(exe)
        .unwrap_or_else(|err| panic!("resolve linked program {}: {err}", exe.display()));
    let mut command = program(&exe);
    // test-scratch: tool allocates: exe: the linked program handles its own temporary names.
    command.env_clear().env("TMPDIR", std::env::temp_dir());
    Program::new(exe, command)
}
