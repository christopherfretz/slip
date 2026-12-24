//! `spec/exec.md` §3 "Exit", at the moments a test from outside cannot hit:
//! the helper is slowed down between taking a byte and giving it back.

use super::*;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc;

#[path = "../../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../../tests/common/proc.rs"]
mod proc;
#[allow(clippy::duplicate_mod, reason = "the store's tests have it too")]
#[path = "../../../../tests/common/scratch.rs"]
mod scratch;
#[path = "../../../../tests/common/slot_server.rs"]
mod slot_server;

use slot_server::{FORMS, SlotServer};

/// Runs `body` on a pool whose implicit token is taken and whose helper is
/// slow, over a server of one slot, on both transports. When the pool is
/// gone, the slot has to be back at that moment.
fn slot_is_back_after(tag: &str, body: impl Fn(Pool, &mut SlotServer)) {
    let dir = scratch::Scratch::in_temp(tag).unwrap();
    for form in FORMS {
        let mut server = SlotServer::start(form, 1, dir.path());
        let pool = Pool::from_fifo(server.path()).unwrap();
        pool.shared.as_ref().unwrap().slow_reader.store(300, SeqCst);
        let implicit = pool.acquire();
        assert_eq!(implicit.kind(), Kind::Implicit);
        body(pool, &mut server);
        assert_eq!(server.drain(0), server.all(), "{form:?}");
        drop(implicit);
    }
}

/// A byte taken for a request that nobody waits for any more.
#[test]
fn pool_end_waits_for_a_byte_taken_for_an_abandoned_request() {
    slot_is_back_after("slip-jobserver-taken", |pool, server| {
        let request = pool.request(|_| panic!("abandoned"));
        server.wait_held(1);
        drop(request);
        drop(pool);
    });
}

/// A token on its way to a receiver that is gone.
#[test]
fn pool_end_waits_for_a_token_nobody_receives() {
    slot_is_back_after("slip-jobserver-delivered", |pool, server| {
        let (tx, rx) = mpsc::channel();
        let request = pool.request(move |t| {
            let _ = tx.send(t);
        });
        server.wait_held(1);
        while request.is_pending() {
            std::thread::yield_now();
        }
        drop((rx, request));
        drop(pool);
    });
}

/// Every slot is with another client, so the wait for an abandoned request
/// would go on: the end of the pool ends it.
#[test]
fn pool_end_does_not_wait_for_a_slot() {
    let dir = scratch::Scratch::in_temp("slip-jobserver-none-free").unwrap();
    for form in FORMS {
        let mut server = SlotServer::start(form, 1, dir.path());
        let other = Pool::from_fifo(server.path()).unwrap();
        let held = [other.acquire(), other.acquire()];
        assert_eq!(held[0].kind(), Kind::Implicit);

        let pool = Pool::from_fifo(server.path()).unwrap();
        let _implicit = pool.acquire();
        let request = pool.request(|_| panic!("no slot is free"));
        while !pool.helper_is_reading() {
            std::thread::yield_now();
        }
        drop(request);
        let start = Instant::now();
        drop(pool);
        assert!(start.elapsed() < SETTLE_BOUND, "{form:?}");
        drop(held);
        assert_eq!(server.drain(0), server.all(), "{form:?}");
    }
}

/// The delivery itself drops the last user of the pool: the helper must not
/// wait for itself.
#[test]
fn delivery_that_ends_the_pool_does_not_wait_for_itself() {
    slot_is_back_after("slip-jobserver-self", |pool, _| {
        let (tx, rx) = mpsc::channel();
        let last = pool.clone();
        let request = pool.request(move |t| {
            let start = Instant::now();
            drop(last);
            drop(t);
            let _ = tx.send(start.elapsed());
        });
        while request.is_pending() {
            std::thread::yield_now();
        }
        drop((request, pool));
        assert!(rx.recv().unwrap() < SETTLE_BOUND);
    });
}

/// A byte that `poll` reports and nobody lets this client have: the helper
/// does not spin on it, takes it as soon as it can, and can still be ended.
#[test]
fn byte_that_cannot_be_had_is_not_spun_on() {
    let dir = scratch::Scratch::in_temp("slip-jobserver-contended").unwrap();
    for form in FORMS {
        let mut server = SlotServer::start(form, 1, dir.path());
        for ends_contended in [false, true] {
            let pool = Pool::from_fifo(server.path()).unwrap();
            // Not an `Owner`, which would keep the pool alive.
            let shared: Arc<Shared> = Arc::clone(pool.shared.as_ref().unwrap());
            let transport = shared.transport.as_ref().unwrap();
            transport.contended.store(true, SeqCst);
            let _implicit = pool.acquire();
            let (tx, rx) = mpsc::channel();
            let start = Instant::now();
            let request = pool.request(move |t| {
                let _ = tx.send(t);
            });
            while transport.in_vain.load(SeqCst) < 3 {
                std::thread::yield_now();
            }
            std::thread::sleep(Duration::from_millis(50));
            // One read in each millisecond, not as many as the CPU can do.
            let reads = u128::from(transport.in_vain.load(SeqCst));
            assert!(reads <= start.elapsed().as_millis() + 1, "{form:?}: {reads} reads");
            if ends_contended {
                drop((request, pool));
                assert!(rx.try_recv().is_err());
            } else {
                transport.contended.store(false, SeqCst);
                assert_eq!(rx.recv().unwrap().kind(), Kind::Pool(0));
            }
            assert!(!shared.lock().reading, "{form:?}");
        }
        assert_eq!(server.drain(0), server.all(), "{form:?}");
    }
}

/// A delivery that blocks, which it must not, holds the end of the pool up
/// for a bounded time only.
#[test]
fn delivery_that_blocks_does_not_hang_the_end() {
    let dir = scratch::Scratch::in_temp("slip-jobserver-blocks").unwrap();
    let mut server = SlotServer::start(slot_server::Form::Terminal, 1, dir.path());
    let pool = Pool::from_fifo(server.path()).unwrap();
    let _implicit = pool.acquire();
    let (go, wait) = mpsc::channel::<()>();
    let request = pool.request(move |t| {
        let _ = wait.recv();
        drop(t);
    });
    while request.is_pending() {
        std::thread::yield_now();
    }
    drop(request);
    let start = Instant::now();
    drop(pool);
    assert!(start.elapsed() >= SETTLE_BOUND);
    drop(go);
    server.wait_held(0);
}
