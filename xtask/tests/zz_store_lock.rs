//! Review probes for the store lock (spec/harness.md §6.6, §9.1).

#![cfg(target_os = "linux")]

mod common;

use common::Fixture;
use std::io::BufRead as _;
use std::path::Path;
use std::process::{Command, Stdio};
use xtask::slip_run;

fn unlocked_soon(dir: &Path) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while slip_run::in_use(dir) == Ok(true) {
        if std::time::Instant::now() > end {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    slip_run::in_use(dir) == Ok(false)
}

/// Child of `zz_lock_drops_when_its_holder_is_killed`: locks the directory
/// it is given, says so, and blocks until killed. Alone, it does nothing.
#[test]
fn zz_lock_holder_child_blocks() {
    let Some(dir) = std::env::var_os("ZZ_LOCK_CHILD") else { return };
    slip_run::create_locked_dir(Path::new(&dir)).unwrap();
    println!("zz-holder: locked");
    let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut Vec::new());
    loop {
        std::thread::sleep(std::time::Duration::from_mins(1));
    }
}

// A run killed by SIGKILL (a crash, no unwinding, no exit) leaves its
// directory unlocked, and the cleanup path then removes it.
#[test]
fn zz_lock_drops_when_its_holder_is_killed() {
    let f = Fixture::empty("zz-lock-kill");
    let corpus = f.path("corpus");
    f.write("corpus/migrate/.keep", "");
    let dir = corpus.join("migrate/llvm-mason-9-1");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "zz_lock_holder_child_blocks", "--nocapture", "--test-threads=1"])
        .env("ZZ_LOCK_CHILD", &dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    assert!(lines.by_ref().map_while(Result::ok).any(|l| l.contains("zz-holder: locked")));
    std::fs::write(dir.join("payload"), "live").unwrap();
    assert_eq!(slip_run::in_use(&dir), Ok(true));
    slip_run::remove_tree(&corpus, &dir).unwrap();
    assert!(dir.join("payload").is_file(), "a live holder's dir stays");
    child.kill().unwrap();
    let status = child.wait().unwrap();
    assert!(!status.success(), "killed, not exited");
    assert!(unlocked_soon(&dir), "the kernel dropped the killed holder's lock");
    slip_run::remove_tree(&corpus, &dir).unwrap();
    assert!(!dir.exists());
}

// The lock file is close-on-exec: a child the run starts (slip, clang) does
// not hold it, so an orphaned child cannot keep a dir locked forever.
#[test]
fn zz_children_do_not_inherit_the_lock() {
    let f = Fixture::empty("zz-lock-exec");
    let corpus = f.path("corpus");
    f.write("corpus/migrate/.keep", "");
    let dir = corpus.join("migrate/llvm-mason-9-2");
    slip_run::create_locked_dir(&dir).unwrap();
    let out = Command::new("sh")
        .args(["-c", "for f in /proc/$$/fd/*; do readlink \"$f\"; done"])
        .output()
        .unwrap();
    let fds = String::from_utf8_lossy(&out.stdout);
    assert!(!fds.contains(slip_run::LOCK_FILE), "a child holds the lock: {fds}");
    slip_run::remove_tree(&corpus, &dir).unwrap();
    assert!(!dir.exists());
}

// Against a live `corpus migrate` run (ZZ_LIVE_DIR = its work dir): the
// cleanup path of another process leaves it whole. Alone, it does nothing.
#[test]
fn zz_live_run_dir_survives_remove_tree() {
    let Some(dir) = std::env::var_os("ZZ_LIVE_DIR") else { return };
    let dir = Path::new(&dir);
    let parent = dir.parent().unwrap();
    let before = std::fs::read_dir(dir).unwrap().count();
    assert!(before > 1, "the live dir holds more than its lock");
    assert_eq!(slip_run::in_use(dir), Ok(true));
    slip_run::remove_tree(parent, dir).unwrap();
    assert!(dir.join(slip_run::LOCK_FILE).is_file());
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), before);
    println!("zz-live: {} kept, {before} entries", dir.display());
}
