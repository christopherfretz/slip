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

use slot_server::{FORMS, Form, SlotServer};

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
        let shared: Arc<Shared> = Arc::clone(pool.shared.as_ref().unwrap());
        let request = pool.request(|_| panic!("abandoned"));
        server.wait_held(1);
        drop(request);
        drop(pool);
        assert_nothing_is_on_its_way(&shared);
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
        let shared: Arc<Shared> = Arc::clone(pool.shared.as_ref().unwrap());
        drop((rx, request));
        drop(pool);
        assert_nothing_is_on_its_way(&shared);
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
    let mut server = SlotServer::start(Form::Terminal, 1, dir.path());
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

/// §7: `release_all`, the last act of an interrupted process, comes while the
/// helper has a byte in hand that nobody has accounted for. It returns once
/// that byte is back too: the process ends right after it.
///
/// The helper holds the byte for half a second. Should this thread get no CPU
/// for that long, the helper has delivered by then and there is nothing to
/// wait for; no assertion depends on it.
#[test]
fn release_of_every_slot_waits_for_the_helpers_byte() {
    let dir = scratch::Scratch::in_temp("slip-jobserver-release-all").unwrap();
    for form in FORMS {
        let mut server = SlotServer::start(form, 2, dir.path());
        let pool = Pool::from_fifo(server.path()).unwrap();
        let _implicit = pool.acquire();
        let held = pool.acquire();
        assert!(matches!(held.kind(), Kind::Pool(_)), "{form:?}");
        pool.shared.as_ref().unwrap().slow_reader.store(500, SeqCst);
        let (tx, rx) = mpsc::channel();
        let request = pool.request(move |t| {
            let _ = tx.send(t);
        });
        server.wait_held(2);
        let returned = pool.release_all();
        assert_nothing_is_on_its_way(pool.shared.as_ref().unwrap());
        let delivered = rx.try_recv().ok();
        assert_eq!(returned, 1 + usize::from(delivered.is_some()), "{form:?}");
        assert_eq!(server.drain(0), server.all(), "{form:?}");
        // Neither a second call nor the end of a token gives a slot twice.
        assert_eq!(pool.release_all(), 0, "{form:?}");
        drop((held, delivered, request));
        assert_eq!(server.drain(2), [0; 0], "{form:?}");
    }
}

/// The helper has no byte that the pool's record does not name. The kernel
/// needs no time for this, so it is asked at once, not waited for.
fn assert_nothing_is_on_its_way(shared: &Shared) {
    let st = shared.lock();
    assert!(!st.reading && !st.delivering, "the helper still has a byte");
}

/// §3 "A jobserver that fails later": a hung-up terminal refuses a slot with
/// `EIO`. That is the end of the server, and nobody is left to miss the slot,
/// so none counts as lost. A fifo stays open here, and takes it.
#[test]
fn slots_given_back_after_the_server_ended_are_not_lost() {
    let dir = scratch::Scratch::in_temp("slip-jobserver-hung-up").unwrap();
    for form in FORMS {
        let mut server = SlotServer::start(form, 2, dir.path());
        let pool = Pool::from_fifo(server.path()).unwrap();
        let held = [pool.acquire(), pool.acquire(), pool.acquire()];
        server.end();
        drop(held);
        let st = pool.shared.as_ref().unwrap().lock();
        assert_eq!((st.ended, st.lost), (form == Form::Terminal, 0), "{form:?}");
    }
}

/// §3.1: a fifo without room, which its reader empties a moment later. The
/// slot waits for the room and is not dropped.
#[test]
fn slot_given_back_to_a_full_pool_waits_for_room() {
    use std::io::{Read as _, Write as _};
    // The one of `transport.rs`.
    const ROOM_BOUND: Duration = Duration::from_secs(2);
    let dir = scratch::Scratch::in_temp("slip-jobserver-full").unwrap();
    // On a machine so loaded that the reader comes too late, the slot is lost
    // as specified. That attempt says nothing.
    for _ in 0..20 {
        let mut server = SlotServer::start(Form::Fifo, 1, dir.path());
        let pool = Pool::from_fifo(server.path()).unwrap();
        let _implicit = pool.acquire();
        let held = pool.acquire();
        assert_eq!(held.kind(), Kind::Pool(0));
        let mut filler = transport::open_to_inspect(server.path()).unwrap();
        let mut filled = 0;
        while let Ok(n) = filler.write(&[b'x'; 4096]) {
            filled += n;
        }
        let start = Instant::now();
        let given = std::thread::scope(|s| {
            s.spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                filler.read_exact(&mut vec![0; filled]).unwrap();
            });
            drop(held);
            start.elapsed()
        });
        if given < ROOM_BOUND {
            assert!(given >= Duration::from_millis(50), "there was no room for {given:?}");
            assert_eq!(server.drain(0), server.all());
            assert_eq!(pool.shared.as_ref().unwrap().lock().lost, 0);
            return;
        }
    }
    panic!("the reader never got the CPU in time");
}

/// §3 "The path": the path is a fifo when it is looked at and may be a
/// regular file when it is opened. No byte of the file is ever taken for a
/// slot, and none is written to it.
#[test]
fn path_that_changes_between_the_look_and_the_open() {
    let dir = scratch::Scratch::in_temp("slip-jobserver-swapped").unwrap();
    let path = dir.join("pool");
    let file = dir.join("file");
    std::fs::write(&file, "++").unwrap();
    // A slot of the fifo is the byte 0, one of the file would be a `+`.
    let mut server = SlotServer::start(Form::Fifo, 1, dir.path());
    let point_to = |target: &Path| {
        let new = dir.join("new");
        std::os::unix::fs::symlink(target, &new).unwrap();
        std::fs::rename(&new, &path).unwrap();
    };
    point_to(server.path());
    let done = std::sync::atomic::AtomicBool::new(false);
    let taken = std::thread::scope(|s| {
        s.spawn(|| {
            while !done.load(SeqCst) {
                point_to(&file);
                point_to(server.path());
            }
        });
        let start = Instant::now();
        let mut taken = (Some(0), 1);
        while taken == (Some(0), 1) && start.elapsed() < Duration::from_millis(500) {
            if let Ok(transport) = Transport::open(&path) {
                taken.0 = transport.take_now().unwrap_or_default();
                if let Some(slot) = taken.0 {
                    let _ = transport.give(slot);
                }
            }
            if let Ok(idle) = status(&path) {
                taken.1 = idle;
            }
        }
        // First of all, or the other thread would never end.
        done.store(true, SeqCst);
        taken
    });
    assert_eq!(taken, (Some(0), 1), "a slot and the idle ones: bytes of the file");
    assert_eq!(std::fs::read(&file).unwrap(), b"++");
    assert_eq!(server.drain(0), server.all());
}
