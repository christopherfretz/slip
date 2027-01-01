//! The coordinator: scheduling and supervision (`spec/exec.md` §5–§7).
//! Work package WP-009.
//!
//! [`run`] runs one phase over a list of observers. It starts workers
//! (`WorkerCommand`), hands each a `Job` over the protocol of §5.2, checks
//! every answer, applies §5.4 (including the shard the coordinator writes
//! for a worker that could not), feeds the sampled resident sizes to
//! [`Admission`] and acts on its decisions, and publishes the run record.
//!
//! **How the loop waits.** Every source of progress is a message on one
//! channel that the loop alone receives from: each worker has a thread
//! reading its standard output (one message per frame, then end of
//! output), a thread copying its standard error to the attempt's log (then
//! end of output), and a thread writing to its standard input (so a worker
//! that does not read can never block the loop); a token is delivered into
//! the channel by the jobserver ([`jobserver::Pool::request`]); the signal
//! path's cleanup ([`cleanup_on_signal`]) sends a cancellation. The loop
//! blocks in `recv_timeout` until the next sampling instant
//! ([`Options::sample_interval`]), at which it samples the running workers,
//! checks the time limit and reaps exited children (there is no portable
//! safe way to be woken by a child's exit; its end of output usually
//! arrives first). While a worker is known to be ending (its output ended
//! but it is not reaped, or its input was closed) the wait is at most
//! 5 ms. Nothing else blocks: the loop never reads, writes or waits on a
//! child directly. The rules in detail, the removal of the workers' `tmp/`
//! entries and [`Summary::outcomes`] included, are `spec/exec.md` §5.6 and
//! §7.1; the interface is §5.7.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fmt;
use std::fs::File;
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use slip_model::formats::{MESSAGE_MAX, clip_message, content_id};
use slip_model::{
    Digest, End, Job as JobRecord, Observer, Outcome, Phase, Run, RunRecord, Shard, Status,
    VerifyWork,
};

use crate::admission::{self, Admission, Decision, JobKey, Pick};
use crate::jobserver::{self, Token};
use crate::process::{self, Child, Io, Killed, Limits, Sample, Sampler};
use crate::store::{Store, StoreError};
use crate::worker::{
    FRAME_MAX, ImageIdentity, Job, PROTOCOL, Post, ToCoordinator, ToWorker, read_frame, write_frame,
};
use crate::{progress, signals};

mod verify_ratio;
use verify_ratio::{Ratio, VerifyRatio};

/// `--observer-timeout` by default (§5.4).
pub const DEFAULT_OBSERVER_TIMEOUT: Duration = Duration::from_hours(1);

/// How long after a worker is reaped the coordinator waits for its output
/// and error streams to end (a descendant may hold them) before it
/// finishes the attempt with what it has.
const PIPE_GRACE: Duration = Duration::from_secs(1);

/// How long a worker whose input was closed may take to exit before it is
/// killed.
const EXIT_GRACE: Duration = Duration::from_secs(5);

/// How long the cancellation waits for the workers to be reaped.
const CANCEL_REAP: Duration = Duration::from_secs(10);

/// How long [`cleanup_on_signal`] waits for the runs in progress to write
/// their run records.
const CANCEL_WAIT: Duration = Duration::from_secs(3);

/// The poll while a worker is ending.
const ENDING_POLL: Duration = Duration::from_millis(5);

/// How a worker is started (§5.1): `program args…` with the variables of
/// `env_remove` removed from the inherited environment. The arguments carry
/// the worker's own `--worker-jobs` and stack size; the protocol does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerCommand {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// Variables the worker must not inherit.
    pub env_remove: Vec<OsString>,
}

/// The parameters of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// `-j`: at most this many jobs run at once (at least 1; also bounded
    /// by the token pool's own `jobs()`).
    pub jobs: usize,
    pub admission: admission::Config,
    /// `--observer-timeout`; `None` disables it.
    pub observer_timeout: Option<Duration>,
    /// Jobs given to one worker process before it is replaced (at least 1).
    /// Must not exceed the worker's own limit carried in
    /// [`WorkerCommand::args`].
    pub worker_jobs: u64,
    /// §4 sampling interval (at least 1 ms).
    pub sample_interval: Duration,
    /// The run record's `tool_slip` and `tool_kiln`.
    pub tool_slip: String,
    pub tool_kiln: String,
    /// Optional coordinator executable identity hint sent once to each new
    /// worker before its first job (WP-482, §5.2).
    pub image_identity: Option<ImageIdentity>,
    /// Which shards are no answer, so that the job runs again (WP-1119).
    pub again: Option<Again>,
}

/// A job whose shard `asks` for it runs again, each time in a process that has run no
/// job, at most `most` times more. Nothing of such a shard is kept. The last one is the
/// job's, whatever it says (`spec/landed/migrate/WP-1119.md`).
#[derive(Debug, Clone, Copy)]
pub struct Again {
    /// What was not the same, for the log.
    pub asks: fn(&Shard) -> Option<String>,
    pub most: u64,
}

impl PartialEq for Again {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::fn_addr_eq(self.asks, other.asks) && self.most == other.most
    }
}

impl Eq for Again {}

impl Options {
    /// `jobs` and `admission` with every other parameter at its default.
    pub fn new(jobs: usize, admission: admission::Config) -> Self {
        Self {
            jobs,
            admission,
            observer_timeout: Some(DEFAULT_OBSERVER_TIMEOUT),
            worker_jobs: 1,
            sample_interval: process::SAMPLE_INTERVAL,
            tool_slip: String::new(),
            tool_kiln: String::new(),
            image_identity: None,
            again: None,
        }
    }
}

/// What a finished run did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    /// The run record as published.
    pub run: RunRecord,
    pub run_path: PathBuf,
    /// Final shards by status (`Status as usize`).
    pub statuses: [u64; 4],
    /// Run-record jobs by end (`End as usize`).
    pub ends: [u64; 5],
    /// The final shard of each observer given to [`run`], in that order
    /// (plan order).
    pub outcomes: Vec<ObserverOutcome>,
    /// The observers that ran again ([`Options::again`]), in that order.
    pub again: Vec<RanAgain>,
}

/// An observer whose job ran again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RanAgain {
    pub observer: Digest,
    /// How often, after its first run.
    pub times: u64,
    /// Its last shard asks for it too.
    pub still: bool,
}

/// What one observer's final shard says (WP-018).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObserverOutcome {
    pub observer: Digest,
    /// The shard's `outcome.status`.
    pub status: Status,
    /// The first line of the shard's `outcome.message` (`str::lines`);
    /// empty if the message is.
    pub message: String,
}

/// Why [`run`] did not finish.
#[derive(Debug)]
pub enum PoolError {
    Store(StoreError),
    Io(io::Error),
    /// [`run_with`] was given a phase and a [`JobExtra`] that the task
    /// refuses (§5.2): a mistake of the caller, not bad input. Nothing was
    /// started. The text says which combination.
    Refused(&'static str),
    /// Interrupted by `SIGINT` or `SIGTERM` (§7). The run record with the
    /// remaining jobs `cancelled` was published (best effort).
    Cancelled,
}

impl fmt::Display for PoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PoolError::Store(e) => write!(f, "{e}"),
            PoolError::Io(e) => write!(f, "{e}"),
            PoolError::Refused(what) => f.write_str(what),
            PoolError::Cancelled => write!(f, "interrupted"),
        }
    }
}

impl std::error::Error for PoolError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PoolError::Store(e) => Some(e),
            PoolError::Io(e) => Some(e),
            PoolError::Refused(_) | PoolError::Cancelled => None,
        }
    }
}

impl From<StoreError> for PoolError {
    fn from(e: StoreError) -> Self {
        PoolError::Store(e)
    }
}

impl From<io::Error> for PoolError {
    fn from(e: io::Error) -> Self {
        PoolError::Io(e)
    }
}

// ----- cancellation from the signal path -------------------------------------

/// A run in progress, as the signal path sees it.
#[derive(Debug)]
struct Active {
    wake: Mutex<Option<Sender<Event>>>,
    done: Mutex<bool>,
    finished: Condvar,
    /// The store's `tmp/` directory.
    tmp: PathBuf,
    /// The workers started whose `tmp/` entries have not been removed yet.
    workers: Mutex<Vec<u32>>,
}

static ACTIVE: Mutex<Vec<Arc<Active>>> = Mutex::new(Vec::new());

/// Registered for the life of a [`run`]; marks it done on every path.
struct ActiveGuard(Arc<Active>);

impl ActiveGuard {
    fn register(wake: Sender<Event>, tmp: PathBuf) -> Self {
        let a = Arc::new(Active {
            wake: Mutex::new(Some(wake)),
            done: Mutex::new(false),
            finished: Condvar::new(),
            tmp,
            workers: Mutex::new(Vec::new()),
        });
        ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).push(Arc::clone(&a));
        Self(a)
    }
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.wake.lock().unwrap_or_else(PoisonError::into_inner).take();
        *self.0.done.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.0.finished.notify_all();
        ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).retain(|a| !Arc::ptr_eq(a, &self.0));
    }
}

/// The callback for [`signals::install`] of a process that runs phases on
/// `store` (§7): tells every [`run`] in progress that it is cancelled,
/// waits (at most 3 s) for each to write its run record with the remaining
/// jobs `cancelled`, removes the `tmp/` entries of every worker those runs
/// started that they have not removed themselves (the signal path has
/// killed them all by then), then removes the store's own `tmp/` files and
/// lock ([`crate::store::cleanup_on_signal`]). Never panics.
pub fn cleanup_on_signal(store: &Store) -> impl FnOnce() + Send + 'static {
    let store_cleanup = crate::store::cleanup_on_signal(store);
    move || {
        let active = wait_for_cancelled_runs(CANCEL_WAIT);
        for a in &active {
            let pids =
                std::mem::take(&mut *a.workers.lock().unwrap_or_else(PoisonError::into_inner));
            for pid in pids {
                // Best effort: the next exclusive open removes what is left.
                let _ = crate::store::remove_entries_of(&a.tmp, pid);
            }
        }
        store_cleanup();
    }
}

/// Cancels every run in progress and waits for them (at most `bound`);
/// returns them.
fn wait_for_cancelled_runs(bound: Duration) -> Vec<Arc<Active>> {
    let active: Vec<Arc<Active>> = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner).clone();
    for a in &active {
        if let Some(tx) = a.wake.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
            let _ = tx.send(Event::Cancel);
        }
    }
    let deadline = Instant::now() + bound;
    'runs: for a in &active {
        let mut done = a.done.lock().unwrap_or_else(PoisonError::into_inner);
        while !*done {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break 'runs;
            }
            done = a.finished.wait_timeout(done, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
    active
}

// ----- the loop ---------------------------------------------------------------

/// What the loop receives.
#[derive(Debug)]
enum Event {
    Token(Token),
    /// One frame of a worker's output, decoded, or why it could not be.
    Message {
        worker: u64,
        message: Result<ToCoordinator, String>,
    },
    /// The worker's output ended (or nothing more will be read from it).
    Stdout {
        worker: u64,
    },
    /// The worker's error stream ended.
    Stderr {
        worker: u64,
    },
    Cancel,
}

/// Where a worker's standard error goes: the current attempt's log.
type LogSink = Arc<Mutex<Option<File>>>;

#[derive(Debug)]
struct Worker {
    serial: u64,
    child: Child,
    /// Its pid while its `tmp/` entries are not removed yet; `None` once
    /// they are (it was reaped, or killed for good by `abandon`).
    unclean: Option<u32>,
    /// Frames for its standard input; `None` once closed.
    input: Option<Sender<Vec<u8>>>,
    log: LogSink,
    ready: bool,
    /// Jobs given to it.
    served: u64,
    job: Option<Attempt>,
    /// When its output ended.
    stdout_done_at: Option<Instant>,
    stderr_done: bool,
    status: Option<ExitStatus>,
    reaped_at: Option<Instant>,
    /// Its input was closed while it had no job.
    closed_at: Option<Instant>,
    /// It violated the protocol or failed: never given another job.
    spent: bool,
}

/// One attempt at one observer, running on a worker.
#[derive(Debug)]
struct Attempt {
    key: JobKey,
    number: u64,
    /// The job's token: dropped when the attempt is finished.
    token: Token,
    started: Instant,
    queued_ns: u64,
    estimate: u64,
    /// Largest sampled resident size while it ran.
    peak: u64,
    /// The worker's first job (its `VmHWM` is the job's own).
    first: bool,
    log: PathBuf,
    /// How it ends, once the coordinator knows and waits for the process.
    ending: Option<Ending>,
    /// What the run says of it (`crate::progress`).
    said: progress::Job,
}

#[derive(Debug, Clone)]
enum Ending {
    /// A crash (§5.4 row 2): the message is the reason; the log's end is
    /// added when the attempt is finished.
    Crash(String),
    /// Killed at its cap; retried (alone) or not.
    Cap { retry: bool, reason: String },
    /// Killed for pressure: requeued, not an attempt.
    Pressure,
    /// Killed for the time limit.
    Time(String),
}

/// How an attempt is finished.
#[derive(Debug)]
enum Finish {
    Done {
        shard: Digest,
        status: Status,
        /// The first line of the shard's message.
        message: String,
        cpu_ns: u64,
        peak_rss: u64,
        verify: Option<VerifyWork>,
        /// Why its job is to run again, and the process that says so.
        asks: Option<(String, u32)>,
    },
    /// The worker answered `Failed`.
    Failed(String),
    Ended(Ending),
}

#[derive(Debug, Clone, Default)]
struct JobState {
    /// The attempt number of the next run.
    attempt: u64,
    crash_retried: bool,
    /// The final shard's status and the first line of its message, once
    /// there is one.
    status: Option<(Status, String)>,
    /// How often it ran again ([`Options::again`]).
    again: u64,
    /// The process of the last shard that asked for it.
    asked_by: Option<u32>,
}

struct Coordinator<'a> {
    store: &'a Store,
    plan: Digest,
    observers: &'a [Observer],
    phase: Phase,
    round: u64,
    extra: &'a JobExtra,
    worker: &'a WorkerCommand,
    options: &'a Options,
    tokens: &'a jobserver::Pool,
    sampler: &'a dyn Sampler,
    jobs: usize,
    interval: Duration,
    worker_jobs: u64,

    tx: Sender<Event>,
    active: Arc<Active>,
    admission: Admission,
    /// What the jobs of this phase need for their map's peak, if it is a verify.
    verify_ratio: VerifyRatio,
    state: Vec<JobState>,
    workers: Vec<Worker>,
    next_serial: u64,
    request: Option<jobserver::Request>,
    running: usize,
    cancelled: bool,
    /// What the command's run is told, if there is one.
    progress: progress::Jobs,
    /// Since when no pending job fits in the memory budget beside those that
    /// run, and how many do.
    no_room: Option<(Instant, usize)>,

    t0: Instant,
    started_unix_ns: u64,
    records: Vec<JobRecord>,
    workers_max: u64,
    peak_rss_sum: u64,
}

/// The optional fields of protocol 6 (§5.2), the same for every job of a run:
/// what [`run_with`] puts in each [`Job`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobExtra {
    /// Only for phase `map` (mutually exclusive with `files`): the content id
    /// of a `TRFM` container in the store.
    pub transform: Option<Digest>,
    /// Required for phase `verify`, refused for `map`.
    pub post: Option<Post>,
    /// Only for phase `map` (mutually exclusive with `transform`): the content
    /// id of an encoded `Ownership` blob (version 3 form) in the store.
    pub files: Option<Digest>,
    /// Only for phase `map`: the content id of an `IMAG` container in the
    /// store whose single overlay the map job observes (`spec/edits.md` §8, M4).
    pub base_image: Option<Digest>,
}

/// [`run_with`] with none of [`JobExtra`]'s fields: a map phase of
/// `spec/model.md` §8.5. (Phase `verify` needs a `post` and is refused.)
#[allow(clippy::too_many_arguments)]
pub fn run(
    store: &Store,
    plan_id: &Digest,
    observers: &[Observer],
    phase: Phase,
    round: u64,
    worker: &WorkerCommand,
    options: &Options,
    tokens: &jobserver::Pool,
    sampler: &dyn Sampler,
) -> Result<Summary, PoolError> {
    let extra = JobExtra::default();
    run_with(store, plan_id, observers, phase, round, &extra, worker, options, tokens, sampler)
}

/// What the task would refuse in every job of the run (§5.2): a map job
/// with a `post`, a map job with both `files` and `transform`, a verify job
/// with a `transform`, a verify job with `files`, a verify job without a
/// `post`.
fn refused_extra(phase: Phase, extra: &JobExtra) -> Option<&'static str> {
    match phase {
        Phase::Map if extra.post.is_some() => Some("a map phase whose jobs carry a post"),
        Phase::Map if extra.files.is_some() && extra.transform.is_some() => {
            Some("a map phase whose jobs carry both files and a transform")
        }
        Phase::Verify if extra.transform.is_some() => {
            Some("a verify phase whose jobs carry a transform")
        }
        Phase::Verify if extra.files.is_some() => Some("a verify phase whose jobs carry files"),
        Phase::Verify if extra.base_image.is_some() => {
            Some("a verify phase whose jobs carry a base image")
        }
        Phase::Verify if extra.post.is_none() => Some("a verify phase whose jobs carry no post"),
        _ => None,
    }
}

/// Runs `phase`, round `round`, of plan `plan_id` over `observers` (in plan
/// order), every job carrying `extra`, and publishes the run record (§5.3,
/// §5.4, §6, §7). A combination of `phase` and `extra` that the task
/// refuses (§5.2) is [`PoolError::Refused`] before anything is started or
/// read. Every observer
/// ends with a shard in the store, unless the run is cancelled. A
/// `PoolError::Store` or `Io` is an error of the store's file system (a log
/// or a coordinator-written shard that cannot be written); the workers are
/// killed and a run record with the remaining jobs `cancelled` is
/// published (best effort) before it is returned.
#[allow(clippy::too_many_arguments)]
pub fn run_with(
    store: &Store,
    plan_id: &Digest,
    observers: &[Observer],
    phase: Phase,
    round: u64,
    extra: &JobExtra,
    worker: &WorkerCommand,
    options: &Options,
    tokens: &jobserver::Pool,
    sampler: &dyn Sampler,
) -> Result<Summary, PoolError> {
    if let Some(what) = refused_extra(phase, extra) {
        return Err(PoolError::Refused(what));
    }
    let t0 = Instant::now();
    let started_unix_ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
    let Previous { peaks, of_map } = previous_peaks(store, plan_id, observers, phase)?;
    let map_peaks = observers.iter().map(|o| of_map.get(&o.id).copied()).collect();
    let (tx, rx) = mpsc::channel();
    let active = ActiveGuard::register(tx.clone(), crate::store::tmp_dir_of(store));
    let mut c = Coordinator {
        store,
        plan: *plan_id,
        observers,
        phase,
        round,
        extra,
        worker,
        options,
        tokens,
        sampler,
        jobs: options.jobs.max(1).min(tokens.jobs().max(1)),
        interval: options.sample_interval.max(Duration::from_millis(1)),
        worker_jobs: options.worker_jobs.max(1),
        tx,
        active: Arc::clone(&active.0),
        admission: Admission::new(options.admission, &peaks, observers),
        verify_ratio: VerifyRatio::new(map_peaks, VERIFY_FROM_MAP),
        state: vec![JobState { attempt: 1, ..JobState::default() }; observers.len()],
        workers: Vec::new(),
        next_serial: 0,
        request: None,
        running: 0,
        cancelled: false,
        progress: progress::jobs(),
        no_room: None,
        t0,
        started_unix_ns,
        records: Vec::new(),
        workers_max: 0,
        peak_rss_sum: 0,
    };
    match c.main_loop(&rx) {
        Ok(()) => c.summary(),
        Err(e) => {
            c.abandon();
            Err(e)
        }
    }
}

/// What a map's peak is multiplied by for a verify before
/// [`admission::estimate`] adds its quarter, as a fraction: together the factor
/// `F` of `spec/exec.md` §6 "Estimate", which has the measurement.
const VERIFY_FROM_MAP: Ratio = Ratio { times: 13, over: 5 };

/// How many run records of a phase are read for the peaks, the newest first
/// (`spec/exec.md` §6.1 "Estimate").
const PEAK_RECORDS: usize = 8;

/// What the run records say of a phase's observers before it starts.
struct Previous {
    /// The peak resident size to expect of each.
    peaks: HashMap<Digest, u64>,
    /// The peak in the map of each one that `peaks` has from there.
    of_map: HashMap<Digest, u64>,
}

/// The peak resident size to expect of each of `observers` in `phase` (§6
/// "Estimate"): its newest peak in the plan's records of `phase`; for a verify,
/// else its newest peak in those of the map times [`VERIFY_FROM_MAP`]. An
/// observer without either is absent.
fn previous_peaks(
    store: &Store,
    plan: &Digest,
    observers: &[Observer],
    phase: Phase,
) -> Result<Previous, PoolError> {
    let mut lacking: HashSet<Digest> = observers.iter().map(|o| o.id).collect();
    let mut peaks = recorded_peaks(store, plan, phase, &mut lacking)?;
    let mut of_map = HashMap::new();
    if phase == Phase::Verify {
        of_map = recorded_peaks(store, plan, Phase::Map, &mut lacking)?;
        peaks.extend(of_map.iter().map(|(o, &peak)| (*o, VERIFY_FROM_MAP.of(peak))));
    }
    Ok(Previous { peaks, of_map })
}

/// The run records of `phase` that the peaks are read from: the newest
/// [`PEAK_RECORDS`], the newest first, without those among them that do not decode.
/// A record is read when the iterator reaches it. A pool over another store that has
/// these records estimates as one over `store`.
pub fn peak_records(
    store: &Store,
    plan: &Digest,
    phase: Phase,
) -> Result<impl Iterator<Item = Result<RunRecord, StoreError>> + use<>, StoreError> {
    let newest = store.runs_newest_first(plan, phase)?.take(PEAK_RECORDS);
    Ok(newest.filter_map(|read| read.map(|bytes| RunRecord::from_bytes(&bytes?).ok()).transpose()))
}

/// The peak of each observer of `lacking` in the newest run record of `phase` that
/// has one for it, which takes the observer out of `lacking`: the largest of its
/// jobs there, where 0 is unknown. It reads the [`peak_records`], and
/// none once `lacking` is empty.
fn recorded_peaks(
    store: &Store,
    plan: &Digest,
    phase: Phase,
    lacking: &mut HashSet<Digest>,
) -> Result<HashMap<Digest, u64>, PoolError> {
    let mut out = HashMap::new();
    if lacking.is_empty() {
        return Ok(out);
    }
    for record in peak_records(store, plan, phase)? {
        let record = record?;
        for j in record.jobs.iter().filter(|j| j.peak_rss != 0 && lacking.contains(&j.observer)) {
            let e = out.entry(j.observer).or_insert(0);
            *e = (*e).max(j.peak_rss);
        }
        lacking.retain(|o| !out.contains_key(o));
        if lacking.is_empty() {
            break;
        }
    }
    Ok(out)
}

fn ns(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Map => "map",
        Phase::Verify => "verify",
    }
}

impl Coordinator<'_> {
    fn is_cancelled(&self) -> bool {
        self.cancelled || signals::interrupted().is_some()
    }

    fn main_loop(&mut self, rx: &Receiver<Event>) -> Result<(), PoolError> {
        let mut next_tick = Instant::now() + self.interval;
        loop {
            if self.is_cancelled() {
                return Err(PoolError::Cancelled);
            }
            self.close_idle_workers();
            self.maybe_request();
            self.note_wait();
            if self.admission.pending_len() == 0 && self.running == 0 && self.workers.is_empty() {
                return Ok(());
            }
            let now = Instant::now();
            let mut wait = next_tick.saturating_duration_since(now);
            if self.workers.iter().any(Worker::ending) {
                wait = wait.min(ENDING_POLL);
            }
            match rx.recv_timeout(wait) {
                Ok(ev) => {
                    self.handle(ev)?;
                    while let Ok(ev) = rx.try_recv() {
                        self.handle(ev)?;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    unreachable!("pool: the coordinator holds a sender of its own channel")
                }
            }
            if self.is_cancelled() {
                return Err(PoolError::Cancelled);
            }
            if Instant::now() >= next_tick {
                self.tick();
                next_tick = Instant::now() + self.interval;
            }
            self.reap()?;
        }
    }

    fn handle(&mut self, ev: Event) -> Result<(), PoolError> {
        match ev {
            Event::Token(token) => {
                self.request = None;
                if self.is_cancelled() || self.running >= self.jobs {
                    return Ok(());
                }
                if let Some(pick) = self.admission.pick() {
                    self.start(pick, token)?;
                    // A token available at once arrives before the next
                    // sampling instant, so jobs that can start together do.
                    self.maybe_request();
                }
            }
            Event::Message { worker, message } => self.on_message(worker, message)?,
            Event::Stdout { worker } => {
                if let Some(w) = self.workers.iter_mut().find(|w| w.serial == worker) {
                    w.stdout_done_at = Some(Instant::now());
                }
            }
            Event::Stderr { worker } => {
                if let Some(w) = self.workers.iter_mut().find(|w| w.serial == worker) {
                    w.stderr_done = true;
                }
            }
            Event::Cancel => self.cancelled = true,
        }
        Ok(())
    }

    /// Asks for a token when a job could start: fewer than `-j` running and
    /// admission would accept one now. At most one request is outstanding.
    fn maybe_request(&mut self) {
        if self.request.is_some()
            || self.running >= self.jobs
            || self.admission.peek().is_none()
            || self.is_cancelled()
        {
            return;
        }
        let tx = self.tx.clone();
        self.request = Some(self.tokens.request(move |t| {
            // A send to a loop that has ended drops (releases) the token.
            let _ = tx.send(Event::Token(t));
        }));
    }

    /// Says how long the pool waited for memory. [`Self::maybe_request`] has just
    /// asked for a token if any job could start.
    fn note_wait(&mut self) {
        let waits = self.request.is_none()
            && self.running < self.jobs
            && self.admission.pending_len() != 0
            && !self.is_cancelled();
        match self.no_room {
            None if waits => self.no_room = Some((Instant::now(), self.running)),
            Some((since, running)) if !waits => {
                self.no_room = None;
                self.progress.note(|| {
                    let took = since.elapsed().as_secs_f64();
                    format!("waited {took:.1} s for the memory budget, {running} running")
                });
            }
            _ => {}
        }
    }

    /// Starts `pick` on an idle worker, or a new one, holding `token`.
    fn start(&mut self, pick: Pick, token: Token) -> Result<(), PoolError> {
        let key = pick.job;
        let attempt = self.state[key].attempt;
        let observer = &self.observers[key];
        let log = self.store.log_path(&self.plan, self.phase, self.round, &observer.id, attempt)?;
        let file = File::create(&log)?;
        let job = Job {
            store: self.store.root().as_os_str().as_encoded_bytes().to_vec(),
            plan: self.plan,
            phase: self.phase,
            round: self.round,
            observer: observer.clone(),
            transform: self.extra.transform,
            post: self.extra.post.clone(),
            files: self.extra.files,
            base_image: self.extra.base_image,
        };
        let frame = ToWorker::Job(Box::new(job)).encode();
        let now = Instant::now();
        let mut attempt = Attempt {
            key,
            number: attempt,
            token,
            started: now,
            queued_ns: ns(now - self.t0),
            estimate: pick.estimate,
            peak: 0,
            first: true,
            log,
            ending: None,
            said: self.progress.begin(phase_name(self.phase), &observer.main.path),
        };
        self.running += 1;
        self.workers_max = self.workers_max.max(self.running as u64);
        let mut idle = self.workers.iter().position(Worker::idle);
        if self.state[key].again > 0
            && let Some(i) = idle.take()
        {
            // A new process, in the place of one that has run a job.
            self.workers[i].input = None;
        }
        let index = match idle {
            Some(i) => i,
            None => match self.spawn() {
                Ok(w) => {
                    self.workers.push(w);
                    self.workers.len() - 1
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted || process::shutting_down() => {
                    self.cancelled = true;
                    self.running -= 1;
                    // Not started: back where it was, for the cancelled record.
                    self.admission.finished(key, true);
                    return Ok(());
                }
                Err(e) => {
                    let _ = (&file)
                        .write_all(format!("slip: cannot start the worker: {e}\n").as_bytes());
                    drop(file);
                    let reason =
                        format!("cannot start the worker {}: {e}", self.worker.program.display());
                    attempt.ending = Some(Ending::Crash(reason.clone()));
                    return self.finish(attempt, Finish::Ended(Ending::Crash(reason)));
                }
            },
        };
        let w = &mut self.workers[index];
        attempt.first = w.served == 0;
        if let (Some(before), now) = (self.state[key].asked_by, w.child.id()) {
            let main = String::from_utf8_lossy(&observer.main.path);
            self.progress.note(|| {
                format!("{main} is judged in the new process {now}, after the process {before}")
            });
        }
        *w.log.lock().unwrap_or_else(PoisonError::into_inner) = Some(file);
        w.served += 1;
        if let Some(input) = &w.input {
            let _ = input.send(frame);
        }
        if w.served >= self.worker_jobs {
            // Its last job: end of input after it.
            w.input = None;
        }
        w.job = Some(attempt);
        Ok(())
    }

    fn spawn(&mut self) -> io::Result<Worker> {
        let mut cmd = Command::new(&self.worker.program);
        cmd.args(&self.worker.args);
        for v in &self.worker.env_remove {
            cmd.env_remove(v);
        }
        let limits = Limits {
            address_space: self.admission.address_space_cap(),
            timeout: None,
            rss_cap: None,
        };
        let mut child = Child::spawn(&cmd, Io::piped(), &limits)?;
        let (Some(mut stdin), Some(mut stdout), Some(mut stderr)) =
            (child.take_stdin(), child.take_stdout(), child.take_stderr())
        else {
            return Err(io::Error::other("the worker's standard streams are not piped"));
        };
        self.next_serial += 1;
        let serial = self.next_serial;
        let log: LogSink = Arc::new(Mutex::new(None));

        let (input_tx, input_rx) = mpsc::channel::<Vec<u8>>();
        if let Some(image) = self.options.image_identity {
            let _ = input_tx.send(ToWorker::Image(image).encode());
        }
        std::thread::Builder::new().name("slip-worker-in".into()).spawn(move || {
            for frame in input_rx {
                if write_frame(&mut stdin, &frame).is_err() {
                    break;
                }
            }
            // Dropping stdin is the worker's end of input.
        })?;

        let tx = self.tx.clone();
        std::thread::Builder::new().name("slip-worker-out".into()).spawn(move || {
            loop {
                match read_frame(&mut stdout, FRAME_MAX) {
                    Ok(Some(payload)) => {
                        let message = ToCoordinator::decode(&payload)
                            .map_err(|e| format!("a message that does not decode: {e}"));
                        let bad = message.is_err();
                        if tx.send(Event::Message { worker: serial, message }).is_err() || bad {
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        let message = Err(format!("unreadable output: {e}"));
                        let _ = tx.send(Event::Message { worker: serial, message });
                        break;
                    }
                }
            }
            let _ = tx.send(Event::Stdout { worker: serial });
        })?;

        let tx = self.tx.clone();
        let sink = Arc::clone(&log);
        std::thread::Builder::new().name("slip-worker-err".into()).spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match stderr.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if let Some(f) =
                            sink.lock().unwrap_or_else(PoisonError::into_inner).as_mut()
                        {
                            let _ = f.write_all(&buf[..n]);
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let _ = tx.send(Event::Stderr { worker: serial });
        })?;

        let pid = child.id();
        self.active.workers.lock().unwrap_or_else(PoisonError::into_inner).push(pid);
        Ok(Worker {
            serial,
            child,
            unclean: Some(pid),
            input: Some(input_tx),
            log,
            ready: false,
            served: 0,
            job: None,
            stdout_done_at: None,
            stderr_done: false,
            status: None,
            reaped_at: None,
            closed_at: None,
            spent: false,
        })
    }

    fn on_message(
        &mut self,
        serial: u64,
        message: Result<ToCoordinator, String>,
    ) -> Result<(), PoolError> {
        let Some(i) = self.workers.iter().position(|w| w.serial == serial) else { return Ok(()) };
        let w = &self.workers[i];
        let ready = w.ready;
        // (job, being ended already)
        let job = w.job.as_ref().map(|a| (a.key, a.ending.is_some()));
        if w.spent && job.is_none_or(|j| j.1) {
            // Already judged; what it says now changes nothing.
            return Ok(());
        }
        let message = match message {
            Err(why) => {
                self.violation(i, &why);
                return Ok(());
            }
            Ok(m) => m,
        };
        match message {
            ToCoordinator::Ready { protocol, .. } => {
                if ready {
                    self.violation(i, "a second Ready");
                } else if protocol != PROTOCOL {
                    self.violation(i, &format!("Ready for protocol {protocol}, not {PROTOCOL}"));
                } else {
                    self.workers[i].ready = true;
                }
            }
            _ if !ready => self.violation(i, "a message before Ready"),
            ToCoordinator::Done { observer, shard, cpu_ns, peak_rss, verify } => {
                let Some((key, ending)) = job else {
                    self.violation(i, "Done while it had no job");
                    return Ok(());
                };
                if ending {
                    // Being killed: that decision stands.
                    return Ok(());
                }
                if observer != self.observers[key].id {
                    self.violation(i, &format!("Done for observer {observer}, not its job's"));
                    return Ok(());
                }
                if verify.is_some() && self.phase != Phase::Verify {
                    self.violation(i, "verify work for a non-verify job");
                    return Ok(());
                }
                match self.check_shard(key, &shard) {
                    Ok((status, message, asks)) => {
                        let w = &mut self.workers[i];
                        let asks = asks.map(|why| (why, w.child.id()));
                        if asks.is_some() {
                            // Not reused: what it holds can be the reason.
                            w.spent = true;
                            w.input = None;
                        }
                        let a = self.take_job(i);
                        let done =
                            Finish::Done { shard, status, message, cpu_ns, peak_rss, verify, asks };
                        self.finish(a, done)?;
                    }
                    Err(why) => self.violation(i, &why),
                }
            }
            ToCoordinator::Failed { observer, message } => {
                let Some((key, ending)) = job else {
                    self.violation(i, "Failed while it had no job");
                    return Ok(());
                };
                if ending {
                    return Ok(());
                }
                if observer != self.observers[key].id {
                    self.violation(i, &format!("Failed for observer {observer}, not its job's"));
                    return Ok(());
                }
                // Not reused: its state is suspect.
                let w = &mut self.workers[i];
                w.spent = true;
                w.input = None;
                let a = self.take_job(i);
                self.finish(a, Finish::Failed(message))?;
            }
        }
        Ok(())
    }

    fn take_job(&mut self, i: usize) -> Attempt {
        self.workers[i]
            .job
            .take()
            .unwrap_or_else(|| unreachable!("pool: the attempt just looked at is gone"))
    }

    /// The shard named by a `Done` is in the store, is a valid `SHRD` with
    /// that content id, for the job's observer, phase and round (§5.2).
    /// The last of the answer is why the job is to run again.
    fn check_shard(
        &self,
        key: JobKey,
        id: &Digest,
    ) -> Result<(Status, String, Option<String>), String> {
        let observer = &self.observers[key].id;
        let bytes = match self.store.read_shard(&self.plan, self.phase, self.round, observer) {
            Ok(Some(b)) => b,
            Ok(None) => return Err(format!("Done names shard {id}, which is not in the store")),
            Err(e) => return Err(format!("Done names shard {id}, which cannot be read: {e}")),
        };
        let shard = named_shard(&bytes, id)?;
        if shard.observer != *observer || shard.phase != self.phase || shard.round != self.round {
            return Err(format!("shard {id} is not for this observer, phase and round"));
        }
        let asks = self.options.again.and_then(|again| (again.asks)(&shard));
        Ok((shard.outcome.status, first_line(&shard.outcome.message), asks))
    }

    /// A protocol violation (§5.2): treated as a crash of its job, if it
    /// has one; the worker is killed and never reused.
    fn violation(&mut self, i: usize, why: &str) {
        let w = &mut self.workers[i];
        w.spent = true;
        w.input = None;
        w.child.kill(Killed::Signal);
        if let Some(a) = &mut w.job
            && a.ending.is_none()
        {
            a.ending = Some(Ending::Crash(format!("protocol violation: {why}")));
            self.admission.stopping(a.key);
        }
    }

    /// Samples the running workers, applies the time limit and the
    /// admission decisions (§6).
    fn tick(&mut self) {
        let mut samples = Vec::new();
        let mut sum = 0u64;
        for w in &mut self.workers {
            if w.status.is_some() {
                continue;
            }
            let Some(a) = &mut w.job else { continue };
            if a.ending.is_some() {
                continue;
            }
            // Until its `exec` a new process shows this one's size (§5.6 "Samples").
            let s = if w.ready { w.child.sample(self.sampler) } else { Sample::default() };
            a.peak = a.peak.max(s.rss).max(if a.first { s.hwm } else { 0 });
            sum = sum.saturating_add(s.rss);
            if let Some(limit) = self.options.observer_timeout
                && a.started.elapsed() >= limit
            {
                w.child.kill(Killed::Time);
                a.ending = Some(Ending::Time(format!(
                    "killed: exceeded the observer timeout of {}s",
                    limit.as_secs_f64()
                )));
                self.admission.stopping(a.key);
                continue;
            }
            samples.push((a.key, s.rss));
        }
        self.peak_rss_sum = self.peak_rss_sum.max(sum);
        let cap = self.admission.rss_cap().unwrap_or(0);
        for d in self.admission.on_samples(&samples) {
            let (key, ending) = match d {
                Decision::KillAtCap { job, retry } => {
                    let rss = samples.iter().find(|s| s.0 == job).map_or(0, |s| s.1);
                    let reason = format!(
                        "killed: resident size {rss} bytes exceeded the cap of {cap} bytes"
                    );
                    (job, Ending::Cap { retry, reason })
                }
                Decision::KillForPressure { job, .. } => (job, Ending::Pressure),
            };
            for w in &mut self.workers {
                if let Some(a) = &mut w.job
                    && a.key == key
                    && a.ending.is_none()
                {
                    w.child.kill(Killed::Memory);
                    a.ending = Some(ending);
                    break;
                }
            }
        }
    }

    /// Reaps exited workers and finishes the attempts of the ones that are
    /// gone; kills a closed worker that does not exit.
    fn reap(&mut self) -> Result<(), PoolError> {
        let mut i = 0;
        while i < self.workers.len() {
            let w = &mut self.workers[i];
            if w.status.is_none() {
                if let Some(s) = w.child.try_wait()? {
                    w.status = Some(s);
                    w.reaped_at = Some(Instant::now());
                    // Before anything else is started, so its pid cannot
                    // be one of ours again yet.
                    clean_worker(&self.active, w);
                } else if w.closed_at.is_some_and(|t| t.elapsed() >= EXIT_GRACE)
                    || w.stdout_done_at.is_some_and(|t| t.elapsed() >= PIPE_GRACE)
                {
                    // Closed and not exiting, or its output ended and it
                    // goes on running: it can never answer.
                    w.child.kill(Killed::Signal);
                }
            }
            let gone = w.reaped_at.is_some_and(|t| {
                (w.stdout_done_at.is_some() && w.stderr_done) || t.elapsed() >= PIPE_GRACE
            });
            if !gone {
                i += 1;
                continue;
            }
            if self.is_cancelled() {
                // Killed by the signal path, perhaps: the attempt is
                // cancelled, not crashed (`abandon` records it).
                return Err(PoolError::Cancelled);
            }
            let mut w = self.workers.swap_remove(i);
            *w.log.lock().unwrap_or_else(PoisonError::into_inner) = None;
            if let Some(a) = w.job.take() {
                let ending = a.ending.clone().unwrap_or_else(|| {
                    Ending::Crash(match w.status {
                        Some(s) => format!("the worker ended without answering ({s})"),
                        None => "the worker ended without answering".to_owned(),
                    })
                });
                self.finish(a, Finish::Ended(ending))?;
            }
        }
        Ok(())
    }

    /// Closes the input of idle workers once no pending job is left for
    /// them, so they exit, and starts the exit grace of every worker with
    /// no job whose input is closed.
    fn close_idle_workers(&mut self) {
        let none_pending = self.admission.pending_len() == 0;
        for w in &mut self.workers {
            if w.job.is_none() && w.closed_at.is_none() && (none_pending || w.input.is_none()) {
                w.input = None;
                w.closed_at = Some(Instant::now());
            }
        }
    }

    /// Records the attempt and applies §5.4: retry, requeue, or the final
    /// shard (the worker's, or a `failed` one written here).
    fn finish(&mut self, a: Attempt, how: Finish) -> Result<(), PoolError> {
        self.running -= 1;
        let key = a.key;
        let observer = self.observers[key].id;
        let wall_ns = ns(a.started.elapsed());
        let mut record = JobRecord {
            observer,
            attempt: a.number,
            end: End::Crashed,
            shard: None,
            queued_ns: a.queued_ns,
            wall_ns,
            cpu_ns: 0,
            peak_rss: a.peak,
            estimate: a.estimate,
            verify: None,
        };
        // (requeue for a crash retry, message of a final failed shard)
        let (retry, failure) = match how {
            Finish::Done { shard, status, message, cpu_ns, peak_rss, verify, asks } => {
                record.end = End::Completed;
                record.shard = Some(shard);
                record.verify = verify;
                record.cpu_ns = cpu_ns;
                record.peak_rss = a.peak.max(peak_rss);
                self.store.remove_log(&self.plan, self.phase, self.round, &observer, a.number)?;
                (self.ask_again(key, asks, (status, message)), None)
            }
            Finish::Failed(message) => {
                let message = if message.is_empty() {
                    "the worker failed without a message".to_owned()
                } else {
                    clip_message(&message).to_owned()
                };
                self.crash(key, message)
            }
            Finish::Ended(Ending::Crash(reason)) => {
                let message = with_log_tail(&reason, &a.log);
                self.crash(key, message)
            }
            Finish::Ended(Ending::Cap { retry, reason }) => {
                record.end = End::KilledMemory;
                if retry {
                    self.state[key].attempt += 1;
                    (false, None)
                } else {
                    (false, Some(with_log_tail(&reason, &a.log)))
                }
            }
            Finish::Ended(Ending::Pressure) => {
                // Not an attempt and not a failure: same attempt number.
                record.end = End::KilledMemory;
                self.store.remove_log(&self.plan, self.phase, self.round, &observer, a.number)?;
                (false, None)
            }
            Finish::Ended(Ending::Time(reason)) => {
                record.end = End::KilledTime;
                (false, Some(with_log_tail(&reason, &a.log)))
            }
        };
        if let Some(message) = failure {
            record.shard = Some(self.write_failed(key, &message)?);
            self.state[key].status = Some((Status::Failed, first_line(clip_message(&message))));
        }
        let state = &self.state[key];
        a.said.end(state.status.is_some(), || {
            let end = match &state.status {
                Some((status, _)) if record.end == End::Completed => status.name().to_owned(),
                Some((status, _)) => format!("{}, {}", record.end.name(), status.name()),
                None => format!("{}, runs again", record.end.name()),
            };
            format!(
                "cpu {:.1} s, peak {} MiB, {end}",
                Duration::from_nanos(record.cpu_ns).as_secs_f64(),
                record.peak_rss >> 20
            )
        });
        let completed = record.end == End::Completed;
        let peak = record.peak_rss;
        self.records.push(record);
        self.admission.finished(key, retry);
        if completed {
            self.learn(key, peak);
        }
        drop(a.token);
        Ok(())
    }

    /// Whether job `key` runs again because its shard `asks` for it. If not, `said` is
    /// what the job says.
    fn ask_again(
        &mut self,
        key: JobKey,
        asks: Option<(String, u32)>,
        said: (Status, String),
    ) -> bool {
        let most = self.options.again.map_or(0, |again| again.most);
        let state = &mut self.state[key];
        state.asked_by = asks.as_ref().map(|(_, process)| *process);
        let Some((why, _)) = asks.filter(|_| state.again < most) else {
            state.status = Some(said);
            return false;
        };
        state.again += 1;
        state.attempt += 1;
        let (k, main) = (state.again, String::from_utf8_lossy(&self.observers[key].main.path));
        self.progress.note(|| {
            format!(
                "reader judged again: {main}, its pre-image digests were not the map's \
                 ({why}; attempt {k})"
            )
        });
        true
    }

    /// `key` completed with `peak`: where that changes what this verify has learned, the
    /// jobs that have not started are estimated again (§6 "Estimate").
    fn learn(&mut self, key: JobKey, peak: u64) {
        if self.verify_ratio.completed(key, peak) {
            self.admission.estimate_again(|job| self.verify_ratio.expected(job));
            if let Some(line) = self.verify_ratio.line() {
                self.progress.note(|| line);
            }
        }
    }

    /// A crashed attempt: retried once, then failed. Returns
    /// `(retry, message of the failed shard)`.
    fn crash(&mut self, key: JobKey, message: String) -> (bool, Option<String>) {
        let s = &mut self.state[key];
        if s.crash_retried {
            (false, Some(message))
        } else {
            s.crash_retried = true;
            s.attempt += 1;
            (true, None)
        }
    }

    /// Publishes the `failed` shard of §5.4 and returns its content id.
    fn write_failed(&self, key: JobKey, message: &str) -> Result<Digest, PoolError> {
        let observer = self.observers[key].id;
        let shard = Shard {
            observer,
            phase: self.phase,
            round: self.round,
            outcome: Outcome {
                status: Status::Failed,
                errors: 0,
                warnings: 0,
                message: clip_message(message).to_owned(),
            },
            inputs: None,
            counters: Vec::new(),
            digests: None,
            verdict: None,
            edits: None,
            binding: None,
            rule_use: None,
            spellings: None,
            names: None,
            negatives: None,
            found: None,
            surplus: None,
            existing_use: None,
            ownership: None,
            token_use: None,
            watched_rows: None,
            facts: None,
            consulted: None,
            relaxed: None,
            owned_lists: None,
            ownership_pending: None,
            pending_sites: None,
            differing_rows: None,
            outcome_digest: None,
            spelling_answers: None,
            symbols: None,
            pins: None,
            cmdline_skipped: None,
            read_only_cuts: None,
            made_by: None,
            token_homes: None,
            by_outcome: None,
            causes: None,
            blame: None,
            one_sided_derived: None,
            uncovered: None,
            fresh_name: None,
            fresh_names: None,
            line_edits: None,
            base_image: None,
        };
        Ok(self.store.publish_shard(
            &self.plan,
            self.phase,
            self.round,
            &observer,
            &shard.to_bytes(),
        )?)
    }

    fn run_record(&self) -> RunRecord {
        RunRecord {
            run: Run {
                tool_slip: self.options.tool_slip.clone(),
                tool_kiln: self.options.tool_kiln.clone(),
                plan: self.plan,
                phase: self.phase,
                round: self.round,
                started_unix_ns: self.started_unix_ns,
                wall_ns: ns(self.t0.elapsed()),
                cores: jobserver::available_cores() as u64,
                workers_max: self.workers_max,
                memory_budget: self.options.admission.budget,
                peak_rss_sum: self.peak_rss_sum,
            },
            jobs: self.records.clone(),
        }
    }

    fn summary(&self) -> Result<Summary, PoolError> {
        let run = self.run_record();
        let run_path = self.store.publish_run(
            &self.plan,
            self.phase,
            self.round,
            self.started_unix_ns,
            &run.to_bytes(),
        )?;
        let mut statuses = [0u64; 4];
        let mut outcomes = Vec::with_capacity(self.state.len());
        for (s, o) in self.state.iter().zip(self.observers) {
            match &s.status {
                Some((status, message)) => {
                    statuses[*status as usize] += 1;
                    outcomes.push(ObserverOutcome {
                        observer: o.id,
                        status: *status,
                        message: message.clone(),
                    });
                }
                None => unreachable!("pool: a finished run left an observer without a shard"),
            }
        }
        let again = self.state.iter().zip(self.observers).filter(|(s, _)| s.again > 0);
        let again = again.map(|(s, o)| RanAgain {
            observer: o.id,
            times: s.again,
            still: s.asked_by.is_some(),
        });
        let again = again.collect();
        let mut ends = [0u64; 5];
        for j in &run.jobs {
            ends[j.end as usize] += 1;
        }
        Ok(Summary { run, run_path, statuses, ends, outcomes, again })
    }

    /// The run did not finish (cancelled or an error): kills the workers,
    /// waits for them (bounded), records every remaining job `cancelled`
    /// and publishes the run record, ignoring errors.
    fn abandon(&mut self) {
        self.request = None;
        for w in &mut self.workers {
            w.input = None;
            w.child.kill(Killed::Signal);
        }
        let deadline = Instant::now() + CANCEL_REAP;
        for w in &mut self.workers {
            while w.status.is_none() {
                match w.child.try_wait() {
                    Ok(Some(s)) => w.status = Some(s),
                    Ok(None) if Instant::now() < deadline => std::thread::sleep(ENDING_POLL),
                    _ => break,
                }
            }
        }
        let elapsed = ns(self.t0.elapsed());
        let mut cancelled = Vec::new();
        for w in &mut self.workers {
            // Killed, reaped or not: it writes nothing more.
            clean_worker(&self.active, w);
            *w.log.lock().unwrap_or_else(PoisonError::into_inner) = None;
            if let Some(a) = w.job.take() {
                cancelled.push((
                    a.key,
                    a.number,
                    a.queued_ns,
                    ns(a.started.elapsed()),
                    a.peak,
                    a.estimate,
                ));
            }
        }
        for key in self.admission.pending() {
            let attempt = self.state[key].attempt;
            cancelled.push((key, attempt, elapsed, 0, 0, self.admission.estimate(key)));
        }
        for (key, attempt, queued_ns, wall_ns, peak_rss, estimate) in cancelled {
            let observer = self.observers[key].id;
            let _ = self.store.remove_log(&self.plan, self.phase, self.round, &observer, attempt);
            self.records.push(JobRecord {
                observer,
                attempt,
                end: End::Cancelled,
                shard: None,
                queued_ns,
                wall_ns,
                cpu_ns: 0,
                peak_rss,
                estimate,
                verify: None,
            });
        }
        let run = self.run_record();
        let _ = self.store.publish_run(
            &self.plan,
            self.phase,
            self.round,
            self.started_unix_ns,
            &run.to_bytes(),
        );
        // The workers (and their tokens) are dropped with the coordinator.
    }
}

impl Worker {
    /// Can be given a job now.
    fn idle(&self) -> bool {
        self.job.is_none()
            && self.input.is_some()
            && !self.spent
            && self.status.is_none()
            && self.stdout_done_at.is_none()
    }

    /// Known to be on its way out: the loop polls it more often.
    fn ending(&self) -> bool {
        self.reaped_at.is_some()
            || self.stdout_done_at.is_some()
            || self.closed_at.is_some()
            || self.job.as_ref().is_some_and(|a| a.ending.is_some())
    }
}

/// Removes the `tmp/` entries of `w`, a worker that is dead (or killed for
/// good), once, and forgets it in `active` (§2 "Cleaning", WP-018). Best
/// effort: an entry that cannot be removed is left to the next exclusive
/// open of the store.
fn clean_worker(active: &Active, w: &mut Worker) {
    let Some(pid) = w.unclean.take() else { return };
    let _ = crate::store::remove_entries_of(&active.tmp, pid);
    active.workers.lock().unwrap_or_else(PoisonError::into_inner).retain(|p| *p != pid);
}

/// The first line of a shard message (`str::lines`), as [`ObserverOutcome`]
/// holds it.
fn first_line(message: &str) -> String {
    message.lines().next().unwrap_or_default().to_owned()
}

/// `reason`, then as much of the end of the log as fits in a shard message.
fn with_log_tail(reason: &str, log: &Path) -> String {
    let mut message = clip_message(reason).to_owned();
    let tail = read_tail(log, MESSAGE_MAX as u64);
    let tail = tail.trim_end();
    if tail.is_empty() || message.len() + 1 >= MESSAGE_MAX {
        return message;
    }
    let room = MESSAGE_MAX - message.len() - 1;
    let mut start = tail.len().saturating_sub(room);
    while !tail.is_char_boundary(start) {
        start += 1;
    }
    message.push('\n');
    message.push_str(&tail[start..]);
    message
}

/// The last `n` bytes of the file, lossily decoded; empty if unreadable.
fn read_tail(path: &Path, n: u64) -> String {
    let Ok(mut f) = File::open(path) else { return String::new() };
    let len = f.metadata().map_or(0, |m| m.len());
    if f.seek(SeekFrom::Start(len.saturating_sub(n))).is_err() {
        return String::new();
    }
    let mut buf = Vec::new();
    let _ = f.take(n).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// The shard in `bytes`, if they are a valid `SHRD` with the content id `id`, from one
/// decode (WP-1013).
fn named_shard(bytes: &[u8], id: &Digest) -> Result<Shard, String> {
    let other = |got| format!("Done names shard {id}, but the store holds {got}");
    match Shard::from_bytes_with_id(bytes) {
        Ok((shard, got)) if got == *id => Ok(shard),
        Ok((_, got)) => Err(other(got)),
        // A valid file of another kind has an id too.
        Err(e) => Err(match content_id(bytes) {
            Ok(got) if got == *id => format!("shard {id} is not valid: {e}"),
            Ok(got) => other(got),
            Err(e) => format!("Done names shard {id}, which is not valid: {e}"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use slip_model::declared::Declared;

    use super::*;

    fn shard() -> Shard {
        Shard {
            observer: Digest([1; 32]),
            phase: Phase::Map,
            round: 0,
            outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
            inputs: None,
            counters: vec![],
            digests: None,
            verdict: None,
            edits: None,
            binding: None,
            rule_use: None,
            spellings: None,
            names: None,
            negatives: None,
            found: None,
            surplus: None,
            existing_use: None,
            ownership: None,
            token_use: None,
            watched_rows: None,
            facts: None,
            consulted: None,
            relaxed: None,
            owned_lists: None,
            ownership_pending: None,
            pending_sites: None,
            differing_rows: None,
            outcome_digest: None,
            spelling_answers: None,
            symbols: None,
            pins: None,
            cmdline_skipped: None,
            read_only_cuts: None,
            made_by: None,
            token_homes: None,
            by_outcome: None,
            causes: None,
            blame: None,
            one_sided_derived: None,
            uncovered: None,
            fresh_name: None,
            fresh_names: None,
            line_edits: None,
            base_image: None,
        }
    }

    /// WP-1013: the shard and every error are those of the two decodes that §5.2 had
    /// before: the content id of any kind of file first, then the shard.
    #[test]
    fn s5_2_one_decode_checks_a_named_shard_as_two_did() {
        let two = |bytes: &[u8], id: &Digest| {
            match content_id(bytes) {
                Ok(got) if got == *id => {}
                Ok(got) => return Err(format!("Done names shard {id}, but the store holds {got}")),
                Err(e) => return Err(format!("Done names shard {id}, which is not valid: {e}")),
            }
            Shard::from_bytes(bytes).map_err(|e| format!("shard {id} is not valid: {e}"))
        };
        let shard = shard().to_bytes();
        let other = Declared::new(vec![], vec![], vec![], vec![]).unwrap().to_bytes();
        let (shard_id, other_id) = (content_id(&shard).unwrap(), content_id(&other).unwrap());
        for (bytes, id, words) in [
            (&shard[..], shard_id, None),
            (&shard, other_id, Some("but the store holds")),
            (&other, other_id, Some("is not valid")),
            (&other, shard_id, Some("but the store holds")),
            (&shard[..shard.len() - 1], shard_id, Some("which is not valid")),
            (b"", shard_id, Some("which is not valid")),
        ] {
            let now = named_shard(bytes, &id);
            assert_eq!(now, two(bytes, &id));
            assert_eq!(now.as_ref().err().is_some(), words.is_some());
            assert!(now.err().is_none_or(|e| e.contains(words.unwrap())));
        }
    }
}
