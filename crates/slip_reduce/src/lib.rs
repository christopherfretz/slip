//! Reduce (`spec/edits.md` §5): a deterministic function from the map
//! shards of a transform run to one edit set (§6) and its declared changes
//! (§6.2). Works on model types only; no Kiln.
//!
//! Two passes over the shards. The first (§5.1 to §5.3) checks each shard,
//! joins its subjects, links, rules and group ties in memory and collapses
//! its claims, reports, `changed` entries, failures and files into runs of
//! at most `fan_in` shards, each a temporary file sorted by site; the runs
//! are merged `fan_in` at a time until one remains (§5.6). Streaming that
//! one file, each site goes through §5.2's treatment and §5.4's table;
//! only the live sites stay in memory. The second pass, when there is a
//! live site, reads the shards again for file agreement (§5.4). Then the
//! groups and the effect (§5.5), and the set's records (§6).
//! Decisions the spec left open: `spec/landed/edits/WP-062.md`.

#![forbid(unsafe_code)]

pub mod aliases;
pub mod batch;
mod declared;
pub mod directives;
pub mod existing;
pub mod fold;
mod geometry;
mod groups;
pub mod ladder;
mod meter;
pub mod ordered;
mod outcome;
mod pass1;
mod records;
mod runs;
mod set;
mod subjects;

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

use slip_model::declared::Declared;
use slip_model::edits::Stance;
use slip_model::editset::EditSet;
use slip_model::hash::{BASIS_TAG, Hasher};
use slip_model::keys::Rule;
use slip_model::transform::{Transform, TransformKind};
use slip_model::wire::Encoder;
use slip_model::{Digest, FileRef};

pub use crate::declared::declared;
pub use crate::meter::Peak;

use crate::meter::Meter;
use crate::pass1::{Ctx, Joined};
use crate::records::{Key, Sample, Val};
use crate::runs::{BasisEntry, BasisReader, Cleanup, RunReader, Scratch};
use crate::set::{Builder, Context, Parts};

/// The most shards of one run of the first pass, unless [`Options`] say otherwise.
pub const FAN_IN: usize = 64;

/// How reduce runs. Nothing here changes the edit set (§5.3).
#[derive(Clone, Debug)]
pub struct Options {
    /// The most shards of one run, and the most temporary files one merge
    /// reads. At least 2; §5.6's default is 64.
    pub fan_in: usize,
    /// The most threads of the first pass and of each merge level. At
    /// least 1.
    pub threads: usize,
    /// The directory of the temporary files (`tmp/` of the store). Reduce
    /// removes every file it made there before it returns.
    pub scratch: PathBuf,
}

impl Options {
    /// §5.6's `fan_in` of 64, one thread, temporary files under `scratch`.
    pub fn new(scratch: PathBuf) -> Options {
        Options { fan_in: FAN_IN, threads: 1, scratch }
    }
}

/// A residue candidate's physical file and pre-image byte range.
pub type ResidueRange = (Vec<u8>, u64, u64);

/// The final migration round's opt-in budget and its recorded site evidence.
#[derive(Debug)]
pub struct ResidueOptions<'a> {
    pub budget: u64,
    pub readers: &'a BTreeMap<Vec<u8>, BTreeSet<Digest>>,
    pub expected: &'a BTreeMap<ResidueRange, BTreeSet<Digest>>,
    pub dropped: &'a BTreeSet<ResidueRange>,
}

/// One opt-in D-1 candidate for a checked tier-0 claim. The map shard
/// remains the basis of the reduction, including when its claim is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimAlternative {
    pub shard: Digest,
    pub file: FileRef,
    pub lo: u64,
    pub hi: u64,
    pub original: Stance,
    /// `None` retains the as-written text at this site.
    pub replacement: Option<Vec<u8>>,
}

/// The shards of a run, in plan order (§5.7). `Sync`: the first pass and
/// the second read shards from several threads (landed WP-062 §1).
#[allow(clippy::len_without_is_empty)]
pub trait Shards: Sync {
    /// The bytes of the stored shard of the observer at `index` of the
    /// plan, or `None` (unparsed). An `Err` is an `Input` error naming the
    /// observer. Reduce decodes them, and their trailer is the `shard` of
    /// the `Basis` (§6): the id is of the bytes read, never asked for apart
    /// from them.
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String>;
    /// The number of observers of the plan.
    fn len(&self) -> usize;
    /// The observer at `index` of the plan.
    fn observer(&self, index: usize) -> Digest;
    /// Optional display path of the observer's main file (for diagnostics such
    /// as `observer <file> has errors`, `09-namespace-migration.md` §3.1).
    fn observer_file(&self, _index: usize) -> Option<String> {
        None
    }
    /// Explicit alternatives selected for one migration judge pass.
    fn claim_alternatives(&self, _index: usize) -> &[ClaimAlternative] {
        &[]
    }
    /// WP-463 choices on these exact map shards, in their base coordinates.
    fn site_ladders(&self) -> Option<&ladder::Ladders> {
        None
    }
    /// Permit a migration judge to parse surviving explicit groups even
    /// when an unrelated refusal prevents publishing an indivisible set.
    fn judge_preview(&self) -> bool {
        false
    }
}

/// What reduce made: the edit set, its declared changes if it was
/// accepted (§6.2), and the most it held at once (§5.6), which is not part
/// of the edit set.
#[derive(Clone, Debug)]
pub struct Reduced {
    pub edits: EditSet,
    pub declared: Option<Declared>,
    pub peak: Peak,
}

/// The first pass starts a run only while it is fewer than
/// `WINDOW_PER_THREAD × threads` runs ahead of the earliest run not yet
/// folded, so at most that many runs' joined states wait (§5.6).
pub const WINDOW_PER_THREAD: usize = 4;

/// Why reduce made no edit set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReduceError {
    /// A shard breaks §5.1 or §4.7, or two shards disagree about a key's
    /// rule (§5.2 rule 1): the least observer index that shows it.
    Input { observer: Digest, message: String },
    /// The temporary files could not be written or read, or reduce made a
    /// set its own reader refuses.
    Io(String),
    /// The [`Options`] are not usable: `fan_in` below 2 or `threads` 0.
    Options(String),
    /// The accepted edit set has both an insertion and a `dependent` piece,
    /// whose landings cannot then be computed from the edit set alone, so
    /// it has no `Declared` (`spec/edits.md` §6.2; WP-174 MF1). Reduce
    /// publishes nothing.
    DependentWithInsertions,
    /// Namespaces of the rename's `free_in` that no observer declares
    /// (`spec/edits.md` §9.5; WP-943): they name nothing, so that the new
    /// name is free there says nothing. `not_ok` observers did not answer
    /// (they did not parse, or their run failed).
    Undeclared { namespaces: Vec<String>, not_ok: u64 },
}

impl std::fmt::Display for ReduceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReduceError::Input { observer, message } => {
                write!(f, "the shard of observer {observer}: {message}")
            }
            ReduceError::Io(m) => write!(f, "reduce: {m}"),
            ReduceError::Options(m) => write!(f, "reduce: the options: {m}"),
            ReduceError::DependentWithInsertions => write!(
                f,
                "reduce: the edit set's declared changes: {}",
                slip_model::landings::LayoutError::DependentWithInsertions
            ),
            ReduceError::Undeclared { namespaces, not_ok } => {
                write!(f, "free-in: no observer declares the namespace")?;
                for (i, n) in namespaces.iter().enumerate() {
                    write!(f, "{} `{n}`", if i == 0 { "" } else { ", nor" })?;
                }
                if *not_ok > 0 {
                    write!(f, " ({not_ok} observer(s) did not answer)")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ReduceError {}

/// The least index of an error seen so far, and its message.
struct Least(Mutex<Option<(usize, String)>>);

impl Least {
    fn new() -> Least {
        Least(Mutex::new(None))
    }

    fn lock(&self) -> MutexGuard<'_, Option<(usize, String)>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Whether an error at a lower index is known: `index` cannot be the
    /// least.
    fn beaten(&self, index: usize) -> bool {
        self.lock().as_ref().is_some_and(|(i, _)| *i < index)
    }

    fn offer(&self, index: usize, message: String) {
        let mut g = self.lock();
        if g.as_ref().is_none_or(|(i, _)| index < *i) {
            *g = Some((index, message));
        }
    }

    fn take(self) -> Option<(usize, String)> {
        self.0.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// A panic's payload, kept to be resumed in the caller.
type Payload = Box<dyn Any + Send + 'static>;

/// Runs `job(0..count)` on up to `threads` threads, each taking the next
/// index; the threads spawned are at most `count` (one with one job or
/// one thread, on the caller's thread). Stops handing out work after the
/// first `Err` and returns it. A job that panics stops the hand-out too,
/// and its panic, the first one's payload, is resumed in the caller once
/// every thread has returned. Nothing is kept per job: a job folds its
/// result into shared state, so that memory does not grow with the number
/// of runs (§5.6).
fn pool(
    threads: usize,
    count: usize,
    job: &(dyn Fn(usize) -> Result<(), String> + Sync),
) -> Result<(), String> {
    let next = AtomicUsize::new(0);
    let failed = Mutex::new((None::<String>, None::<Payload>));
    let work = || {
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= count {
                break;
            }
            match catch_unwind(AssertUnwindSafe(|| job(i))) {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    next.store(count, Ordering::Relaxed);
                    let mut f = failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    f.0.get_or_insert(e);
                    break;
                }
                Err(payload) => {
                    next.store(count, Ordering::Relaxed);
                    let mut f = failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    f.1.get_or_insert(payload);
                    break;
                }
            }
        }
    };
    let n = threads.min(count).max(1);
    if n == 1 {
        work();
    } else {
        std::thread::scope(|s| {
            for _ in 0..n {
                spawn(s, work);
            }
        });
    }
    match failed.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner) {
        (_, Some(payload)) => resume_unwind(payload),
        (Some(e), None) => Err(e),
        (None, None) => Ok(()),
    }
}

/// `Scope::spawn` with a name, by which a process's reduce threads can be
/// counted from outside.
fn spawn<'s>(s: &'s std::thread::Scope<'s, '_>, work: impl FnOnce() + Send + 's) {
    let named = std::thread::Builder::new().name("slip-reduce".to_owned());
    named.spawn_scoped(s, work).expect("failed to spawn thread");
}

/// Snapshot of the first-pass window state reported to a test phase hook (WP-235).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowState {
    pub started: usize,
    pub folded: usize,
    pub waiting: usize,
    pub parked_workers: usize,
    pub stopped: bool,
}

/// The state the workers of the first pass share (see [`first_pass`]).
struct Fold {
    /// The next run to start: runs `..started` have been handed out.
    started: usize,
    /// The earliest run not yet folded: runs `..folded` are in `joined`.
    folded: usize,
    /// Runs that finished before an earlier one, by run: all in
    /// `folded + 1 .. folded + window`.
    waiting: BTreeMap<usize, Joined>,
    joined: Joined,
    /// Workers currently parked on the window condvar.
    parked_workers: usize,
    /// No more runs are handed out: a run failed, or a worker panicked.
    stop: bool,
    failed: Option<String>,
    /// The payload of the first run that panicked, resumed in the caller.
    panic: Option<Payload>,
}

impl Fold {
    fn snapshot(&self) -> WindowState {
        WindowState {
            started: self.started,
            folded: self.folded,
            waiting: self.waiting.len(),
            parked_workers: self.parked_workers,
            stopped: self.stop,
        }
    }
}

fn lock(m: &Mutex<Fold>) -> MutexGuard<'_, Fold> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Stops the first pass and wakes every worker when a worker unwinds
/// outside a run (a run's own panic is caught, see [`first_pass`]), so
/// that no worker waits for a run that the panicking one will never fold.
/// Such a panic is not caught: with one thread it reaches the caller as it
/// is; with several, `std::thread::scope` joins the workers and raises its
/// own panic ("a scoped thread panicked"), the original's payload lost.
struct WakeOnPanic<'a> {
    state: &'a Mutex<Fold>,
    wake: &'a Condvar,
}

impl Drop for WakeOnPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            lock(self.state).stop = true;
            self.wake.notify_all();
        }
    }
}

/// The first pass over `count` runs on up to `threads` threads: `job(r)`
/// is run `r`'s joined state, folded into one in run order (§5.6). The
/// threads spawned are at most `count` (one with one run or one thread,
/// on the caller's thread), whatever `threads` is.
///
/// **Back-pressure.** A worker starts run `r` only if `r < folded +
/// window`, `window = WINDOW_PER_THREAD × threads` (both saturating, so
/// that no `threads` makes it wrap to 0), `folded` the earliest
/// run not yet folded; otherwise it waits on `wake`. So every run in
/// `waiting` is in `folded + 1 .. folded + window`: at most `window - 1`
/// states wait, `window` with the run just finished before it is folded
/// (`reduce.peak.waiting_runs`).
///
/// **No deadlock.** A worker waits only between runs, never while it holds
/// one, and only while `started >= folded + window`. Then `started >
/// folded` (the window is at least 1), so run `folded` has been handed out
/// to a worker that is running it, not waiting: that worker finishes it
/// (or fails, or panics) without needing any other worker. When it
/// finishes, run `folded` is folded, `folded` grows, and it wakes every
/// waiting worker (`notify_all`), each of which checks the condition
/// again under the lock. When `started == folded` no worker waits (the
/// condition is false), so the earliest unfolded run can always be started.
/// A failed run stops the hand-out and wakes everyone: each worker
/// finishes the run it holds and returns, and the first error is the
/// result, as before the window. A run that panics is caught: the worker
/// stops the hand-out, keeps the first payload under the lock, wakes
/// everyone and returns; once every worker has returned, the caller
/// resumes that payload (`resume_unwind`), so the run's own panic reaches
/// the caller with any number of threads. A panic of a worker outside a
/// run (in the fold) is [`WakeOnPanic`]'s.
///
/// With one thread the condition is never true (each run is folded before
/// the next is started) and the runs are run in order on the caller's
/// thread, as before the window.
fn first_pass(
    threads: usize,
    count: usize,
    meter: &Meter,
    on_window: Option<&(dyn Fn(WindowState) + Sync)>,
    job: &(dyn Fn(usize) -> Result<Joined, String> + Sync),
) -> Result<Joined, String> {
    let window = WINDOW_PER_THREAD.saturating_mul(threads.max(1));
    let state = Mutex::new(Fold {
        started: 0,
        folded: 0,
        waiting: BTreeMap::new(),
        joined: Joined::default(),
        parked_workers: 0,
        stop: false,
        failed: None,
        panic: None,
    });
    let wake = Condvar::new();
    let notify = |s: &Fold| {
        if let Some(h) = on_window {
            h(s.snapshot());
        }
    };
    let work = || {
        let _wake = WakeOnPanic { state: &state, wake: &wake };
        let mut s = lock(&state);
        loop {
            if s.stop || s.started >= count {
                break;
            }
            if s.started >= s.folded.saturating_add(window) {
                s.parked_workers += 1;
                notify(&s);
                s = wake.wait(s).unwrap_or_else(std::sync::PoisonError::into_inner);
                s.parked_workers -= 1;
                continue;
            }
            let r = s.started;
            s.started += 1;
            drop(s);
            let out = catch_unwind(AssertUnwindSafe(|| job(r)));
            s = lock(&state);
            let f = &mut *s;
            match out {
                Ok(Ok(part)) => {
                    f.waiting.insert(r, part);
                    meter.waiting.at(f.waiting.len());
                    let before = f.folded;
                    while let Some(p) = f.waiting.remove(&f.folded) {
                        f.joined.join(p);
                        f.folded += 1;
                    }
                    notify(f);
                    if f.folded != before {
                        wake.notify_all();
                    }
                }
                Ok(Err(e)) => {
                    f.stop = true;
                    f.failed.get_or_insert(e);
                    notify(f);
                    wake.notify_all();
                }
                Err(payload) => {
                    f.stop = true;
                    f.panic.get_or_insert(payload);
                    notify(f);
                    wake.notify_all();
                }
            }
        }
    };
    let n = threads.min(count).max(1);
    if n == 1 {
        work();
    } else {
        std::thread::scope(|sc| {
            for _ in 0..n {
                spawn(sc, work);
            }
        });
    }
    let f = state.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(payload) = f.panic {
        resume_unwind(payload);
    }
    match f.failed {
        Some(e) => Err(e),
        None => Ok(f.joined),
    }
}

/// A run of the first pass: its shards' joined state.
fn first_pass_run(
    ctx: &Ctx<'_>,
    scratch: &Scratch,
    fan_in: usize,
    run: usize,
    least: &Least,
) -> Result<Joined, String> {
    let n = ctx.shards.len();
    let start = run * fan_in;
    let end = (start + fan_in).min(n);
    let mut records: BTreeMap<Key, Val> = BTreeMap::new();
    let mut joined = Joined::default();
    let mut entries = Vec::with_capacity(end - start);
    let meter = ctx.meter;
    for index in start..end {
        // Every index, read or not: the merge counts the indices of each
        // observer (§5.7: one observer once in a plan).
        let one = Val::Sample(Sample::one(index as u64));
        match records.entry(Key::Observer(ctx.shards.observer(index))) {
            std::collections::btree_map::Entry::Occupied(mut e) => e.get_mut().join(&one)?,
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(one);
            }
        }
        if least.beaten(index) {
            entries.push(BasisEntry { observer: ctx.shards.observer(index), shard: None });
            continue;
        }
        match pass1::read(ctx, index) {
            Err(m) => {
                least.offer(index, m);
                entries.push(BasisEntry { observer: ctx.shards.observer(index), shard: None });
            }
            Ok(r) => {
                match r.base_image {
                    pass1::ObservedImage::Absent => {}
                    pass1::ObservedImage::Base => joined.record_base_image(index, None),
                    pass1::ObservedImage::Image(id) => joined.record_base_image(index, Some(id)),
                }
                if r.shard.is_none() && !ctx.shards.claim_alternatives(index).is_empty() {
                    least.offer(index, "a judge alternative has no checked map shard".into());
                }
                if let Some(shard) = &r.shard
                    && let Err(m) =
                        pass1::fold(ctx, index, shard, r.entry.shard, &mut records, &mut joined)
                {
                    least.offer(index, m);
                }
                entries.push(r.entry);
            }
        }
    }
    meter.records.at(records.len());
    runs::write_basis(&scratch.basis(), start, &entries, meter)?;
    runs::write_run(scratch.run(0, run), &records, meter)?;
    Ok(joined)
}

/// The second pass (§5.4's file agreement) over one run of shards: every
/// `(size, content)` an `ok` shard gives a file of `wanted` in `inputs` or
/// `files`. Also checks that the shard is the one the first pass read.
fn second_pass_run(
    shards: &dyn Shards,
    meter: &Meter,
    scratch: &Scratch,
    fan_in: usize,
    run: usize,
    wanted: &BTreeMap<&[u8], u32>,
    least: &Least,
) -> Result<BTreeMap<u32, BTreeSet<(u64, Digest)>>, String> {
    let n = shards.len();
    let start = run * fan_in;
    let end = (start + fan_in).min(n);
    let mut seen: BTreeMap<u32, BTreeSet<(u64, Digest)>> = BTreeMap::new();
    let mut basis = BasisReader::open(&scratch.basis(), start, meter)?;
    for index in start..end {
        let entry = basis.next()?;
        let Some(id) = entry.shard else { continue };
        if least.beaten(index) {
            continue;
        }
        let changed = "the shard changed between the two passes of reduce";
        // The id of what this pass read against the id of what the first
        // pass read: bytes that no longer decode changed too.
        let (shard, _held) = match shards.open(index) {
            Ok(Some(bytes)) => match pass1::decode(&bytes) {
                Ok((s, again)) if again == id => (s, meter.sections.hold()),
                _ => {
                    least.offer(index, changed.into());
                    continue;
                }
            },
            Ok(None) => {
                least.offer(index, changed.into());
                continue;
            }
            Err(e) => {
                least.offer(index, format!("the shard cannot be read: {e}"));
                continue;
            }
        };
        let mut add = |path: &[u8], size: u64, content: Digest| {
            if let Some(&pid) = wanted.get(path) {
                seen.entry(pid).or_default().insert((size, content));
            }
        };
        for f in shard.inputs.iter().flatten() {
            add(&f.path, f.size, f.content);
        }
        for f in shard.edits.iter().flat_map(|e| e.files.iter()) {
            add(&f.path, f.size, f.content);
        }
    }
    Ok(seen)
}

/// §9.5 (WP-943): an error when no observer declares a namespace of the
/// request's `free_in`. With no answer at all nothing is said: the set is
/// then refused for having no observer.
fn undeclared(request: &Transform, joined: &Joined, observers: usize) -> Result<(), ReduceError> {
    let Some(rename) = request.rename.as_ref().filter(|_| joined.free_in.answers > 0) else {
        return Ok(());
    };
    let namespaces: Vec<String> = (0u64..)
        .zip(&rename.free_in)
        .filter(|(i, _)| !joined.free_in.declared.contains(i))
        .map(|(_, name)| String::from_utf8_lossy(&name.join(&b"::"[..])).into_owned())
        .collect();
    if namespaces.is_empty() {
        return Ok(());
    }
    let not_ok = (observers as u64).saturating_sub(joined.free_in.answers);
    Err(ReduceError::Undeclared { namespaces, not_ok })
}

/// The basis of the set (§6) and its unparsed observers, from the basis
/// file, in plan order.
fn basis_of(scratch: &Scratch, n: usize, meter: &Meter) -> Result<(Digest, Vec<Digest>), String> {
    let mut hasher = Hasher::new();
    hasher.update(BASIS_TAG.as_bytes()).update(&[0]);
    let mut enc = Encoder::new();
    enc.count(n);
    hasher.update(enc.as_bytes());
    let mut unparsed = Vec::new();
    let mut reader = BasisReader::open(&scratch.basis(), 0, meter)?;
    for _ in 0..n {
        let b = reader.next()?;
        let mut enc = Encoder::new();
        enc.digest(&b.observer);
        match &b.shard {
            None => {
                enc.u8(0);
                unparsed.push(b.observer);
            }
            Some(s) => {
                enc.u8(1).digest(s);
            }
        }
        hasher.update(enc.as_bytes());
    }
    Ok((hasher.finalize(), unparsed))
}

/// Guard G1 (`spec/edits.md` §4.2, `docs/design/10-insertion-lexical-obligations.md`
/// §3; WP-174 I0): the observers of the plan, selected or not, that have a
/// command-line argument or a main file by which clang may know a header
/// unit. The driver decides them from the plan (reduce does not read the
/// plan); reduce refuses with them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderUnits {
    /// How many observers of the plan G1 names; at least 1.
    pub observers: u64,
    /// The least [`slip_model::editset::FIRST_MAX`] of them by plan index,
    /// in plan order.
    pub first: Vec<Digest>,
}

/// Reduces the shards of round `round` of plan `plan` for the transform
/// `request` (its id `request_id`) to one edit set (§5, §6).
///
/// # Errors
///
/// [`ReduceError::Input`] for a shard that breaks §5.1 or §4.7, or a plan
/// that names one observer twice, naming the least observer index that
/// shows an error; [`ReduceError::Io`] if the temporary files fail;
/// [`ReduceError::Options`] if `options.fan_in` is less than 2 or
/// `options.threads` is 0.
pub fn reduce(
    request: &Transform,
    request_id: Digest,
    plan: Digest,
    round: u64,
    shards: &dyn Shards,
    options: &Options,
) -> Result<Reduced, ReduceError> {
    reduce_guarded(request, request_id, plan, round, shards, options, None)
}

/// As [`reduce`], under guard G1 when `header_units` is given (`spec/edits.md`
/// §4.2; WP-174 I0): a set that would be accepted with at least one
/// insertion edit is refused instead, with one `header_units` refusal of the
/// set that counts `header_units`' observers. Any other set is the set
/// [`reduce`] makes.
///
/// # Errors
///
/// As [`reduce`].
pub fn reduce_guarded(
    request: &Transform,
    request_id: Digest,
    plan: Digest,
    round: u64,
    shards: &dyn Shards,
    options: &Options,
    header_units: Option<&HeaderUnits>,
) -> Result<Reduced, ReduceError> {
    reduce_guarded_with_residue(
        request,
        request_id,
        plan,
        round,
        shards,
        options,
        header_units,
        None,
    )
}

/// As [`reduce_guarded`], with an opt-in budget on the final migration round.
///
/// # Errors
/// As [`reduce_guarded`]. Returns [`ReduceError::Options`] if a
/// residue policy is supplied to a non-migration request.
#[allow(clippy::too_many_arguments)]
pub fn reduce_guarded_with_residue(
    request: &Transform,
    request_id: Digest,
    plan: Digest,
    round: u64,
    shards: &dyn Shards,
    options: &Options,
    header_units: Option<&HeaderUnits>,
    residue: Option<&ResidueOptions<'_>>,
) -> Result<Reduced, ReduceError> {
    reduce_with_window_hook_inner(
        request,
        request_id,
        plan,
        round,
        shards,
        options,
        header_units,
        residue,
        None,
    )
}

/// [`reduce`] with a first-pass window state hook for deterministic test
/// synchronisation (test use only, WP-235).
#[doc(hidden)]
pub fn reduce_with_window_hook(
    request: &Transform,
    request_id: Digest,
    plan: Digest,
    round: u64,
    shards: &dyn Shards,
    options: &Options,
    on_window: &(dyn Fn(WindowState) + Sync),
) -> Result<Reduced, ReduceError> {
    reduce_with_window_hook_inner(
        request,
        request_id,
        plan,
        round,
        shards,
        options,
        None,
        None,
        Some(on_window),
    )
}

#[allow(clippy::too_many_arguments)]
fn reduce_with_window_hook_inner(
    request: &Transform,
    request_id: Digest,
    plan: Digest,
    round: u64,
    shards: &dyn Shards,
    options: &Options,
    header_units: Option<&HeaderUnits>,
    residue: Option<&ResidueOptions<'_>>,
    on_window: Option<&(dyn Fn(WindowState) + Sync)>,
) -> Result<Reduced, ReduceError> {
    if options.fan_in < 2 {
        return Err(ReduceError::Options(format!("fan_in is {}, not at least 2", options.fan_in)));
    }
    if options.threads == 0 {
        return Err(ReduceError::Options("threads is 0, not at least 1".into()));
    }
    if !request.indivisible || request.script.as_ref().is_none_or(|s| s.file != b"<migrate>") {
        if residue.is_some() {
            return Err(ReduceError::Options("residue requires an indivisible migration".into()));
        }
        if shards.judge_preview() || shards.site_ladders().is_some() {
            return Err(ReduceError::Options(
                "a judge preview requires an indivisible migration".into(),
            ));
        }
    }
    let scratch = Scratch::new(&options.scratch);
    let meter = Meter::default();
    let mut cleanup = Cleanup::new(&scratch, options.fan_in);
    let r = run(
        request,
        request_id,
        plan,
        round,
        shards,
        options,
        header_units,
        residue,
        &scratch,
        &mut cleanup,
        &meter,
        on_window,
    );
    drop(cleanup);
    r
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn run(
    request: &Transform,
    request_id: Digest,
    plan: Digest,
    round: u64,
    shards: &dyn Shards,
    options: &Options,
    header_units: Option<&HeaderUnits>,
    residue: Option<&ResidueOptions<'_>>,
    scratch: &Scratch,
    cleanup: &mut Cleanup<'_>,
    meter: &Meter,
    on_window: Option<&(dyn Fn(WindowState) + Sync)>,
) -> Result<Reduced, ReduceError> {
    let fan_in = options.fan_in;
    let n = shards.len();
    let input = |index: usize, message: String| ReduceError::Input {
        observer: shards.observer(index),
        message,
    };

    // Pass 1.
    let ctx = Ctx { request, request_id, round, shards, meter };
    let n_runs = n.div_ceil(fan_in).max(1);
    cleanup.basis = true;
    runs::create_basis(&scratch.basis(), n, meter).map_err(ReduceError::Io)?;
    cleanup.runs = n_runs;
    let least = Least::new();
    // The runs' states are joined in run order as they finish; the runs
    // that finish before an earlier one wait, at most a window of them
    // (§5.6, [`first_pass`]).
    let mut joined = first_pass(options.threads, n_runs, meter, on_window, &|r| {
        first_pass_run(&ctx, scratch, fan_in, r, &least)
    })
    .map_err(ReduceError::Io)?;
    // Merge.
    let mut level = 0;
    let mut count = n_runs;
    while count > 1 {
        let next = count.div_ceil(fan_in);
        let lv = level;
        pool(options.threads, next, &|g| {
            let inputs: Vec<PathBuf> =
                (g * fan_in..((g + 1) * fan_in).min(count)).map(|i| scratch.run(lv, i)).collect();
            runs::merge(&inputs, scratch.run(lv + 1, g), meter)?;
            for p in &inputs {
                std::fs::remove_file(p).map_err(|e| runs::io(p, &e))?;
            }
            Ok(())
        })
        .map_err(ReduceError::Io)?;
        level += 1;
        count = next;
    }

    let mut error = least.take();
    if let Some((c, id)) = joined.rule_conflict() {
        let c = usize::try_from(c).unwrap_or(usize::MAX);
        if error.as_ref().is_none_or(|(i, _)| c < *i) {
            error = Some((
                c,
                format!("the subject {id} has a rule other than an earlier shard gives it"),
            ));
        }
    }
    if let Some((c, msg)) = joined.base_image_conflict.take()
        && error.as_ref().is_none_or(|(i, _)| c < *i)
    {
        error = Some((c, msg));
    }

    // The merged stream opens with the observer records (they sort first):
    // a plan that names one observer twice is an error at the second index
    // that names it, the least with every error of the first pass (§5.7).
    let mut reader = RunReader::open(scratch.run(level, 0), meter).map_err(ReduceError::Io)?;
    let mut first = None;
    while let Some((k, v)) = reader.next().map_err(ReduceError::Io)? {
        let (Key::Observer(o), Val::Sample(s)) = (&k, &v) else {
            first = Some((k, v));
            break;
        };
        if let [a, b, ..] = s.first[..] {
            let i = usize::try_from(b).unwrap_or(usize::MAX);
            if error.as_ref().is_none_or(|(e, _)| i < *e) {
                error = Some((
                    i,
                    format!("the plan names the observer {o} at index {a} and again here"),
                ));
            }
        }
    }
    if let Some((i, m)) = error {
        return Err(input(i, m));
    }

    // Selection.
    let rename = request.kind == TransformKind::Rename;
    undeclared(request, &joined, n)?;
    let selection =
        subjects::select(&joined.subjects, &joined.links, rename, &joined.free_in.taken);
    let refused_subjects: BTreeSet<Digest> =
        selection.refusals.iter().filter_map(|r| r.subject).collect();

    // The stream.
    let mut builder = Builder::default();
    {
        let mut cx = Context {
            selected: &selection.selected,
            ties: &mut joined.ties,
            ladders: shards.site_ladders(),
        };
        if let Some((k, v)) = first {
            builder.push(k, v, &mut cx).map_err(ReduceError::Io)?;
            while let Some((k, v)) = reader.next().map_err(ReduceError::Io)? {
                builder.push(k, v, &mut cx).map_err(ReduceError::Io)?;
            }
        }
        builder.finish(&mut cx).map_err(ReduceError::Io)?;
    }
    builder.geometry();

    // Pass 2.
    let files = builder.agreement_files();
    let mut seen: BTreeMap<u32, BTreeSet<(u64, Digest)>> = BTreeMap::new();
    if !files.is_empty() {
        let wanted: BTreeMap<&[u8], u32> =
            files.iter().map(|&pid| (builder.paths[pid as usize].as_slice(), pid)).collect();
        let n_runs = n.div_ceil(fan_in);
        let least = Least::new();
        // A union: the order in which runs finish does not matter.
        let joined_seen = Mutex::new(BTreeMap::<u32, BTreeSet<(u64, Digest)>>::new());
        pool(options.threads, n_runs, &|r| {
            let part = second_pass_run(shards, meter, scratch, fan_in, r, &wanted, &least)?;
            let mut all = joined_seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            for (pid, s) in part {
                all.entry(pid).or_default().extend(s);
            }
            Ok(())
        })
        .map_err(ReduceError::Io)?;
        if let Some((i, m)) = least.take() {
            return Err(input(i, m));
        }
        seen = joined_seen.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    }
    builder.file_agreement(&seen);
    let observer = |i: u64| shards.observer(usize::try_from(i).unwrap_or(usize::MAX));
    let residue = residue
        .filter(|_| selection.refusals.is_empty())
        .map_or_else(Vec::new, |options| builder.residue(options, &observer));
    let indivisible = request.indivisible && !shards.judge_preview();
    builder.groups(
        indivisible,
        &refused_subjects,
        !selection.refusals.is_empty(),
        !residue.is_empty(),
    );

    // The set.
    let (basis, unparsed) = basis_of(scratch, n, meter).map_err(ReduceError::Io)?;
    let unparsed_held = unparsed.len();
    let set_subjects: Vec<_> = joined
        .subjects
        .iter()
        .filter(|(id, _)| selection.selected.contains(*id))
        .map(|(id, s)| s.to_subject(*id))
        .collect();
    let union: BTreeSet<Rule> = joined
        .rules
        .iter()
        .cloned()
        .chain(set_subjects.iter().filter_map(|s| s.rule.clone()))
        .collect();
    let rule_conflict = declared::conflicts(&union);
    let stats = &joined.stats;
    let mut counters = joined.counters.clone();
    let mut put = |name: &str, v: u64| {
        counters.insert(name.to_owned(), v);
    };
    put("reduce.shards", stats.ok);
    put("reduce.unparsed", unparsed.len() as u64);
    put("reduce.failed_runs", stats.failed_runs);
    put("reduce.claims", stats.claims);
    for (i, name) in ["replace", "keep", "refuse", "unresolved"].iter().enumerate() {
        put(&format!("reduce.claims.{name}"), stats.by_stance[i]);
    }
    put("reduce.subjects", joined.subjects.len() as u64);
    put("reduce.subjects.selected", set_subjects.len() as u64);
    put("reduce.rules", union.len() as u64);
    let display = |id: Digest| joined.subjects.get(&id).map(|s| s.display.clone());
    let set = builder.assemble(Parts {
        plan,
        round,
        transform: request_id,
        basis,
        indivisible,
        subjects: set_subjects,
        rules: declared::table_of(&joined.rules),
        subject_refusals: selection.refusals,
        residue,
        no_observer: stats.ok == stats.failed_runs,
        rule_conflict,
        header_units,
        unparsed,
        counters,
        observer: &observer,
        display: &display,
    });
    set.validate()
        .map_err(|e| ReduceError::Io(format!("reduce made an edit set its reader refuses: {e}")))?;
    // The one refusal of `declared` that a set reduce makes can meet, by
    // its own name (the same test `slip_model::landings::layout` makes).
    if set.state == slip_model::editset::SetState::Accepted
        && !set.insertions.edits.is_empty()
        && slip_model::landings::has_dependent(&set)
    {
        return Err(ReduceError::DependentWithInsertions);
    }
    let declared = declared(&set, &request.ownership).map_err(ReduceError::Io)?;
    Ok(Reduced { edits: set, declared, peak: meter.peak(unparsed_held) })
}
