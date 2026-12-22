//! Counting the idle tokens once, right after the last token of a run came
//! back, can miss a byte: the pool's helper can still be in the read of a
//! request that another token has already served. It takes the byte that was
//! just written back, finds nobody waiting and writes it back again. This is
//! how `pool.rs::s5_3_jobs_bound_implicit_token_and_tokens_returned` (its
//! case of one token and `-j3`) ends: "every token is back, left: 0, right: 1".
#![cfg(unix)]

mod common;

use common::proc;
use slip_exec::jobserver::{self, Kind, Pool, Token};
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const ROUNDS: usize = 20_000;

fn fifo(dir: &Path, tokens: usize) -> (PathBuf, File) {
    let path = dir.join("fifo");
    assert!(proc::tool("mkfifo").arg(&path).status().unwrap().success(), "mkfifo");
    let mut hold = OpenOptions::new().read(true).write(true).open(&path).unwrap();
    hold.write_all(&vec![b'+'; tokens]).unwrap();
    (path, hold)
}

fn eventually(what: &str, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < Duration::from_mins(1), "timed out waiting for {what}");
        std::thread::yield_now();
    }
}

/// Takes the implicit token and the only byte, asks for a third token (the
/// helper blocks in its read), serves that request with the implicit token,
/// then gives everything back. The helper is left in its read.
fn end_of_a_run(pool: &Pool) {
    let implicit = pool.acquire();
    assert_eq!(implicit.kind(), Kind::Implicit);
    let byte = pool.acquire();
    assert_eq!(byte.kind(), Kind::Pool(b'+'));
    let (tx, rx) = mpsc::channel::<Token>();
    let request = pool.request(move |t| {
        let _ = tx.send(t);
    });
    eventually("the helper in its read", || pool.helper_is_reading());
    drop(implicit);
    let served = rx.recv().unwrap();
    drop(request);
    drop(served);
    drop(byte);
}

/// One count, as `pool.rs` makes it after a run: fails.
#[test]
fn one_count_after_the_last_drop() {
    let dir = case_scratch::Scratch::from_root(common::work_root, "slip-exec-idle-once").unwrap();
    let (path, _hold) = fifo(&dir, 1);
    let pool = Pool::from_fifo(&path).unwrap();
    let mut missed = 0;
    for round in 0..ROUNDS {
        end_of_a_run(&pool);
        // A run writes its record after the last token is back, so the count
        // comes a little later: sweep that distance.
        let pause = Duration::from_micros((round % 100) as u64);
        let start = Instant::now();
        while start.elapsed() < pause {
            std::hint::spin_loop();
        }
        missed += usize::from(jobserver::status(&path).unwrap() != 1);
        eventually("the helper out of its read", || !pool.helper_is_reading());
    }
    assert_eq!(missed, 0, "of {ROUNDS} counts, this many missed the byte the helper held");
}

/// The same count once the pool itself says that its helper is out of the
/// read: passes.
#[test]
fn a_count_once_the_helper_is_out_of_its_read() {
    let dir = case_scratch::Scratch::from_root(common::work_root, "slip-exec-idle-wait").unwrap();
    let (path, _hold) = fifo(&dir, 1);
    let pool = Pool::from_fifo(&path).unwrap();
    for _ in 0..ROUNDS {
        end_of_a_run(&pool);
        eventually("the helper out of its read", || !pool.helper_is_reading());
        assert_eq!(jobserver::status(&path).unwrap(), 1);
    }
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
