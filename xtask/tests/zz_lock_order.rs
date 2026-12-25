//! Probes: the unlocks no permanent test asks after.
#![cfg(target_os = "linux")]

mod common;
#[path = "../../crates/slip_kiln/tests/common/work_root.rs"]
#[allow(dead_code)]
mod work_root;

use common::Fixture;
use std::fs::{self, File, TryLockError};
use std::os::unix::fs::PermissionsExt as _;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use xtask::slip_run;

/// Runs `work` while four threads spawn `true`; its answer and the children spawned.
fn under_forks<T>(work: impl FnOnce() -> T) -> (T, u64) {
    let (stop, count) = (AtomicBool::new(false), AtomicU64::new(0));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    if Command::new("true").status().is_ok() {
                        count.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
        let out = work();
        stop.store(true, Ordering::Relaxed);
        (out, count.load(Ordering::Relaxed))
    })
}

/// The order `folding_root_or` has: `sweep` of the ordinary directories (through
/// `work_root_or`), then `sweep_folding`. The ended twin has a recent kept
/// failure, so `sweep` leaves it, and its folding sibling has none and must go.
#[test]
fn zz_folding_sweep_after_sweep_under_forks() {
    let f = Fixture::empty("zz-sweep-order");
    let (missed, spawned) = under_forks(|| {
        let mut missed = 0u32;
        for i in 0..2000 {
            let ordinary = f.path(&format!("{i}/ordinary"));
            let folding = f.path(&format!("{i}/folding"));
            for d in ["keep", "ended"] {
                fs::create_dir_all(ordinary.join(d)).unwrap();
                fs::create_dir_all(folding.join(d)).unwrap();
            }
            let held = File::create(ordinary.join("keep").join(work_root::LOCK)).unwrap();
            held.lock().unwrap();
            let stale = SystemTime::now() - Duration::from_mins(1);
            let ended = ordinary.join("ended");
            File::create(ended.join(work_root::LOCK)).unwrap().set_modified(stale).unwrap();
            File::create(ended.join(".kept-failure")).unwrap();
            File::open(folding.join("ended")).unwrap().set_modified(stale).unwrap();
            let swept = work_root::sweep(&ordinary, &ordinary.join("keep"), work_root::STALE);
            assert!(swept.is_empty(), "a recent kept failure stays");
            let folded = work_root::sweep_folding(
                &folding,
                &folding.join("keep"),
                &ordinary,
                work_root::STALE,
            );
            missed += u32::from(folded.is_empty());
        }
        missed
    });
    eprintln!("sweep_folding after sweep: missed {missed}/2000, {spawned} children");
    assert!(spawned > 0);
    assert_eq!(missed, 0, "a free lock read as held");
}

/// A removal that fails (the parent cannot be written; not as root) has let go of the lock too.
#[test]
fn zz_failed_removal_has_released_the_lock() {
    let f = Fixture::empty("zz-failed-removal");
    let corpus = f.path("corpus");
    let probe = f.path("corpus/probe");
    fs::create_dir_all(probe.join("x")).unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o555)).unwrap();
    let root = fs::remove_dir(probe.join("x")).is_ok();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o755)).unwrap();
    if root {
        eprintln!("failed removal: skipped: run it as an unprivileged user");
        return;
    }
    let (held, spawned) = under_forks(|| {
        let mut held = 0u32;
        for i in 0..4000 {
            let parent = corpus.join(format!("p{i}"));
            let dir = parent.join("d");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(slip_run::LOCK_FILE), "").unwrap();
            let other = File::open(dir.join(slip_run::LOCK_FILE)).unwrap();
            fs::set_permissions(&parent, fs::Permissions::from_mode(0o555)).unwrap();
            slip_run::remove_tree(&corpus, &dir).unwrap_err();
            held += u32::from(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
            fs::set_permissions(&parent, fs::Permissions::from_mode(0o755)).unwrap();
        }
        held
    });
    eprintln!("failed removal: held {held}/4000, {spawned} children");
    assert!(spawned > 0);
    assert_eq!(held, 0, "a failed removal's lock outlived its return");
}
