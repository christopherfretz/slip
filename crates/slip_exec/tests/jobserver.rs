//! `spec/exec.md` §3 against fifos and pseudo-terminals made by the tests.
//! Ported from the tests of Kiln's `xtask/src/jobs.rs`. No test reads
//! `MAKEFLAGS` or touches the host's pool: every fifo is created in a fresh
//! temporary directory, every pseudo-terminal by the test's own server
//! ([`SlotServer`]), and `Pool::from_env` is only exercised through
//! `Pool::from_makeflags` with explicit values.
#![cfg(unix)]

mod common;

use common::proc;
use common::slot_server::{FORMS, Form, SlotServer};

use slip_exec::jobserver::{
    self, DEFAULT_FIFO, DEFAULT_POOL_SIZE, Kind, Pool, RefillReport, Token, announced,
    fifo_from_makeflags, strict_from,
};
use std::fs::{File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A fifo in a directory of its own, with a holder end primed with the pool
/// (like `scripts/jobserver.sh`); the directory is removed on drop.
struct TestFifo {
    path: PathBuf,
    dir: case_scratch::Scratch,
    _holder: File,
}

fn scratch(tag: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::from_root(common::work_root, &format!("slip-exec-jobserver-{tag}"))
        .unwrap()
}

fn fifo(tag: &str, tokens: usize) -> TestFifo {
    let dir = scratch(tag);
    let path = dir.join("fifo");
    let ok = proc::tool("mkfifo").arg(&path).status().unwrap().success();
    assert!(ok, "mkfifo failed");
    let mut holder = OpenOptions::new().read(true).write(true).open(&path).unwrap();
    holder.write_all(&vec![b'+'; tokens]).unwrap();
    TestFifo { path, dir, _holder: holder }
}

fn idle(f: &TestFifo) -> usize {
    jobserver::status(&f.path).unwrap()
}

/// Hang backstop for liveness and synchronisation waits (60 s).
const HANG_BACKSTOP: Duration = Duration::from_mins(1);

/// Polls `cond` until it holds, panicking as hung if [`HANG_BACKSTOP`] elapses.
fn eventually(what: &str, mut cond: impl FnMut() -> bool) {
    let t = Instant::now();
    while !cond() {
        assert!(t.elapsed() < HANG_BACKSTOP, "hung waiting for {what} (60s backstop)");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// §3 "Honoured": the last `--jobserver-auth=` word wins, only its fifo form.
#[test]
fn s3_parses_makeflags() {
    let f = |s: &str| fifo_from_makeflags(s);
    assert_eq!(f(""), None);
    assert_eq!(f("-j8"), None);
    assert_eq!(
        f(" -j8 --jobserver-auth=fifo:/run/x/jobserver.fifo"),
        Some(PathBuf::from("/run/x/jobserver.fifo"))
    );
    assert_eq!(f("--jobserver-auth=fifo:/a --jobserver-auth=fifo:/b"), Some("/b".into()));
    // The last word is a descriptor form: no fifo, even after a fifo word.
    assert_eq!(f("--jobserver-auth=fifo:/a --jobserver-auth=3,4"), None);
    assert_eq!(f("-j --jobserver-auth=3,4"), None);
    assert_eq!(f("--jobserver-fds=3,4 -j"), None);
    assert_eq!(f("--jobserver-auth=fifo:"), None);
}

/// §3 "Forms": what is announced and cannot be used is told from what is not
/// announced, with the word and the reason.
#[test]
fn unsupported_forms_are_announced_but_unusable() {
    for flags in ["", "-j8", "k -j8 -- V=--jobserver", "--jobserver-style=fifo"] {
        assert_eq!(announced(flags), Ok(None), "{flags:?}");
    }
    let descriptors = "the descriptor form is not supported, only `fifo:<path>`";
    let unknown = "the form is not known, only `fifo:<path>` is supported";
    for (flags, word, reason) in [
        ("-j --jobserver-auth=3,4", "--jobserver-auth=3,4", descriptors),
        ("--jobserver-fds=3,4 -j", "--jobserver-fds=3,4", descriptors),
        ("--jobserver-auth=fifo:/a --jobserver-auth=3,4", "--jobserver-auth=3,4", descriptors),
        // make's word for a child that may not use its jobserver.
        ("--jobserver-auth=-2,-2", "--jobserver-auth=-2,-2", descriptors),
        ("--jobserver-auth=fifo:", "--jobserver-auth=fifo:", "it names no path"),
        ("--jobserver-auth=", "--jobserver-auth=", unknown),
        ("--jobserver-auth=sem:/x", "--jobserver-auth=sem:/x", unknown),
        ("--jobserver-auth=3", "--jobserver-auth=3", unknown),
        ("--jobserver-fds=fifo:/a", "--jobserver-fds=fifo:/a", unknown),
    ] {
        let e = announced(flags).unwrap_err();
        assert_eq!((e.word.as_str(), e.reason.as_str()), (word, reason), "{flags}");
        assert_eq!(
            e.to_string(),
            format!("cannot use the jobserver `{word}` of MAKEFLAGS: {reason}")
        );
    }
    // The newer word wins over the older one, wherever it stands.
    assert_eq!(
        announced("--jobserver-auth=fifo:/a --jobserver-fds=3,4"),
        Ok(Some(PathBuf::from("/a")))
    );
    for (value, strict) in [(None, false), (Some(""), false), (Some("0"), false), (Some("1"), true)]
    {
        assert_eq!(strict_from(value.map(std::ffi::OsStr::new)), strict, "{value:?}");
    }
}

/// §3 defaults of the inspection commands, with the `SLIP_` names.
#[test]
fn s3_default_fifo_and_pool_size() {
    use jobserver::{resolve_fifo, resolve_pool_size};
    assert_eq!(resolve_fifo(None, None), PathBuf::from(DEFAULT_FIFO));
    assert_eq!(DEFAULT_FIFO, "/run/slip/jobserver.fifo");
    assert_eq!(resolve_fifo(None, Some("/x".into())), PathBuf::from("/x"));
    assert_eq!(resolve_fifo(Some("-j2"), Some("/x".into())), PathBuf::from("/x"));
    assert_eq!(
        resolve_fifo(Some("--jobserver-auth=fifo:/m"), Some("/x".into())),
        PathBuf::from("/m")
    );
    assert_eq!(resolve_pool_size(None), Ok(DEFAULT_POOL_SIZE));
    assert_eq!(DEFAULT_POOL_SIZE, 8);
    assert_eq!(resolve_pool_size(Some("3")), Ok(3));
    assert!(resolve_pool_size(Some("x")).is_err());
}

/// §3 "No jobserver announced": acquisition is free, and only then.
#[test]
fn no_jobserver_is_free() {
    for flags in ["", "-j4", "k -- X=1"] {
        let p = Pool::from_makeflags(flags);
        assert_eq!(p.describe(), None, "{flags}");
        assert!(p.is_free());
        let toks: Vec<Token> = (0..16).map(|_| p.acquire()).collect();
        assert!(toks.iter().all(|t| t.kind() == Kind::Free), "{flags}");
        assert_eq!(p.try_acquire().map(|t| t.kind()), Some(Kind::Free));
        assert_eq!(p.release_all(), 0);
        assert_eq!(p.acquire().kind(), Kind::Free, "still free");
    }
}

/// The implicit token is all `pool` has to give: a second request waits
/// until it is free, and gets it.
fn only_the_implicit_token(pool: &Pool, what: &str) {
    assert!(!pool.is_free(), "{what}");
    let implicit = pool.try_acquire().expect(what);
    assert_eq!(implicit.kind(), Kind::Implicit, "{what}");
    assert!(pool.try_acquire().is_none(), "{what}: a second slot");
    let (tx, rx) = mpsc::channel::<Token>();
    let request = pool.request(move |t| {
        let _ = tx.send(t);
    });
    // A helper that read something would have delivered it by then.
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err(), "{what}: a second slot");
    assert!(request.is_pending(), "{what}");
    drop(implicit);
    let next = rx.recv_timeout(HANG_BACKSTOP).expect(what);
    assert_eq!(next.kind(), Kind::Implicit, "{what}");
    assert!(pool.try_acquire().is_none(), "{what}");
}

/// A socket `socket` in `dir`, whose own path may be longer than the 108
/// bytes an address holds.
fn bind_in(dir: &Path) -> std::os::unix::net::UnixListener {
    use std::os::fd::AsRawFd as _;
    let open = File::open(dir).unwrap();
    let short = format!("/proc/self/fd/{}/socket", open.as_raw_fd());
    std::os::unix::net::UnixListener::bind(short).unwrap()
}

/// §3 "An announced jobserver that cannot be used": another form, and a path
/// that is missing or neither a fifo nor a character device, leave one job
/// at a time. Nothing of the path is consumed.
#[test]
fn unusable_jobserver_leaves_the_implicit_token() {
    let dir = scratch("unusable");
    let plain = dir.join("plain");
    std::fs::write(&plain, "++").unwrap();
    let missing = dir.join("missing");
    let socket = dir.join("longer-than-an-address-".repeat(5));
    std::fs::create_dir(&socket).unwrap();
    let _socket = bind_in(&socket);
    let socket = socket.join("socket");
    for (path, reason) in [
        (plain.as_path(), "it is a regular file, neither a fifo nor a character device"),
        (&missing, "No such file or directory (os error 2)"),
        (&dir, "it is a directory, neither a fifo nor a character device"),
        (&socket, "it is a socket, neither a fifo nor a character device"),
    ] {
        assert_eq!(Pool::from_fifo(path).unwrap_err().to_string(), reason);
        let flags = format!("-j8 --jobserver-auth=fifo:{}", path.display());
        let pool = Pool::from_makeflags(&flags);
        assert_eq!(pool.describe().as_deref(), Some("unusable, one job at a time"));
        only_the_implicit_token(&pool, &flags);
    }
    for flags in ["-j8 --jobserver-auth=3,4", "--jobserver-fds=0,1", "--jobserver-auth=sem:x"] {
        only_the_implicit_token(&Pool::from_makeflags(flags), flags);
    }
    assert_eq!(std::fs::read(&plain).unwrap(), b"++");
}

/// §3 "-j": the bound is carried, defaults to the cores, and is at least 1.
#[test]
fn s3_jobs_limit() {
    assert_eq!(Pool::none().jobs(), jobserver::available_cores());
    assert!(jobserver::available_cores() >= 1);
    assert_eq!(Pool::none().with_jobs(3).jobs(), 3);
    assert_eq!(Pool::none().with_jobs(0).jobs(), 1);
    let f = fifo("jobs", 0);
    assert_eq!(Pool::from_fifo(&f.path).unwrap().with_jobs(5).jobs(), 5);
}

/// §3 "The implicit token": concurrency stays within pool + 1, and every
/// pool byte comes back.
#[test]
fn s3_bounds_concurrency_by_pool_plus_implicit() {
    use std::sync::Barrier;

    let f = fifo("bound", 2);
    let c = Pool::from_fifo(&f.path).unwrap();
    assert!(c.describe().unwrap().starts_with("fifo:"));
    let live = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    // Synchronise 3 threads holding all 3 tokens (2 pool + 1 implicit)
    // simultaneously via a barrier (WP-235: no overlap sleep).
    let barrier = Barrier::new(3);
    std::thread::scope(|s| {
        for tid in 0..8 {
            let (c, live, peak, b) = (&c, &live, &peak, &barrier);
            s.spawn(move || {
                for iter in 0..5 {
                    let _t = c.acquire();
                    let n = live.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(n, Ordering::SeqCst);
                    if tid < 3 && iter == 0 {
                        b.wait();
                    } else {
                        std::thread::yield_now();
                    }
                    live.fetch_sub(1, Ordering::SeqCst);
                }
            });
        }
    });
    let peak = peak.load(Ordering::SeqCst);
    assert!(peak <= 3, "peak {peak} exceeds 2 pool tokens + the implicit one");
    assert_eq!(peak, 3, "peak {peak}: expected all 2 pool tokens + implicit held at once");
    eventually("the helper out of its read", || !c.helper_is_reading());
    assert_eq!(idle(&f), 2, "every byte back");
}

/// §3 "The implicit token": the first acquisition reads nothing, and a
/// freed implicit token wakes a blocked waiter.
#[test]
fn s3_implicit_token_frees_a_waiter() {
    let f = fifo("implicit", 0);
    let c = Pool::from_fifo(&f.path).unwrap();
    let first = c.acquire();
    assert_eq!(first.kind(), Kind::Implicit);
    std::thread::scope(|s| {
        let h = s.spawn(|| c.acquire().kind());
        eventually("waiter queued on empty pool", || c.pending_count() == 1);
        assert!(!h.is_finished(), "a second token out of an empty pool");
        drop(first);
        assert_eq!(h.join().unwrap(), Kind::Implicit);
    });
}

/// §3 "Release": a dropped token, an early error return and a panic all
/// give the byte back.
#[test]
fn s3_release_on_every_path() {
    let f = fifo("release-paths", 1);
    let c = Pool::from_fifo(&f.path).unwrap();
    let _implicit = c.acquire();
    // Drop.
    let t = c.acquire();
    assert_eq!(t.kind(), Kind::Pool(b'+'));
    assert_eq!(idle(&f), 0);
    drop(t);
    assert_eq!(idle(&f), 1);
    // Error return.
    let job = |c: &Pool| -> Result<(), String> {
        let _t = c.acquire();
        Err("failed".into())
    };
    assert!(job(&c).is_err());
    assert_eq!(idle(&f), 1);
    // Panic.
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let t = c.acquire();
        assert!(matches!(t.kind(), Kind::Pool(b'+')));
        panic!("worker died");
    }));
    assert!(r.is_err());
    assert_eq!(idle(&f), 1);
}

/// §3: `try_acquire` takes the implicit token, then a byte only if one is
/// there now, and never blocks.
#[test]
fn s3_try_acquire_never_blocks() {
    let fifo = fifo("try", 1);
    let pool = std::sync::Arc::new(Pool::from_fifo(&fifo.path).unwrap());
    let a = pool.try_acquire().unwrap();
    assert_eq!(a.kind(), Kind::Implicit);
    let b = pool.try_acquire().unwrap();
    assert_eq!(b.kind(), Kind::Pool(b'+'));
    // Structural non-blocking check (WP-235 Class C): `a` and `b` stay live
    // and unreleased on this thread while `try_acquire` runs on a helper
    // thread. If `try_acquire` blocked waiting for a token, it would deadlock
    // forever and hit the 60s hang backstop.
    let (tx, rx) = mpsc::channel();
    let p = std::sync::Arc::clone(&pool);
    std::thread::spawn(move || {
        let _ = tx.send(p.try_acquire().is_none());
    });
    let got_none = rx
        .recv_timeout(HANG_BACKSTOP)
        .expect("try_acquire hung on empty pool while tokens are still held (60s backstop)");
    assert!(got_none, "empty pool must return None while both tokens are held");
    drop(b);
    assert_eq!(idle(&fifo), 1);
    drop(a);
    assert_eq!(pool.try_acquire().unwrap().kind(), Kind::Implicit);
}

/// §3 last paragraph: a request is answered over the caller's channel, by
/// the implicit token or a pool byte, in order.
#[test]
fn s3_request_delivers_over_a_channel() {
    let f = fifo("request", 1);
    let c = Pool::from_fifo(&f.path).unwrap();
    let (tx, rx) = mpsc::channel::<(u32, Token)>();
    let tx1 = tx.clone();
    let r1 = c.request(move |t| {
        let _ = tx1.send((1, t));
    });
    // The implicit token was free: delivered at once.
    let (n, t1) = rx.try_recv().unwrap();
    assert_eq!((n, t1.kind()), (1, Kind::Implicit));
    assert!(!r1.is_pending());
    let tx2 = tx.clone();
    let _r2 = c.request(move |t| {
        let _ = tx2.send((2, t));
    });
    let (n, t2) = rx.recv_timeout(HANG_BACKSTOP).expect("request 2 hung (60s backstop)");
    assert_eq!((n, t2.kind()), (2, Kind::Pool(b'+')));
    let tx3 = tx.clone();
    let r3 = c.request(move |t| {
        let _ = tx3.send((3, t));
    });
    eventually("helper blocked reading empty pool for r3", || {
        c.pending_count() == 1 && c.helper_is_reading()
    });
    assert!(rx.try_recv().is_err(), "nothing left in the pool");
    assert!(r3.is_pending());
    // A finished job's token goes to the waiting request.
    drop(t1);
    let (n, t3) = rx.recv_timeout(HANG_BACKSTOP).expect("request 3 hung (60s backstop)");
    assert_eq!((n, t3.kind()), (3, Kind::Implicit));
    drop((t2, t3));
    // The helper, still in the read for r3, takes the byte and puts it back.
    eventually("the helper out of its read", || !c.helper_is_reading());
    assert_eq!(idle(&f), 1, "the byte back");
}

/// §3 last paragraph: an abandoned request gets nothing, and a byte read
/// for it afterwards is written straight back.
#[test]
fn s3_abandoned_request_puts_a_late_byte_back() {
    let f = fifo("abandon", 0);
    let c = Pool::from_fifo(&f.path).unwrap();
    let _implicit = c.acquire();
    let (tx, rx) = mpsc::channel::<Token>();
    let r = c.request(move |t| {
        let _ = tx.send(t);
    });
    assert!(r.is_pending());
    // Wait until the helper has entered its blocking FIFO read, then abandon
    // the request (WP-235: no ordering sleep).
    eventually("helper blocked in read", || c.helper_is_reading());
    drop(r);
    // A byte arrives (another client released one): the helper reads it
    // for nobody, writes it back under the lock, and clears `reading`.
    let mut w = OpenOptions::new().read(true).write(true).open(&f.path).unwrap();
    w.write_all(b"x").unwrap();
    eventually("helper returned late byte and cleared reading", || !c.helper_is_reading());
    assert!(rx.try_recv().is_err(), "an abandoned request got a token");
    assert_eq!(idle(&f), 1, "the late byte back");
}

/// §3 last paragraph: a request whose receiver is gone returns the token it
/// is handed.
#[test]
fn s3_request_with_a_dead_receiver_returns_its_token() {
    let f = fifo("dead-rx", 1);
    let c = Pool::from_fifo(&f.path).unwrap();
    let _implicit = c.acquire();
    let (tx, rx) = mpsc::channel::<Token>();
    drop(rx);
    let (done, served) = mpsc::channel::<()>();
    let _r = c.request(move |t| {
        // The failed send hands the token back, and it is dropped here.
        let _ = tx.send(t);
        let _ = done.send(());
    });
    served.recv_timeout(HANG_BACKSTOP).expect("the request was never served (60s backstop)");
    assert_eq!(idle(&f), 1, "the byte back, once");
}

/// §3 last paragraph: a request served by another token leaves the helper in
/// its read. It takes the next byte that comes back, finds nobody waiting and
/// writes it back again, so a count in between misses that byte. Once the
/// helper is out of its read every byte is there.
#[test]
fn s3_every_byte_is_back_once_the_helper_is_out_of_its_read() {
    let spin_until = |what: &str, cond: &dyn Fn() -> bool| {
        let t = Instant::now();
        while !cond() {
            assert!(t.elapsed() < HANG_BACKSTOP, "hung waiting for {what} (60s backstop)");
            std::thread::yield_now();
        }
    };
    let f = fifo("left-reading", 1);
    let c = Pool::from_fifo(&f.path).unwrap();
    for _ in 0..2_000 {
        let implicit = c.acquire();
        assert_eq!(implicit.kind(), Kind::Implicit);
        let byte = c.acquire();
        assert_eq!(byte.kind(), Kind::Pool(b'+'));
        let (tx, rx) = mpsc::channel::<Token>();
        let request = c.request(move |t| {
            let _ = tx.send(t);
        });
        spin_until("the helper in its read", &|| c.helper_is_reading());
        drop(implicit);
        let served = rx.recv_timeout(HANG_BACKSTOP).expect("request hung (60s backstop)");
        assert_eq!(served.kind(), Kind::Implicit);
        drop((request, served, byte));
        spin_until("the helper out of its read", &|| !c.helper_is_reading());
        assert_eq!(idle(&f), 1);
    }
}

/// §3 and §7: `release_all` writes back every held byte (delivered or not)
/// exactly once; later drops return nothing. The pool still bounds the
/// process: pending requests and new acquisitions get the implicit token.
#[test]
fn s3_release_all_returns_each_byte_once() {
    let f = fifo("release", 2);
    let c = Pool::from_fifo(&f.path).unwrap();
    let implicit = c.acquire();
    let a = c.acquire();
    // Delivered into a channel but never received.
    let (tx, rx) = mpsc::channel::<Token>();
    let tx2 = tx.clone();
    let ra = c.request(move |t| {
        let _ = tx.send(t);
    });
    // The pool's own record: the fifo is empty as soon as the helper has read
    // the byte, before it is in the bytes held that `release_all` returns.
    eventually("the second byte delivered", || !ra.is_pending());
    assert_eq!(idle(&f), 0);
    let (txp, rxp) = mpsc::channel::<Token>();
    let rp = c.request(move |t| {
        let _ = txp.send(t);
    });
    assert!(rp.is_pending());
    assert_eq!(c.release_all(), 2);
    assert_eq!(c.release_all(), 0, "idempotent");
    assert!(rxp.try_recv().is_err(), "a third job once two slots are given back");
    drop(implicit);
    let last = rxp.recv_timeout(HANG_BACKSTOP).expect("the implicit token hung");
    assert_eq!(last.kind(), Kind::Implicit);
    drop(a);
    drop(rx);
    drop(tx2);
    assert!(c.try_acquire().is_none(), "a slot that was given back is not used again");
    drop((last, rp));
    only_the_implicit_token(&c, "after release_all");
    assert_eq!(idle(&f), 2);
    // The global form finds nothing more to return for this pool.
    assert_eq!(c.release_all(), 0);
}

/// §3 "Inspection": `status` counts without blocking; `refill` tops up to
/// `n` and leaves a fuller pool alone; neither accepts a non-fifo.
#[test]
fn s3_status_and_refill() {
    let f = fifo("refill", 3);
    assert_eq!(jobserver::status(&f.path).unwrap(), 3);
    assert_eq!(jobserver::refill(&f.path, 5).unwrap(), RefillReport { idle: 3, added: 2 });
    assert_eq!(jobserver::refill(&f.path, 5).unwrap(), RefillReport { idle: 5, added: 0 });
    assert_eq!(jobserver::refill(&f.path, 4).unwrap(), RefillReport { idle: 5, added: 0 });
    assert_eq!(jobserver::status(&f.path).unwrap(), 5);
    let empty = fifo("refill-empty", 0);
    let empty_path = empty.path.clone();
    // Structural non-blocking check (WP-235 Class C): nobody writes to
    // `empty`, so a blocking read in `status` or `refill` would deadlock and
    // hit the 60s hang backstop.
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let s = jobserver::status(&empty_path).unwrap();
        let r = jobserver::refill(&empty_path, 2).unwrap();
        let _ = tx.send((s, r));
    });
    let (s, r) =
        rx.recv_timeout(HANG_BACKSTOP).expect("status/refill hung on empty fifo (60s backstop)");
    assert_eq!(s, 0);
    assert_eq!(r, RefillReport { idle: 0, added: 2 });
    let p = empty.dir.join("plain");
    std::fs::write(&p, "").unwrap();
    assert!(jobserver::refill(&p, 1).is_err(), "not a fifo");
    assert!(jobserver::status(&p).is_err());
    assert!(jobserver::status(Path::new("/nonexistent/slip-fifo")).is_err());
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// §3 on both transports: with 3 slots and 8 threads that want one, never
/// more than 4 jobs, and 4 at once; every slot comes back with the value it
/// had, one write each.
#[test]
fn slots_bound_the_jobs_and_come_back_unchanged() {
    const JOBS: usize = 400;
    let dir = scratch("both");
    for form in FORMS {
        let mut server = SlotServer::start(form, 3, &dir);
        let pool = Pool::from_makeflags(&server.makeflags());
        assert_eq!(pool.describe().unwrap(), format!("fifo:{}", server.path().display()));
        let (live, peak, left) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(JOBS));
        std::thread::scope(|s| {
            for thread in 0..8 {
                let (pool, live, peak, left) = (&pool, &live, &peak, &left);
                s.spawn(move || {
                    // The first four, whatever the others are quick to do.
                    let mut first = thread < 4;
                    let more = || {
                        let one_less = |n: usize| n.checked_sub(1);
                        left.fetch_update(Ordering::SeqCst, Ordering::SeqCst, one_less).is_ok()
                    };
                    while first || more() {
                        let _token = pool.acquire();
                        peak.fetch_max(live.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                        if std::mem::take(&mut first) {
                            eventually("four jobs at once", || peak.load(Ordering::SeqCst) >= 4);
                        }
                        live.fetch_sub(1, Ordering::SeqCst);
                    }
                });
            }
        });
        assert_eq!(peak.load(Ordering::SeqCst), 4, "{form:?}");
        drop(pool);
        let count = server.wait_held(0);
        assert_eq!(count.unknown, 0, "{form:?}");
        assert!(count.high <= 3, "{form:?}: {count:?}");
        assert_eq!(server.drain(0), server.all(), "{form:?}");
    }
}

/// §3 "A jobserver that fails later": the server ends while two of its slots
/// and the implicit one are held and a fourth job waits. The three go on; the
/// waiting one gets the implicit token and no other; nothing hangs.
#[test]
fn server_that_ends_leaves_the_implicit_token() {
    let dir = scratch("ended");
    let mut server = SlotServer::start(Form::Terminal, 2, &dir);
    let pool = Pool::from_fifo(server.path()).unwrap();
    let implicit = pool.acquire();
    let (a, b) = (pool.acquire(), pool.acquire());
    assert!(matches!((a.kind(), b.kind()), (Kind::Pool(_), Kind::Pool(_))));
    let (tx, rx) = mpsc::channel::<Token>();
    let request = pool.request(move |t| {
        let _ = tx.send(t);
    });
    eventually("the helper waiting", || pool.helper_is_reading());
    server.end();
    eventually("the helper seeing the end", || !pool.helper_is_reading());
    assert!(pool.try_acquire().is_none());
    drop((a, b));
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err(), "a token of the ended server");
    drop(implicit);
    assert_eq!(rx.recv_timeout(HANG_BACKSTOP).unwrap().kind(), Kind::Implicit);
    drop((request, rx));
    only_the_implicit_token(&pool, "after the end");
}

/// §3 "Limits": a character device that is no terminal. `/dev/null` is a
/// server that has ended; `/dev/zero` gives tokens as long as they are asked
/// for, so the caller's `-j` is the bound; `/dev/full` takes none back.
#[test]
fn other_character_devices() {
    only_the_implicit_token(&Pool::from_fifo(Path::new("/dev/null")).unwrap(), "/dev/null");
    let pool = Pool::from_fifo(Path::new("/dev/zero")).unwrap().with_jobs(3);
    assert_eq!((pool.is_free(), pool.jobs()), (false, 3));
    let tokens: Vec<Kind> =
        (0..5).map(|_| pool.acquire()).collect::<Vec<_>>().iter().map(Token::kind).collect();
    assert_eq!(tokens[0], Kind::Implicit);
    assert_eq!(tokens[1..], [Kind::Pool(0); 4]);
    let pool = Pool::from_fifo(Path::new("/dev/full")).unwrap();
    let (implicit, zero) = (pool.acquire(), pool.acquire());
    assert_eq!((implicit.kind(), zero.kind()), (Kind::Implicit, Kind::Pool(0)));
    drop(zero);
    drop(implicit);
    only_the_implicit_token(&pool, "/dev/full after a write that failed");
}

/// §3 "Inspection": a character device is refused, unopened and untouched:
/// its server counts the slots.
#[test]
fn inspection_refuses_a_character_device() {
    let dir = scratch("inspect");
    let mut server = SlotServer::start(Form::Terminal, 3, &dir);
    for path in [server.path().to_owned(), PathBuf::from("/dev/null")] {
        for e in [jobserver::status(&path).unwrap_err(), jobserver::refill(&path, 5).unwrap_err()] {
            let e = e.to_string();
            assert!(
                e.contains("character device") && e.contains("the host's own status command"),
                "{e}"
            );
        }
    }
    let count = server.wait_held(0);
    assert_eq!((count.high, count.returned), (0, 0));
    assert_eq!(server.drain(0), server.all());
}

/// The counting server of these tests, on both transports: a slot taken is
/// counted as held, the same byte comes back, and a server that ended is
/// seen. A machine without pseudo-terminals fails here.
#[test]
fn slot_server_counts_on_both_transports() {
    let dir = scratch("server");
    for form in FORMS {
        let mut server = SlotServer::start(form, 256, &dir);
        let mut client = OpenOptions::new().read(true).write(true).open(server.path()).unwrap();
        let mut slots = [0u8; 256];
        client.read_exact(&mut slots).unwrap();
        server.wait_held(256);
        for slot in slots {
            client.write_all(&[slot]).unwrap();
        }
        let count = server.wait_held(0);
        assert_eq!((count.high, count.unknown), (256, 0), "{form:?}");
        assert_eq!(server.drain(0), server.all(), "{form:?}");
        server.end();
        if form == Form::Terminal {
            assert_eq!(client.read(&mut slots).map_err(|e| e.raw_os_error()).unwrap_or(0), 0);
            assert!(client.write_all(b"x").is_err());
        }
        assert!(!server.path().exists(), "{form:?}");
    }
}
