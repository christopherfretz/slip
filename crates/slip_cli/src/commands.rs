//! `plan`, `parse`, `dump` and `resource` (`spec/exec.md` §8.1–§8.3,
//! §8.10), each over its parsed options and the two output streams, and
//! the pieces `verify` (`crate::verify_cmd`), `declare` and `units` share
//! with them: the store, the plan, the selection, the pool's options, the
//! worker command and the summary lines.
//!
//! Every write to standard output or standard error ignores its error
//! (`let _ = …`): a closed pipe must not become a panic and status 70.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use slip_cdb::plan::{self as cdb_plan, PlanError, Source, Tool};
use slip_exec::admission::{self, Config};
use slip_exec::jobserver::Pool;
use slip_exec::pool::{self, JobExtra, Options, PoolError, Summary, WorkerCommand};
use slip_exec::process::ProcSampler;
use slip_exec::signals;
use slip_exec::store::{Access, Store, StoreError};
use slip_kiln::{HostToolchain, KilnCheck};
use slip_model::text_escape::escape;
use slip_model::{Digest, End, Observer, Phase, Plan, Reason, Status, formats, json};
use slip_refactor::relocate::TRIAL_FRIEND_LINES_ENV;

use crate::args::{self, Db, Invocation, ParseArgs, PlanArgs, PlanSource, RunArgs};
use crate::status;

/// Why a command stopped early: the line to print and the status.
#[derive(Debug)]
pub(crate) enum Failure {
    /// Status 2; the usage text follows the line.
    Usage(String),
    /// Status 3; the line is `slip: <what>: <why>`.
    Input(String),
    /// `parse` was interrupted (§7): the signal path ends the process.
    Interrupted,
}

pub(crate) type Result<T> = std::result::Result<T, Failure>;

/// Runs `invocation` (anything but the worker).
pub fn dispatch(invocation: Invocation, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode {
    let parses = match &invocation {
        Invocation::Parse(_)
        | Invocation::Verify(_)
        | Invocation::Declare(_)
        | Invocation::Units(_)
        | Invocation::Toolchain { .. }
        | Invocation::Map(_)
        | Invocation::Rename(_)
        | Invocation::Check(_)
        | Invocation::Census(_)
        | Invocation::MigrateRun(_) => true,
        Invocation::Version
        | Invocation::Help
        | Invocation::Plan(_)
        | Invocation::Dump { .. }
        | Invocation::Resource { .. }
        | Invocation::Reduce(_)
        | Invocation::Apply(_)
        | Invocation::Panic
        | Invocation::Worker(_) => false,
    };
    if parses && let Err(e) = refuse_kiln_switch() {
        return finish(Err(e), out, err);
    }
    let result = match invocation {
        Invocation::Version => {
            let _ = writeln!(out, "{}", crate::version_line());
            Ok(status::OK)
        }
        Invocation::Help => {
            let _ = write!(out, "{}", args::USAGE);
            Ok(status::OK)
        }
        Invocation::Plan(a) => plan(&a, out, err),
        Invocation::Parse(a) => parse(&a, out, err),
        Invocation::Dump { file } => dump(&file, out),
        Invocation::Resource { write } => write_resource(&write),
        Invocation::Toolchain { json } => print_toolchain(json, out),
        Invocation::Verify(a) => return crate::verify_cmd::main(&a, out, err),
        Invocation::Declare(a) => return crate::declare::main(&a, out, err),
        Invocation::Units(a) => return crate::units::main(&a, out, err),
        Invocation::Map(a) => crate::transform::map::main(&a, out, err),
        Invocation::Rename(a) => crate::transform::rename::main(&a, out, err),
        Invocation::Reduce(a) => crate::transform::reduce::main(&a, out, err),
        Invocation::Check(a) => crate::transform::check::main(&a, out, err),
        Invocation::Apply(a) => crate::transform::apply::main(&a, out, err),
        Invocation::Census(a) => crate::census::main(&a, out, err),
        Invocation::MigrateRun(a) => crate::migrate_run::main(&a, out, err),
        Invocation::Panic => panic!("slip __panic: a deliberate panic"),
        Invocation::Worker(_) => unreachable!("the worker is run by `run`, not dispatched"),
    };
    finish(result, out, err)
}

/// A command's result as its exit status (§8.5): the line of a failure on
/// standard error (with the usage text for status 2).
pub(crate) fn finish(result: Result<u8>, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode {
    let _ = out.flush();
    match result {
        Ok(code) => ExitCode::from(code),
        Err(Failure::Usage(line)) => {
            let _ = writeln!(err, "slip: {line}");
            let _ = write!(err, "{}", args::USAGE);
            ExitCode::from(status::USAGE)
        }
        Err(Failure::Input(line)) => {
            let _ = writeln!(err, "slip: {line}");
            ExitCode::from(status::INPUT)
        }
        // `main` returns through `signals::finish`, which waits for the
        // signal thread to end the process by the signal.
        Err(Failure::Interrupted) => ExitCode::FAILURE,
    }
}

// ----- shared pieces -----------------------------------------------------------

pub(crate) fn tool() -> Tool {
    Tool { slip: env!("CARGO_PKG_VERSION").to_owned(), kiln: slip_kiln::kiln_version().to_owned() }
}

pub(crate) fn open_store(dir: &Path, access: Access) -> Result<Store> {
    Store::open(dir, access).map_err(|e| store_failure(dir, &e))
}

/// `slip: <what>: <why>` for a store error: the errors that name a path
/// already start with it.
pub(crate) fn store_failure(dir: &Path, e: &StoreError) -> Failure {
    match e {
        StoreError::Unrecognised(_) | StoreError::Io { .. } => Failure::Input(e.to_string()),
        _ => Failure::Input(format!("{}: {e}", dir.display())),
    }
}

fn sources(dbs: &[Db]) -> Vec<Source> {
    dbs.iter()
        .map(|d| Source {
            name: d.name.clone().unwrap_or_else(|| "default".to_owned()),
            path: d.path.clone(),
        })
        .collect()
}

/// Builds the plan (`spec/cdb.md` §7) with Kiln's front-end check, hashing
/// on the threads whose CPU tokens can be had without waiting (§8.1), and
/// publishes it. Prints the three kinds of line of §8.1; returns the plan,
/// its id and the status of `plan`.
pub(crate) fn build_and_publish(
    dbs: &[Db],
    closed_world: bool,
    jobs: Option<usize>,
    store: &Store,
    out: &mut dyn Write,
) -> Result<(Plan, Digest, u8)> {
    let tokens = token_pool(jobs);
    let mut held = Vec::new();
    while held.len() < tokens.jobs() {
        match tokens.try_acquire() {
            Some(t) => held.push(t),
            None => break,
        }
    }
    let threads = held.len().max(1);
    let built = cdb_plan::build(&sources(dbs), &KilnCheck, &tool(), threads);
    drop(held);
    let mut plan = built.map_err(|e| match e {
        PlanError::Usage(detail) => Failure::Usage(detail),
        e @ PlanError::Database { .. } => Failure::Input(e.to_string()),
    })?;
    plan.closed_world = closed_world;
    let id = store.publish_plan(&plan.to_bytes()).map_err(|e| store_failure(store.root(), &e))?;
    let _ = writeln!(out, "plan {id}");
    let _ = writeln!(out, "observers {}", plan.observers.len());
    if plan.closed_world {
        let _ = writeln!(out, "closed_world true");
    }
    let mut code = status::OK;
    for reason in Reason::ALL {
        let n = plan.excluded.iter().filter(|x| x.reason == reason).count();
        let _ = writeln!(out, "excluded {} {n}", reason.name());
        if n > 0 && reason != Reason::NotACompile {
            code = status::FINDINGS;
        }
    }
    Ok((plan, id, code))
}

/// The jobserver pool, bounded by `-j` (default: the cores available).
pub(crate) fn token_pool(jobs: Option<usize>) -> Pool {
    let pool = Pool::from_env();
    match jobs {
        Some(j) => pool.with_jobs(j),
        None => pool,
    }
}

/// Runs `f` with the number of threads it may use: one for each token of
/// `tokens` that can be had without waiting, at least one
/// (`spec/exec.md` §3). The tokens go back when `f` ends, however it ends.
pub(crate) fn with_threads<T>(tokens: &Pool, f: impl FnOnce(usize) -> T) -> T {
    with_threads_within(tokens, Duration::ZERO, f)
}

/// The same, but the asking ends only when no token has come for `refill`.
fn with_threads_within<T>(tokens: &Pool, refill: Duration, f: impl FnOnce(usize) -> T) -> T {
    let mut held = Vec::new();
    let mut last = Instant::now();
    while held.len() < tokens.jobs() {
        if let Some(token) = tokens.try_acquire() {
            held.push(token);
            last = Instant::now();
        } else if last.elapsed() < refill {
            std::thread::sleep(Duration::from_millis(1));
        } else {
            break;
        }
    }
    f(held.len().max(1))
}

/// The most threads that read a round's shards. The shards of as many readers are held at once.
const READERS: usize = 8;

/// How long a step over a round's shards waits for one more slot. A jobserver may keep
/// few of its free slots in the pipe and look only now and then whether they are gone.
const REFILL: Duration = Duration::from_millis(150);

/// The threads of a step over a round's shards: at most `most` and [`READERS`].
fn with_round_threads<T>(tokens: Pool, most: usize, f: impl FnOnce(usize) -> T) -> T {
    let most = tokens.jobs().min(READERS).min(most).max(1);
    with_threads_within(&tokens.with_jobs(most), REFILL, f)
}

/// Runs `f` with the threads that may read `shards` of a round: one for each, and the
/// caller's.
pub(crate) fn with_readers<T>(run: &RunArgs, shards: usize, f: impl FnOnce(usize) -> T) -> T {
    with_round_threads(token_pool(run.jobs), shards.saturating_add(1), |threads| {
        record_threads("read", threads);
        f(threads)
    })
}

/// The environment variable that names a directory where `migrate run`
/// appends one line per reduce, and one per step that reads a round's shards:
/// the number of threads it was given. Unset or
/// empty: nothing is written. A measuring aid for tests, which can see
/// threads that live for milliseconds only by chance; no result depends on it.
const REDUCE_THREADS_ENV: &str = "SLIP_REDUCE_THREADS";

/// The same for a reduce of `migrate run` over `shards`: no more than it has first runs.
pub(crate) fn with_reduce_threads<T>(
    run: &RunArgs,
    shards: usize,
    f: impl FnOnce(usize) -> T,
) -> T {
    with_round_threads(token_pool(run.jobs), shards.div_ceil(slip_reduce::FAN_IN), |threads| {
        record_threads("reduce", threads);
        f(threads)
    })
}

/// Records the threads of one `step` where [`REDUCE_THREADS_ENV`] says.
fn record_threads(step: &str, threads: usize) {
    if let Some(dir) = std::env::var_os(REDUCE_THREADS_ENV).filter(|d| !d.is_empty()) {
        record_threads_in(Path::new(&dir), step, threads);
    }
}

/// Appends the line of one step to `<dir>/<pid>.<step>.tsv`.
/// A line that cannot be written is dropped.
fn record_threads_in(dir: &Path, step: &str, threads: usize) {
    // test-scratch: one case owner: the CLI test supplies a private output tree.
    let path = dir.join(format!("{}.{step}.tsv", std::process::id()));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(format!("{threads}\n").as_bytes());
    }
}

// ----- plan (§8.1) ------------------------------------------------------------

fn plan(a: &PlanArgs, out: &mut dyn Write, _err: &mut dyn Write) -> Result<u8> {
    let store = open_store(&a.store, Access::Shared)?;
    signals::install(Box::new(slip_exec::store::cleanup_on_signal(&store)));
    let (_, _, code) = build_and_publish(&a.dbs, a.closed_world, a.jobs, &store, out)?;
    Ok(code)
}

// ----- parse (§8.2) -----------------------------------------------------------

fn parse(a: &ParseArgs, out: &mut dyn Write, err: &mut dyn Write) -> Result<u8> {
    let files = ownership(&a.owned, &a.readonly)?;
    let store = open_store(&a.run.store, Access::Exclusive)?;
    // From here an interruption kills the workers, returns the tokens,
    // publishes the run record, removes the workers' `tmp/` entries and
    // removes the lock (§7).
    signals::install(Box::new(pool::cleanup_on_signal(&store)));

    let (plan, id, plan_code) = match &a.source {
        PlanSource::Db(dbs) => build_and_publish(dbs, false, a.run.jobs, &store, out)?,
        PlanSource::Plan(x) => {
            let (plan, id) = load_plan_for_kiln(&store, x)?;
            let _ = writeln!(out, "plan {id}");
            if plan.closed_world {
                let _ = writeln!(out, "closed_world true");
            }
            (plan, id, status::OK)
        }
    };

    let selected = select_for_phase(&plan, &a.run, err);
    let tokens = token_pool(a.run.jobs);
    let options = pool_options(&a.run, tokens.jobs(), err);
    let worker = worker_command(&a.run)?;

    let run = match files {
        None => pool::run(
            &store,
            &id,
            &selected,
            Phase::Map,
            0,
            &worker,
            &options,
            &tokens,
            &ProcSampler,
        ),
        Some(o) => {
            let files_id =
                store.publish_blob(&o.to_bytes()).map_err(|e| store_failure(store.root(), &e))?;
            let extra =
                JobExtra { transform: None, post: None, files: Some(files_id), base_image: None };
            pool::run_with(
                &store,
                &id,
                &selected,
                Phase::Map,
                0,
                &extra,
                &worker,
                &options,
                &tokens,
                &ProcSampler,
            )
        }
    };
    let summary = match run {
        Ok(summary) => summary,
        Err(PoolError::Cancelled) => return Err(Failure::Interrupted),
        Err(PoolError::Store(e)) => return Err(store_failure(store.root(), &e)),
        Err(PoolError::Io(e)) => return Err(Failure::Input(format!("parse: {e}"))),
        Err(PoolError::Refused(what)) => {
            unreachable!("parse runs the map phase with only optional files: {what}")
        }
    };

    print_summary(&summary, &selected, out);

    let all_ok = report_not_ok(&summary, &selected, err);
    let parse_code = if all_ok { status::OK } else { status::FINDINGS };
    Ok(plan_code.max(parse_code))
}

/// The selection of a phase (§8.2): [`select`], with the warning when a
/// non-empty plan is left with no observer.
pub(crate) fn select_for_phase(plan: &Plan, a: &RunArgs, err: &mut dyn Write) -> Vec<Observer> {
    let selected = select(&plan.observers, &a.only, a.limit);
    if selected.is_empty() && !plan.observers.is_empty() {
        let _ = writeln!(
            err,
            "slip: warning: the selection keeps none of the plan's {} observer(s); the phase \
             runs over nothing",
            plan.observers.len()
        );
    }
    selected
}

/// The pool's parameters from the options (§6, §8.2).
pub(crate) fn pool_options(a: &RunArgs, jobs: usize, err: &mut dyn Write) -> Options {
    let budget = if let Some(b) = a.memory {
        b
    } else {
        let (cgroup, total) = admission::read_system();
        let b = admission::budget_from_system(cgroup, total);
        if b == 0 {
            let _ = writeln!(
                err,
                "slip: warning: the memory available is unknown; memory admission and caps \
                 are off (as with --memory 0)"
            );
        }
        b
    };
    let mut config = Config::with_budget(budget);
    config.observer_memory = a.observer_memory;
    config.worker_stack = a.worker_stack;
    if let Some(base) = a.estimate_base {
        config.estimate_base = base;
    }
    if let Some(per_byte) = a.estimate_per_byte {
        config.estimate_per_byte = per_byte;
    }
    let mut options = Options::new(jobs, config);
    let Tool { slip, kiln } = tool();
    options.tool_slip = slip;
    options.tool_kiln = kiln;
    options.worker_jobs = a.worker_jobs;
    if let Some(seconds) = a.observer_timeout {
        options.observer_timeout = (seconds > 0).then(|| Duration::from_secs(seconds));
    }
    options
}

/// The lines of §8.2 after the phase, but `plan`.
fn print_summary(summary: &Summary, selected: &[Observer], out: &mut dyn Write) {
    let _ = writeln!(out, "selected {}", selected.len());
    for s in Status::ALL {
        let _ = writeln!(out, "shard {} {}", s.name(), summary.statuses[s as usize]);
    }
    for e in End::ALL {
        let _ = writeln!(out, "job {} {}", e.name(), summary.ends[e as usize]);
    }
    print_run(summary, selected, out);
    let _ = out.flush();
}

/// Prints the shared `wall`, `peak_rss` and `run` lines of parse and verify.
pub(crate) fn print_run(summary: &Summary, selected: &[Observer], out: &mut dyn Write) {
    let (wall, peak) = wall_and_peak(summary, selected);
    let _ = writeln!(out, "wall {wall}");
    if let Some((bytes, main)) = peak {
        let _ = writeln!(out, "peak_rss {bytes} {}", escape(main));
    }
    let _ = writeln!(out, "run {}", escape(&args::os_bytes(summary.run_path.as_os_str())));
}

/// `wall` (the run record's `wall_ns` in seconds, truncated to
/// milliseconds) and `peak_rss` (the largest `peak_rss` of the run
/// record's jobs, the first such job on a tie, and its observer's main
/// file; `None` when every job's is 0 or there is no job) of §8.2.
fn wall_and_peak<'a>(
    summary: &Summary,
    selected: &'a [Observer],
) -> (String, Option<(u64, &'a [u8])>) {
    let ms = summary.run.run.wall_ns / 1_000_000;
    let wall = format!("{}.{:03}", ms / 1000, ms % 1000);
    let mains: HashMap<Digest, &[u8]> =
        selected.iter().map(|o| (o.id, o.main.path.as_slice())).collect();
    let mut peak: Option<(u64, Digest)> = None;
    for job in &summary.run.jobs {
        if job.peak_rss > 0 && peak.is_none_or(|(p, _)| job.peak_rss > p) {
            peak = Some((job.peak_rss, job.observer));
        }
    }
    let peak = peak.map(|(bytes, o)| (bytes, mains.get(&o).copied().unwrap_or_default()));
    (wall, peak)
}

/// One line on standard error per observer whose shard is not `ok`, in
/// plan order (§8.2), from the pool's outcomes. Returns whether every one
/// is `ok`.
pub(crate) fn report_not_ok(summary: &Summary, selected: &[Observer], err: &mut dyn Write) -> bool {
    debug_assert_eq!(summary.outcomes.len(), selected.len(), "one outcome per observer run");
    let mut all_ok = summary.outcomes.len() == selected.len();
    for (o, outcome) in selected.iter().zip(&summary.outcomes) {
        debug_assert_eq!(o.id, outcome.observer, "outcomes in the order given");
        if outcome.status != Status::Ok {
            all_ok = false;
            let _ = write!(err, "slip: {}: ", outcome.status.name());
            let _ = err.write_all(&o.main.path);
            let _ = writeln!(err, ": {}", outcome.message);
        }
    }
    all_ok
}

/// `--plan <x>` (§8.2): an id prefix of 4 to 64 hexadecimal digits, which
/// must match exactly one plan of the store, or else a plan file, which is
/// read, validated and published.
pub(crate) fn load_plan(store: &Store, x: &OsString) -> Result<(Plan, Digest)> {
    if let Some(prefix) = x
        .to_str()
        .filter(|t| (4..=64).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        let prefix = prefix.to_ascii_lowercase();
        let ids = store.find_plan(&prefix).map_err(|e| store_failure(store.root(), &e))?;
        let id = match ids.as_slice() {
            [id] => *id,
            [] => {
                return Err(Failure::Input(format!(
                    "plan {prefix}: no plan in the store {} has an id starting with it",
                    store.root().display()
                )));
            }
            several => {
                let names: Vec<String> = several.iter().map(ToString::to_string).collect();
                return Err(Failure::Input(format!(
                    "plan {prefix}: {} plans have an id starting with it: {}",
                    several.len(),
                    names.join(", ")
                )));
            }
        };
        let path = store.plan_path(&id);
        let bytes = store
            .read_plan(&id)
            .map_err(|e| store_failure(store.root(), &e))?
            .ok_or_else(|| Failure::Input(format!("{}: the plan has gone", path.display())))?;
        let plan = Plan::from_bytes(&bytes)
            .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
        // A plan stored under another plan's id (`spec/exec.md` §2.1
        // "Which reads are checked").
        if formats::content_id(&bytes).ok() != Some(id) {
            return Err(Failure::Input(format!(
                "{}: the file's content id is not its name",
                path.display()
            )));
        }
        return Ok((plan, id));
    }
    let path = PathBuf::from(x);
    let bytes =
        std::fs::read(&path).map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
    let plan =
        Plan::from_bytes(&bytes).map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
    let id = store.publish_plan(&bytes).map_err(|e| store_failure(store.root(), &e))?;
    Ok((plan, id))
}

/// Checks that `recorded` (a stored plan's or map run record's `tool_kiln`)
/// matches this binary's [`slip_kiln::kiln_version`], refusing with an input
/// error that names both Kiln identities when they differ.
pub(crate) fn check_kiln_version(what: &str, recorded: &str) -> Result<()> {
    let current = slip_kiln::kiln_version();
    if recorded != current {
        return Err(Failure::Input(format!(
            "{what} was made with kiln {recorded}, but this slip links kiln {current}; \
             rebuild the plan and map run with this slip"
        )));
    }
    Ok(())
}

/// [`load_plan`], refusing any plan whose `tool_kiln` does not match the Kiln
/// front end linked into this binary (naming both Kiln identities).
pub(crate) fn load_plan_for_kiln(store: &Store, x: &OsString) -> Result<(Plan, Digest)> {
    let (plan, id) = load_plan(store, x)?;
    check_kiln_version(&format!("plan {id}"), &plan.tool_kiln)?;
    Ok((plan, id))
}

/// `--only` (any substring of the main file's path), then `--limit` (§8.2).
pub(crate) fn select(
    observers: &[Observer],
    only: &[Vec<u8>],
    limit: Option<u64>,
) -> Vec<Observer> {
    let limit = limit.map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX));
    observers
        .iter()
        .filter(|o| only.is_empty() || only.iter().any(|s| contains(&o.main.path, s)))
        .take(limit)
        .cloned()
        .collect()
}

pub(crate) fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    needle.is_empty() || haystack.windows(needle.len()).any(|w| w == needle)
}

/// The run's files from `--owned` and `--readonly` (`spec/edits.md` §2.1,
/// §10.1 step 2: "made real paths"; `spec/verify.md` §2.1: ownership is
/// of real paths, which are the subject paths). Each entry is made a real
/// path (`slip_spelling::real_path`: a symbolic link is resolved, the
/// result is canonical and spelled as its directories list it, §2.1 "One
/// spelling"); an entry that does not exist, or one that is in both
/// lists once resolved, is an input error. Sorted, no two equal. `None` when no option is given; the
/// caller has refused `--readonly` without `--owned` (a
/// usage error).
pub(crate) fn ownership(
    owned: &[PathBuf],
    readonly: &[PathBuf],
) -> Result<Option<slip_model::transform::Ownership>> {
    use std::os::unix::ffi::OsStrExt;
    if owned.is_empty() {
        return Ok(None);
    }
    let real = |list: &[PathBuf]| -> Result<Vec<Vec<u8>>> {
        let mut v = list
            .iter()
            .map(|p| {
                slip_spelling::real_path(p)
                    .map(|r| r.as_os_str().as_bytes().to_vec())
                    .map_err(|e| Failure::Input(format!("{}: {}", p.display(), e.detail())))
            })
            .collect::<Result<Vec<_>>>()?;
        v.sort();
        v.dedup();
        Ok(v)
    };
    let (owned, readonly) = (real(owned)?, real(readonly)?);
    if let Some(e) = readonly.iter().find(|r| owned.binary_search(r).is_ok()) {
        return Err(Failure::Input(format!(
            "{}: given as --owned and as --readonly",
            String::from_utf8_lossy(e)
        )));
    }
    Ok(Some(slip_model::transform::Ownership { owned, readonly }))
}

/// The check of a record's ownership entries where they are read for a
/// run (`spec/edits.md` §2.1 "One spelling": a `TRFM`'s `ownership`, a
/// `DECL`'s `files`; `docs/wp/WP-151.md` item 1): every entry, owned and
/// read-only, must exist and be its own real path, the spelling
/// [`ownership`] gives a command line's (`slip_spelling::real_path`: a
/// symbolic link resolved, each component spelled as its directory lists
/// it). An entry spelled otherwise covers none of the paths it means,
/// which are real paths, so a read-only one would protect nothing. The
/// one function every reader calls; `Err` is the line of an input error
/// (status 3) or of a failed job, naming the entry and, when it has one,
/// its spelling on disk. An entry that finds nothing is refused, never
/// passed: on a volume that answers lookups inconsistently, "missing" is
/// the answer that would let it carve nothing.
pub fn entries_on_disk(o: &slip_model::transform::Ownership) -> std::result::Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    for (list, name) in [(&o.owned, "owned"), (&o.readonly, "readonly")] {
        for e in list {
            let entry = String::from_utf8_lossy(e);
            match slip_spelling::real_path(Path::new(std::ffi::OsStr::from_bytes(e))) {
                Ok(real) if real.as_os_str().as_bytes() == e.as_slice() => {}
                Ok(real) => {
                    return Err(format!(
                        "ownership: the {name} entry {entry} is not spelled as on disk ({})",
                        real.display()
                    ));
                }
                Err(err) if err.is_not_found() => {
                    return Err(format!("ownership: the {name} entry {entry} does not exist"));
                }
                Err(err) => {
                    return Err(format!(
                        "ownership: the {name} entry {entry} has no spelling on disk: {}",
                        err.detail()
                    ));
                }
            }
        }
    }
    Ok(())
}

thread_local! {
    static WORKER_PROGRAM_OVERRIDE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs [`dispatch`] with a caller-supplied worker executable path instead of
/// `std::env::current_exe()` (WP-482: lets integration tests verify the
/// coordinator's refusal when workers run another binary).
#[doc(hidden)]
pub fn dispatch_with_worker_program(
    invocation: Invocation,
    worker_program: PathBuf,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitCode {
    struct Reset(Option<PathBuf>);
    impl Drop for Reset {
        fn drop(&mut self) {
            WORKER_PROGRAM_OVERRIDE.with(|slot| *slot.borrow_mut() = self.0.take());
        }
    }
    let prev = WORKER_PROGRAM_OVERRIDE.with(|slot| slot.borrow_mut().replace(worker_program));
    let _reset = Reset(prev);
    dispatch(invocation, out, err)
}

/// Refuses to parse while a Kiln check switch that Slip does not model is
/// active in the process environment (`slip_kiln::kiln_switch_in_environment`).
pub(crate) fn refuse_kiln_switch() -> Result<()> {
    if let Some(var) = slip_kiln::kiln_switch_in_environment() {
        return Err(Failure::Input(slip_kiln::switch_message(var)));
    }
    Ok(())
}

/// The worker command (§8.2): this executable, `__worker` with the same
/// `--worker-jobs` the pool is given and `--worker-stack`, without the
/// coordinator's `KILN_*` variables. `verify` appends its own two options
/// (§8.7). Every read of the trial switch of WP-827 is in a worker, so a run in
/// which no judge decides withholds it here, and its facts are those without it.
pub(crate) fn worker_command(a: &RunArgs) -> Result<WorkerCommand> {
    let program = WORKER_PROGRAM_OVERRIDE.with(|slot| slot.borrow().clone()).map_or_else(
        || {
            std::env::current_exe()
                .map_err(|e| Failure::Input(format!("cannot find the slip executable: {e}")))
        },
        Ok,
    )?;
    let mut env_remove: Vec<OsString> = std::env::vars_os()
        .map(|(name, _)| name)
        .filter(|name| {
            args::os_bytes(name).starts_with(b"KILN_")
                || (!a.trial_friend_lines && name == TRIAL_FRIEND_LINES_ENV)
        })
        .collect();
    // Workers never acquire jobserver tokens (the coordinator owns the slot);
    // removing MAKEFLAGS prevents any worker or descendant from touching the FIFO.
    env_remove.push(OsString::from("MAKEFLAGS"));
    let mut args = vec![
        "__worker".into(),
        "--worker-jobs".into(),
        a.worker_jobs.to_string().into(),
        "--worker-stack".into(),
        a.worker_stack.to_string().into(),
    ];
    if let Some((from, to)) = &a.symbols {
        args.extend(["--symbols-from".into(), from.into(), "--symbols-to".into(), to.into()]);
    }
    if let Some(file) = &a.symbols_compilers {
        args.extend(["--symbols-compilers".into(), file.into()]);
    }
    Ok(WorkerCommand { program, args, env_remove })
}

// ----- dump (§8.3) ------------------------------------------------------------

fn dump(file: &Path, out: &mut dyn Write) -> Result<u8> {
    let bytes =
        std::fs::read(file).map_err(|e| Failure::Input(format!("{}: {e}", file.display())))?;
    let text =
        formats::dump(&bytes).map_err(|e| Failure::Input(format!("{}: {e}", file.display())))?;
    let _ = out.write_all(text.as_bytes());
    if !text.ends_with('\n') {
        let _ = writeln!(out);
    }
    Ok(status::OK)
}

/// `slip resource --write <dir>` (§8.10): nothing on standard output.
fn write_resource(dir: &Path) -> Result<u8> {
    slip_script::resource::write_to(dir).map_err(|e| Failure::Input(e.to_string()))?;
    Ok(status::OK)
}

/// `slip toolchain [--json]` (§8.15, WP-257, Design 257r): prints Kiln's
/// resolved host toolchain (`kiln_driver::toolchain::Toolchain`) and realized
/// lookup-log search lists for the four probe commands.
fn print_toolchain(as_json: bool, out: &mut dyn Write) -> Result<u8> {
    let tc = slip_kiln::host_toolchain().map_err(Failure::Input)?;
    if as_json {
        let value = toolchain_to_json(&tc);
        let text = json::write_compact(&value)
            .map_err(|e| Failure::Input(format!("toolchain json: {e}")))?;
        let _ = writeln!(out, "{text}");
    } else {
        let _ = writeln!(out, "target {}", tc.target);
        let _ = writeln!(out, "kiln_pin {}", tc.kiln_pin);
        let _ = writeln!(out, "clang_compat {}", tc.clang_compat);
        let _ = writeln!(out, "llvm_dir {}", tc.llvm_dir.as_deref().unwrap_or("missing"));
        match tc.llvm_major {
            Some(m) => {
                let _ = writeln!(out, "llvm_major {m}");
            }
            None => {
                let _ = writeln!(out, "llvm_major missing");
            }
        }
        let _ = writeln!(out, "clangxx {}", tc.clangxx.as_deref().unwrap_or("missing"));
        let _ = writeln!(
            out,
            "libcxx_include_base {}",
            tc.libcxx_include_base.as_deref().unwrap_or("missing")
        );
        let _ = writeln!(out, "gcc {}", tc.gcc.as_ref().map_or("missing", |g| g.path.as_str()));
        let _ = writeln!(out, "resource_dir {}", tc.resource_dir);
    }
    Ok(status::OK)
}

fn toolchain_to_json(tc: &HostToolchain) -> json::Value {
    let opt_str = |v: Option<&str>| match v {
        Some(s) => json::Value::Str(s.to_owned()),
        None => json::Value::Null,
    };
    let gcc = match &tc.gcc {
        Some(g) => json::Value::Object(vec![
            ("path".to_owned(), json::Value::Str(g.path.clone())),
            ("triple".to_owned(), json::Value::Str(g.triple.clone())),
            ("version".to_owned(), json::Value::Str(g.version.clone())),
        ]),
        None => json::Value::Null,
    };
    let str_arr =
        |v: &[String]| json::Value::Array(v.iter().cloned().map(json::Value::Str).collect());
    let search = json::Value::Array(
        tc.search
            .iter()
            .map(|p| {
                json::Value::Object(vec![
                    ("flags".to_owned(), str_arr(&p.flags)),
                    ("quote".to_owned(), str_arr(&p.quote)),
                    ("angled".to_owned(), str_arr(&p.angled)),
                ])
            })
            .collect(),
    );
    json::Value::Object(vec![
        ("target".to_owned(), json::Value::Str(tc.target.clone())),
        ("kiln_pin".to_owned(), json::Value::Str(tc.kiln_pin.clone())),
        ("clang_compat".to_owned(), json::Value::Int(i128::from(tc.clang_compat))),
        ("llvm_dir".to_owned(), opt_str(tc.llvm_dir.as_deref())),
        (
            "llvm_major".to_owned(),
            tc.llvm_major.map_or(json::Value::Null, |m| json::Value::Int(i128::from(m))),
        ),
        ("clangxx".to_owned(), opt_str(tc.clangxx.as_deref())),
        ("libcxx_include_base".to_owned(), opt_str(tc.libcxx_include_base.as_deref())),
        ("libcxx_include_dirs".to_owned(), str_arr(&tc.libcxx_include_dirs)),
        ("gcc".to_owned(), gcc),
        ("libstdcxx_include_dirs".to_owned(), str_arr(&tc.libstdcxx_include_dirs)),
        ("resource_dir".to_owned(), json::Value::Str(tc.resource_dir.clone())),
        ("search".to_owned(), search),
    ])
}

#[cfg(test)]
mod tests {
    use super::{record_threads_in, with_round_threads, with_threads, with_threads_within};
    use slip_exec::jobserver::Pool;
    use std::io::Write as _;
    use std::os::fd::AsRawFd as _;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::Path;
    use std::time::{Duration, Instant};

    /// `spec/exec.md` §3: `-j` threads only where the jobserver gives a
    /// token for each, and every token is back however the work ends.
    #[test]
    fn threads_are_the_tokens_held() {
        let pool = |flags: &str| Pool::from_makeflags(flags).with_jobs(8);
        // No jobserver, and one with slots without end: `-j` is the bound.
        assert_eq!(with_threads(&pool(""), |n| n), 8);
        assert_eq!(with_threads(&pool("--jobserver-auth=fifo:/dev/zero"), |n| n), 8);
        // One that cannot be used: the implicit token alone.
        let one = pool("--jobserver-auth=3,4");
        assert_eq!(with_threads(&one, |n| (n, one.try_acquire().is_none())), (1, true));
        assert!(catch_unwind(AssertUnwindSafe(|| with_threads(&one, |_| panic!("work")))).is_err());
        assert!(one.try_acquire().is_some(), "the token of the work that panicked");
        // Nothing left: the caller's own thread, which waits for no one.
        let held = one.acquire();
        assert_eq!(with_threads(&one, |n| n), 1);
        drop(held);
    }

    /// A jobserver whose pipe has one slot at a time gives all of them to a step that
    /// waits for the next. A step that does not wait has its own and the one that is there.
    #[test]
    fn slots_that_come_one_by_one_are_all_taken() {
        let (read, mut write) = std::io::pipe().unwrap();
        let flags = format!("--jobserver-auth=fifo:/proc/self/fd/{}", read.as_raw_fd());
        let pool = Pool::from_makeflags(&flags).with_jobs(4);
        write.write_all(b"+").unwrap();
        assert_eq!(with_threads(&pool, |n| n), 2);
        let threads = std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..2 {
                    std::thread::sleep(Duration::from_millis(5));
                    (&write).write_all(b"+").unwrap();
                }
            });
            with_threads_within(&pool, Duration::from_secs(20), |n| n)
        });
        assert_eq!(threads, 4);
    }

    /// `spec/exec.md` §3: a step over a round's shards has at most 8 threads, however many
    /// jobs and shards there are, and no more than either.
    #[test]
    fn a_step_over_a_rounds_shards_has_at_most_8_threads() {
        for (jobs, most, threads) in [(64, 100, 8), (9, 9, 8), (64, 3, 3), (2, 100, 2), (4, 0, 1)] {
            let pool = Pool::from_makeflags("").with_jobs(jobs);
            assert_eq!(with_round_threads(pool, most, |n| n), threads, "-j {jobs}, {most}");
        }
    }

    /// `spec/exec.md` §3: such a step begins with fewer threads than it asks for only when
    /// no slot has come for at least 150 ms. A slow machine makes the wait longer, never shorter.
    #[test]
    fn a_step_over_a_rounds_shards_waits_for_more_slots() {
        let (read, write) = std::io::pipe().unwrap();
        let flags = format!("--jobserver-auth=fifo:/proc/self/fd/{}", read.as_raw_fd());
        let pool = Pool::from_makeflags(&flags).with_jobs(4);
        let start = Instant::now();
        let (threads, waited) = with_round_threads(pool, 4, |n| (n, start.elapsed()));
        assert_eq!(threads, 1);
        assert!(waited >= Duration::from_millis(150), "{waited:?}");
        drop(write);
    }

    #[test]
    fn a_record_that_cannot_be_written_is_dropped() {
        record_threads_in(Path::new("/dev/null/no-directory"), "reduce", 3);
    }
}
