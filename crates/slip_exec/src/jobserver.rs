//! GNU make jobserver client (`spec/exec.md` §3).
//!
//! Ported from Kiln's `xtask/src/jobs.rs` (`kiln/spec/harness.md`
//! "Jobserver"); both projects are MIT OR Apache-2.0 with the same owner.
//! Kept: the `MAKEFLAGS` parsing, the implicit token, one helper thread that
//! does every blocking `read`, release by `Drop`, [`Pool::release_all`] for
//! the signal path (every byte returned exactly once), and the non-blocking
//! `status`/`refill`. Changed: a waiter is a queue entry served by a
//! delivery callback (so the scheduler can receive its token over its own
//! channel and abandon the request, §3 last paragraph), [`Pool::try_acquire`]
//! reads without blocking, pools register themselves for [`release_all`],
//! and the names use the `SLIP_` prefix. Left out: Kiln's `cargo xtask
//! jobserver` command line (Slip's is a later work package) and the signal
//! thread, which is [`crate::signals`].
//!
//! A [`Pool`] is a connection to the jobserver `MAKEFLAGS` announces (a fifo,
//! or a pseudo-terminal whose other side the server holds), or the "no
//! jobserver" stand-in, in which every acquisition is free and `-j` alone
//! bounds the parallelism. Like make, the process owns one *implicit* token
//! that is not in the pool: one job may run without reading a byte; every
//! further concurrent job holds one byte read from the pool, which its
//! [`Token`] writes back when dropped. An announced jobserver that cannot be
//! used, or that fails later, leaves the implicit token alone: acquisition
//! never becomes free because something went wrong.

mod announced;
mod transport;

pub use announced::{STRICT_VAR, Unusable, announced, strict_from};
use transport::Transport;

use std::collections::{BTreeSet, VecDeque};
use std::io::{self, ErrorKind, Read as _, Write as _};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// The fifo `cargo xtask jobserver` and [`default_fifo`] fall back to.
pub const DEFAULT_FIFO: &str = "/run/slip/jobserver.fifo";

/// The pool size of `scripts/jobserver.sh` when `SLIP_JOBS` is unset.
pub const DEFAULT_POOL_SIZE: usize = 8;

/// How long the end of a pool waits for its helper: reached only if the
/// machine does not run the thread for that long, or a delivery blocks,
/// which it must not. (Shorter for the test of that.)
const SETTLE_BOUND: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 10 });

/// The path of the jobserver `MAKEFLAGS` announces in the `fifo:<path>` form
/// ([`announced`] tells every other form from no jobserver).
pub fn fifo_from_makeflags(flags: &str) -> Option<PathBuf> {
    announced(flags).ok().flatten()
}

/// `MAKEFLAGS` of this process. One that is not UTF-8 is read with
/// replacement characters, so that a jobserver it announces is refused with a
/// warning rather than overlooked.
fn makeflags_env() -> String {
    std::env::var_os("MAKEFLAGS").map_or_else(String::new, |v| v.to_string_lossy().into_owned())
}

/// Opens the jobserver `flags` announces, if they announce one.
fn open_announced(flags: &str) -> Result<Option<(String, Transport)>, Unusable> {
    let Some(path) = announced(flags)? else { return Ok(None) };
    let label = label(&path);
    match Transport::open(&path) {
        Ok(transport) => Ok(Some((label, transport))),
        Err(e) => {
            Err(Unusable { word: format!("--jobserver-auth={label}"), reason: e.to_string() })
        }
    }
}

/// How messages name the jobserver at `path`.
fn label(path: &Path) -> String {
    format!("fifo:{}", path.display())
}

/// Whether [`STRICT_VAR`] is set for this process.
pub fn strict_env() -> bool {
    strict_from(std::env::var_os(STRICT_VAR).as_deref())
}

/// §3 "Strict": in strict mode, an error if `MAKEFLAGS` announces a jobserver
/// that cannot be used, tried by opening it. A program calls this before it
/// does anything. Without strict mode it looks at nothing.
pub fn check_strict() -> Result<(), String> {
    if !strict_env() {
        return Ok(());
    }
    match open_announced(&makeflags_env()) {
        Ok(_) => Ok(()),
        Err(e) => Err(format!("{e} ({STRICT_VAR} is set)")),
    }
}

/// `slip: warning: <text>`, once per process for one jobserver (`about`, the
/// value of its word): a program connects more than once in a run.
fn warn_once(about: &str, text: &str) {
    static WARNED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    if WARNED.lock().unwrap_or_else(PoisonError::into_inner).insert(about.to_owned()) {
        say(format_args!("slip: warning: {text}"));
    }
}

/// [`Pool::from_makeflags`]'s warning for an announced jobserver that cannot
/// be used, for a caller that only passes the jobserver on.
pub fn warn_unusable(e: &Unusable) {
    let about = e.word.split_once('=').map_or(e.word.as_str(), |(_, v)| v);
    warn_once(about, &format!("{e}; running one job at a time"));
}

/// The fifo an inspection command addresses: `MAKEFLAGS`' `fifo:` path,
/// else `$SLIP_JOBSERVER_FIFO`, else [`DEFAULT_FIFO`].
pub fn default_fifo() -> PathBuf {
    resolve_fifo(
        std::env::var("MAKEFLAGS").ok().as_deref(),
        std::env::var_os("SLIP_JOBSERVER_FIFO").map(PathBuf::from),
    )
}

/// [`default_fifo`] from explicit values (`MAKEFLAGS`, `SLIP_JOBSERVER_FIFO`).
pub fn resolve_fifo(makeflags: Option<&str>, fifo_var: Option<PathBuf>) -> PathBuf {
    makeflags
        .and_then(fifo_from_makeflags)
        .or(fifo_var.filter(|p| !p.as_os_str().is_empty()))
        .unwrap_or_else(|| PathBuf::from(DEFAULT_FIFO))
}

/// The pool size an inspection command assumes: `$SLIP_JOBS`, else
/// [`DEFAULT_POOL_SIZE`]. A value that is not a number is an error.
pub fn default_pool_size() -> Result<usize, String> {
    resolve_pool_size(std::env::var("SLIP_JOBS").ok().as_deref())
}

/// [`default_pool_size`] from an explicit `SLIP_JOBS` value.
pub fn resolve_pool_size(jobs_var: Option<&str>) -> Result<usize, String> {
    match jobs_var {
        None => Ok(DEFAULT_POOL_SIZE),
        Some(v) => v.trim().parse().map_err(|_| format!("bad SLIP_JOBS `{v}`")),
    }
}

/// The number of cores available to this process (at least 1): the default
/// `-j`.
pub fn available_cores() -> usize {
    std::thread::available_parallelism().map_or(1, NonZeroUsize::get)
}

/// One line on stderr that never panics: stderr may be a pipe whose reader
/// is gone (EPIPE), where `eprintln!` panics.
pub(crate) fn say(args: std::fmt::Arguments<'_>) {
    let _ = writeln!(io::stderr(), "{args}");
}

/// A jobserver connection (or the "no jobserver" stand-in) and the `-j`
/// bound. Cloning shares the connection. When the last clone and the last
/// [`Request`] are gone, no byte is left in this process but those of live
/// tokens (§3 "Exit").
#[derive(Debug, Clone)]
pub struct Pool {
    shared: Option<Arc<Owner>>,
    jobs: usize,
}

/// Those who can ask for tokens; dropped with the last of them.
#[derive(Debug)]
struct Owner(Arc<Shared>);

impl std::ops::Deref for Owner {
    type Target = Arc<Shared>;

    fn deref(&self) -> &Arc<Shared> {
        &self.0
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.0.close();
    }
}

struct Shared {
    /// How messages name it.
    label: String,
    /// Absent for an announced jobserver that cannot be used.
    transport: Option<Transport>,
    state: Mutex<State>,
    /// The helper waiting for a request.
    helper: Condvar,
    /// `reading` or `delivering` was cleared ([`Shared::settle`] waits on it).
    settled: Condvar,
    /// Test only, in milliseconds: how long the helper keeps a byte before it
    /// looks who wants it, and again before it delivers it.
    #[cfg(test)]
    slow_reader: std::sync::atomic::AtomicU64,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared").field("label", &self.label).finish_non_exhaustive()
    }
}

type Deliver = Box<dyn FnOnce(Token) + Send>;

// Independent flags of one mutex-guarded state machine.
#[allow(clippy::struct_excessive_bools)]
struct State {
    implicit_free: bool,
    /// Requests not yet served, oldest first.
    pending: VecDeque<(u64, Deliver)>,
    next_id: u64,
    helper_started: bool,
    /// The connection failed, or there never was one: nothing is read any
    /// more, and the implicit token alone serves requests.
    broken: bool,
    /// It failed because the server ended: nobody is left to give a byte
    /// back to.
    ended: bool,
    /// Bytes that could not be given back although the server is there.
    lost: usize,
    /// Pool bytes held by live tokens, including tokens delivered but not
    /// yet received (returned by [`Pool::release_all`]).
    held: Vec<u8>,
    /// [`Pool::release_all`] ran: tokens dropped later return nothing, and
    /// nothing is read any more (the process is exiting).
    released: bool,
    /// Nobody can ask any more ([`Owner`] was dropped).
    closing: bool,
    /// The helper is in (or just back from) a `read`, so it may hold a byte
    /// nobody has accounted for yet.
    reading: bool,
    /// The helper hands a token over: if nobody takes it, the helper drops
    /// it, which gives the byte back.
    delivering: bool,
    /// The helper, while it runs.
    helper_thread: Option<ThreadId>,
}

/// A held parallelism slot; dropping it releases it, on every path.
#[derive(Debug)]
pub struct Token {
    kind: Kind,
    shared: Option<Arc<Shared>>,
}

/// What a [`Token`] stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// No jobserver: nothing to give back.
    Free,
    /// The process's own token, not in the pool.
    Implicit,
    /// One byte read from the pool; the same byte is written back on release.
    Pool(u8),
}

impl Token {
    /// What this token stands for.
    pub fn kind(&self) -> Kind {
        self.kind
    }
}

/// An outstanding [`Pool::request`]. Dropping it abandons the request: if
/// its token has not been delivered yet, it never will be, and a byte the
/// helper reads for it afterwards goes straight back.
#[derive(Debug)]
pub struct Request {
    shared: Option<Arc<Owner>>,
    id: u64,
}

impl Request {
    /// Whether the token has not been delivered yet.
    pub fn is_pending(&self) -> bool {
        let Some(sh) = &self.shared else { return false };
        sh.lock().pending.iter().any(|(id, _)| *id == self.id)
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        let Some(sh) = &self.shared else { return };
        let removed = {
            let mut st = sh.lock();
            st.pending.iter().position(|(id, _)| *id == self.id).and_then(|i| st.pending.remove(i))
        };
        // The callback (and whatever it owns) is dropped outside the lock.
        drop(removed);
    }
}

/// The pools of this process, for [`release_all`] (the signal path).
static POOLS: Mutex<Vec<Weak<Shared>>> = Mutex::new(Vec::new());

impl Pool {
    /// No jobserver: every acquisition is free; `-j` is the number of cores.
    pub fn none() -> Self {
        Self { shared: None, jobs: available_cores() }
    }

    /// The jobserver this process inherited through `MAKEFLAGS` (§3). One
    /// that is announced and cannot be used (another form than
    /// `fifo:<path>`, a path that is neither a fifo nor a character device or
    /// cannot be opened) gives one warning and a pool with the implicit token
    /// alone; without one it is [`Pool::none`].
    pub fn from_env() -> Self {
        Self::from_makeflags(&makeflags_env())
    }

    /// [`Pool::from_env`] for an explicit `MAKEFLAGS` value.
    pub fn from_makeflags(flags: &str) -> Self {
        match open_announced(flags) {
            Ok(None) => Self::none(),
            Ok(Some((label, transport))) => Self::over(label, Some(transport)),
            Err(e) => {
                warn_unusable(&e);
                Self::over("unusable, one job at a time".to_owned(), None)
            }
        }
    }

    /// Connects to the fifo or character device at `path`, opened
    /// read+write. An error if it is neither or cannot be opened.
    pub fn from_fifo(path: &Path) -> io::Result<Self> {
        Ok(Self::over(label(path), Some(Transport::open(path)?)))
    }

    fn over(label: String, transport: Option<Transport>) -> Self {
        let shared = Arc::new(Shared {
            label,
            state: Mutex::new(State {
                implicit_free: true,
                pending: VecDeque::new(),
                next_id: 0,
                helper_started: false,
                broken: transport.is_none(),
                ended: false,
                lost: 0,
                held: Vec::new(),
                released: false,
                closing: false,
                reading: false,
                delivering: false,
                helper_thread: None,
            }),
            transport,
            helper: Condvar::new(),
            settled: Condvar::new(),
            #[cfg(test)]
            slow_reader: std::sync::atomic::AtomicU64::new(0),
        });
        let mut pools = POOLS.lock().unwrap_or_else(PoisonError::into_inner);
        pools.retain(|w| w.strong_count() > 0);
        pools.push(Arc::downgrade(&shared));
        drop(pools);
        Self { shared: Some(Arc::new(Owner(shared))), jobs: available_cores() }
    }

    /// The same pool with `-j` set to `jobs` (at least 1).
    #[must_use]
    pub fn with_jobs(mut self, jobs: usize) -> Self {
        self.jobs = jobs.max(1);
        self
    }

    /// The `-j` bound: an upper bound on concurrent jobs, which the pool can
    /// only lower. The scheduler enforces it; the pool only carries it.
    pub fn jobs(&self) -> usize {
        self.jobs
    }

    /// `fifo:<path>`, or that the announced jobserver is unusable; `None`
    /// without a jobserver.
    pub fn describe(&self) -> Option<String> {
        self.shared.as_ref().map(|s| s.label.clone())
    }

    /// Whether acquisition is free: no jobserver was announced.
    pub fn is_free(&self) -> bool {
        self.shared.is_none()
    }

    /// Whether the helper thread is currently inside (or just returning from)
    /// its blocking `read` (test synchronisation only, WP-235).
    #[doc(hidden)]
    pub fn helper_is_reading(&self) -> bool {
        self.shared.as_ref().is_some_and(|sh| sh.lock().reading)
    }

    /// Number of currently queued pending requests (test synchronisation only,
    /// WP-235).
    #[doc(hidden)]
    pub fn pending_count(&self) -> usize {
        self.shared.as_ref().map_or(0, |sh| sh.lock().pending.len())
    }

    /// Blocks until a slot is available: the implicit token if it is free,
    /// else one byte from the pool. Without a jobserver it returns at once.
    pub fn acquire(&self) -> Token {
        if let Some(t) = self.fast_path() {
            return t;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let request = self.request(move |t| {
            let _ = tx.send(t);
        });
        let token = rx.recv();
        drop(request);
        token.unwrap_or_else(|_| {
            // The delivery callback is only dropped undelivered by the
            // request's own `Drop`, which has not run yet.
            unreachable!("jobserver: a request was dropped without delivery")
        })
    }

    /// A slot if one is available now, without blocking: the implicit token,
    /// a free token without a jobserver, or a byte that is there at this
    /// moment (read without blocking). `None` otherwise.
    pub fn try_acquire(&self) -> Option<Token> {
        if let Some(t) = self.fast_path() {
            return Some(t);
        }
        let sh = self.shared.as_ref()?;
        // Under the lock, so `release_all` cannot run between the read and
        // the byte being accounted for in `held`.
        let mut st = sh.lock();
        if st.broken || st.released {
            return None;
        }
        match sh.transport.as_ref()?.take_now() {
            Ok(slot) => slot.map(|b| {
                st.held.push(b);
                Token { kind: Kind::Pool(b), shared: Some(Arc::clone(sh)) }
            }),
            Err(e) => {
                sh.fail(&mut st, &e, "cannot take a slot");
                None
            }
        }
    }

    /// Asks for a token and returns at once. The token is handed to
    /// `deliver` exactly once, on whichever thread makes it available (the
    /// caller's if one is available now, the helper thread after a read, or
    /// the thread dropping another token), so `deliver` must not block: the
    /// intended use is a send on the scheduler's own channel. Dropping the
    /// returned [`Request`] before delivery abandons it. Requests are served
    /// in order.
    pub fn request(&self, deliver: impl FnOnce(Token) + Send + 'static) -> Request {
        let Some(sh) = &self.shared else {
            deliver(Token { kind: Kind::Free, shared: None });
            return Request { shared: None, id: 0 };
        };
        let mut st = sh.lock();
        if st.implicit_free {
            st.implicit_free = false;
            drop(st);
            deliver(Token { kind: Kind::Implicit, shared: Some(Arc::clone(sh)) });
            return Request { shared: None, id: 0 };
        }
        let id = st.next_id;
        st.next_id += 1;
        st.pending.push_back((id, Box::new(deliver)));
        // With nothing left to read from, the implicit token serves it.
        if !(st.broken || st.released) {
            if st.helper_started {
                sh.helper.notify_one();
            } else {
                st.helper_started = true;
                // Not an `Owner`: the helper does not keep the pool alive.
                let shared: Arc<Shared> = Arc::clone(sh);
                let spawned = std::thread::Builder::new()
                    .name("jobserver".into())
                    .spawn(move || shared.help());
                if let Err(e) = spawned {
                    sh.fail(&mut st, &e, "cannot start the thread that waits for a slot");
                }
            }
        }
        drop(st);
        Request { shared: Some(Arc::clone(sh)), id }
    }

    /// Writes every pool byte this process holds (by live tokens, delivered
    /// or not) back and returns how many. Afterwards dropping a token
    /// returns nothing, and only the implicit token can be had: it is the
    /// last act of an interrupted process (§7).
    /// Idempotent, so each byte goes back exactly once.
    pub fn release_all(&self) -> usize {
        self.shared.as_ref().map_or(0, |sh| sh.release_all())
    }

    fn fast_path(&self) -> Option<Token> {
        let Some(sh) = &self.shared else { return Some(Token { kind: Kind::Free, shared: None }) };
        let mut st = sh.lock();
        if !st.implicit_free {
            return None;
        }
        st.implicit_free = false;
        Some(Token { kind: Kind::Implicit, shared: Some(Arc::clone(sh)) })
    }
}

/// [`Pool::release_all`] for every pool of this process; returns the bytes
/// written back. The signal path (§7) calls it after the children are dead.
pub fn release_all() -> usize {
    let pools: Vec<Arc<Shared>> = POOLS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter_map(Weak::upgrade)
        .collect();
    pools.iter().map(|sh| sh.release_all()).sum()
}

impl Shared {
    /// The state is a handful of counters and queues updated atomically
    /// under the lock, so a poisoned lock still holds a consistent value.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Gives `byte` back, unless the server has ended.
    fn give_back(&self, st: &mut State, byte: u8) {
        let Some(transport) = &self.transport else { return };
        if st.ended {
            return;
        }
        if let Err(e) = transport.give(byte) {
            if !transport::is_end(&e) {
                st.lost += 1;
            }
            self.fail(st, &e, "cannot give a slot back");
        }
    }

    /// The connection failed (warned once): nothing is read any more, jobs
    /// that run finish, and the requests wait for the implicit token.
    fn fail(&self, st: &mut State, e: &io::Error, what: &str) {
        if st.broken {
            return;
        }
        st.broken = true;
        st.ended = transport::is_end(e);
        let cause = if st.ended { "the server has ended".to_owned() } else { what.to_owned() };
        warn_once(
            &self.label,
            &format!("jobserver {}: {cause} ({e}); running one job at a time", self.label),
        );
    }

    fn release_all(&self) -> usize {
        let returned = {
            let mut st = self.lock();
            st.released = true;
            let bytes = std::mem::take(&mut st.held);
            for &b in &bytes {
                self.give_back(&mut st, b);
            }
            bytes.len()
        };
        self.settle();
        returned
    }

    /// Nobody can ask for a token any more.
    fn close(&self) {
        self.lock().closing = true;
        self.settle();
        let st = self.lock();
        if st.lost > 0 {
            say(format_args!(
                "slip: warning: jobserver {}: {} slot(s) not given back",
                self.label, st.lost
            ));
        }
    }

    /// Ends the helper, which nobody needs any more, and waits until it holds
    /// no byte. It may be waiting for a slot for a request that was served
    /// otherwise, or handing one to a receiver that is gone; if the process
    /// ended now, that byte would never be given back.
    fn settle(&self) {
        let mut st = self.lock();
        self.helper.notify_all();
        if let Some(transport) = &self.transport {
            transport.stop();
        }
        // A delivery that drops the last user of the pool comes here on the
        // helper itself, which must not wait for its own end.
        if st.helper_thread == Some(std::thread::current().id()) {
            return;
        }
        let deadline = Instant::now() + SETTLE_BOUND;
        while st.reading || st.delivering {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                drop(st);
                say(format_args!(
                    "slip: warning: jobserver {}: the thread that waits for a slot did not end \
                     within {} s; a slot it holds is lost",
                    self.label,
                    SETTLE_BOUND.as_secs()
                ));
                return;
            }
            st = self.settled.wait_timeout(st, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    #[cfg(test)]
    fn wait_slowly(&self) {
        let ms = self.slow_reader.load(std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(ms));
    }

    /// The helper thread: reads one byte per pending request and delivers it
    /// to the oldest; a byte nobody waits for any more goes straight back.
    /// Ends when nobody can ask any more, after [`Pool::release_all`], or when
    /// the connection fails.
    fn help(self: &Arc<Self>) {
        let Some(transport) = &self.transport else { return };
        let mut st = self.lock();
        st.helper_thread = Some(std::thread::current().id());
        loop {
            while !(st.released || st.broken || st.closing) && st.pending.is_empty() {
                st = self.helper.wait(st).unwrap_or_else(PoisonError::into_inner);
            }
            if st.released || st.broken || st.closing {
                return;
            }
            st.reading = true;
            drop(st);
            let taken = transport.take();
            #[cfg(test)]
            self.wait_slowly();
            st = self.lock();
            let mut served = None;
            match taken {
                Ok(Some(b)) => {
                    let next = if st.released { None } else { st.pending.pop_front() };
                    if let Some((_, deliver)) = next {
                        st.held.push(b);
                        served = Some((deliver, b));
                    } else {
                        self.give_back(&mut st, b);
                    }
                }
                // Stopped: nobody asks any more.
                Ok(None) => {}
                Err(e) => self.fail(&mut st, &e, "cannot take a slot"),
            }
            // Only now, under the same lock: whoever sees `reading` clear
            // knows that the byte is back or accounted for in `held`.
            st.reading = false;
            st.delivering = served.is_some();
            self.settled.notify_all();
            if let Some((deliver, b)) = served {
                drop(st);
                #[cfg(test)]
                self.wait_slowly();
                deliver(Token { kind: Kind::Pool(b), shared: Some(Arc::clone(self)) });
                st = self.lock();
                st.delivering = false;
                self.settled.notify_all();
            }
        }
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        let Some(sh) = &self.shared else { return };
        let mut st = sh.lock();
        match self.kind {
            Kind::Free => {}
            Kind::Implicit => {
                if let Some((_, deliver)) = st.pending.pop_front() {
                    // Hand it to the oldest waiter; a read the helper may
                    // have in flight for it then goes straight back.
                    drop(st);
                    deliver(Token { kind: Kind::Implicit, shared: Some(Arc::clone(sh)) });
                } else {
                    st.implicit_free = true;
                }
            }
            Kind::Pool(b) => {
                if st.released {
                    // `release_all` already wrote this byte back.
                    return;
                }
                // After a failure a slot that ends is not handed on: jobs
                // that ran keep theirs, new ones get the implicit token.
                let next = if st.broken { None } else { st.pending.pop_front() };
                if let Some((_, deliver)) = next {
                    // Still held, now by the waiter.
                    drop(st);
                    deliver(Token { kind: Kind::Pool(b), shared: Some(Arc::clone(sh)) });
                } else {
                    if let Some(i) = st.held.iter().position(|&h| h == b) {
                        st.held.swap_remove(i);
                    }
                    sh.give_back(&mut st, b);
                }
            }
        }
    }
}

// ----- inspection (`cargo xtask jobserver status|refill`) ------------------

/// What [`refill`] found and did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefillReport {
    /// Idle tokens found.
    pub idle: usize,
    /// Tokens written on top of the ones put back.
    pub added: usize,
}

/// Counts the idle tokens of the fifo without blocking: reads until the fifo
/// would block and writes the same bytes back. An error for a character
/// device: its server counts the slots.
pub fn status(fifo: &Path) -> io::Result<usize> {
    drain_and_refill(fifo, None).map(|r| r.idle)
}

/// Tops the pool up to `jobs` idle tokens without blocking (a pool above
/// `jobs` is left alone). Only correct while no client holds tokens: tokens
/// in use come back on top of the refill.
pub fn refill(fifo: &Path, jobs: usize) -> io::Result<RefillReport> {
    drain_and_refill(fifo, Some(jobs))
}

fn drain_and_refill(path: &Path, target: Option<usize>) -> io::Result<RefillReport> {
    let mut f = transport::open_to_inspect(path)?;
    let mut got = Vec::new();
    let mut buf = [0u8; 64];
    loop {
        match f.read(&mut buf) {
            // Opened read+write, so there is always a writer: 0 cannot be
            // EOF, but stop rather than spin.
            Ok(0) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => {
                // Put back what was taken before failing.
                let _ = f.write_all(&got);
                return Err(e);
            }
        }
    }
    let idle = got.len();
    let added = target.map_or(0, |t| t.saturating_sub(idle));
    got.resize(idle + added, b'+');
    f.write_all(&got)?;
    Ok(RefillReport { idle, added })
}

#[cfg(test)]
mod tests;
