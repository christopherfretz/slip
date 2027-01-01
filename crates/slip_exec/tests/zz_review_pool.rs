//! `spec/exec.md` §5–§7 end to end: [`pool::run`] drives `slip-fake-worker`
//! (whose behaviour per job is the observer's `argv[1]`) under a
//! [`FakeSampler`], against a store and, where tokens matter, a fifo made by
//! the test. The signal tests re-execute this binary as a probe that runs
//! the pool and is then signalled. Every run is bounded ([`run_bounded`]),
//! every wait is on a condition with a deadline, and every test removes its
//! directory. The coordinator's rules in detail are §5.6 and §7.1.
#![cfg(target_os = "linux")]

mod common;

use common::proc;

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::{Read as _, Write as _};
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slip_exec::admission::{Config, GIB};
use slip_exec::jobserver::{self, Kind, Pool};
use slip_exec::pool::{self, JobExtra, Options, PoolError, Summary, WorkerCommand};
use slip_exec::process::{Sample, Sampler};
use slip_exec::signals;
use slip_exec::store::{Access, Store, StoreError};
use slip_exec::worker::{Post, PostImage};
use slip_model::formats::content_id;
use slip_model::{
    Command as Cmd, Digest, End, FileRef, Language, Observer, Origin, Phase, RunRecord, Shard,
    Status,
};

const MIB: u64 = 1 << 20;

/// How long any one run or wait of these tests may take (a loaded machine).
const DEADLINE: Duration = Duration::from_mins(2);

/// The fake worker's stack (`--stack`), also the admission's worker stack.
const STACK: u64 = 16 * MIB;

// ---------------------------------------------------------------------------
// Helpers

use case_scratch::Scratch;

fn scratch(tag: &str) -> Scratch {
    Scratch::from_root(common::work_root, &format!("slip-exec-pool-{tag}")).unwrap()
}

const PLAN: Digest = Digest([0x55; 32]);

/// Observer `i` with the fake behaviour `argv[1..]` (unique by directory).
fn observer(i: usize, args: &[&str]) -> Observer {
    let mut words = vec![b"fake".to_vec()];
    words.extend(args.iter().map(|a| a.as_bytes().to_vec()));
    let command = Cmd { directory: format!("/d{i}").into_bytes(), argv: words, env: vec![] };
    Observer {
        id: command.observer_id(),
        command,
        language: Language::C,
        main: FileRef {
            path: format!("/d{i}/m.c").into_bytes(),
            size: 100,
            content: Digest([7; 32]),
        },
        cost_hint: 100,
        origins: vec![Origin { configuration: 0, entry: i as u64 }],
    }
}

fn observers(behaviours: &[&str]) -> Vec<Observer> {
    behaviours.iter().enumerate().map(|(i, b)| observer(i, &[b])).collect()
}

fn fake_worker(jobs: u64) -> WorkerCommand {
    WorkerCommand {
        program: PathBuf::from(env!("CARGO_BIN_EXE_slip-fake-worker")),
        args: vec![
            "--jobs".into(),
            jobs.to_string().into(),
            "--stack".into(),
            STACK.to_string().into(),
        ],
        env_remove: vec!["MAKEFLAGS".into()],
    }
}

/// [`fake_worker`] with `--scratch 1`: every job leaves `tmp/` entries
/// behind unless the worker ends normally.
fn scratch_worker(jobs: u64) -> WorkerCommand {
    let mut w = fake_worker(jobs);
    w.args.extend(["--scratch".into(), "1".into()]);
    w
}

/// Admission with estimates of 1 MiB per job.
fn config(budget: u64, observer_memory: Option<u64>) -> Config {
    Config {
        budget,
        estimate_base: MIB,
        estimate_per_byte: 0,
        observer_memory,
        worker_stack: STACK,
    }
}

fn options(jobs: usize, admission: Config) -> Options {
    let mut o = Options::new(jobs, admission);
    o.sample_interval = Duration::from_millis(10);
    o.observer_timeout = Some(Duration::from_mins(1));
    o.tool_slip = "slip-test".into();
    o.tool_kiln = "kiln-test".into();
    o
}

/// What the sampler reports.
#[derive(Debug, Clone)]
enum Mode {
    /// `/proc/<pid>/status`, as the real sampler.
    Real,
    /// Every process has this resident size.
    Constant(u64),
    /// As [`Mode::Real`], and at least this resident size.
    AtLeast(u64),
    /// 1 MiB until the worker's log has a complete record of the scratch
    /// entries it created, this resident size from then on.
    AfterScratch { log: PathBuf, rss: u64 },
    /// This resident size until `gate` exists, 1 MiB from then on.
    Until { gate: PathBuf, rss: u64 },
    /// Deterministic pressure-overlap barrier (WP-229): reports `rss` once
    /// `<tmp>/<pid>.d` exists, holds workers on `gate` until at least two
    /// distinct workers overlap with scratch directories AND one is killed (or
    /// `max_overlap_samples` overlapping samples elapse, so a broken pressure
    /// killer fails cleanly instead of hanging).
    AfterScratchBarrier { tmp: PathBuf, rss: u64, gate: PathBuf, max_overlap_samples: usize },
    /// Deterministic concurrency barrier (WP-235): writes `gate` once `want`
    /// distinct fake-worker PIDs are simultaneously alive.
    ReleaseAfterConcurrent { want: usize, gate: PathBuf },
    /// Deterministic sample barrier (WP-235): writes `gates[k]` once `k + 1`
    /// distinct worker PIDs have been sampled (after `sh` has exec'd
    /// `slip-fake-worker` when `want_worker_exec` is true).
    ReleaseAfterSamples { gates: Vec<PathBuf>, rss: Option<u64>, want_worker_exec: bool },
    /// Deterministic pressure-overlap barrier without scratch dirs (WP-235):
    /// holds two workers on `gate` until both are observed alive simultaneously
    /// and one is subsequently killed for pressure (or `max_overlap_samples`).
    ReleaseAfterPressure { rss: u64, gate: PathBuf, max_overlap_samples: usize },
}

#[derive(Debug, Default)]
struct BarrierState {
    scratched: HashSet<u32>,
    seen_pids: HashSet<u32>,
    seen_both: bool,
    overlap_samples: usize,
    released: bool,
    released_gates: usize,
}

/// What [`FakeSampler`] runs once, inside its next sample, between its
/// reads of `limits` and `environ` and its second look at the process image.
type BetweenReads = Box<dyn FnOnce(u32) + Send>;

/// A sampler that reports [`Mode`] and remembers, per fake worker sampled,
/// the process's `limits` and `environ` as of its latest sample whose reads
/// all describe the worker's own image (WP-266). A sample can land in the
/// `sh` wrapper of §4 before its `ulimit -v` and `exec`, so a sample counts
/// as the worker's only when [`worker_image`] found the worker before the
/// reads (`exec` is one-way) and the same process after them; the barrier
/// modes then use that one decision for the sampled pid, so a gate is never
/// released by a sample whose recorded facts are the wrapper's.
struct FakeSampler {
    mode: Mode,
    seen: Mutex<HashMap<u32, (String, Vec<u8>)>>,
    barrier: Mutex<BarrierState>,
    between_reads: Mutex<Option<BetweenReads>>,
}

impl FakeSampler {
    fn new(mode: Mode) -> Arc<Self> {
        Arc::new(Self {
            mode,
            seen: Mutex::new(HashMap::new()),
            barrier: Mutex::new(BarrierState::default()),
            between_reads: Mutex::new(None),
        })
    }

    /// Runs `hook` inside the next sample, between its reads and its second
    /// look at the image (the regression test of WP-266 makes the wrapper
    /// `exec` there).
    fn between_reads(&self, hook: impl FnOnce(u32) + Send + 'static) {
        *self.between_reads.lock().unwrap() = Some(Box::new(hook));
    }

    /// The fake workers with a recorded sample.
    fn pids(&self) -> usize {
        self.seen.lock().unwrap().len()
    }
}

/// A process of this size that was never larger.
fn flat(size: u64) -> Sample {
    Sample { rss: size, hwm: size }
}

fn at_least(size: u64, real: Sample) -> Sample {
    Sample { rss: real.rss.max(size), hwm: real.hwm.max(size) }
}

impl Sampler for FakeSampler {
    fn sample(&self, pid: u32) -> Sample {
        // The image first, then the reads, then the same image again: a check
        // made after the reads could vouch for an `exec` that happened
        // between them (WP-266).
        let image = worker_image(pid);
        let limits = fs::read_to_string(format!("/proc/{pid}/limits")).unwrap_or_default();
        let environ = fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
        let hook = self.between_reads.lock().unwrap().take();
        if let Some(hook) = hook {
            hook(pid);
        }
        let worker = image.is_some()
            && worker_image(pid) == image
            && !limits.is_empty()
            && !environ.is_empty();
        if worker {
            self.seen.lock().unwrap().insert(pid, (limits, environ));
        }
        match &self.mode {
            Mode::Real => slip_exec::process::ProcSampler.sample(pid),
            Mode::Constant(v) => Sample { rss: *v, hwm: *v },
            Mode::AtLeast(v) => at_least(*v, slip_exec::process::ProcSampler.sample(pid)),
            Mode::Until { gate, rss } => flat(if gate.exists() { MIB } else { *rss }),
            Mode::AfterScratch { log, rss } => flat(if scratch_logged(log) { *rss } else { MIB }),
            Mode::AfterScratchBarrier { tmp, rss, gate, max_overlap_samples } => {
                let has_scratch = tmp.join(format!("{pid}.d")).exists();
                let mut st = self.barrier.lock().unwrap();
                if has_scratch {
                    st.scratched.insert(pid);
                }
                if !st.released {
                    let live_scratched = st
                        .scratched
                        .iter()
                        .filter(|&&p| tmp.join(format!("{p}.d")).exists())
                        .count();
                    if live_scratched >= 2 {
                        st.seen_both = true;
                        st.overlap_samples += 1;
                    }
                    if (st.seen_both && live_scratched < 2)
                        || st.overlap_samples >= *max_overlap_samples
                    {
                        st.released = true;
                        let _ = fs::write(gate, b"go");
                    }
                }
                drop(st);
                let v = if has_scratch { *rss } else { MIB };
                Sample { rss: v, hwm: v }
            }
            Mode::ReleaseAfterConcurrent { want, gate } => {
                let mut st = self.barrier.lock().unwrap();
                if worker {
                    st.seen_pids.insert(pid);
                }
                if !st.released {
                    let live = st.seen_pids.iter().filter(|&&p| worker_alive(p)).count();
                    if live >= *want {
                        st.released = true;
                        let _ = fs::write(gate, b"go");
                    }
                }
                drop(st);
                slip_exec::process::ProcSampler.sample(pid)
            }
            Mode::ReleaseAfterSamples { gates, rss, want_worker_exec } => {
                let ready = !*want_worker_exec || worker;
                if ready {
                    let mut st = self.barrier.lock().unwrap();
                    st.seen_pids.insert(pid);
                    while st.released_gates < gates.len() && st.seen_pids.len() > st.released_gates
                    {
                        let _ = fs::write(&gates[st.released_gates], b"go");
                        st.released_gates += 1;
                    }
                }
                match rss {
                    Some(v) if ready => Sample { rss: *v, hwm: *v },
                    Some(_) => Sample { rss: 0, hwm: 0 },
                    None => slip_exec::process::ProcSampler.sample(pid),
                }
            }
            Mode::ReleaseAfterPressure { rss, gate, max_overlap_samples } => {
                let mut st = self.barrier.lock().unwrap();
                if worker {
                    st.seen_pids.insert(pid);
                }
                if !st.released {
                    let live = st.seen_pids.iter().filter(|&&p| worker_alive(p)).count();
                    if live >= 2 {
                        st.seen_both = true;
                        st.overlap_samples += 1;
                    }
                    if (st.seen_both && live < 2) || st.overlap_samples >= *max_overlap_samples {
                        st.released = true;
                        let _ = fs::write(gate, b"go");
                    }
                }
                drop(st);
                // Report pressure RSS only post-exec (WP-273 FR1 MF-1), so a
                // pre-exec wrapper is never killed before `seen_pids` records it.
                Sample { rss: if worker { *rss } else { 0 }, hwm: if worker { *rss } else { 0 } }
            }
        }
    }
}

struct Run {
    store: Store,
    result: Result<Summary, PoolError>,
}

/// [`pool::run`] on a thread, failing the test if it does not return within
/// [`DEADLINE`].
fn run_bounded(
    store: Store,
    obs: &[Observer],
    worker: &WorkerCommand,
    options: &Options,
    tokens: &Pool,
    sampler: &Arc<FakeSampler>,
) -> Run {
    run_bounded_round(store, obs, 0, worker, options, tokens, sampler)
}

/// [`run_bounded`] at round `round`.
fn run_bounded_round(
    store: Store,
    obs: &[Observer],
    round: u64,
    worker: &WorkerCommand,
    options: &Options,
    tokens: &Pool,
    sampler: &Arc<FakeSampler>,
) -> Run {
    let (obs, worker, options, tokens, sampler) =
        (obs.to_vec(), worker.clone(), options.clone(), tokens.clone(), Arc::clone(sampler));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = pool::run(
            &store,
            &PLAN,
            &obs,
            Phase::Map,
            round,
            &worker,
            &options,
            &tokens,
            &*sampler,
        );
        let _ = tx.send(Run { store, result });
    });
    rx.recv_timeout(DEADLINE).expect("pool::run did not return within the deadline")
}

fn records_of(run: &RunRecord, o: &Observer) -> Vec<slip_model::Job> {
    run.jobs.iter().filter(|j| j.observer == o.id).cloned().collect()
}

fn shard_of(store: &Store, o: &Observer) -> Shard {
    let bytes = store.read_shard(&PLAN, Phase::Map, 0, &o.id).unwrap().expect("a shard");
    Shard::from_bytes(&bytes).unwrap()
}

fn log_of(store: &Store, o: &Observer, attempt: u64) -> PathBuf {
    store.log_path(&PLAN, Phase::Map, 0, &o.id, attempt).unwrap()
}

/// The checks every finished run passes (§1 principle 5, §5.4, `spec/model.md`
/// §9): the published record is the summary's and validates; every
/// observer's records are its attempts in order, only the last carrying the
/// shard, which is the one in the store; the counts add up; no more than
/// `jobs` attempts overlap.
fn check_run(s: &Summary, store: &Store, obs: &[Observer], jobs: usize) {
    let bytes = fs::read(&s.run_path).unwrap();
    let published = RunRecord::from_bytes(&bytes).unwrap();
    assert_eq!(published, s.run);
    published.validate().unwrap();
    assert_eq!(s.run.run.plan, PLAN);
    assert_eq!(s.run.run.phase, Phase::Map);
    assert_eq!(s.run.run.round, 0);
    assert_eq!(s.run.run.tool_slip, "slip-test");
    assert!(s.run_path.starts_with(store.root().join("runs")));
    for o in obs {
        let rs = records_of(&s.run, o);
        assert!(!rs.is_empty(), "observer {} has no record", o.id);
        let (last, earlier) = rs.split_last().unwrap();
        for w in rs.windows(2) {
            assert!(w[0].attempt <= w[1].attempt && w[1].attempt <= w[0].attempt + 1, "{rs:?}");
        }
        assert_eq!(rs[0].attempt, 1);
        assert!(earlier.iter().all(|j| j.shard.is_none()), "{rs:?}");
        let id = last.shard.expect("the last attempt carries the shard");
        let stored = store.read_shard(&PLAN, Phase::Map, 0, &o.id).unwrap().unwrap();
        assert_eq!(content_id(&stored).unwrap(), id);
    }
    // WP-018: one outcome per observer, in the order given, saying what
    // its final shard in the store says.
    assert_eq!(s.outcomes.len(), obs.len());
    for (o, outcome) in obs.iter().zip(&s.outcomes) {
        let shard = shard_of(store, o);
        assert_eq!(outcome.observer, o.id);
        assert_eq!(outcome.status, shard.outcome.status);
        let first = shard.outcome.message.lines().next().unwrap_or_default();
        assert_eq!(outcome.message, first);
    }
    assert_eq!(s.run.jobs.len(), s.ends.iter().sum::<u64>() as usize);
    for (i, n) in s.ends.iter().enumerate() {
        assert_eq!(*n, s.run.jobs.iter().filter(|j| j.end as usize == i).count() as u64);
    }
    assert_eq!(s.statuses.iter().sum::<u64>() as usize, obs.len());
    assert_eq!(s.ends[End::Cancelled as usize], 0);
    // At most `jobs` at once, from the records' own intervals.
    let mut edges: Vec<(u64, i64)> = Vec::new();
    for j in &s.run.jobs {
        edges.push((j.queued_ns, 1));
        edges.push((j.queued_ns + j.wall_ns, -1));
    }
    edges.sort_unstable();
    let (mut now, mut most) = (0i64, 0i64);
    for (_, d) in edges {
        now += d;
        most = most.max(now);
    }
    assert!(most as usize <= jobs, "{most} attempts overlapped with -j {jobs}");
    assert!(s.run.run.workers_max as usize <= jobs);
}

/// A fifo in `dir` holding `tokens` bytes, and the descriptor that keeps it
/// open.
fn fifo(dir: &Path, tokens: usize) -> (PathBuf, fs::File) {
    let path = dir.join("fifo");
    assert!(proc::tool("mkfifo").arg(&path).status().unwrap().success(), "mkfifo");
    let mut holder = fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
    holder.write_all(&vec![b'+'; tokens]).unwrap();
    (path, holder)
}

/// The idle tokens of `fifo`, counted once, after a run that used `pool`.
///
/// The pool's helper can still be in the read of a request that another
/// token has served. It takes the byte the last job gave back, finds nobody
/// waiting and writes it back again; a count in between misses it. So hold
/// the implicit token and ask for a byte: once the helper has delivered it,
/// it is out of its read, and nothing asks for another. The pool must have
/// at least one byte.
fn idle_after_run(pool: &Pool, fifo: &Path) -> usize {
    let implicit = pool.try_acquire().expect("the run gave the implicit token back");
    assert_eq!(implicit.kind(), Kind::Implicit);
    let (tx, rx) = std::sync::mpsc::channel();
    let request = pool.request(move |token| {
        let _ = tx.send(token);
    });
    let byte = rx.recv_timeout(DEADLINE).expect("the run gave no byte back to the fifo");
    assert_eq!(byte.kind(), Kind::Pool(b'+'));
    drop((request, byte, implicit));
    jobserver::status(fifo).unwrap()
}

fn open(dir: &Path) -> Store {
    Store::open(&dir.join("store"), Access::Exclusive).unwrap()
}

// ---------------------------------------------------------------------------
// §5.4: every row, the retry, the logs

/// §5.4 every row with the fake worker: `Done` → completed with the
/// worker's shard; `Failed`, an exit, a signal, a protocol violation →
/// crashed, retried once (two `Job` records), then a `failed` shard written
/// by the coordinator with the worker's message or the end of its log;
/// the time limit → `killed_time`, failed, no retry. §2/§5.2: logs are kept
/// only for failed attempts.
#[test]
fn s5_4_every_row_retry_and_logs() {
    let dir = scratch("rows");
    let behaviours = [
        "ok",
        "diagnosed",
        "fail:boom",
        "panic",
        "exit:3",
        "abort",
        "garbage",
        "wrong-observer",
        "wrong-work",
        "no-shard",
        "hang",
        "late-output",
    ];
    let obs = observers(&behaviours);
    let mut opts = options(4, config(0, None));
    opts.observer_timeout = Some(Duration::from_secs(3));
    let sampler = FakeSampler::new(Mode::Real);
    let r =
        run_bounded(open(&dir), &obs, &fake_worker(1), &opts, &Pool::none().with_jobs(4), &sampler);
    let s = r.result.unwrap();
    let store = &r.store;
    check_run(&s, store, &obs, 4);
    let by: HashMap<&str, &Observer> = behaviours.iter().copied().zip(obs.iter()).collect();
    let ends = |b: &str| -> Vec<(u64, End)> {
        records_of(&s.run, by[b]).iter().map(|j| (j.attempt, j.end)).collect()
    };
    let message = |b: &str| shard_of(store, by[b]).outcome.message;

    for b in ["ok", "late-output"] {
        assert_eq!(ends(b), [(1, End::Completed)], "{b}");
        assert_eq!(shard_of(store, by[b]).outcome.status, Status::Ok);
        assert_eq!(shard_of(store, by[b]).counters.len(), 1, "the worker's shard");
        assert!(
            !log_of(store, by[b], 1).exists(),
            "{b}: the log of a completed attempt is removed"
        );
    }
    assert_eq!(ends("diagnosed"), [(1, End::Completed)]);
    assert_eq!(shard_of(store, by["diagnosed"]).outcome.status, Status::Diagnosed);

    let crashes = [
        "fail:boom",
        "panic",
        "exit:3",
        "abort",
        "garbage",
        "wrong-observer",
        "wrong-work",
        "no-shard",
    ];
    for b in crashes {
        assert_eq!(ends(b), [(1, End::Crashed), (2, End::Crashed)], "{b}: retried once");
        let shard = shard_of(store, by[b]);
        assert_eq!(shard.outcome.status, Status::Failed, "{b}");
        assert_eq!(shard.inputs, None);
        assert!(shard.counters.is_empty());
        for attempt in [1, 2] {
            let log = fs::read_to_string(log_of(store, by[b], attempt)).unwrap();
            assert!(log.contains(&format!("slip-fake-worker: {b}")), "{b} log {attempt}: {log:?}");
        }
    }
    assert_eq!(message("fail:boom"), "boom", "the worker's message");
    assert_eq!(message("panic"), "panicked: fake worker panic");
    let exit = message("exit:3");
    assert!(exit.starts_with("the worker ended without answering (exit status: 3)"), "{exit}");
    assert!(exit.ends_with("slip-fake-worker: exit:3"), "the end of its log: {exit}");
    let abort = message("abort");
    assert!(abort.contains("signal: 9"), "{abort}");
    assert!(abort.ends_with("slip-fake-worker: abort"), "{abort}");
    assert!(message("garbage").starts_with("protocol violation: unreadable output"));
    assert!(
        message("wrong-work").starts_with("protocol violation: verify work for a non-verify job")
    );
    let wrong = message("wrong-observer");
    assert!(wrong.starts_with("protocol violation: Done for observer"), "{wrong}");
    assert!(message("no-shard").contains("which is not in the store"), "{}", message("no-shard"));

    assert_eq!(ends("hang"), [(1, End::KilledTime)], "no retry");
    let hang = message("hang");
    assert!(hang.starts_with("killed: exceeded the observer timeout of 3s"), "{hang}");
    assert!(hang.ends_with("slip-fake-worker: hang"), "{hang}");
    assert!(log_of(store, by["hang"], 1).exists());
    let hang_job = &records_of(&s.run, by["hang"])[0];
    assert!(hang_job.wall_ns >= 3_000_000_000, "{}", hang_job.wall_ns);

    assert_eq!(s.statuses, [2, 1, 0, 9]);
    assert_eq!(s.ends, [3, 16, 0, 1, 0]);
    // WP-018: the outcomes hold the first line of a message of several.
    let outcome = |b: &str| s.outcomes.iter().find(|x| x.observer == by[b].id).unwrap().clone();
    assert!(message("exit:3").contains('\n'));
    assert_eq!(outcome("exit:3").message, "the worker ended without answering (exit status: 3)");
    assert_eq!(outcome("exit:3").status, Status::Failed);
    assert_eq!(outcome("diagnosed").message, "fake diagnostic");
    assert_eq!(outcome("diagnosed").status, Status::Diagnosed);
    assert_eq!(outcome("ok").message, "");
    let completed = &records_of(&s.run, by["ok"])[0];
    assert!(completed.peak_rss > 0, "the worker's own VmHWM at least");
    drop(r.store);
}

/// [`pool::run_with`] on a thread at round 1, bounded as [`run_bounded`].
fn run_bounded_with(
    store: Store,
    obs: &[Observer],
    phase: Phase,
    extra: &JobExtra,
    worker: &WorkerCommand,
    options: &Options,
    sampler: &Arc<FakeSampler>,
) -> Run {
    run_bounded_in(store, obs, phase, extra, worker, options, &Pool::none(), sampler)
}

/// [`run_bounded_with`] with the tokens of `tokens`.
#[allow(clippy::too_many_arguments)]
fn run_bounded_in(
    store: Store,
    obs: &[Observer],
    phase: Phase,
    extra: &JobExtra,
    worker: &WorkerCommand,
    options: &Options,
    tokens: &Pool,
    sampler: &Arc<FakeSampler>,
) -> Run {
    let (obs, extra, worker, options) =
        (obs.to_vec(), extra.clone(), worker.clone(), options.clone());
    let (tokens, sampler) = (tokens.clone(), Arc::clone(sampler));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = pool::run_with(
            &store, &PLAN, &obs, phase, 1, &extra, &worker, &options, &tokens, &*sampler,
        );
        let _ = tx.send(Run { store, result });
    });
    rx.recv_timeout(DEADLINE).expect("pool::run_with did not return within the deadline")
}

/// §5.2 "Protocol 2", §5.7 `run_with`: the fields of `JobExtra` reach
/// every job's worker (the fake worker echoes them into its shard's
/// counters), for a map phase with a transform and for a verify phase
/// with a post of each image form.
#[test]
fn s5_2_job_extra_reaches_the_worker() {
    let dir = scratch("extra");
    let obs = observers(&["ok", "ok"]);
    let opts = options(2, config(0, None));
    let sampler = FakeSampler::new(Mode::Real);
    let counters = |store: &Store, phase: Phase, o: &Observer| {
        let bytes = store.read_shard(&PLAN, phase, 1, &o.id).unwrap().expect("a shard");
        let shard = Shard::from_bytes(&bytes).unwrap();
        assert_eq!(shard.outcome.status, Status::Ok);
        shard.counters.iter().map(|c| (c.name.clone(), c.value)).collect::<Vec<_>>()
    };
    let named = |pairs: &[(&str, u64)]| {
        pairs.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect::<Vec<_>>()
    };
    let cases = [
        (Phase::Map, JobExtra::default(), named(&[("fake.jobs", 1)])),
        (
            Phase::Map,
            JobExtra {
                transform: Some(Digest([0x31; 32])),
                post: None,
                files: None,
                base_image: None,
            },
            named(&[("fake.jobs", 1), ("fake.transform", 0x31)]),
        ),
        (
            Phase::Map,
            JobExtra {
                transform: None,
                post: None,
                files: Some(Digest([0x34; 32])),
                base_image: None,
            },
            named(&[("fake.files", 0x34), ("fake.jobs", 1)]),
        ),
        (
            Phase::Verify,
            JobExtra {
                transform: None,
                post: Some(Post {
                    pre: 0,
                    declared: Digest([0x32; 32]),
                    image: PostImage::Tree(vec![
                        (b"/a".to_vec(), b"/b".to_vec()),
                        (b"/c".to_vec(), b"/d".to_vec()),
                    ]),
                }),
                files: None,
                base_image: None,
            },
            named(&[
                ("fake.jobs", 1),
                ("fake.post.declared", 0x32),
                ("fake.post.image", 0),
                ("fake.post.pre", 0),
                ("fake.post.roots", 2),
            ]),
        ),
        (
            Phase::Verify,
            JobExtra {
                transform: None,
                post: Some(Post {
                    pre: 1,
                    declared: Digest([0x32; 32]),
                    image: PostImage::Overlay(Digest([0x33; 32])),
                }),
                files: None,
                base_image: None,
            },
            named(&[
                ("fake.jobs", 1),
                ("fake.post.declared", 0x32),
                ("fake.post.image", 1),
                ("fake.post.overlay", 0x33),
                ("fake.post.pre", 1),
            ]),
        ),
        (
            Phase::Map,
            JobExtra {
                transform: Some(Digest([0x41; 32])),
                post: None,
                files: None,
                base_image: Some(Digest([0x44; 32])),
            },
            named(&[("fake.base_image", 0x44), ("fake.jobs", 1), ("fake.transform", 0x41)]),
        ),
    ];
    let mut store = open(&dir);
    for (phase, extra, want) in &cases {
        let r = run_bounded_with(store, &obs, *phase, extra, &fake_worker(1), &opts, &sampler);
        store = r.store;
        let s = r.result.unwrap();
        assert_eq!(s.statuses[Status::Ok as usize], 2, "{extra:?}");
        assert_eq!((s.run.run.phase, s.run.run.round), (*phase, 1));
        for o in &obs {
            assert_eq!(&counters(&store, *phase, o), want, "{extra:?}");
        }
    }
}

/// §5.2, model §9: worker reuse, an unmeasured success, and the
/// coordinator's failed shard must preserve which work was measured.
#[test]
fn s5_2_pool_publishes_verify_work_for_the_reporting_attempt_only() {
    use slip_model::VerifyWork;
    let dir = scratch("verify-work");
    let obs = observers(&["measured:cold", "measured:warm", "ok", "fail:boom"]);
    let mut opts = options(1, config(0, None));
    opts.worker_jobs = 4;
    let post = Post { pre: 0, declared: Digest([1; 32]), image: PostImage::Tree(vec![]) };
    let extra = JobExtra { post: Some(post), ..JobExtra::default() };
    let sampler = FakeSampler::new(Mode::Real);
    let r =
        run_bounded_with(open(&dir), &obs, Phase::Verify, &extra, &fake_worker(4), &opts, &sampler);
    let s = r.result.unwrap();
    let published = RunRecord::from_bytes(&fs::read(&s.run_path).unwrap()).unwrap();
    assert_eq!(published, s.run);
    let measured =
        |i| records_of(&published, &obs[i]).into_iter().map(|j| j.verify).collect::<Vec<_>>();
    assert_eq!(
        measured(0),
        [Some(VerifyWork { frontend_runs: 2, pre_cached: false, snapshot_bytes: 4096 })]
    );
    assert_eq!(
        measured(1),
        [Some(VerifyWork { frontend_runs: 1, pre_cached: true, snapshot_bytes: 0 })]
    );
    assert_eq!(measured(2), [None]);
    assert_eq!(measured(3), [None, None]);

    let r = run_bounded_with(
        r.store,
        &obs[..2],
        Phase::Map,
        &JobExtra::default(),
        &fake_worker(4),
        &opts,
        &sampler,
    );
    let map = r.result.unwrap().run;
    assert!(map.jobs.iter().all(|j| j.end == End::Completed && j.verify.is_none()));
    assert!(map.to_json().get("sections").unwrap().get("verify").is_none());
}

/// §5.2, §5.7: `run_with` refuses, before any worker is started, a map
/// phase with a `post`, a verify phase with a `transform`, and a verify
/// phase without a `post` (so `run` refuses phase `verify`): `Refused`,
/// no run record, no log, no shard.
#[test]
fn s5_2_run_with_refuses_what_the_task_refuses() {
    let dir = scratch("refused");
    let obs = observers(&["ok"]);
    let opts = options(1, config(0, None));
    let sampler = FakeSampler::new(Mode::Real);
    let post = Post { pre: 0, declared: Digest([1; 32]), image: PostImage::Tree(vec![]) };
    let cases = [
        (
            Phase::Map,
            JobExtra { transform: None, post: Some(post.clone()), files: None, base_image: None },
            "a post",
        ),
        (
            Phase::Map,
            JobExtra {
                transform: Some(Digest([2; 32])),
                post: None,
                files: Some(Digest([3; 32])),
                base_image: None,
            },
            "both files and a transform",
        ),
        (
            Phase::Verify,
            JobExtra {
                transform: Some(Digest([2; 32])),
                post: Some(post.clone()),
                files: None,
                base_image: None,
            },
            "a transform",
        ),
        (
            Phase::Verify,
            JobExtra {
                transform: None,
                post: Some(post.clone()),
                files: Some(Digest([3; 32])),
                base_image: None,
            },
            "files",
        ),
        (
            Phase::Verify,
            JobExtra {
                transform: None,
                post: Some(post),
                files: None,
                base_image: Some(Digest([4; 32])),
            },
            "base image",
        ),
        (Phase::Verify, JobExtra::default(), "no post"),
    ];
    let mut store = open(&dir);
    for (phase, extra, want) in &cases {
        let r = run_bounded_with(store, &obs, *phase, extra, &fake_worker(1), &opts, &sampler);
        store = r.store;
        match r.result {
            Err(e @ PoolError::Refused(m)) => {
                assert!(m.contains(want), "{m}");
                assert_eq!(e.to_string(), m, "the text alone");
            }
            other => panic!("{phase:?} {extra:?}: {other:?}"),
        }
    }
    // `run` is `run_with` with neither field.
    let r = run_bounded_round_phase(store, &obs, Phase::Verify, &opts, &sampler);
    assert!(matches!(r.result, Err(PoolError::Refused(_))), "{:?}", r.result);
    assert_eq!(sampler.pids(), 0, "no worker was started");
    for sub in ["runs", "logs", "shards"] {
        let d = r.store.root().join(sub).join(PLAN.to_string());
        assert!(!d.exists(), "{} exists", d.display());
    }
}

/// `pool::run` itself at `phase`, round 0, with the fake worker.
fn run_bounded_round_phase(
    store: Store,
    obs: &[Observer],
    phase: Phase,
    options: &Options,
    sampler: &Arc<FakeSampler>,
) -> Run {
    let (obs, options, sampler) = (obs.to_vec(), options.clone(), Arc::clone(sampler));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = pool::run(
            &store,
            &PLAN,
            &obs,
            phase,
            0,
            &fake_worker(1),
            &options,
            &Pool::none(),
            &*sampler,
        );
        let _ = tx.send(Run { store, result });
    });
    rx.recv_timeout(DEADLINE).expect("pool::run did not return within the deadline")
}

/// §5.2 "protocol violation": a `Ready` for another protocol, and a worker
/// that exits 0 without answering, are crashes; a worker that cannot be
/// started is one too (§5.6).
#[test]
fn s5_2_ready_protocol_and_silent_exit_are_crashes() {
    let dir = scratch("ready");
    let obs = observers(&["ok"]);
    let opts = options(1, config(0, None));
    let sampler = FakeSampler::new(Mode::Real);
    let cases: [(WorkerCommand, &str); 3] = [
        (
            WorkerCommand {
                program: "sh".into(),
                args: vec![
                    "-c".into(),
                    // A worker of protocol 5 (before the base image field).
                    r"printf '\004\000\000\000\001\005\001t'; cat >/dev/null".into(),
                ],
                env_remove: vec![],
            },
            "protocol violation: Ready for protocol 5, not 6",
        ),
        (
            WorkerCommand {
                program: "sh".into(),
                args: vec!["-c".into(), "exit 0".into()],
                env_remove: vec![],
            },
            "the worker ended without answering (exit status: 0)",
        ),
        (
            WorkerCommand { program: dir.join("no-such-worker"), args: vec![], env_remove: vec![] },
            "cannot start the worker",
        ),
    ];
    let mut store = open(&dir);
    for (worker, want) in &cases {
        let r = run_bounded(store, &obs, worker, &opts, &Pool::none().with_jobs(1), &sampler);
        store = r.store;
        let s = r.result.unwrap();
        check_run(&s, &store, &obs, 1);
        let rs: Vec<(u64, End)> =
            records_of(&s.run, &obs[0]).iter().map(|j| (j.attempt, j.end)).collect();
        assert_eq!(rs, [(1, End::Crashed), (2, End::Crashed)], "{want}");
        let shard = shard_of(&store, &obs[0]);
        assert_eq!(shard.outcome.status, Status::Failed);
        assert!(shard.outcome.message.starts_with(want), "{:?}", shard.outcome.message);
    }
}

// ---------------------------------------------------------------------------
// §5.3, §3: -j, tokens, plan order

/// §5.3, §3: never more than `-j` jobs; the implicit token is used (a pool
/// with no tokens still runs one job at a time); every token is back in the
/// fifo afterwards, after success and after failures.
#[test]
fn s5_3_jobs_bound_implicit_token_and_tokens_returned() {
    // (fifo tokens, -j, expected most at once)
    for (tokens, jobs, most) in [(8, 3, 3), (1, 3, 2), (0, 3, 1)] {
        let dir = scratch("tokens");
        let (path, holder) = fifo(&dir, tokens);
        let pool = Pool::from_fifo(&path).unwrap().with_jobs(8);
        let gate = dir.join("release.gate");
        let wait_arg = format!("wait:{}", gate.display());
        let obs = observers(&[wait_arg.as_str(); 5]);
        let sampler = FakeSampler::new(Mode::ReleaseAfterConcurrent { want: most, gate });
        let r = run_bounded(
            open(&dir),
            &obs,
            &fake_worker(1),
            &options(jobs, config(0, None)),
            &pool,
            &sampler,
        );
        let s = r.result.unwrap();
        check_run(&s, &r.store, &obs, jobs);
        assert_eq!(s.run.run.workers_max, most as u64, "{tokens} tokens, -j {jobs}");
        assert_eq!(s.statuses[Status::Ok as usize], 5);
        // Without a byte in the pool the helper has none to hold.
        let idle = if tokens == 0 {
            jobserver::status(&path).unwrap()
        } else {
            idle_after_run(&pool, &path)
        };
        assert_eq!(idle, tokens, "every token is back");
        drop(holder);
    }
}

/// §3 "Release … on every path": tokens come back after crashes, kills and
/// coordinator-written shards too.
#[test]
fn s5_3_tokens_returned_after_failures() {
    let dir = scratch("tokens-fail");
    let (path, holder) = fifo(&dir, 2);
    let pool = Pool::from_fifo(&path).unwrap();
    let obs = observers(&["fail:x", "exit:9", "abort", "garbage", "hang", "ok"]);
    let mut opts = options(3, config(0, None));
    opts.observer_timeout = Some(Duration::from_secs(2));
    let sampler = FakeSampler::new(Mode::Real);
    let r = run_bounded(open(&dir), &obs, &fake_worker(1), &opts, &pool, &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 3);
    assert_eq!(s.statuses, [1, 0, 0, 5]);
    assert_eq!(idle_after_run(&pool, &path), 2);
    drop(holder);
}

/// §5.3: pending jobs start in plan order (the order given).
#[test]
fn s5_3_plan_order() {
    let dir = scratch("order");
    let obs: Vec<Observer> = (0..6).map(|i| observer(i, &["ok"])).collect();
    let sampler = FakeSampler::new(Mode::Real);
    let r = run_bounded(
        open(&dir),
        &obs,
        &fake_worker(1),
        &options(1, config(0, None)),
        &Pool::none(),
        &sampler,
    );
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 1);
    let order: Vec<Digest> = s.run.jobs.iter().map(|j| j.observer).collect();
    assert_eq!(order, obs.iter().map(|o| o.id).collect::<Vec<_>>());
    assert!(s.run.jobs.windows(2).all(|w| w[0].queued_ns < w[1].queued_ns));
}

/// §5.2 `--worker-jobs` above 1: a worker serves that many jobs, then a new
/// process takes over; a worker that answered `Failed` is not reused
/// (§5.6); every observer still gets its shard.
#[test]
fn s5_2_worker_jobs_above_one() {
    let dir = scratch("reuse");
    let g0 = dir.join("g0.gate");
    let g1 = dir.join("g1.gate");
    let g2 = dir.join("g2.gate");
    let w0 = format!("wait:{}", g0.display());
    let w1 = format!("wait:{}", g1.display());
    let w2 = format!("wait:{}", g2.display());
    // First job of each 3-job worker process waits until its PID is sampled
    // (WP-235: no ordering sleep).
    let obs = observers(&[&w0, "ok", "ok", &w1, "ok", "ok", &w2]);
    let mut opts = options(1, config(0, None));
    opts.worker_jobs = 3;
    let sampler = FakeSampler::new(Mode::ReleaseAfterSamples {
        gates: vec![g0, g1, g2],
        rss: None,
        want_worker_exec: true,
    });
    let r = run_bounded(open(&dir), &obs, &fake_worker(3), &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 1);
    assert_eq!(s.statuses[Status::Ok as usize], 7);
    assert_eq!(sampler.pids(), 3, "7 jobs, 3 per process");

    let obs = observers(&["ok", "fail:once", "ok", "ok", "ok", "ok"]);
    let sampler = FakeSampler::new(Mode::Real);
    let r = run_bounded(r.store, &obs, &fake_worker(3), &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 1);
    assert_eq!(s.statuses, [5, 0, 0, 1]);
    assert_eq!(shard_of(&r.store, &obs[1]).outcome.message, "once");
}

// ---------------------------------------------------------------------------
// §6 through the pool

/// §6 "Caps", "Retry": killed at its cap alone: `killed_memory`, a failed
/// shard, no retry.
#[test]
fn s6_cap_alone_fails() {
    let dir = scratch("cap-alone");
    let obs = observers(&["sleep:30000"]);
    let sampler = FakeSampler::new(Mode::Constant(200 * MIB));
    let opts = options(1, config(GIB, Some(100 * MIB)));
    let r = run_bounded(open(&dir), &obs, &fake_worker(1), &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 1);
    let rs = records_of(&s.run, &obs[0]);
    assert_eq!(rs.iter().map(|j| (j.attempt, j.end)).collect::<Vec<_>>(), [(1, End::KilledMemory)]);
    assert_eq!(rs[0].peak_rss, 200 * MIB);
    let shard = shard_of(&r.store, &obs[0]);
    assert_eq!(shard.outcome.status, Status::Failed);
    let m = &shard.outcome.message;
    assert!(
        m.starts_with(&format!(
            "killed: resident size {} bytes exceeded the cap of {} bytes",
            200 * MIB,
            100 * MIB
        )),
        "{m}"
    );
    assert!(log_of(&r.store, &obs[0], 1).exists(), "a failed attempt keeps its log");
}

/// §6 "Retry": killed at the cap while others run: retried once, alone
/// (it overlaps nothing), then fails alone.
#[test]
fn s6_cap_retry_alone() {
    let dir = scratch("cap-retry");
    let obs = observers(&["sleep:30000", "sleep:30000"]);
    let sampler = FakeSampler::new(Mode::Constant(200 * MIB));
    let opts = options(2, config(GIB, Some(100 * MIB)));
    let r = run_bounded(open(&dir), &obs, &fake_worker(1), &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 2);
    for o in &obs {
        let rs = records_of(&s.run, o);
        assert_eq!(
            rs.iter().map(|j| (j.attempt, j.end)).collect::<Vec<_>>(),
            [(1, End::KilledMemory), (2, End::KilledMemory)]
        );
        let retry = &rs[1];
        let is_retry = |j: &slip_model::Job| j.observer == o.id && j.attempt == 2;
        for other in s.run.jobs.iter().filter(|j| !is_retry(j)) {
            let (a0, a1) = (retry.queued_ns, retry.queued_ns + retry.wall_ns);
            let (b0, b1) = (other.queued_ns, other.queued_ns + other.wall_ns);
            assert!(a1 <= b0 || b1 <= a0, "the retry ran beside {other:?}: {:#?}", s.run.jobs);
        }
        assert_eq!(shard_of(&r.store, o).outcome.status, Status::Failed);
    }
    assert_eq!(s.statuses, [0, 0, 0, 2]);
}

/// §6 "Pressure": samples summing to more than `B` with two jobs running:
/// the newer is killed (`killed_memory`, no shard, same attempt number),
/// requeued with `e = 2 ×` its sample, which no longer fits beside the
/// other, so it runs after it and completes.
#[test]
fn s6_pressure_requeues_newest() {
    let dir = scratch("pressure");
    let gate = dir.join("release.gate");
    let wait_arg = format!("wait:{}", gate.display());
    let obs = observers(&[&wait_arg, &wait_arg]);
    let sampler = FakeSampler::new(Mode::ReleaseAfterPressure {
        rss: 200 * MIB,
        gate,
        max_overlap_samples: 60,
    });
    let opts = options(2, config(300 * MIB, Some(GIB)));
    let r = run_bounded(open(&dir), &obs, &fake_worker(1), &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 2);
    let a = records_of(&s.run, &obs[0]);
    let b = records_of(&s.run, &obs[1]);
    assert_eq!(a.iter().map(|j| (j.attempt, j.end)).collect::<Vec<_>>(), [(1, End::Completed)]);
    assert_eq!(
        b.iter().map(|j| (j.attempt, j.end, j.shard.is_some())).collect::<Vec<_>>(),
        [(1, End::KilledMemory, false), (1, End::Completed, true)],
        "not an attempt, not a failure"
    );
    assert_eq!(b[0].estimate, MIB);
    assert_eq!(b[1].estimate, 400 * MIB, "2 × its last sample");
    assert!(b[1].queued_ns >= a[0].queued_ns + a[0].wall_ns, "it waited for the other");
    assert!(!log_of(&r.store, &obs[1], 1).exists(), "not a failure: no log kept");
    assert_eq!(s.statuses, [2, 0, 0, 0]);
    assert_eq!(s.run.run.memory_budget, 300 * MIB);
    assert_eq!(s.run.run.peak_rss_sum, 400 * MIB);
}

/// §6 `--memory 0`: no caps, no pressure, whatever the samples.
#[test]
fn s6_budget_zero_never_kills() {
    let dir = scratch("budget0");
    let gate = dir.join("release.gate");
    let wait_arg = format!("wait:{}", gate.display());
    let obs = observers(&[&wait_arg, &wait_arg, &wait_arg]);
    // Hold workers until at least two overlap under `rss = 1 << 50` across
    // multiple sample rounds so a regression in `budget == 0` pressure
    // disabling (mutant X5) deterministically triggers a kill (WP-235 N-9).
    let sampler =
        FakeSampler::new(Mode::ReleaseAfterPressure { rss: 1 << 50, gate, max_overlap_samples: 6 });
    let r = run_bounded(
        open(&dir),
        &obs,
        &fake_worker(1),
        &options(3, config(0, Some(MIB))),
        &Pool::none(),
        &sampler,
    );
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 3);
    assert_eq!(s.statuses, [3, 0, 0, 0]);
    assert_eq!(s.ends, [3, 0, 0, 0, 0], "budget 0 must never kill any worker: {:?}", s.ends);
    assert_eq!(s.run.jobs.len(), 3, "budget 0 must not requeue any worker");
    // No address-space cap either: the worker has this process's limit.
    let address_space = |limits: &str| -> String {
        limits.lines().find(|l| l.starts_with("Max address space")).unwrap().to_owned()
    };
    let ours = address_space(&fs::read_to_string("/proc/self/limits").unwrap());
    let seen = sampler.seen.lock().unwrap();
    assert!(!seen.is_empty());
    for (limits, _) in seen.values() {
        assert_eq!(address_space(limits), ours);
    }
}

/// §6 "Estimate" rule 1 through the store: the second run's estimates are
/// the first run's peaks × 1.25; with no previous record, rule 3.
#[test]
fn s6_estimate_from_previous_run_record() {
    let dir = scratch("estimate");
    let obs = observers(&["ok", "ok"]);
    let sampler = FakeSampler::new(Mode::Real);
    let opts = options(1, config(0, None));
    let r = run_bounded(open(&dir), &obs, &fake_worker(1), &opts, &Pool::none(), &sampler);
    let first = r.result.unwrap();
    assert!(first.run.jobs.iter().all(|j| j.estimate == MIB), "rule 3: base + 0 × size");
    let r = run_bounded(r.store, &obs, &fake_worker(1), &opts, &Pool::none(), &sampler);
    let second = r.result.unwrap();
    for o in &obs {
        let peak = records_of(&first.run, o)[0].peak_rss;
        assert!(peak > 0);
        assert_eq!(records_of(&second.run, o)[0].estimate, peak + peak / 4);
    }
    assert_ne!(first.run_path, second.run_path);
}

/// Publishes a run record of `phase` of `plan`, started at `ns`, in which each of
/// `peaks` is one attempt of that observer with that peak. The last attempt of an
/// observer completes, those before it crash.
fn publish_peaks(store: &Store, plan: Digest, phase: Phase, ns: u64, peaks: &[(&Observer, u64)]) {
    let of =
        |o: &Observer, jobs: &[(&Observer, u64)]| jobs.iter().filter(|j| j.0.id == o.id).count();
    let job = |(at, &(o, peak_rss)): (usize, &(&Observer, u64))| slip_model::Job {
        observer: o.id,
        attempt: 1 + of(o, &peaks[..at]) as u64,
        end: if of(o, &peaks[at + 1..]) == 0 { End::Completed } else { End::Crashed },
        shard: (of(o, &peaks[at + 1..]) == 0).then_some(Digest([9; 32])),
        queued_ns: 0,
        wall_ns: 1,
        cpu_ns: 1,
        peak_rss,
        estimate: 1,
        verify: None,
    };
    let run = slip_model::Run {
        tool_slip: "slip-test".into(),
        tool_kiln: "kiln-test".into(),
        plan,
        phase,
        round: 0,
        started_unix_ns: ns,
        wall_ns: 1,
        cores: 1,
        workers_max: 1,
        memory_budget: 0,
        peak_rss_sum: 0,
    };
    let record = RunRecord { run, jobs: peaks.iter().enumerate().map(job).collect() };
    store.publish_run(&plan, phase, 0, ns, &record.to_bytes()).unwrap();
}

/// The estimate of each of `obs` in a verify phase over the records in `store`.
fn verify_estimates(store: Store, obs: &[Observer]) -> Vec<u64> {
    let post = Post { pre: 0, declared: Digest([1; 32]), image: PostImage::Tree(vec![]) };
    let extra = JobExtra { post: Some(post), ..JobExtra::default() };
    let sampler = FakeSampler::new(Mode::Real);
    let opts = options(1, config(0, None));
    let worker = fake_worker(1);
    let r = run_bounded_with(store, obs, Phase::Verify, &extra, &worker, &opts, &sampler);
    let run = r.result.unwrap().run;
    obs.iter().map(|o| records_of(&run, o)[0].estimate).collect()
}

/// [`observers`], where a behaviour can have arguments, after spaces.
fn observers_with_arguments(behaviours: &[&str]) -> Vec<Observer> {
    let of = |(i, b): (usize, &&str)| observer(i, &b.split(' ').collect::<Vec<_>>());
    behaviours.iter().enumerate().map(of).collect()
}

/// A verify of `behaviours` under `budget`, each after a map that needed 40 MiB. A
/// worker has the size that it really has, and at least 60 MiB.
fn verify_after_maps(tag: &str, behaviours: &[&str], jobs: usize, budget: u64) -> Run {
    let dir = scratch(tag);
    let obs = observers_with_arguments(behaviours);
    let store = open(&dir);
    let maps: Vec<_> = obs.iter().map(|o| (o, 40 * MIB)).collect();
    publish_peaks(&store, PLAN, Phase::Map, 1, &maps);
    let post = Post { pre: 0, declared: Digest([1; 32]), image: PostImage::Tree(vec![]) };
    let extra = JobExtra { post: Some(post), ..JobExtra::default() };
    let sampler = FakeSampler::new(Mode::AtLeast(60 * MIB));
    let opts = options(jobs, config(budget, None));
    let worker = fake_worker(1);
    let pool = Pool::none().with_jobs(jobs);
    run_bounded_in(store, &obs, Phase::Verify, &extra, &worker, &opts, &pool, &sampler)
}

/// What a map's peak of 40 MiB gives a verify by rule 2, and with the ratio of 60 MiB.
const BY_RULE_2: u64 = 130 * MIB;
const LEARNED: u64 = 75 * MIB;

/// §6 "Estimate": once 32 jobs of a verify completed, those that have not started are
/// estimated with their largest ratio, and more of them run at once.
#[test]
fn s6_verify_learns_from_its_own_jobs() {
    let behaviours = [&["sleep:40"; 35][..], &["sleep:1500"; 5]].concat();
    let r = verify_after_maps("verify-learns", &behaviours, 8, 4 * BY_RULE_2);
    let s = r.result.unwrap();
    assert_eq!((s.statuses, s.ends[End::Completed as usize]), ([40, 0, 0, 0], 40));
    let jobs = observers(&behaviours);
    let estimates: Vec<_> = jobs.iter().map(|o| records_of(&s.run, o)[0].estimate).collect();
    assert_eq!(estimates[..32], [BY_RULE_2; 32], "nothing is known yet");
    // At most three others ran when the 32nd completed.
    assert_eq!(estimates[35..], [LEARNED; 5]);
    assert!(s.run.run.workers_max >= 5, "four have room by rule 2: {}", s.run.run.workers_max);
}

/// §6 "Estimate": fewer than 32 jobs teach nothing.
#[test]
fn s6_verify_of_32_jobs_keeps_rule_2() {
    let r = verify_after_maps("verify-short", &["sleep:20"; 32], 1, 4 * BY_RULE_2);
    let run = r.result.unwrap().run;
    assert_eq!(run.jobs.iter().filter(|j| j.estimate == BY_RULE_2).count(), 32);
}

/// §6 "Estimate": a job that was killed is none of the 32, although its size is known.
#[test]
fn s6_verify_does_not_learn_from_a_killed_job() {
    let behaviours = [&["sleep:20"; 31][..], &["alloc:88 5000", "ok"]].concat();
    let r = verify_after_maps("verify-killed", &behaviours, 1, 80 * MIB);
    let run = r.result.unwrap().run;
    assert_eq!((run.jobs[31].end, run.jobs[31].shard.is_some()), (End::KilledMemory, true));
    // Less than the 104 MiB of the constant: a ratio from it would lower the estimate.
    assert!((80 * MIB..100 * MIB).contains(&run.jobs[31].peak_rss));
    assert_eq!(run.jobs[32].estimate, BY_RULE_2);
}

/// §6 "Estimate": a later job that needs three times its map's peak raises the
/// estimates of those after it, up to the constant.
#[test]
fn s6_verify_learns_from_a_late_job() {
    let behaviours = [&["sleep:40"; 32][..], &["ok", "alloc:120", "ok", "ok"]].concat();
    let r = verify_after_maps("verify-late", &behaviours, 1, 4 * BY_RULE_2);
    let run = r.result.unwrap().run;
    let estimates: Vec<_> = run.jobs.iter().map(|j| j.estimate).collect();
    assert_eq!(estimates[32..], [LEARNED, LEARNED, BY_RULE_2, BY_RULE_2]);
}

/// §6 "Estimate", "Pressure": a job that needs more than what the others taught is
/// killed for pressure and runs again. That is no failure.
#[test]
fn s6_verify_that_learned_too_little_requeues() {
    let behaviours = [&["sleep:40"; 33][..], &["sleep:2000", "alloc:120 1000"]].concat();
    // Room for two with the learned estimate, and not for 60 MiB and 120 MiB.
    let r = verify_after_maps("verify-overrun", &behaviours, 2, 170 * MIB);
    let s = r.result.unwrap();
    assert_eq!(s.statuses, [35, 0, 0, 0]);
    let late = records_of(&s.run, &observers_with_arguments(&behaviours)[34]);
    let ends: Vec<_> = late.iter().map(|j| (j.attempt, j.end)).collect();
    assert_eq!(ends, [(1, End::KilledMemory), (1, End::Completed)]);
    assert_eq!(late[0].estimate, LEARNED);
    assert!(late[1].estimate > 220 * MIB, "2 × its last sample: {}", late[1].estimate);
    assert_eq!(s.ends[End::KilledMemory as usize], 1);
}

/// The estimate of each of `obs` in a map phase over the records in `store`.
fn map_estimates(store: Store, obs: &[Observer]) -> Vec<u64> {
    let sampler = FakeSampler::new(Mode::Real);
    let opts = options(1, config(0, None));
    let r = run_bounded(store, obs, &fake_worker(1), &opts, &Pool::none(), &sampler);
    let run = r.result.unwrap().run;
    obs.iter().map(|o| records_of(&run, o)[0].estimate).collect()
}

/// §6 "Estimate" rule 2: a verify without a verify record takes the peak of the
/// newest map record times F, whatever the size of the unit's file.
#[test]
fn s6_estimate_of_a_verify_from_the_map() {
    let dir = scratch("estimate-from-map");
    let obs = observers(&["ok", "ok"]);
    let store = open(&dir);
    publish_peaks(&store, PLAN, Phase::Map, 1, &[(&obs[0], 900 * MIB), (&obs[1], 900 * MIB)]);
    publish_peaks(&store, PLAN, Phase::Map, 2, &[(&obs[0], 100 * MIB), (&obs[1], 40 * MIB)]);
    assert_eq!(verify_estimates(store, &obs), [325 * MIB, 130 * MIB]);
}

/// §6 "Estimate" rule 1 before rule 2: a peak of the phase itself wins, also when
/// the other phase has the newer record and the larger peak.
#[test]
fn s6_estimate_own_phase_wins() {
    let dir = scratch("estimate-own");
    let obs = observers(&["ok"]);
    let store = open(&dir);
    publish_peaks(&store, PLAN, Phase::Verify, 1, &[(&obs[0], 80 * MIB)]);
    publish_peaks(&store, PLAN, Phase::Map, 2, &[(&obs[0], 800 * MIB)]);
    assert_eq!(verify_estimates(store, &obs), [100 * MIB]);
}

/// §6 "Estimate": each unit takes its rule alone. One that the verify record lacks,
/// or has with an unknown peak (0), takes the map's; one that neither has takes its
/// file's size.
#[test]
fn s6_estimate_falls_back_unit_by_unit() {
    let dir = scratch("estimate-units");
    let obs = observers(&["ok", "ok", "ok", "ok"]);
    let store = open(&dir);
    publish_peaks(&store, PLAN, Phase::Verify, 1, &[(&obs[0], 80 * MIB), (&obs[1], 0)]);
    let map = [(&obs[0], 40 * MIB), (&obs[1], 40 * MIB), (&obs[2], 40 * MIB)];
    publish_peaks(&store, PLAN, Phase::Map, 2, &map);
    assert_eq!(verify_estimates(store, &obs), [100 * MIB, 130 * MIB, 130 * MIB, MIB]);
}

/// §6 "Estimate" rule 1: a map takes map records only. A unit that the newest one
/// lacks takes its peak in the one before, not its larger and newer verify peak; a
/// unit that only a verify has measured takes its file's size.
#[test]
fn s6_map_after_a_verify() {
    let dir = scratch("map-after-verify");
    let obs = observers(&["ok", "ok", "ok"]);
    let store = open(&dir);
    publish_peaks(&store, PLAN, Phase::Map, 1, &[(&obs[0], 40 * MIB), (&obs[1], 40 * MIB)]);
    let verify = [(&obs[0], 120 * MIB), (&obs[1], 120 * MIB), (&obs[2], 120 * MIB)];
    publish_peaks(&store, PLAN, Phase::Verify, 2, &verify);
    publish_peaks(&store, PLAN, Phase::Map, 3, &[(&obs[0], 60 * MIB)]);
    assert_eq!(map_estimates(store, &obs), [75 * MIB, 50 * MIB, MIB]);
}

/// §6 "Estimate" rule 1: under a budget, a map after a verify whose peaks would each
/// fill half of it runs as wide as its jobs, on any number of cores. The newest map
/// record has one unit.
#[test]
fn s6_map_after_a_verify_is_not_narrow() {
    let dir = scratch("map-after-verify-width");
    let obs = observers(&["sleep:1000"; 8]);
    let store = open(&dir);
    let verify: Vec<_> = obs.iter().map(|o| (o, GIB)).collect();
    publish_peaks(&store, PLAN, Phase::Verify, 1, &verify);
    publish_peaks(&store, PLAN, Phase::Map, 2, &[(&obs[0], 300 * MIB)]);
    let sampler = FakeSampler::new(Mode::Constant(MIB));
    let opts = options(8, config(2048 * MIB, None));
    let pool = Pool::none().with_jobs(8);
    let r = run_bounded(store, &obs, &fake_worker(1), &opts, &pool, &sampler);
    assert_eq!(r.result.unwrap().run.run.workers_max, 8);
}

/// §6 "Estimate": the peak of a unit is that of the newest record that has one for
/// it, in a verify's own records and in the map's. A record with a peak of 0 for the
/// unit, or one that does not decode, is passed over.
#[test]
fn s6_estimate_from_the_newest_record_that_has_the_unit() {
    let obs = observers(&["ok", "ok", "ok", "ok"]);
    let full = [(&obs[0], 40 * MIB), (&obs[1], 40 * MIB), (&obs[2], 40 * MIB)];
    let part = [(&obs[0], 20 * MIB), (&obs[1], 0)];
    let records = |tag: &str, phase: Phase| {
        let store = open(&scratch(tag));
        publish_peaks(&store, PLAN, phase, 1, &full);
        publish_peaks(&store, PLAN, phase, 2, &part);
        fs::write(store.run_path(&PLAN, phase, 0, 3), b"not a record").unwrap();
        store
    };
    let map = records("newest-map", Phase::Map);
    assert_eq!(map_estimates(map, &obs), [25 * MIB, 50 * MIB, 50 * MIB, MIB]);
    let own = records("newest-verify", Phase::Verify);
    assert_eq!(verify_estimates(own, &obs), [25 * MIB, 50 * MIB, 50 * MIB, MIB]);
    let other = records("newest-verify-from-map", Phase::Map);
    assert_eq!(verify_estimates(other, &obs), [65 * MIB, 130 * MIB, 130 * MIB, MIB]);
}

/// §6.1 "Estimate": the newest 8 records of a phase are read, and no older one.
#[test]
fn s6_1_estimate_reads_eight_records() {
    let obs = observers(&["ok", "ok", "ok"]);
    let store = open(&scratch("estimate-bound"));
    publish_peaks(&store, PLAN, Phase::Map, 1, &[(&obs[2], 40 * MIB)]);
    publish_peaks(&store, PLAN, Phase::Map, 2, &[(&obs[1], 40 * MIB)]);
    for ns in 3..10 {
        publish_peaks(&store, PLAN, Phase::Map, ns, &[(&obs[0], 4 * MIB * (10 - ns))]);
    }
    assert_eq!(map_estimates(store, &obs), [5 * MIB, 50 * MIB, MIB]);
}

/// §6.1 "Estimate": a unit with two jobs in one record has the larger of their peaks,
/// whichever of the two came first.
#[test]
fn s6_estimate_takes_the_largest_job() {
    let dir = scratch("estimate-largest");
    let obs = observers(&["ok", "ok"]);
    let store = open(&dir);
    let peaks =
        [(&obs[0], 20 * MIB), (&obs[1], 40 * MIB), (&obs[0], 40 * MIB), (&obs[1], 20 * MIB)];
    publish_peaks(&store, PLAN, Phase::Map, 1, &peaks);
    assert_eq!(map_estimates(store, &obs), [50 * MIB, 50 * MIB]);
}

/// §6.1 "Estimate": a record that does not decode has no peak and counts as one of the
/// 8. So the ninth is not read, and the unit that it alone has takes its file's size.
#[test]
fn s6_1_undecodable_counts_among_eight() {
    let dir = scratch("estimate-undecodable");
    let obs = observers(&["ok", "ok"]);
    let store = open(&dir);
    publish_peaks(&store, PLAN, Phase::Map, 1, &[(&obs[1], 40 * MIB)]);
    for ns in 2..10 {
        if ns == 5 {
            fs::write(store.run_path(&PLAN, Phase::Map, 0, ns), b"not a record").unwrap();
        } else {
            publish_peaks(&store, PLAN, Phase::Map, ns, &[(&obs[0], 40 * MIB)]);
        }
    }
    assert_eq!(map_estimates(store, &obs), [50 * MIB, MIB]);
}

/// §5.6 "Errors": an earlier run record that cannot be read, here a directory of its
/// name, is an error of the store, returned before anything starts: no worker has a log
/// or leaves a shard, and no run record is published.
#[test]
fn s5_6_read_error_of_a_run_record() {
    let dir = scratch("estimate-read-error");
    let obs = observers(&["fail"]);
    let store = open(&dir);
    let record = store.run_path(&PLAN, Phase::Map, 0, 1);
    fs::create_dir_all(&record).unwrap();
    let sampler = FakeSampler::new(Mode::Real);
    let opts = options(1, config(0, None));
    let r = run_bounded(store, &obs, &fake_worker(1), &opts, &Pool::none(), &sampler);
    match r.result {
        Err(PoolError::Store(StoreError::Io { path, .. })) => assert_eq!(path, record),
        other => panic!("the run returns the error of the read: {other:?}"),
    }
    assert!(!log_of(&r.store, &obs[0], 1).exists(), "a worker was started");
    assert!(r.store.read_shard(&PLAN, Phase::Map, 0, &obs[0].id).unwrap().is_none());
    assert_eq!(fs::read_dir(record.parent().unwrap()).unwrap().count(), 1, "a run record");
}

/// §6 "Estimate": the records of another plan say nothing.
#[test]
fn s6_estimate_not_from_another_plan() {
    let dir = scratch("estimate-plan");
    let obs = observers(&["ok"]);
    let store = open(&dir);
    let other = Digest([0x56; 32]);
    publish_peaks(&store, other, Phase::Map, 1, &[(&obs[0], 800 * MIB)]);
    publish_peaks(&store, other, Phase::Verify, 2, &[(&obs[0], 800 * MIB)]);
    assert_eq!(verify_estimates(store, &obs), [MIB]);
}

/// §5.6 "Samples": what is read of a worker before its `Ready` is not its size, so
/// it neither kills the worker, for pressure or at its cap, nor is recorded. The
/// sampler shows a process of 8 GiB until the workers may send `Ready`, which is
/// ten sampling intervals after the first can have started.
#[test]
fn s5_6_no_sample_counts_before_ready() {
    for (tag, observer_memory) in [("cap", None), ("pressure", Some(16 * GIB))] {
        let dir = scratch(&format!("before-ready-{tag}"));
        let gate = dir.join("gate");
        let mut worker = fake_worker(1);
        worker.args.extend(["--ready-when".into(), gate.clone().into()]);
        let obs = observers(&["ok", "ok"]);
        let sampler = FakeSampler::new(Mode::Until { gate: gate.clone(), rss: 8 * GIB });
        let opts = options(2, config(4 * GIB, observer_memory));
        let release = std::thread::spawn({
            let interval = opts.sample_interval;
            move || {
                std::thread::sleep(10 * interval);
                fs::write(gate, b"go").unwrap();
            }
        });
        let r = run_bounded(open(&dir), &obs, &worker, &opts, &Pool::none(), &sampler);
        release.join().unwrap();
        let run = r.result.unwrap().run;
        assert_eq!(run.jobs.len(), 2, "{tag}: nothing is started again: {:?}", run.jobs);
        for j in &run.jobs {
            assert_eq!((j.end, j.estimate), (End::Completed, MIB), "{tag}");
            assert!(j.peak_rss < GIB, "{tag}: a peak of {}", j.peak_rss);
        }
        assert!(run.run.peak_rss_sum < GIB, "{tag}: a sum of {}", run.run.peak_rss_sum);
    }
}

/// `spec/model.md` §9, `spec/exec.md` §2: the run record names the round
/// it ran, and is published under that round.
#[test]
fn s2_run_record_carries_its_round() {
    let dir = scratch("round");
    let obs = observers(&["ok"]);
    let sampler = FakeSampler::new(Mode::Real);
    let opts = options(1, config(0, None));
    let r = run_bounded_round(open(&dir), &obs, 3, &fake_worker(1), &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    assert_eq!(s.run.run.round, 3);
    let published = RunRecord::from_bytes(&fs::read(&s.run_path).unwrap()).unwrap();
    assert_eq!(published.run.round, 3);
    let started = published.run.started_unix_ns;
    assert_eq!(s.run_path, r.store.run_path(&PLAN, Phase::Map, 3, started));
    assert!(r.store.read_shard(&PLAN, Phase::Map, 3, &obs[0].id).unwrap().is_some());
}

/// §4, §6 "Caps": the worker runs under the address-space cap (twice the
/// resident cap plus the stack plus 1 GiB); §5.1: `env_remove` is applied.
#[test]
fn s6_address_space_cap_and_env_remove() {
    let dir = scratch("limits");
    let gate = dir.join("release.gate");
    let wait_arg = format!("wait:{}", gate.display());
    let obs = observers(&[&wait_arg]);
    let sampler = FakeSampler::new(Mode::ReleaseAfterSamples {
        gates: vec![gate],
        rss: Some(MIB),
        want_worker_exec: true,
    });
    let mut worker = fake_worker(1);
    let var = "CARGO_MANIFEST_DIR";
    assert!(std::env::var_os(var).is_some(), "cargo sets {var} for tests");
    worker.env_remove.push(var.into());
    let r = run_bounded(
        open(&dir),
        &obs,
        &worker,
        &options(1, config(GIB, Some(100 * MIB))),
        &Pool::none(),
        &sampler,
    );
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 1);
    let seen = sampler.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    let (limits, environ) = seen.values().next().unwrap();
    let cap = 2 * 100 * MIB + STACK + GIB;
    let line = limits.lines().find(|l| l.starts_with("Max address space")).unwrap();
    assert!(line.contains(&format!(" {cap} ")), "{line} (want {cap})");
    let vars: Vec<&[u8]> = environ.split(|&b| b == 0).collect();
    assert!(!vars.is_empty());
    assert!(
        !vars.iter().any(|v| v.starts_with(format!("{var}=").as_bytes())),
        "{var} was inherited"
    );
}

/// WP-266: [`FakeSampler`] records a process's `limits` and `environ`, and
/// releases a barrier, only from a sample whose reads all follow the
/// worker's `exec`. The worker runs under a wrapper shaped like §4's (`sh`,
/// the worker's path among its arguments, `ulimit -v` then `exec`) that
/// first blocks on a fifo, so each step happens exactly where the test puts
/// it: a sample of the waiting wrapper records and releases nothing; a
/// sample during which the wrapper is let go and `exec`s (the hook runs
/// between the reads and the second look, and returns once the worker has
/// sent `Ready`) records and releases nothing either; the next sample
/// records the worker's capped limits and releases the gate.
#[test]
fn s6_sampler_reads_follow_the_exec() {
    let dir = scratch("exec-race");
    let hold = dir.join("hold.fifo");
    assert!(proc::tool("mkfifo").arg(&hold).status().unwrap().success(), "mkfifo");
    // Held open both ways by the test, so neither the wrapper's open nor the
    // test's write ever blocks: the wrapper waits in `read` alone.
    let mut holder = fs::OpenOptions::new().read(true).write(true).open(&hold).unwrap();
    let gate = dir.join("release.gate");
    let cap = 2 * 100 * MIB + STACK + GIB;
    let worker = fake_worker(1);
    // The wrapper is reached through an outer `sh` image that does not name
    // the worker and stays 0.5 s before `exec`ing it (its script, fifo and
    // worker come through the environment), so a `/proc/<pid>` read made
    // before the readiness byte sees the outer image and fails the cmdline
    // assertion below every time, not about 3% of runs (review 273 r3 SF-1).
    let wrapper = format!(
        "printf w; read -r line < \"$1\" || exit 125; shift; ulimit -v {} || exit 125; exec \"$@\"",
        cap / 1024
    );
    let outer = r#"sleep 0.5; exec sh -c "$SLIP_TEST_WRAPPER" slip-mem-limit "$SLIP_TEST_HOLD" "$SLIP_TEST_WORKER" "$@""#;
    let mut child = proc::tool("sh")
        .arg("-c")
        .arg(outer)
        .arg("slip-test-outer")
        .args(&worker.args)
        .env("SLIP_TEST_WRAPPER", wrapper)
        .env("SLIP_TEST_HOLD", &hold)
        .env("SLIP_TEST_WORKER", &worker.program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let mut stdout = child.stdout.take().unwrap();
    let _child = Probe(Some(child));
    // Wait until `sh` has finished `exec` and entered user space before
    // inspecting `/proc/<pid>` (WP-273: `Command::spawn` returns as soon as
    // `fork`/`vfork`+`begin_new_exec` unblocks the parent, before the kernel
    // finishes populating `/proc/<pid>/cmdline`).
    let mut ready = [0u8; 1];
    stdout.read_exact(&mut ready).expect("the wrapper starts and signals readiness");
    assert_eq!(ready, *b"w");
    let sampler = FakeSampler::new(Mode::ReleaseAfterSamples {
        gates: vec![gate.clone()],
        rss: Some(MIB),
        want_worker_exec: true,
    });
    let address_space = |limits: &str| -> String {
        limits.lines().find(|l| l.starts_with("Max address space")).unwrap().to_owned()
    };
    let ours = address_space(&fs::read_to_string("/proc/self/limits").unwrap());
    assert_eq!(address_space(&fs::read_to_string(format!("/proc/{pid}/limits")).unwrap()), ours);

    // The wrapper, held before its `ulimit -v`: its cmdline names the worker.
    let cmdline = fs::read(format!("/proc/{pid}/cmdline")).unwrap();
    assert!(
        String::from_utf8_lossy(&cmdline).contains("slip-fake-worker"),
        "wrapper cmdline did not name slip-fake-worker: {:?}",
        String::from_utf8_lossy(&cmdline)
    );
    let sample = sampler.sample(pid);
    assert_eq!((sample.rss, sample.hwm), (0, 0), "a wrapper must not report pressure");
    assert_eq!(sampler.pids(), 0, "a sample of the wrapper was recorded");
    assert!(!gate.exists(), "a sample of the wrapper released the gate");

    // The wrapper applies its cap and `exec`s between the reads and the
    // second look at the image.
    sampler.between_reads(move |_| {
        holder.write_all(b"go\n").unwrap();
        let mut first = [0u8; 1];
        stdout.read_exact(&mut first).expect("the worker starts and sends Ready");
    });
    let sample = sampler.sample(pid);
    assert_eq!((sample.rss, sample.hwm), (0, 0), "reads made before exec cannot report pressure");
    assert_eq!(sampler.pids(), 0, "reads made before the exec were recorded");
    assert!(!gate.exists(), "the gate was released on reads made before the exec");

    // After the exec: the worker's own limits, and the gate.
    let sample = sampler.sample(pid);
    assert_eq!((sample.rss, sample.hwm), (MIB, MIB), "post-exec pressure is reported");
    assert_eq!(sampler.pids(), 1);
    assert!(gate.exists());
    let seen = sampler.seen.lock().unwrap();
    let (limits, environ) = &seen[&pid];
    let line = address_space(limits);
    assert!(line.contains(&format!(" {cap} ")), "{line} (want {cap})");
    assert!(!environ.is_empty());
}

// ---------------------------------------------------------------------------
// §2 "Cleaning": the pool removes the tmp/ entries of the workers it reaps
// (WP-018)

fn scratch_records(log: &str) -> impl Iterator<Item = &str> {
    log.split_inclusive('\n')
        .filter_map(|line| line.strip_suffix('\n')?.strip_prefix("slip-fake-worker: scratch "))
}

fn scratch_logged(log: &Path) -> bool {
    fs::read_to_string(log).is_ok_and(|log| scratch_records(&log).next().is_some())
}

/// The entries every `scratch` line of the attempt's log names: they were
/// made (the line is written after them), and none exists any more.
fn assert_scratch_removed(store: &Store, o: &Observer, attempt: u64) {
    let log = fs::read_to_string(log_of(store, o, attempt)).unwrap();
    let lines: Vec<&str> = scratch_records(&log).collect();
    assert_eq!(lines.len(), 1, "attempt {attempt} made its scratch: {log:?}");
    for path in lines[0].split(' ') {
        assert!(Path::new(path).starts_with(store.root().join("tmp")), "{path}");
        assert!(!Path::new(path).exists(), "{path} is left after the run");
    }
}

/// The store's `tmp/` is empty.
fn assert_tmp_empty(store: &Store) {
    let tmp: Vec<OsString> =
        fs::read_dir(store.root().join("tmp")).unwrap().flatten().map(|e| e.file_name()).collect();
    assert!(tmp.is_empty(), "tmp/ is clean once run returns: {tmp:?}");
}

/// §2 "Cleaning": a worker that crashed (died by a signal, exited without
/// answering, panicked), violated the protocol or was killed for the time
/// limit leaves no `tmp/` entry once `run` returns: the pool removes them
/// when it reaps the worker.
#[test]
fn s2_cleaning_crashed_violating_and_timed_out_workers() {
    let dir = scratch("clean-crash");
    let behaviours = ["abort", "exit:3", "panic", "garbage", "hang", "ok"];
    let obs = observers(&behaviours);
    let mut opts = options(4, config(0, None));
    opts.observer_timeout = Some(Duration::from_secs(3));
    let sampler = FakeSampler::new(Mode::Real);
    let r = run_bounded(
        open(&dir),
        &obs,
        &scratch_worker(1),
        &opts,
        &Pool::none().with_jobs(4),
        &sampler,
    );
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 4);
    assert_eq!(s.statuses, [1, 0, 0, 5]);
    for (b, o) in behaviours.iter().zip(&obs) {
        let attempts: &[u64] = match *b {
            "ok" => &[],
            "hang" => &[1],
            _ => &[1, 2],
        };
        for &attempt in attempts {
            assert_scratch_removed(&r.store, o, attempt);
        }
    }
    assert_tmp_empty(&r.store);
}

/// §2 "Cleaning", §6 "Caps": a worker killed at its memory cap leaves no
/// `tmp/` entry.
#[test]
fn s2_cleaning_worker_killed_at_its_cap() {
    let dir = scratch("clean-cap");
    let store = open(&dir);
    let obs = observers(&["sleep:30000"]);
    let sampler =
        FakeSampler::new(Mode::AfterScratch { log: log_of(&store, &obs[0], 1), rss: 200 * MIB });
    let opts = options(1, config(GIB, Some(100 * MIB)));
    let r = run_bounded(store, &obs, &scratch_worker(1), &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 1);
    let ends: Vec<End> = records_of(&s.run, &obs[0]).iter().map(|j| j.end).collect();
    assert_eq!(ends, [End::KilledMemory]);
    assert_scratch_removed(&r.store, &obs[0], 1);
    assert_tmp_empty(&r.store);
}

/// §2 "Cleaning", §6 "Caps": hold the worker at its loose scratch file
/// after it creates `<pid>.d`, before it can log the complete scratch record.
#[test]
fn s2_cleaning_cap_waits_for_complete_scratch_record() {
    let dir = scratch("clean-cap-fifo");
    let store = open(&dir);
    let tmp = store.root().join("tmp");
    fs::create_dir_all(&tmp).unwrap();
    let worker = shell_worker(
        scratch_worker(1),
        r#"tmp="$1"; shift
           mkfifo "$tmp/$$.fake.tmp" || exit 125
           (while [ ! -d "$tmp/$$.d" ]; do sleep 0.01; done
            sleep 1; cat "$tmp/$$.fake.tmp" > /dev/null) &
           exec "$@""#,
        &[&tmp],
    );
    let obs = observers(&["sleep:30000"]);
    let sampler =
        FakeSampler::new(Mode::AfterScratch { log: log_of(&store, &obs[0], 1), rss: 200 * MIB });
    let opts = options(1, config(GIB, Some(100 * MIB)));
    let r = run_bounded(store, &obs, &worker, &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 1);
    let ends: Vec<End> = records_of(&s.run, &obs[0]).iter().map(|j| j.end).collect();
    assert_eq!(ends, [End::KilledMemory]);
    assert_scratch_removed(&r.store, &obs[0], 1);
    assert_tmp_empty(&r.store);
}

/// §2 "Cleaning", §6 "Pressure": a worker killed for pressure (and
/// requeued) leaves no `tmp/` entry. Uses an explicit overlap barrier
/// (`Mode::AfterScratchBarrier`, WP-229) so both workers always overlap with
/// scratch entries present regardless of host load.
#[test]
fn s2_cleaning_worker_killed_for_pressure() {
    let dir = scratch("clean-pressure");
    let store = open(&dir);
    let gate = dir.join("release.gate");
    let wait_arg = format!("wait:{}", gate.display());
    let obs = observers(&[&wait_arg, &wait_arg]);
    let sampler = FakeSampler::new(Mode::AfterScratchBarrier {
        tmp: store.root().join("tmp"),
        rss: 200 * MIB,
        gate,
        max_overlap_samples: 60,
    });
    let opts = options(2, config(300 * MIB, Some(GIB)));
    let r = run_bounded(store, &obs, &scratch_worker(1), &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 2);
    assert!(s.ends[End::KilledMemory as usize] >= 1, "a kill for pressure: {:#?}", s.run.jobs);
    assert_eq!(s.statuses, [2, 0, 0, 0]);
    assert_tmp_empty(&r.store);
}

// ---------------------------------------------------------------------------
// §7: signals delivered to a process running the pool

const PROBE: &str = "SLIP_EXEC_POOL_PROBE";
const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;
/// The probe's fifo.
const POOL_TOKENS: usize = 4;
/// The probe's `-j`.
const PROBE_JOBS: usize = 3;

/// The re-executed side: runs the pool over six `hang` jobs with `-j 3`
/// under the signal path, with workers that make `tmp/` entries. Does
/// nothing in a normal test run.
#[test]
fn probe() {
    let Some(dir) = std::env::var_os(PROBE) else { return };
    let dir = PathBuf::from(dir);
    let store = open(&dir);
    let pool = Pool::from_fifo(&dir.join("fifo")).unwrap();
    assert!(signals::install(Box::new(pool::cleanup_on_signal(&store))));
    let obs = observers(&["hang"; 6]);
    let mut opts = options(PROBE_JOBS, config(0, None));
    opts.observer_timeout = None;
    let result = pool::run(
        &store,
        &PLAN,
        &obs,
        Phase::Map,
        0,
        &scratch_worker(1),
        &opts,
        &pool,
        &slip_exec::process::ProcSampler,
    );
    assert!(matches!(result, Err(PoolError::Cancelled)), "{result:?}");
    let _ = signals::finish(std::process::ExitCode::SUCCESS);
    unreachable!("finish ends an interrupted process");
}

/// Our fake worker with that pid is alive (not gone, not a zombie, past the
/// wrapper's `exec`).
fn worker_alive(pid: u32) -> bool {
    worker_image(pid).is_some()
}

/// The start time (`stat` field 22) of the process with that pid, if it is
/// running the `slip-fake-worker` image and is not a zombie. The image is
/// its `exe`, not its `cmdline`: the address-space wrapper of §4 is `sh`
/// with the worker's path among its arguments until it `exec`s (WP-266).
/// The start time tells a later look whether it is the same process.
fn worker_image(pid: u32) -> Option<u64> {
    let proc = PathBuf::from(format!("/proc/{pid}"));
    let stat = fs::read_to_string(proc.join("stat")).ok()?;
    let exe = fs::read_link(proc.join("exe")).ok()?;
    if !exe.file_name()?.to_string_lossy().starts_with("slip-fake-worker") {
        return None;
    }
    let (_, rest) = stat.rsplit_once(')')?;
    let mut fields = rest.split_whitespace();
    if fields.next()? == "Z" {
        return None;
    }
    fields.nth(18)?.parse().ok()
}

/// The fake workers whose parent is `parent`.
fn workers_of(parent: u32) -> Vec<u32> {
    let mut out = Vec::new();
    for e in fs::read_dir("/proc").unwrap().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        let stat = fs::read_to_string(e.path().join("stat")).unwrap_or_default();
        let parent_pid = stat
            .rsplit_once(')')
            .and_then(|(_, rest)| rest.split_whitespace().nth(1)?.parse::<u32>().ok());
        if parent_pid == Some(parent) && worker_alive(pid) {
            out.push(pid);
        }
    }
    out
}

/// Kills and reaps the probe on every exit path of a test.
struct Probe(Option<std::process::Child>);

impl Drop for Probe {
    fn drop(&mut self) {
        if let Some(mut p) = self.0.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
    }
}

fn wait_for(what: &str, probe: &mut Probe, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        if let Ok(Some(s)) = probe.0.as_mut().unwrap().try_wait() {
            panic!("the probe ended ({s}) before {what}");
        }
        assert!(start.elapsed() < DEADLINE, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// §7 for a process running the pool: it dies by the signal; its workers
/// are gone; every token is back; the lock and `tmp/` are clean (the
/// workers' entries included, §2 "Cleaning"); a run
/// record exists with every job `cancelled` (the three running and the
/// three pending), and no log is left.
fn interrupted_run(signal: i32) {
    let dir = scratch(&format!("signal-{signal}"));
    let (fifo_path, holder) = fifo(&dir, POOL_TOKENS);
    let mut cmd = proc::program(std::env::current_exe().unwrap());
    cmd.args(["--exact", "probe", "--nocapture", "--test-threads=1", "-q"])
        .env(PROBE, &*dir)
        .env_remove("MAKEFLAGS")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut probe = Probe(Some(cmd.spawn().unwrap()));
    let pid = probe.0.as_ref().unwrap().id();
    let mut stderr = probe.0.as_mut().unwrap().stderr.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let store_dir = dir.join("store");
    let logs = store_dir.join("logs").join(PLAN.to_string()).join("map.0");
    let running = || {
        fs::read_dir(&logs).map_or(0, |d| {
            d.flatten()
                .filter(|e| {
                    fs::read_to_string(e.path()).is_ok_and(|t| t.contains("slip-fake-worker: hang"))
                })
                .count()
        })
    };
    wait_for("three running jobs", &mut probe, || running() == PROBE_JOBS);
    // Each running worker has its scratch directory and loose file (§2,
    // WP-018), which the signal path must remove.
    let entries = || fs::read_dir(store_dir.join("tmp")).map_or(0, |d| d.flatten().count());
    wait_for("the workers' tmp/ entries", &mut probe, || entries() >= 2 * PROBE_JOBS);
    let workers = workers_of(pid);
    assert_eq!(workers.len(), PROBE_JOBS, "{workers:?}");
    assert_eq!(
        jobserver::status(&fifo_path).unwrap(),
        POOL_TOKENS - (PROBE_JOBS - 1),
        "implicit + 2 held"
    );
    assert!(store_dir.join("lock").exists());

    assert!(
        proc::tool("kill")
            .args([format!("-{signal}"), pid.to_string()])
            .status()
            .unwrap()
            .success()
    );
    let signalled = Instant::now();
    let status = loop {
        if let Some(s) = probe.0.as_mut().unwrap().try_wait().unwrap() {
            break s;
        }
        assert!(signalled.elapsed() < DEADLINE, "the probe outlived its signal");
        std::thread::sleep(Duration::from_millis(10));
    };
    probe.0 = None;
    let stderr = reader.join().unwrap();
    assert_eq!(status.signal(), Some(signal), "{status} ({stderr})");
    // One line (spec §7). How many children and tokens the signal path
    // itself found depends on whether the cancelled pool got there first;
    // the fifo below is the real check.
    let lines: Vec<&str> = stderr.lines().filter(|l| l.starts_with("slip:")).collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    assert!(lines[0].starts_with(&format!("slip: signal {signal}: killed ")), "{stderr}");
    assert!(lines[0].ends_with(" jobserver token(s)"), "{stderr}");
    let start = Instant::now();
    while let Some(w) = workers.iter().find(|&&w| worker_alive(w)) {
        assert!(start.elapsed() < DEADLINE, "worker {w} survived the probe");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(jobserver::status(&fifo_path).unwrap(), POOL_TOKENS, "every token is back");
    assert!(!store_dir.join("lock").exists(), "the lock is removed");
    let tmp: Vec<_> =
        fs::read_dir(store_dir.join("tmp")).unwrap().flatten().map(|e| e.file_name()).collect();
    assert!(tmp.is_empty(), "tmp/ is clean: {tmp:?}");
    let runs: Vec<PathBuf> = fs::read_dir(store_dir.join("runs").join(PLAN.to_string()))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    assert_eq!(runs.len(), 1, "{runs:?}");
    let record = RunRecord::from_bytes(&fs::read(&runs[0]).unwrap()).unwrap();
    let obs = observers(&["hang"; 6]);
    let mut seen = HashSet::new();
    for j in &record.jobs {
        assert_eq!((j.attempt, j.end, j.shard), (1, End::Cancelled, None), "{j:?}");
        assert!(seen.insert(j.observer), "one record per observer");
    }
    assert_eq!(seen, obs.iter().map(|o| o.id).collect::<HashSet<_>>());
    let left: Vec<OsString> =
        fs::read_dir(&logs).unwrap().flatten().map(|e| e.file_name()).collect();
    assert!(left.is_empty(), "the logs of cancelled attempts are removed: {left:?}");
    drop(holder);
}

#[test]
fn s7_sigint_while_the_pool_runs() {
    interrupted_run(SIGINT);
}

#[test]
fn s7_sigterm_while_the_pool_runs() {
    interrupted_run(SIGTERM);
}

/// WP-524: a worker killed directly with `SIGKILL` mid-job cannot return a
/// jobserver token itself; because the coordinator holds the token for each
/// worker and releases it on reap/finish, the private FIFO is whole again
/// when the coordinator exits. The tokens in use are read once, with all
/// three workers in their gated jobs: nothing is asking for a token then,
/// and [`jobserver::status`] takes the idle ones out to count them.
#[test]
fn wp524_worker_sigkill_mid_job_returns_jobserver_tokens() {
    let dir = scratch("wp524-worker-sigkill");
    let (fifo_path, _holder) = fifo(&dir, POOL_TOKENS);
    let pool = Pool::from_fifo(&fifo_path).unwrap().with_jobs(3);
    assert_eq!(jobserver::status(&fifo_path).unwrap(), POOL_TOKENS);

    let gate = dir.join("release.gate");
    let wait_arg = format!("wait:{}", gate.display());
    let obs = observers(&[&wait_arg, &wait_arg, &wait_arg]);
    let opts = options(3, config(0, None));
    let store = open(&dir);
    let tmp_dir = store.root().join("tmp");

    let fifo_for_killer = fifo_path.clone();
    let gate_for_killer = gate.clone();
    let killer = std::thread::spawn(move || {
        let start = Instant::now();
        // Wait deterministically for this test's own workers (identified by
        // `<pid>.d` inside this test's private `<store>/tmp`, avoiding any
        // parallel test's workers), which each hold a token before they start.
        let victim = loop {
            let pids: Vec<u32> = fs::read_dir(&tmp_dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name();
                    let s = name.to_str()?;
                    let pid: u32 = s.strip_suffix(".d")?.parse().ok()?;
                    worker_alive(pid).then_some(pid)
                })
                .collect();
            if pids.len() == 3 {
                break pids[0];
            }
            assert!(start.elapsed() < DEADLINE, "timed out waiting for three workers ({pids:?})");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(
            jobserver::status(&fifo_for_killer).unwrap(),
            POOL_TOKENS - 2,
            "three workers hold the implicit token and 2 of the pool"
        );
        let status = proc::program("kill")
            .args(["-KILL", &victim.to_string()])
            .status()
            .expect("kill -KILL victim worker");
        assert!(status.success(), "kill -KILL {victim} failed: {status}");
        // Wait until the victim worker is gone, then release the gate so the
        // coordinator reaps/retries and completes cleanly.
        let reap_start = Instant::now();
        while worker_alive(victim) {
            assert!(reap_start.elapsed() < DEADLINE, "victim {victim} survived SIGKILL");
            std::thread::sleep(Duration::from_millis(10));
        }
        fs::write(&gate_for_killer, b"go\n").unwrap();
    });

    let sampler = FakeSampler::new(Mode::Constant(0));
    let r = run_bounded(store, &obs, &scratch_worker(1), &opts, &pool, &sampler);
    killer.join().unwrap();
    let s = r.result.expect("coordinator finishes after worker SIGKILL retry");
    check_run(&s, &r.store, &obs, 3);
    assert!(
        s.ends[End::Crashed as usize] >= 1,
        "expected at least one crashed attempt from SIGKILL: {:?}",
        s.ends
    );
    assert_eq!(
        idle_after_run(&pool, &fifo_path),
        POOL_TOKENS,
        "every jobserver token must be back in the FIFO after worker SIGKILL"
    );
}

/// Wraps `fake_worker(1)` in `/bin/sh -c 'sleep 0.3; exec "$@"'` so
/// the sampler observes the pre-exec shell image under realistic load.
fn late_exec_worker(inner: WorkerCommand) -> WorkerCommand {
    shell_worker(inner, "sleep 0.3; exec \"$@\"", &[])
}

fn shell_worker(inner: WorkerCommand, script: &str, paths: &[&Path]) -> WorkerCommand {
    let mut args: Vec<OsString> = vec!["-c".into(), script.into(), "slip-test-worker".into()];
    args.extend(paths.iter().map(|p| p.as_os_str().to_owned()));
    args.push(inner.program.into());
    args.extend(inner.args);
    WorkerCommand { program: PathBuf::from("/bin/sh"), args, env_remove: inner.env_remove }
}

/// WP-273 FR1 MF-1: a fake sampler whose release depends on seeing each worker
/// after its `exec` must not report synthetic pressure RSS for a pre-exec
/// wrapper, otherwise the pool kills the newest worker before `seen_pids`
/// records it and `ReleaseAfterPressure` never writes the gate.
#[test]
fn s6_pressure_with_late_exec() {
    let dir = scratch("pressure-late-exec");
    let gate = dir.join("release.gate");
    let wait_arg = format!("wait:{}", gate.display());
    let obs = observers(&[&wait_arg, &wait_arg]);
    let sampler = FakeSampler::new(Mode::ReleaseAfterPressure {
        rss: 200 * MIB,
        gate,
        max_overlap_samples: 60,
    });
    let opts = options(2, config(300 * MIB, Some(GIB)));
    let late = late_exec_worker(fake_worker(1));
    let r = run_bounded(open(&dir), &obs, &late, &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 2);
    let b = records_of(&s.run, &obs[1]);
    assert_eq!(
        b.iter().map(|j| (j.attempt, j.end, j.shard.is_some())).collect::<Vec<_>>(),
        [(1, End::KilledMemory, false), (1, End::Completed, true)]
    );
    assert_eq!(s.run.run.peak_rss_sum, 400 * MIB);
}

/// Control for [`s6_pressure_with_late_exec`]: the same late-`exec` worker
/// under a budget with no pressure completes cleanly.
#[test]
fn s6_control_late_exec_no_pressure() {
    let dir = scratch("control-late-exec");
    let gate = dir.join("release.gate");
    let wait_arg = format!("wait:{}", gate.display());
    let obs = observers(&[&wait_arg, &wait_arg]);
    let sampler = FakeSampler::new(Mode::ReleaseAfterPressure {
        rss: 200 * MIB,
        gate,
        max_overlap_samples: 60,
    });
    let opts = options(2, config(4 * GIB, Some(GIB)));
    let late = late_exec_worker(fake_worker(1));
    let r = run_bounded(open(&dir), &obs, &late, &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 2);
}

/// `spec/exec.md` §4 and §6, WP-273 FR2 SF-2: only the second worker
/// arrives late. Its shell contributes no pressure even while the first
/// worker is already sampled. Pressure then kills and requeues the second
/// worker once, after its exec.
#[test]
fn s6_pressure_with_only_second_late_exec() {
    let dir = scratch("pressure-second-late-exec");
    let gate = dir.join("release.gate");
    let wait_arg = format!("wait:{}", gate.display());
    let obs = observers(&[&wait_arg, &wait_arg]);
    let sampler = FakeSampler::new(Mode::ReleaseAfterPressure {
        rss: 200 * MIB,
        gate,
        max_overlap_samples: 60,
    });
    let mut opts = options(2, config(300 * MIB, Some(GIB)));
    opts.observer_timeout = Some(Duration::from_secs(10));
    let worker = shell_worker(
        fake_worker(1),
        r#"if ! mkdir "$1" 2>/dev/null && mkdir "$2" 2>/dev/null; then sleep 0.5; fi
           shift 2; exec "$@""#,
        &[&dir.join("first"), &dir.join("second")],
    );
    let r = run_bounded(open(&dir), &obs, &worker, &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 2);
    let second = records_of(&s.run, &obs[1]);
    assert_eq!(
        second.iter().map(|j| (j.attempt, j.end, j.shard.is_some())).collect::<Vec<_>>(),
        [(1, End::KilledMemory, false), (1, End::Completed, true)]
    );
    assert_eq!(s.run.run.peak_rss_sum, 400 * MIB);
    assert_eq!(s.statuses, [2, 0, 0, 0]);
}

/// `spec/exec.md` §4 and §6, WP-273 FR2 MF-2: the first-started wrapper waits
/// until the other process releases gate 1. Sharing gate 2 ensures neither
/// observer can finish before its own worker is sampled.
#[test]
fn s6_late_exec_observers_share_second_sample_gate() {
    let dir = scratch("late-samples");
    let g1 = dir.join("g1.gate");
    let g2 = dir.join("g2.gate");
    let wait_arg = format!("wait:{}", g2.display());
    let obs = observers(&[&wait_arg, &wait_arg]);
    let sampler = FakeSampler::new(Mode::ReleaseAfterSamples {
        gates: vec![g1.clone(), g2],
        rss: Some(200 * MIB),
        want_worker_exec: true,
    });
    let mut opts = options(2, config(300 * MIB, Some(GIB)));
    opts.sample_interval = Duration::from_millis(250);
    opts.observer_timeout = Some(Duration::from_secs(10));
    let worker = shell_worker(
        fake_worker(1),
        r#"if mkdir "$1" 2>/dev/null; then while [ ! -e "$2" ]; do sleep 0.01; done; fi
           shift 2; exec "$@""#,
        &[&dir.join("first"), &g1],
    );
    let r = run_bounded(open(&dir), &obs, &worker, &opts, &Pool::none(), &sampler);
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 2);
    assert_eq!(s.ends[End::KilledTime as usize], 0);
    assert_eq!(s.statuses, [2, 0, 0, 0]);
    assert!(sampler.pids() >= 2);
}

/// WP-273 FR1 MF-1 variant probes: late-`exec` workers under the other
/// [`FakeSampler`] modes (`ReleaseAfterConcurrent`, `AfterScratchBarrier`,
/// `Constant`).
#[test]
fn s6_late_exec_variant_probes() {
    // 1. `ReleaseAfterConcurrent`: uses `ProcSampler` (no synthetic pressure)
    //    and releases once two post-exec workers overlap.
    let dir = scratch("late-concurrent");
    let gate = dir.join("conc.gate");
    let wait_arg = format!("wait:{}", gate.display());
    let obs = observers(&[&wait_arg, &wait_arg]);
    let sampler = FakeSampler::new(Mode::ReleaseAfterConcurrent { want: 2, gate });
    let opts = options(2, config(0, None));
    let r = run_bounded(
        open(&dir),
        &obs,
        &late_exec_worker(fake_worker(1)),
        &opts,
        &Pool::none(),
        &sampler,
    );
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 2);

    // 2. `AfterScratchBarrier`: gates synthetic pressure RSS on `<tmp>/<pid>.d`
    //    (created by the worker after `exec`), so late `exec` completes cleanly.
    let dir = scratch("late-scratch");
    let gate = dir.join("scratch.gate");
    let wait_arg = format!("wait:{}", gate.display());
    let obs = observers(&[&wait_arg, &wait_arg]);
    let store = open(&dir);
    let sampler = FakeSampler::new(Mode::AfterScratchBarrier {
        tmp: store.root().join("tmp"),
        rss: 200 * MIB,
        gate,
        max_overlap_samples: 60,
    });
    let opts = options(2, config(300 * MIB, Some(GIB)));
    let r = run_bounded(
        store,
        &obs,
        &late_exec_worker(scratch_worker(1)),
        &opts,
        &Pool::none(),
        &sampler,
    );
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 2);

    // 3. `Constant`: no gate/barrier; killing a late-exec worker on cap fails
    //    promptly without hanging.
    let dir = scratch("late-constant");
    let obs = observers(&["sleep:30000"]);
    let sampler = FakeSampler::new(Mode::Constant(200 * MIB));
    let opts = options(1, config(GIB, Some(100 * MIB)));
    let r = run_bounded(
        open(&dir),
        &obs,
        &late_exec_worker(fake_worker(1)),
        &opts,
        &Pool::none(),
        &sampler,
    );
    let s = r.result.unwrap();
    check_run(&s, &r.store, &obs, 1);
    assert_eq!(records_of(&s.run, &obs[0])[0].end, End::KilledMemory);
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// §6 "Estimate": a job that rule 1 estimated keeps its estimate while the verify learns.
#[test]
fn s6_verify_learning_leaves_rule_1() {
    let dir = scratch("verify-rule-1");
    let obs = observers_with_arguments(&["sleep:40"; 36]);
    let store = open(&dir);
    let maps: Vec<_> = obs.iter().map(|o| (o, 40 * MIB)).collect();
    publish_peaks(&store, PLAN, Phase::Map, 1, &maps);
    publish_peaks(&store, PLAN, Phase::Verify, 1, &[(&obs[35], 200 * MIB)]);
    let post = Post { pre: 0, declared: Digest([1; 32]), image: PostImage::Tree(vec![]) };
    let extra = JobExtra { post: Some(post), ..JobExtra::default() };
    let sampler = FakeSampler::new(Mode::AtLeast(60 * MIB));
    let opts = options(1, config(4 * BY_RULE_2, None));
    let pool = Pool::none().with_jobs(1);
    let r = run_bounded_in(store, &obs, Phase::Verify, &extra, &fake_worker(1), &opts, &pool, &sampler);
    let run = r.result.unwrap().run;
    assert_eq!((run.jobs[34].estimate, run.jobs[35].estimate), (LEARNED, 250 * MIB));
}

// ---- review probes ----
fn zz_run(
    tag: &str,
    behaviours: &[String],
    map: &dyn Fn(usize) -> u64,
    own: &dyn Fn(usize) -> u64,
    jobs: usize,
    budget: u64,
) -> (Vec<u64>, Vec<u64>) {
    let dir = scratch(tag);
    let refs: Vec<&str> = behaviours.iter().map(String::as_str).collect();
    let obs: Vec<Observer> = refs
        .iter()
        .enumerate()
        .map(|(i, b)| observer(i, &b.split(' ').collect::<Vec<_>>()))
        .collect();
    let store = open(&dir);
    let maps: Vec<_> =
        obs.iter().enumerate().filter(|(i, _)| map(*i) != 0).map(|(i, o)| (o, map(i))).collect();
    publish_peaks(&store, PLAN, Phase::Map, 1, &maps);
    let owns: Vec<_> =
        obs.iter().enumerate().filter(|(i, _)| own(*i) != 0).map(|(i, o)| (o, own(i))).collect();
    if !owns.is_empty() {
        publish_peaks(&store, PLAN, Phase::Verify, 1, &owns);
    }
    let post = Post { pre: 0, declared: Digest([1; 32]), image: PostImage::Tree(vec![]) };
    let extra = JobExtra { post: Some(post), ..JobExtra::default() };
    let sampler = FakeSampler::new(Mode::AtLeast(60 * MIB));
    let opts = options(jobs, config(budget, None));
    let worker = fake_worker(1);
    let tokens = Pool::none().with_jobs(jobs);
    let o2 = obs.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let t0 = std::time::Instant::now();
    std::thread::spawn(move || {
        let r = pool::run_with(
            &store, &PLAN, &o2, Phase::Verify, 1, &extra, &worker, &opts, &tokens, &*sampler,
        );
        let _ = tx.send((store, r));
    });
    let (store, r) = rx.recv_timeout(std::time::Duration::from_secs(110)).expect("livelock?");
    let s = r.unwrap();
    let run = Run { store, result: Ok(s) };
    let s = run.result.unwrap();
    let mut first = Vec::new();
    let mut attempts_max = 0usize;
    let mut finals = Vec::new();
    for o in &obs {
        let rec = records_of(&s.run, o);
        first.push(rec[0].estimate / MIB);
        finals.push(rec[rec.len() - 1].estimate / MIB);
        attempts_max = attempts_max.max(rec.len());
    }
    eprintln!(
        "ZZ {tag}: statuses {:?} ends {:?} attempts_max {attempts_max} workers_max {} wall {:.1}s",
        s.statuses,
        s.ends,
        s.run.run.workers_max,
        t0.elapsed().as_secs_f64()
    );
    eprintln!("ZZ {tag}: first estimates {first:?}");
    eprintln!("ZZ {tag}: final estimates {finals:?}");
    (first, finals)
}

fn zz_none(_: usize) -> u64 {
    0
}

#[test]
fn zz_small_then_three_times() {
    let mut b = vec!["sleep:100".to_owned(); 32];
    b.extend(vec!["alloc:180 600".to_owned(); 24]);
    zz_run("zz-3x", &b, &|_| 60 * MIB, &zz_none, 8, 780 * MIB);
}

#[test]
fn zz_alternating_1_and_3_4() {
    let b: Vec<String> = (0..64)
        .map(|i| if i % 2 == 0 { "sleep:250".to_owned() } else { "alloc:204 250".to_owned() })
        .collect();
    zz_run("zz-alt", &b, &|_| 60 * MIB, &zz_none, 8, 780 * MIB);
}

#[test]
fn zz_unknown_map_and_own_record() {
    // every 5th: no map record (rule 3); every 7th: an own verify record (rule 1)
    let mut b = vec!["sleep:40".to_owned(); 60];
    b.extend(vec!["sleep:200".to_owned(); 20]);
    zz_run(
        "zz-mixed",
        &b,
        &|i| if i % 5 == 4 { 0 } else { 60 * MIB },
        &|i| if i % 7 == 6 { 200 * MIB } else { 0 },
        4,
        2000 * MIB,
    );
}

#[test]
fn zz_budget_below_one_estimate() {
    let b = vec!["sleep:20".to_owned(); 40];
    zz_run("zz-tiny", &b, &|_| 60 * MIB, &zz_none, 4, 70 * MIB);
}

#[test]
fn zz_map_peak_tiny() {
    // map peak of 1 byte for half: the ratio is capped, the estimate is tiny
    let b = vec!["sleep:40".to_owned(); 48];
    zz_run("zz-one-byte", &b, &|i| if i % 2 == 0 { 1 } else { 60 * MIB }, &zz_none, 4, 400 * MIB);
}
