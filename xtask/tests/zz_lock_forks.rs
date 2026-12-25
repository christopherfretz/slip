//! Probes: a `flock`-style lock released by close alone stays held while a
//! child that another thread forked has not yet reached its exec.
#![cfg(target_os = "linux")]

mod common;
#[path = "../../crates/slip_kiln/tests/common/work_root.rs"]
#[allow(dead_code)]
mod work_root;

use common::Fixture;
use std::fs::{self, File, TryLockError};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use xtask::slip_run;

/// Runs `work` while four threads spawn `true` in a loop; returns its answer
/// and the number of children spawned.
fn under_forks<T>(work: impl FnOnce() -> T) -> (T, u64) {
    let stop = Arc::new(AtomicBool::new(false));
    let count = Arc::new(AtomicU64::new(0));
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let (stop, count) = (Arc::clone(&stop), Arc::clone(&count));
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    if Command::new("true").status().is_ok() {
                        count.fetch_add(1, Ordering::Relaxed);
                    }
                }
            })
        })
        .collect();
    let out = work();
    stop.store(true, Ordering::Relaxed);
    for t in threads {
        t.join().unwrap();
    }
    (out, count.load(Ordering::Relaxed))
}

/// `remove_tree` has let go of the lock when it returns: one who opened the
/// lock file before gets it at the first try, whatever is being forked.
#[test]
fn zz_remove_tree_has_released_the_lock_when_it_returns() {
    let f = Fixture::empty("zz-remove-forks");
    f.write("corpus/migrate/.keep", "");
    let corpus = f.path("corpus");
    let (held, spawned) = under_forks(|| {
        let mut held = 0u32;
        for i in 0..4000 {
            let dir = corpus.join(format!("migrate/a-b-7-{i}"));
            // Both ways to the lock: this process's own, and one taken by the removal.
            if i % 2 == 0 {
                slip_run::create_locked_dir(&dir).unwrap();
            } else {
                fs::create_dir(&dir).unwrap();
                fs::write(dir.join(slip_run::LOCK_FILE), "").unwrap();
            }
            let other = File::open(dir.join(slip_run::LOCK_FILE)).unwrap();
            slip_run::remove_tree(&corpus, &dir).unwrap();
            assert!(!dir.exists());
            held += u32::from(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
        }
        held
    });
    eprintln!("remove_tree: held {held}/4000, {spawned} children");
    assert!(spawned > 0);
    assert_eq!(held, 0, "the removal's lock outlived its return");
}

/// Two threads that ask about one free lock at the same time.
#[test]
fn zz_two_readers_of_a_free_lock() {
    let f = Fixture::empty("zz-two-readers");
    f.write(&format!("corpus/s/{}", slip_run::LOCK_FILE), "");
    let dir = f.path("corpus/s");
    let ask = |dir: &std::path::Path| {
        (0..20_000).filter(|_| slip_run::in_use(dir).unwrap()).count()
    };
    let (a, b) = std::thread::scope(|s| {
        let t = s.spawn(|| ask(&dir));
        (ask(&dir), t.join().unwrap())
    });
    eprintln!("two readers: held {a} + {b} of 2 x 20000");
    assert_eq!(a + b, 0, "a reader's own test of the lock reads as a holder");
}

/// The two sweeps of `wp289_kept_failures_expire_after_twenty_four_hours`
/// (`xtask/tests/lint.rs`): the first takes and closes the lock the second asks for.
#[test]
fn zz_sweep_after_folding_sweep_under_forks() {
    let f = Fixture::empty("zz-sweeps");
    let (missed, spawned) = under_forks(|| {
        let mut missed = 0u32;
        for i in 0..1000 {
            let ordinary = f.path(&format!("{i}/ordinary"));
            let folding = f.path(&format!("{i}/folding"));
            for d in ["keep", "ended"] {
                fs::create_dir_all(ordinary.join(d)).unwrap();
                fs::create_dir_all(folding.join(d)).unwrap();
            }
            let held = File::create(ordinary.join("keep").join(work_root::LOCK)).unwrap();
            held.lock().unwrap();
            let stale = SystemTime::now() - Duration::from_secs(60);
            let ended = ordinary.join("ended");
            File::create(ended.join(work_root::LOCK)).unwrap().set_modified(stale).unwrap();
            File::open(folding.join("ended")).unwrap().set_modified(stale).unwrap();
            let folded = work_root::sweep_folding(
                &folding,
                &folding.join("keep"),
                &ordinary,
                work_root::STALE,
            );
            assert_eq!(folded.len(), 1);
            let swept = work_root::sweep(&ordinary, &ordinary.join("keep"), work_root::STALE);
            missed += u32::from(swept.is_empty());
        }
        missed
    });
    eprintln!("sweep after sweep_folding: missed {missed}/1000, {spawned} children");
    assert!(spawned > 0);
    assert_eq!(missed, 0, "a free lock read as held");
}
