//! Review probe (WP-524): `Child::spawn` copies a `Command` through
//! `get_envs()`, which cannot see `env_clear()`. The PR routes the corpus
//! build conductors (`BuildEnv::command`, which calls `env_clear()`) through
//! `Child::spawn`, so they now inherit the caller's whole environment.

#![cfg(target_os = "linux")]

use std::io::Read as _;
use std::process::{Command, Stdio};

use slip_exec::process::{Child, Io, Limits};

fn env_of(spawn_command: bool) -> String {
    let mut cmd = Command::new("/usr/bin/env");
    cmd.env_clear().env("ZZ_ONLY", "1");
    let io = || Io { stdin: Stdio::null(), stdout: Stdio::piped(), stderr: Stdio::null() };
    let mut child = if spawn_command {
        Child::spawn_command(&mut cmd, io(), &Limits::default()).unwrap()
    } else {
        Child::spawn(&cmd, io(), &Limits::default()).unwrap()
    };
    let mut text = String::new();
    child.take_stdout().unwrap().read_to_string(&mut text).unwrap();
    assert!(child.wait().unwrap().success());
    text
}

#[test]
fn zz_review_wp524_spawn_keeps_env_clear() {
    let text = env_of(false);
    // Only a count is printed: the inherited environment may hold secrets.
    assert!(
        text == "ZZ_ONLY=1\n",
        "Child::spawn dropped env_clear(): the child saw {} variables, expected only ZZ_ONLY",
        text.lines().count()
    );
}

#[test]
fn zz_review_wp524_spawn_command_keeps_env_clear() {
    let text = env_of(true);
    assert!(text == "ZZ_ONLY=1\n", "spawn_command: {} variables", text.lines().count());
}
