//! `spec/harness.md` §6: an interrupted `cargo xtask transform` stops the
//! `slip`s it started and gives every jobserver token back. The fifo is made
//! by the test; the host's own pool is never opened.
#![cfg(target_os = "linux")]

mod common;

use std::io::Write as _;
use std::os::unix::process::ExitStatusExt as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_mins(1);

/// Kills the run if the test fails while it is alive.
struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < DEADLINE, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn interrupted_transform_returns_its_tokens() {
    let f = common::Fixture::empty("transform-stop");
    let fifo = f.path("pool");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let mut holder = std::fs::OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
    holder.write_all(b"++").unwrap();
    let running = f.path("running");
    std::fs::create_dir(&running).unwrap();
    // A `slip` that never ends: each one runs on a token.
    let slip = f.path("slip");
    common::make_script(
        &slip,
        &format!(": > '{}'/$$\nwhile :; do sleep 0.1; done\n", running.display()),
    );
    let mut run = Running(
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["transform", "--no-clang", "-j", "3", "--slip"])
            .arg(&slip)
            .env("MAKEFLAGS", format!("--jobserver-auth=fifo:{}", fifo.display()))
            .env("SLIP_TEST_ROOT", f.path("work"))
            .env_remove("CARGO_MAKEFLAGS")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let started = || std::fs::read_dir(&running).unwrap().count();
    wait_for("three tests to run", || started() == 3);
    assert_eq!(slip_exec::jobserver::status(&fifo).unwrap(), 0, "two of them hold the pool");
    let pid = run.0.id().to_string();
    assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
    let mut status = None;
    wait_for("the run to end", || {
        status = run.0.try_wait().unwrap();
        status.is_some()
    });
    assert_eq!(status.unwrap().signal(), Some(15), "{status:?}");
    assert_eq!(slip_exec::jobserver::status(&fifo).unwrap(), 2, "both tokens are back");
    for pid in std::fs::read_dir(&running).unwrap() {
        let pid = pid.unwrap().file_name().into_string().unwrap();
        wait_for("the `slip`s to be gone", || {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
            !stat.contains("(slip)") || stat.contains(") Z ")
        });
    }
}
