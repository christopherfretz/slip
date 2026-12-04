//! Review 263 re-check 3 probes (zz, not permanent).
use super::{assert_fifo_tokens_returned, mkfifo};
use crate::common::Fixture;
use slip_exec::jobserver::{self, Kind, Pool};
use std::time::{Duration, Instant};

const ROUNDS: usize = 400;

/// Puts the real helper into the scheduler's end state: it is blocked reading
/// the empty FIFO for a request the implicit token already served, and the
/// only pool byte is then returned (`give_back`), which wakes that read.
/// Returns once the byte has been written back by the Token drop.
fn stale_read_then_return(pool: &Pool) {
    let implicit = pool.try_acquire().expect("implicit");
    assert_eq!(implicit.kind(), Kind::Implicit);
    let pooled = pool.acquire();
    assert!(matches!(pooled.kind(), Kind::Pool(_)));
    let (tx, rx) = std::sync::mpsc::channel();
    let req = pool.request(move |t| {
        let _ = tx.send(t);
    });
    let dl = Instant::now() + Duration::from_mins(1);
    while !pool.helper_is_reading() {
        assert!(Instant::now() < dl, "helper never read");
        std::hint::spin_loop();
    }
    // The scheduler's finished job: its implicit token serves the waiting
    // request, so the helper's read is now for nobody.
    drop(implicit);
    let served = rx.recv_timeout(Duration::from_mins(1)).expect("served by the implicit token");
    assert_eq!(served.kind(), Kind::Implicit);
    drop(req);
    drop(served);
    assert_eq!(pool.pending_count(), 0);
    assert!(pool.helper_is_reading());
    // The last pool byte comes back.
    drop(pooled);
}

fn settle(pool: &Pool) {
    let dl = Instant::now() + Duration::from_mins(1);
    while pool.helper_is_reading() {
        assert!(Instant::now() < dl, "helper never settled");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The original flake, on the real helper: a raw FIFO snapshot taken right
/// after the last byte returns can see 0 because the abandoned read holds it.
/// Expected to FAIL (shows the window is real and reachable without any
/// test-made withholding).
#[test]
fn zz_review263r3_raw_status_races_the_abandoned_helper_read() {
    let f = Fixture::empty("zz-263r3-raw-race");
    let (fifo, _hold) = mkfifo(&f, "js1.fifo", 1);
    let pool = Pool::from_fifo(&fifo).unwrap();
    let mut zeros = 0;
    for _ in 0..ROUNDS {
        stale_read_then_return(&pool);
        if jobserver::status(&fifo).unwrap() == 0 {
            zeros += 1;
        }
        settle(&pool);
        assert_eq!(jobserver::status(&fifo).unwrap(), 1, "settled count");
    }
    eprintln!("raw snapshot saw 0 tokens in {zeros}/{ROUNDS} rounds");
    assert_eq!(zeros, 0, "raw snapshot saw 0 tokens in {zeros}/{ROUNDS} rounds");
}

/// The same real window measured through the FR3 barrier: never 0.
#[test]
fn zz_review263r3_barrier_settles_the_real_abandoned_helper_read() {
    let f = Fixture::empty("zz-263r3-barrier-race");
    let (fifo, _hold) = mkfifo(&f, "js1.fifo", 1);
    let pool = Pool::from_fifo(&fifo).unwrap();
    for _ in 0..ROUNDS {
        stale_read_then_return(&pool);
        assert_fifo_tokens_returned(&pool, &fifo, 1);
        assert!(!pool.helper_is_reading(), "the barrier left the helper reading");
    }
}
