//! The map job of a transform (`spec/edits.md` §8.1; `spec/exec.md` §5.2,
//! §8.4): the map task's parse and walk, then, in the same parse, the
//! transform over the same input. Work package WP-074, item 1.
//!
//! What a map job with a transform adds to M1's shard is the `edits`
//! section (17) and the `edits.*` counters (`spec/edits.md` §6.3), in a
//! shard that is `ok`; everything else is the map task's
//! ([`super::map_observer`]), which a job without a transform runs
//! unchanged.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Write as _;
use std::os::unix::ffi::OsStringExt as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;
use std::time::Instant;

use slip_digest::Input;
use slip_digest::query::Keys;
use slip_exec::store::{Object, Store};
use slip_exec::worker::Job;
use slip_model::LineEdits;
use slip_model::edits::Edits;
use slip_model::formats::content_id;
use slip_model::transform::{Script, TransformKind};
use slip_model::uncovered::Uncovered;
use slip_model::{Counter, Digest, Shard, Transform};
use slip_script::driver::{self, Budgets, Loaded, Outcome};
use slip_script::kiln_subject::KilnSubject;
use slip_script::subject::Subject as _;

/// The message of a script job reaching [`run_transform`] without the
/// loaded transform: only the worker's transform thread
/// ([`ScriptThread`]) runs a script.
pub const NO_SCRIPT: &str =
    "internal error: a script transform runs only on the worker's transform thread";

/// The environment variable that names a directory where each worker
/// appends one line per script job: the job's times (`docs/wp/WP-093.md`
/// rule 2), which are not deterministic and so are no counters. Unset or
/// empty: nothing is written. A measurement's switch, read by
/// `cargo xtask corpus script`; the shards do not depend on it.
pub const TIMES_ENV: &str = "SLIP_TRANSFORM_TIMES";

/// The stack the transform thread keeps below `with_transform` for itself.
const THREAD_MARGIN: usize = 1 << 20;

/// The `edits` section and counters for a finished unit; called inside the
/// closure of the parse, after the digest walk, on the same input
/// (`spec/edits.md` §8.1: the walk's output is complete before the
/// transform is entered).
///
/// `id` is the job's request id, the content id of the `TRFM` bytes read
/// ([`read_transform`]); the section names it.
///
/// The transform is chosen by the request's kind: `rename` is
/// `slip_refactor::run_counted` with keys over `input` and no rules (the
/// pre-image's key space) and the `FileRef` of each buffer that is an
/// input; `script` is [`LoadedScript::run`] over the unit, which `script`
/// must hold (else [`NO_SCRIPT`]).
///
/// # Errors
///
/// The script's (an error of the worker, not a failed run: a failed run is
/// a section with a `failure`); `slip_refactor`'s (a failure of Slip: §4.6,
/// the native rename has no failed run).
pub fn run_transform(
    transform: &Transform,
    id: Digest,
    unit: &slip_kiln::Unit<'_>,
    input: &Input<'_>,
    script: Option<&mut LoadedScript<'_>>,
) -> Result<(Edits, Vec<Counter>), String> {
    match transform.kind {
        TransformKind::Rename => {
            let mut keys = Keys::new(input);
            let inputs = unit.inputs();
            // `Sites::file_ref`'s answer, which `slip_refactor` documents
            // the worker passes: the input whose path is the buffer's real
            // path. A buffer with a real path is one the unit read (Kiln
            // lists no virtual buffer among the inputs).
            let files = |file| {
                let path = unit.real_path(file)?;
                let at = inputs.binary_search_by(|f| f.path.as_slice().cmp(path)).ok()?;
                Some(inputs[at].clone())
            };
            slip_refactor::run_counted(transform, id, unit, &mut keys, &files)
        }
        TransformKind::Script => match script {
            Some(loaded) => loaded.run(transform, id, unit),
            None => Err(NO_SCRIPT.to_owned()),
        },
    }
}

/// What a job's request asks for in its unit: the sections of a map shard.
#[derive(Debug)]
pub struct Ran {
    /// The one rename's or script's, or the first rename's of a batch.
    pub edits: Edits,
    /// `edits.*`, over all renames of a batch.
    pub counters: Vec<Counter>,
    pub uncovered: Option<Vec<Uncovered>>,
    /// The other renames' of a batch (`spec/landed/edits/WP-1005.md` §3).
    pub more: Option<Vec<LineEdits>>,
}

/// [`run_transform`] for the request, or for each rename of a batch in turn,
/// over the one parse; with the [`uncovered`] places unless the unit is an
/// `image` of the tree.
///
/// # Errors
///
/// Those of [`run_transform`].
pub fn run_request(
    transform: &Transform,
    id: Digest,
    unit: &slip_kiln::Unit<'_>,
    input: &Input<'_>,
    script: Option<&mut LoadedScript<'_>>,
    image: bool,
) -> Result<Ran, String> {
    if transform.batch.is_empty() {
        let (edits, counters) = run_transform(transform, id, unit, input, script)?;
        let uncovered = if image { None } else { uncovered(transform, unit, &[&edits]) };
        return Ok(Ran { edits, counters, uncovered, more: None });
    }
    let lines = transform.lines();
    let mut sum = std::collections::BTreeMap::<String, u64>::new();
    let mut edits = Vec::with_capacity(lines.len());
    for line in &lines {
        let (e, counters) = run_transform(line, id, unit, input, None)?;
        for c in counters {
            *sum.entry(c.name).or_default() += c.value;
        }
        edits.push(e);
    }
    let all: Vec<&Edits> = edits.iter().collect();
    let mut places: Vec<_> =
        lines.iter().map(|l| if image { None } else { uncovered(l, unit, &all) }).collect();
    let first = places.remove(0);
    let mut edits = edits.into_iter();
    let head = edits.next().ok_or("a batch without a rename")?;
    let more = edits
        .zip(places)
        .map(|(edits, places)| LineEdits { edits, uncovered: places.unwrap_or_default() })
        .collect();
    Ok(Ran {
        edits: head,
        counters: sum.into_iter().map(|(name, value)| Counter { name, value }).collect(),
        uncovered: first,
        more: Some(more),
    })
}

/// The places that spell a rename's old name in an owned file of the unit
/// and that no claim of `edits` (of a batch, every rename's) covers, each
/// with what the preprocessing record says of it (`spec/edits.md` §8.4,
/// WP-947); `None` when there is none, for another request, and without a
/// record.
pub fn uncovered(
    transform: &Transform,
    unit: &slip_kiln::Unit<'_>,
    edits: &[&Edits],
) -> Option<Vec<Uncovered>> {
    let name = transform.rename.as_ref()?.target.last()?;
    unit.pp_record()?;
    // The claims by the input they are in: `edits.files` are inputs.
    let mut claims: HashMap<u64, Vec<(u64, u64)>> = HashMap::new();
    for edits in edits {
        for c in &edits.claims {
            let path = edits.files[usize::try_from(c.file).ok()?].path.as_slice();
            let input = unit.inputs().binary_search_by(|f| f.path.as_slice().cmp(path)).ok()?;
            claims.entry(input as u64).or_default().push((c.lo, c.hi));
        }
    }
    let covered = |input: u64, lo: u64, hi: u64| {
        claims.get(&input).is_some_and(|c| c.iter().any(|&(a, b)| a <= lo && hi <= b))
    };
    let owned = |path: &[u8]| transform.ownership.is_owned(path);
    let places = slip_kiln::uncovered::uncovered(unit, name, &owned, &covered);
    (!places.is_empty()).then_some(places)
}

/// The request `id` from the store (`Object::Transform`): decoded with
/// every rule of `TRFM`, checked to have the content id `id`, and its
/// ownership's entries checked to exist and be spelled on disk
/// ([`crate::commands::entries_on_disk`], `spec/edits.md` §2.1), before
/// anything is parsed.
///
/// # Errors
///
/// A failure of the run, never a shard (`docs/wp/WP-074.md` "Interface"):
/// the store cannot be read, the request is not there, it is not a valid
/// `TRFM`, its content id is not `id`, or an ownership entry does not
/// exist or is not spelled on disk.
pub fn read_transform(store: &Store, id: &Digest) -> Result<Transform, String> {
    let path = store.object_path(Object::Transform, id);
    let bytes = store
        .read_object(Object::Transform, id)
        .map_err(|e| format!("cannot read the request {id}: {e}"))?
        .ok_or_else(|| format!("the request {id} is not in the store ({})", path.display()))?;
    let transform = Transform::from_bytes(&bytes)
        .map_err(|e| format!("{} is not a valid TRFM file: {e}", path.display()))?;
    match content_id(&bytes) {
        Ok(actual) if actual == *id => {
            crate::commands::entries_on_disk(&transform.ownership)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(transform)
        }
        Ok(actual) => Err(format!("{} has the content id {actual}, not {id}", path.display())),
        Err(e) => Err(format!("{} is not a valid TRFM file: {e}", path.display())),
    }
}

/// The transform of a script request, loaded once on the worker's
/// transform thread (`docs/wp/WP-092.md` rule 2), with the times of the
/// job running on it.
pub struct LoadedScript<'l> {
    /// The request id the transform was loaded for.
    request: Digest,
    loaded: Loaded<'l>,
    /// The job's times; the compile's are in the first job's only.
    times: Times,
}

impl std::fmt::Debug for LoadedScript<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadedScript")
            .field("request", &self.request)
            .field("loaded", &self.loaded)
            .finish_non_exhaustive()
    }
}

/// The times of one script job, in nanoseconds (`docs/wp/WP-093.md` rule
/// 2): wall and CPU of the transform thread.
#[derive(Clone, Copy, Debug, Default)]
struct Times {
    compile_wall: u64,
    compile_cpu: u64,
    run_wall: u64,
    run_cpu: u64,
    steps: u64,
    host_calls: u64,
}

impl LoadedScript<'_> {
    /// Runs the transform once over `unit` (`spec/api.md` §2.4) with the
    /// request's budgets and its ownership (`docs/wp/WP-092.md` rules 5
    /// and 6), inside the subject's key server, and encodes the outcome
    /// (`slip_script::shard`, `spec/edits.md` §4.8, §4.6).
    ///
    /// # Errors
    ///
    /// An error of the worker: the request is not the one loaded, the
    /// unit has no written-reference tables, the run is refused
    /// (`Loaded::run`'s errors: a retired transform), the key server
    /// panicked, or the section does not encode.
    fn run(
        &mut self,
        transform: &Transform,
        id: Digest,
        unit: &slip_kiln::Unit<'_>,
    ) -> Result<(Edits, Vec<Counter>), String> {
        let script = script_of(transform)?;
        if id != self.request || self.loaded.id() != script.id {
            return Err(format!(
                "internal error: the job's request {id} is not the request {} the transform \
                 thread loaded",
                self.request
            ));
        }
        let budgets = Budgets {
            steps: script.steps,
            bytes: script.bytes,
            depth: u32::try_from(script.depth).unwrap_or(u32::MAX),
        };
        let ownership = &transform.ownership;
        let owned = |path: &[u8]| ownership.is_owned(path);
        let subject = KilnSubject::new(unit, &owned)?;
        let started = Instant::now();
        let cpu = thread_cpu_ns();
        let loaded = &mut self.loaded;
        let keyed =
            subject.with_keys(|s| loaded.run(s, budgets, &slip_kiln::session::Cancel::new()));
        self.times.run_wall = elapsed_ns(started);
        self.times.run_cpu = thread_cpu_ns().saturating_sub(cpu);
        if keyed.server_panicked {
            return Err("internal error: the subject's key server panicked during the run".into());
        }
        let (outcome, stats) = keyed.value?;
        self.times.steps = stats.steps;
        self.times.host_calls = stats.host_calls;
        match outcome {
            Outcome::Completed(out) => slip_script::shard::encode(id, script, &out),
            Outcome::Failed(failure) => {
                slip_script::shard::encode_failure(id, &failure, &stats, &|file| {
                    subject.file_ref(file)
                })
            }
        }
    }
}

/// The script of a request of kind `script`.
fn script_of(transform: &Transform) -> Result<&Script, String> {
    transform.script.as_ref().ok_or_else(|| "a script request without its script".to_owned())
}

/// The worker's transform thread (`docs/wp/WP-092.md` rule 2): started at
/// the first job of a script request, it loads the transform once and
/// runs that request's jobs, each parsed on it
/// (`ParseOptions::on_calling_thread`), since a loaded transform runs only
/// on the thread that loaded it (`spec/api.md` §2.5 rule 5). The task's
/// job thread hands each job over and waits for its shard. A job of
/// another request ends the thread and starts another.
#[derive(Default)]
pub struct ScriptThread {
    running: Option<Running>,
}

impl std::fmt::Debug for ScriptThread {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScriptThread")
            .field("request", &self.running.as_ref().map(|r| r.request))
            .finish()
    }
}

struct Running {
    request: Digest,
    jobs: Sender<Job>,
    shards: Receiver<Result<Shard, String>>,
    handle: JoinHandle<()>,
}

impl ScriptThread {
    /// The shard of `job`, whose request `transform` (of id `request`) is
    /// a script, made on the transform thread, which has `stack` bytes of
    /// stack.
    ///
    /// # Errors
    ///
    /// The job's (`map_script_job`); the thread cannot be started.
    ///
    /// # Panics
    ///
    /// When the transform thread panicked: the job's thread panics in
    /// turn, so that the worker ends (`spec/exec.md` §5.2) as it does when
    /// a job's own thread panics.
    pub fn run(
        &mut self,
        job: &Job,
        transform: &Transform,
        request: Digest,
        stack: usize,
    ) -> Result<Shard, String> {
        if self.running.as_ref().is_some_and(|r| r.request != request) {
            self.stop();
        }
        if self.running.is_none() {
            self.running = Some(start(transform.clone(), request, stack)?);
        }
        let Some(running) = self.running.as_ref() else {
            unreachable!("the thread was just started")
        };
        let answer = running.jobs.send(job.clone()).ok().and_then(|()| running.shards.recv().ok());
        if let Some(shard) = answer {
            return shard;
        }
        let message = match self.running.take().map(|r| r.handle.join()) {
            Some(Err(payload)) => panic_text(&*payload),
            _ => "it ended without a shard".to_owned(),
        };
        panic!("the transform thread panicked: {message}")
    }

    /// Ends the transform thread, if one runs.
    fn stop(&mut self) {
        if let Some(r) = self.running.take() {
            drop(r.jobs);
            let _ = r.handle.join();
        }
    }
}

impl Drop for ScriptThread {
    fn drop(&mut self) {
        self.stop();
    }
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "a panic payload that is not text".to_owned()
    }
}

/// Starts the transform thread of `request`.
fn start(transform: Transform, request: Digest, stack: usize) -> Result<Running, String> {
    let stack = stack.max(driver::STACK + THREAD_MARGIN);
    let (jobs, jobs_in) = channel::<Job>();
    let (shards_out, shards) = channel::<Result<Shard, String>>();
    let handle = std::thread::Builder::new()
        .name("slip-transform".into())
        .stack_size(stack)
        .spawn(move || serve(&transform, request, stack - THREAD_MARGIN, &jobs_in, &shards_out))
        .map_err(|e| format!("cannot start the transform thread ({stack} bytes of stack): {e}"))?;
    Ok(Running { request, jobs, shards, handle })
}

/// The transform thread's body: loads the transform once, then makes the
/// shard of each job until the task drops its end of the channel.
fn serve(
    transform: &Transform,
    request: Digest,
    stack: usize,
    jobs: &Receiver<Job>,
    shards: &Sender<Result<Shard, String>>,
) {
    let fail_all = |message: String| {
        while jobs.recv().is_ok() {
            if shards.send(Err(message.clone())).is_err() {
                return;
            }
        }
    };
    let script = match script_of(transform) {
        Ok(s) => s,
        Err(e) => return fail_all(e),
    };
    let (resource, author, file) = match load_inputs(script) {
        Ok(x) => x,
        Err(e) => return fail_all(e),
    };
    let started = Instant::now();
    let cpu = thread_cpu_ns();
    driver::with_transform(&resource, &author, &file, stack, |loaded| {
        let compile_wall = elapsed_ns(started);
        let compile_cpu = thread_cpu_ns().saturating_sub(cpu);
        let loaded = match loaded {
            Ok(l) => l,
            // §4 rule 4: the coordinator loaded it before any worker
            // started, so this is the worker's failure, not the author's.
            Err(e) => {
                return fail_all(format!(
                    "internal error: the worker cannot load the transform the coordinator \
                     loaded: {e}"
                ));
            }
        };
        if loaded.id() != script.id {
            return fail_all(format!(
                "the transform's TransformId is {} in this worker and {} in the request: a file \
                 of the transform changed during the run (spec/edits.md §3)",
                loaded.id(),
                script.id
            ));
        }
        let mut state = super::ScriptState::new(LoadedScript {
            request,
            loaded,
            times: Times { compile_wall, compile_cpu, ..Times::default() },
        });
        while let Ok(job) = jobs.recv() {
            let started = Instant::now();
            let cpu = thread_cpu_ns();
            let shard = super::map_script_job(&job, transform, request, &mut state);
            let job_wall = elapsed_ns(started);
            let job_cpu = thread_cpu_ns().saturating_sub(cpu);
            let times = std::mem::take(&mut state.loaded.times);
            record_times(&job.observer.id, &times, job_wall, job_cpu);
            if shards.send(shard).is_err() {
                return;
            }
        }
    });
}

/// The resource directory, the author's options and the transform's file
/// of `script` (`spec/api.md` §2.1), as the coordinator's `slip map` gave
/// them.
fn load_inputs(script: &Script) -> Result<(PathBuf, Vec<String>, PathBuf), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find the slip binary: {e}"))?;
    let resource = slip_script::resource::resource_dir(
        &exe,
        std::env::var_os(slip_script::resource::RESOURCE_DIR_VAR).as_deref(),
    );
    let author = script
        .options
        .iter()
        .map(|o| {
            String::from_utf8(o.clone())
                .map_err(|_| "an option of the transform is not UTF-8".to_owned())
        })
        .collect::<Result<Vec<String>, String>>()?;
    let file = PathBuf::from(OsString::from_vec(script.file.clone()));
    Ok((resource, author, file))
}

fn elapsed_ns(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// The calling thread's CPU time, nanoseconds (the first field of
/// `/proc/thread-self/schedstat`); 0 where it cannot be read.
fn thread_cpu_ns() -> u64 {
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|s| s.split_ascii_whitespace().next()?.parse().ok())
        .unwrap_or(0)
}

/// Appends the job's line to `<$SLIP_TRANSFORM_TIMES>/<pid>.tsv` when the
/// variable names a directory ([`TIMES_ENV`]): the observer, then wall
/// and CPU nanoseconds of the compile (0 after the process's first job),
/// of the whole job (parse, digest, run, encode), and of the run, then
/// the run's steps and host calls. A line that cannot be written is
/// dropped: the times are a measurement, never the job's result.
fn record_times(observer: &Digest, t: &Times, job_wall: u64, job_cpu: u64) {
    let Some(dir) = std::env::var_os(TIMES_ENV).filter(|d| !d.is_empty()) else { return };
    // test-scratch: one case owner: the CLI test supplies a private output tree.
    let path = Path::new(&dir).join(format!("{}.tsv", std::process::id()));
    let line = format!(
        "{observer}\t{}\t{}\t{job_wall}\t{job_cpu}\t{}\t{}\t{}\t{}\n",
        t.compile_wall, t.compile_cpu, t.run_wall, t.run_cpu, t.steps, t.host_calls
    );
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(line.as_bytes());
    }
}
