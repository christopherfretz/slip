//! `spec/exec.md` §3.1, "Every byte goes back exactly once": a pool byte in
//! flight when the process ends. Each test runs this test binary again as a
//! probe on a private fifo. The probe stops one thread inside a window
//! ([`At`]), ends the process one way (`main` returning, a panic, a signal),
//! and the test counts the pool once the probe is gone. Nothing here depends
//! on a sleep: the stopped thread goes on when the end of the process waits
//! for it (it finds the state locked), and otherwise stays where it is, so a
//! byte that the end does not see is lost every time.
#![cfg(unix)]

#[path = "../../../../tests/common/oracle.rs"]
#[allow(dead_code, unused_imports)]
mod oracle;
#[path = "../../../../tests/common/proc.rs"]
#[allow(dead_code)]
mod proc;

use super::*;
use crate::signals::{self, Timing};
use crate::store::case_scratch::Scratch;
use std::os::unix::process::ExitStatusExt as _;
use std::process::{ExitCode, ExitStatus, Stdio};
use std::sync::TryLockError;

const PROBE: &str = "SLIP_EXEC_EXIT_PROBE";
const PROBE_DIR: &str = "SLIP_EXEC_EXIT_PROBE_DIR";
const HANG_BACKSTOP: Duration = Duration::from_mins(1);

// ----- the stage --------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The first thread at the window stops.
    Armed,
    Stopped,
    /// The stopped thread goes on.
    Going,
    /// It has dropped its token.
    Done,
}

#[derive(Debug, Clone, Copy)]
struct Stage {
    window: At,
    /// Once [`Pool::release_all`] is through, the stopped thread goes on and
    /// drops its token before the process ends (a byte written twice);
    /// otherwise it never moves again (a byte lost).
    late: bool,
    phase: Phase,
}

static STAGE: Mutex<Option<Stage>> = Mutex::new(None);
static MOVED: Condvar = Condvar::new();

fn stage() -> MutexGuard<'static, Option<Stage>> {
    STAGE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn arm(window: At, late: bool) {
    *stage() = Some(Stage { window, late, phase: Phase::Armed });
}

fn enter(mut s: MutexGuard<'static, Option<Stage>>, phase: Phase) {
    s.as_mut().unwrap().phase = phase;
    drop(s);
    MOVED.notify_all();
}

/// Waits until the stage is past `phase`.
fn wait_past(phase: Phase) {
    let mut s = stage();
    while s.unwrap().phase == phase {
        s = MOVED.wait(s).unwrap_or_else(PoisonError::into_inner);
    }
}

pub(super) fn at(point: At, sh: &Shared) {
    let s = stage();
    let Some(Stage { window, late, phase }) = *s else { return };
    if point == window && phase == Phase::Armed {
        enter(s, Phase::Stopped);
        wait_past(Phase::Stopped);
    } else if point == At::Release && phase == Phase::Stopped {
        // The end of the process waits for the stopped thread.
        if matches!(sh.state.try_lock(), Err(TryLockError::WouldBlock)) {
            enter(s, Phase::Going);
        }
    } else if point == At::Released && phase == Phase::Stopped && late {
        enter(s, Phase::Going);
        wait_past(Phase::Going);
    }
}

// ----- the probe --------------------------------------------------------------

/// The re-executed side: does nothing in a normal test run (no [`PROBE`]).
#[test]
fn probe() {
    let (Ok(case), Some(dir)) = (std::env::var(PROBE), std::env::var_os(PROBE_DIR)) else {
        return;
    };
    assert_eq!(std::env::var_os("MAKEFLAGS"), None, "a private pool only");
    let dir = PathBuf::from(dir);
    let (window, end) = case.split_once('/').unwrap();
    // The cleanup of the signal path is still running at the bound.
    let bound = Duration::from_secs(if end == "bound" { 1 } else { 600 });
    assert!(signals::install_with(Box::new(|| {}), Timing { bound, ..Timing::default() }));
    let pool = Pool::from_fifo(&dir.join("fifo")).unwrap();
    // Nothing of this goes out of scope: the probe ends inside `end_by`.
    let implicit = pool.acquire();
    assert_eq!(implicit.kind(), Kind::Implicit);
    let _other = (window != "waiting").then(|| pool.acquire());
    let other = pool.clone();
    let _request = match window {
        "drop" => {
            let token = pool.acquire();
            arm(At::Drop, false);
            std::thread::spawn(move || drop(token));
            None
        }
        "try-acquire" => {
            arm(At::TryRead, false);
            std::thread::spawn(move || std::mem::forget(other.try_acquire()));
            None
        }
        // The helper has a byte for a job nobody waits for any more.
        "deliver" | "deliver-late" => {
            arm(At::Deliver, window == "deliver-late");
            Some(pool.request(|token| {
                drop(token);
                enter(stage(), Phase::Done);
            }))
        }
        // The cleanup of the signal path stops with the list in its hands.
        "release" => {
            arm(At::ReleaseWrite, false);
            None
        }
        // No byte comes: the helper waits for one for ever.
        "waiting" => {
            let request = pool.request(|_| ());
            while !pool.helper_is_reading() {
                std::thread::yield_now();
            }
            Some(request)
        }
        _ => unreachable!("{case}"),
    };
    if !matches!(window, "release" | "waiting") {
        wait_past(Phase::Armed);
    }
    end_by(end, &dir);
}

fn end_by(end: &str, dir: &Path) -> ! {
    match end {
        // `main` returns: the C library's `exit` in both cases.
        "normal" => {
            let _ = signals::finish(ExitCode::SUCCESS);
            std::process::exit(0)
        }
        "panic" => {
            let _ = std::panic::catch_unwind(|| {
                let _tokens = ReleaseAtExit;
                panic!("a command panics");
            });
            std::process::exit(101)
        }
        "signal" | "bound" => {
            std::fs::write(dir.join("ready"), "").unwrap();
            while signals::interrupted().is_none() {
                std::thread::yield_now();
            }
            let _ = signals::finish(ExitCode::SUCCESS);
            unreachable!("`finish` does not return once interrupted")
        }
        _ => unreachable!("{end}"),
    }
}

// ----- the tests --------------------------------------------------------------

/// Kills the probe if the test fails while it runs.
struct Running(std::process::Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Runs the probe `window`/`end` on a pool of `tokens` and returns how it
/// ended and the tokens in the pool once it is gone.
fn run(window: &str, end: &str, tokens: usize) -> (ExitStatus, usize) {
    let dir = Scratch::in_temp(&format!("slip-exec-exit-{window}-{end}")).unwrap();
    let fifo = dir.join("fifo");
    assert!(proc::tool("mkfifo").arg(&fifo).status().unwrap().success(), "mkfifo");
    let mut holder = OpenOptions::new().read(true).write(true).open(&fifo).unwrap();
    holder.write_all(&vec![b'+'; tokens]).unwrap();
    let name = format!("{}::probe", module_path!().split_once("::").unwrap().1);
    let mut probe = Running(
        proc::program(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--nocapture", "--test-threads=1", "-q"])
            .env(PROBE, format!("{window}/{end}"))
            .env(PROBE_DIR, dir.path())
            .env_remove("MAKEFLAGS")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let started = Instant::now();
    let mut signalled = !matches!(end, "signal" | "bound");
    let ended = loop {
        if let Some(ended) = probe.0.try_wait().unwrap() {
            break ended;
        }
        if !signalled && dir.join("ready").exists() {
            let pid = probe.0.id().to_string();
            assert!(proc::tool("kill").args(["-TERM", &pid]).status().unwrap().success());
            signalled = true;
        }
        assert!(started.elapsed() < HANG_BACKSTOP, "{window}/{end}: the end hangs");
        std::thread::sleep(Duration::from_millis(2));
    };
    // Only the test has the fifo now.
    let idle = status(&fifo).unwrap();
    (ended, idle)
}

fn ended_as_asked(end: &str, status: ExitStatus) {
    match end {
        "normal" => assert_eq!(status.code(), Some(0), "{status}"),
        "panic" => assert_eq!(status.code(), Some(101), "{status}"),
        _ => assert_eq!(status.signal(), Some(15), "{status}"),
    }
}

/// Two tokens in the pool, both read by the probe: both are back.
fn two_come_back(window: &str, ends: &[&str]) {
    for end in ends {
        let (status, idle) = run(window, end, 2);
        ended_as_asked(end, status);
        assert_eq!(idle, 2, "{window}/{end}: tokens in a pool of 2");
    }
}

/// A token dropped on another thread as the process ends.
#[test]
fn dropped_token_goes_back_once() {
    two_come_back("drop", &["normal", "panic", "signal"]);
}

/// A byte `try_acquire` has just read.
#[test]
fn byte_of_try_acquire_goes_back_once() {
    two_come_back("try-acquire", &["normal", "panic", "signal"]);
}

/// A byte the helper is about to deliver: the end returns it, whether or not
/// the helper gets as far as dropping the token in the meantime.
#[test]
fn delivered_token_goes_back_once() {
    two_come_back("deliver", &["normal", "panic", "signal"]);
    two_come_back("deliver-late", &["normal", "panic", "signal"]);
}

/// §7: at its bound the signal thread returns the tokens and ends the
/// process while the cleanup thread is still writing them.
#[test]
fn second_release_waits_for_the_first() {
    two_come_back("release", &["bound"]);
}

/// The helper waits for a byte that never comes: the end does not wait
/// for the helper.
#[test]
fn empty_pool_does_not_hold_the_end() {
    for end in ["normal", "panic", "signal"] {
        let (status, idle) = run("waiting", end, 0);
        ended_as_asked(end, status);
        assert_eq!(idle, 0, "{end}");
    }
}
