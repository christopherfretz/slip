//! `slip map` (`spec/exec.md` §8.11, `spec/edits.md` §10.1): the request
//! built and published, a new round, the map phase with jobs that carry
//! the request's id, the transform run record, and the first three lines
//! of §10.5. Work package WP-076.

use std::collections::HashMap;
use std::io::Write;

use slip_exec::jobserver::Pool;
use slip_exec::pool::{self, JobExtra, Options, PoolError, WorkerCommand};
use slip_exec::process::ProcSampler;
use slip_exec::store::{Access, Object, Store};
use slip_model::migrate::RenameKind;
use slip_model::transform::{
    BatchClash, Ownership, Rename, Script, TargetKind, Transform, TransformKind,
};
use slip_model::transform_run::{Step, StepName};
use slip_model::{Digest, Observer, Phase, Plan, Shard, Status};

use super::run_record::{Clock, Record, install_signals, run_id};
use super::{CommandError, command_error, failure, store_error};
use crate::args::{self, MapArgs, MapTransform, PlanSource, RunArgs, TransformOptions};
use crate::commands::{self, Failure, open_store};
use crate::status;

/// What [`map`] runs.
#[derive(Debug)]
pub struct MapInput<'a> {
    pub store: &'a Store,
    pub plan_id: Digest,
    pub plan: &'a Plan,
    /// Indices of `plan.observers`, ascending.
    pub selected: &'a [usize],
    pub transform_id: Digest,
    pub transform: &'a Transform,
    /// The round, taken by the caller (`Store::next_round`) so that its
    /// run record can name it whatever happens to the phase.
    pub round: u64,
    pub pool: &'a Options,
    pub worker: &'a WorkerCommand,
    pub tokens: &'a Pool,
}

/// The counts of §10.5's `map:` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapCounts {
    pub selected: u64,
    pub ok: u64,
    pub not_ok: u64,
    /// The `ok` shards whose `edits` have a `failure` (§4.6).
    pub failed_runs: u64,
}

/// A pool's error as the command's: `what` names the phase.
pub(crate) fn pool_error(store: &Store, e: PoolError, what: &str) -> CommandError {
    match e {
        PoolError::Cancelled => CommandError::Interrupted,
        PoolError::Store(e) => store_error(store, &e),
        PoolError::Io(e) => CommandError::Input(format!("{what}: {e}")),
        PoolError::Refused(why) => unreachable!("{what}: the task refuses the jobs: {why}"),
    }
}

/// The observers at `selected` (indices of the plan).
pub(crate) fn observers_at(plan: &Plan, selected: &[usize]) -> Vec<Observer> {
    selected.iter().map(|&i| plan.observers[i].clone()).collect()
}

/// Prints `transform <id>` and `round <n>`, runs the map phase of round
/// `input.round` and prints the `map:` line; one `map` step. The lines of
/// the observers whose shard is not `ok` go to `err` (`spec/exec.md` §8.2).
pub fn map(
    input: &MapInput<'_>,
    record: &mut Vec<Step>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(u64, MapCounts), CommandError> {
    let store = input.store;
    let _ = writeln!(out, "transform {}", input.transform_id);
    let _ = writeln!(out, "round {}", input.round);
    let _ = out.flush();
    let observers = observers_at(input.plan, input.selected);
    slip_exec::progress::begin("map", observers.len(), "units");
    let clock = Clock::start(StepName::Map);
    let extra =
        JobExtra { transform: Some(input.transform_id), post: None, files: None, base_image: None };
    let run = pool::run_with(
        store,
        &input.plan_id,
        &observers,
        Phase::Map,
        input.round,
        &extra,
        input.worker,
        input.pool,
        input.tokens,
        &ProcSampler,
    );
    let summary = match run {
        Ok(s) => s,
        Err(e) => {
            record.push(clock.end(None));
            return Err(pool_error(store, e, "map"));
        }
    };
    record.push(clock.end(run_id(&summary.run_path)));
    let mut counts =
        MapCounts { selected: observers.len() as u64, ok: 0, not_ok: 0, failed_runs: 0 };
    for o in &summary.outcomes {
        if o.status != Status::Ok {
            counts.not_ok += 1;
            continue;
        }
        counts.ok += 1;
        let bytes = store
            .read_shard(&input.plan_id, Phase::Map, input.round, &o.observer)
            .map_err(|e| store_error(store, &e))?;
        let failed = bytes
            .and_then(|b| Shard::from_bytes(&b).ok())
            .and_then(|s| s.edits)
            .is_some_and(|e| e.failure.is_some());
        counts.failed_runs += u64::from(failed);
    }
    // An observer the pool reported nothing for is not `ok` either.
    counts.not_ok = counts.selected - counts.ok;
    commands::report_not_ok(&summary, &observers, err);
    let _ = writeln!(
        out,
        "map: selected {}, ok {}, not ok {}, failed runs {}",
        counts.selected, counts.ok, counts.not_ok, counts.failed_runs
    );
    let _ = out.flush();
    Ok((input.round, counts))
}

/// §3: the request of a rename from `--from`, `--to`, `--kind`, each
/// `--free-in` (sorted, one given twice kept once) and `--dependent` (not
/// given: the request's default, `offer`), with the
/// ownership of `--owned` and `--readonly` made real paths. `--from` and
/// `--free-in` are split at `::`, a leading `::` ignored (§10.1). A name §3 refuses is a
/// usage error naming the option, decided before any path is resolved.
pub fn rename_request(
    from: &[u8],
    to: &[u8],
    kind: Option<TargetKind>,
    free_in: &[Vec<u8>],
    options: &TransformOptions,
) -> Result<Transform, CommandError> {
    let components = |name: &[u8]| {
        let rest = name.strip_prefix(b"::").unwrap_or(name);
        if rest.is_empty() { Vec::new() } else { split_qualified(rest) }
    };
    let mut request = Transform {
        kind: TransformKind::Rename,
        // A placeholder, for checking the names alone.
        ownership: Ownership {
            owned: vec![b"/".to_vec()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        },
        indivisible: true,
        rename: Some(Rename {
            target: components(from),
            kind: kind.unwrap_or(TargetKind::AnyWithClass),
            new_name: to.to_vec(),
            dependent: options.dependent.unwrap_or_default(),
            free_in: Vec::new(),
        }),
        batch: Vec::new(),
        script: None,
    };
    if let Err(e) = request.validate() {
        let why = e.split_once(": ").map_or(e.as_str(), |(_, w)| w);
        let (option, value) = if e.contains("new_name") { ("--to", to) } else { ("--from", from) };
        return Err(CommandError::Usage(format!(
            "`{option}`: `{}`: {why}",
            String::from_utf8_lossy(value)
        )));
    }
    // One at a time, so that the error names the value given.
    let mut names: Vec<Vec<Vec<u8>>> = Vec::with_capacity(free_in.len());
    for value in free_in {
        let name = components(value);
        if let Some(r) = &mut request.rename {
            r.free_in = vec![name.clone()];
        }
        if let Err(e) = request.validate() {
            return Err(CommandError::Usage(format!(
                "`--free-in`: `{}`: {}",
                String::from_utf8_lossy(value),
                e.split_once(": ").map_or(e.as_str(), |(_, w)| w)
            )));
        }
        names.push(name);
    }
    // Two namespaces of one name in one scope are one namespace, also when no
    // reader sees both: the new name must be free in the scope for every
    // reader, not only for those that see the target (WP-998).
    if let Some(r) = &request.rename
        && r.kind == TargetKind::Namespace
        && let [scope @ .., _] = r.target.as_slice()
        && !scope.is_empty()
    {
        names.push(scope.to_vec());
    }
    names.sort_unstable();
    names.dedup();
    if let Some(r) = &mut request.rename {
        r.free_in = names;
    }
    request.ownership = commands::ownership(&options.owned, &options.readonly, &options.rebuilt)
        .map_err(command_error)?
        .ok_or_else(|| CommandError::Usage("a transform needs `--owned`".to_owned()))?;
    request.validate().map_err(|e| CommandError::Input(format!("the request: {e}")))?;
    Ok(request)
}

/// §3, §10.1: the request of a script: the transform `file` compiled
/// once here, with the author's `options` and the resource directory of
/// this `slip` (`spec/api.md` §2.1), its `TransformId` in the request
/// (`docs/wp/WP-092.md` rule 1), the default budgets of `spec/api.md`
/// §2.5, `indivisible` as given, and the ownership of `--owned`,
/// `--readonly` and `--rebuilt` made real paths. The compile is the
/// run record's `load` step.
///
/// A transform that does not load stops the command with the error of
/// `spec/api.md` §12, before the store is opened: an `Input` failure
/// (status 3) whose line names the error.
fn script_request(
    file: &std::path::Path,
    options: &[std::ffi::OsString],
    indivisible: bool,
    transform_options: &TransformOptions,
    steps: &mut Vec<Step>,
) -> commands::Result<Transform> {
    let author = options
        .iter()
        .map(|o| {
            o.to_str().map(str::to_owned).ok_or_else(|| {
                Failure::Usage(format!("`--transform-arg`: `{}` is not UTF-8", o.to_string_lossy()))
            })
        })
        .collect::<commands::Result<Vec<String>>>()?;
    let ownership = commands::ownership(
        &transform_options.owned,
        &transform_options.readonly,
        &transform_options.rebuilt,
    )?
    .ok_or_else(|| Failure::Usage("a transform needs `--owned`".to_owned()))?;
    let clock = Clock::start(StepName::Load);
    let id = load_transform(file, &author);
    steps.push(clock.end(None));
    let id = id.map_err(|e| Failure::Input(format!("map: {e}")))?;
    let budgets = slip_script::driver::Budgets::default();
    let request = Transform {
        kind: TransformKind::Script,
        ownership,
        indivisible,
        rename: None,
        batch: Vec::new(),
        script: Some(Script {
            id,
            file: args::os_bytes(file.as_os_str()).into_owned(),
            options: author.iter().map(|o| o.as_bytes().to_vec()).collect(),
            steps: budgets.steps,
            bytes: budgets.bytes,
            depth: u64::from(budgets.depth),
        }),
    };
    request.validate().map_err(|e| Failure::Input(format!("the request: {e}")))?;
    commands::entries_on_disk(&request.ownership)
        .map_err(|e| Failure::Input(format!("the request: {e}")))?;
    Ok(request)
}

/// Compiles the transform `file` once, on a thread with the stack a
/// transform needs (`spec/api.md` §2.5 rule 5), and gives its
/// `TransformId`; the error of `spec/api.md` §12 as its text if it does
/// not load.
fn load_transform(file: &std::path::Path, author: &[String]) -> Result<Digest, String> {
    use slip_script::driver;
    const MARGIN: usize = 1 << 20;
    let exe = std::env::current_exe().map_err(|e| format!("cannot find the slip binary: {e}"))?;
    let resource = slip_script::resource::resource_dir(
        &exe,
        std::env::var_os(slip_script::resource::RESOURCE_DIR_VAR).as_deref(),
    );
    std::thread::scope(|s| {
        let compiled = std::thread::Builder::new()
            .name("slip-transform".into())
            .stack_size(driver::STACK + MARGIN)
            .spawn_scoped(s, || {
                driver::with_transform(&resource, author, file, driver::STACK, |loaded| {
                    loaded.map(|l| l.id()).map_err(|e| e.to_string())
                })
            })
            .map_err(|e| format!("cannot start the thread that compiles the transform: {e}"))?;
        compiled.join().unwrap_or_else(|_| Err("the compile of the transform panicked".to_owned()))
    })
}

/// `a::b::c` as its components; an empty component stays (and is refused
/// as no identifier).
fn split_qualified(name: &[u8]) -> Vec<Vec<u8>> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i + 1 < name.len() {
        if &name[i..i + 2] == b"::" {
            parts.push(name[start..i].to_vec());
            i += 2;
            start = i;
        } else {
            i += 1;
        }
    }
    parts.push(name[start..].to_vec());
    parts
}

/// The plan of `--plan` or `--db` (§10.1 step 1): the plan lines of
/// `parse` and a `plan` step when it is built.
pub(crate) fn plan_of(
    source: &PlanSource,
    run: &RunArgs,
    store: &Store,
    steps: &mut Vec<Step>,
    out: &mut dyn Write,
) -> commands::Result<(Plan, Digest, u8)> {
    match source {
        PlanSource::Db(dbs) => {
            let clock = Clock::start(StepName::Plan);
            let built = commands::build_and_publish(dbs, false, run.jobs, store, out)?;
            steps.push(clock.end(None));
            Ok(built)
        }
        PlanSource::Plan(x) => {
            let (plan, id) = commands::load_plan_for_kiln(store, x)?;
            Ok((plan, id, status::OK))
        }
    }
}

/// The selection of `--only` and `--limit` (`spec/exec.md` §8.2) as
/// indices of the plan, ascending.
pub(crate) fn selection(plan: &Plan, run: &RunArgs, err: &mut dyn Write) -> Vec<usize> {
    let index: HashMap<Digest, usize> =
        plan.observers.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
    commands::select_for_phase(plan, run, err).iter().map(|o| index[&o.id]).collect()
}

/// The request of `map` or `rename`, checked before the store is opened:
/// its ownership's entries too, by the one function a request read from
/// the store is checked with (`spec/edits.md` §2.1, WP-151; made real
/// paths by [`commands::ownership`], they pass it unless the tree changed
/// since).
pub(crate) fn request_of(
    target: &args::RenameTarget,
    options: &TransformOptions,
) -> commands::Result<Transform> {
    let request = rename_request(
        &args::os_bytes(&target.from),
        &args::os_bytes(&target.to),
        target.kind,
        &target.free_in.iter().map(|n| args::os_bytes(n).into_owned()).collect::<Vec<_>>(),
        options,
    )
    .map_err(failure)?;
    commands::entries_on_disk(&request.ownership)
        .map_err(|e| Failure::Input(format!("the request: {e}")))?;
    Ok(request)
}

/// The request of `slip rename`, and the line of each rename of a file with
/// more than one (`spec/landed/edits/WP-1005.md` §1, §2). A file with one is
/// the request of `--from` and `--to`.
pub(crate) fn request_of_input(
    input: &args::RenameInput,
    options: &TransformOptions,
) -> commands::Result<(Transform, Vec<usize>)> {
    let (file, free_in) = match input {
        args::RenameInput::One(target) => return Ok((request_of(target, options)?, Vec::new())),
        args::RenameInput::File { file, free_in } => (file, free_in),
    };
    let shown = file.display();
    let usage = |line: usize, why: &str| Failure::Usage(format!("{shown}: line {line}: {why}"));
    let text = std::fs::read(file).map_err(|e| Failure::Input(format!("{shown}: {e}")))?;
    let text = std::str::from_utf8(&text).map_err(|e| {
        let line = text[..e.valid_up_to()].split(|&b| b == b'\n').count();
        usage(line, "not UTF-8")
    })?;
    let steps = slip_model::migrate::rename_lines(text).map_err(|(line, why)| usage(line, &why))?;
    let mut requests = Vec::with_capacity(steps.len());
    for s in &steps {
        let kind = match s.kind {
            None => None,
            Some(RenameKind::Class) => Some(TargetKind::Class),
            Some(RenameKind::Function) => Some(TargetKind::Function),
            Some(RenameKind::Variable) => Some(TargetKind::Variable),
            Some(RenameKind::Namespace) => {
                let why = "`rename` of a `namespace`: the kind is `class`, `function` or \
                           `variable` here; rename a namespace with `--kind namespace`";
                return Err(usage(s.line, why));
            }
        };
        let target = args::RenameTarget {
            from: s.from.clone().into(),
            to: s.to.clone().into(),
            kind,
            free_in: free_in.clone(),
        };
        let request = request_of(&target, options).map_err(|e| match e {
            Failure::Usage(why) => usage(s.line, &why),
            e => e,
        })?;
        requests.push(request);
    }
    let Some(first) = requests.first() else {
        return Err(Failure::Usage(format!("{shown}: no `rename` line")));
    };
    if requests.len() == 1 {
        return Ok((first.clone(), Vec::new()));
    }
    let batch: Vec<Rename> = requests.iter().filter_map(|r| r.rename.clone()).collect();
    if let Some(clash) = slip_model::transform::batch_clash(&batch) {
        let at = |i: usize| (steps[i].line, &steps[i]);
        let why = match clash {
            BatchClash::Target(i, j) => {
                let ((first, _), (line, s)) = (at(i), at(j));
                (line, format!("a second rename of `{}`, which line {first} renames", s.from))
            }
            BatchClash::NewName(i, j) => {
                let ((first, _), (line, s)) = (at(i), at(j));
                let why = "two entities would have one new name";
                (line, format!("the new name `{}` is that of line {first} too: {why}", s.to))
            }
            BatchClash::Chain(i, j) => {
                let ((first, old), (line, s)) = (at(i), at(j));
                let why = "one run neither chains nor swaps names";
                (
                    line,
                    format!(
                        "the new name `{}` is the last part of `{}`, which line {first} renames: \
                         {why}",
                        s.to, old.from
                    ),
                )
            }
        };
        return Err(usage(why.0, &why.1));
    }
    let request = Transform { rename: None, batch, ..first.clone() };
    request.validate().map_err(|e| Failure::Input(format!("the request: {e}")))?;
    Ok((request, steps.iter().map(|s| s.line).collect()))
}

/// The plan, the request published and a new round: what `map` and
/// `rename` do before the map phase (§10.1 steps 1 to 3), on a store
/// opened exclusively.
pub(crate) struct Started {
    pub plan: Plan,
    pub plan_id: Digest,
    pub plan_code: u8,
    pub selected: Vec<usize>,
    pub transform_id: Digest,
    pub round: u64,
}

pub(crate) fn start(
    store: &Store,
    source: &PlanSource,
    run: &RunArgs,
    request: &Transform,
    record: &mut Record,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> commands::Result<Started> {
    let (plan, plan_id, plan_code) = plan_of(source, run, store, &mut record.steps, out)?;
    let selected = selection(&plan, run, err);
    let transform_id = store
        .publish_object(Object::Transform, &request.to_bytes())
        .map_err(|e| commands::store_failure(store.root(), &e))?;
    let round =
        store.next_round(&plan_id).map_err(|e| commands::store_failure(store.root(), &e))?;
    Ok(Started { plan, plan_id, plan_code, selected, transform_id, round })
}

/// `slip map` (§10.1, §10.5): status 0 when every selected observer's
/// shard is `ok` and no run failed, else 1 (with the plan's own status).
pub(crate) fn main(a: &MapArgs, out: &mut dyn Write, err: &mut dyn Write) -> commands::Result<u8> {
    let mut record = Record::new();
    let request = match &a.transform {
        MapTransform::Rename(target) => request_of(target, &a.options)?,
        MapTransform::Script { file, options, indivisible } => {
            script_request(file, options, *indivisible, &a.options, &mut record.steps)?
        }
    };
    let store = open_store(&a.run.store, Access::Exclusive)?;
    let published = install_signals(&store, || {});
    let s = start(&store, &a.source, &a.run, &request, &mut record, out, err)?;
    let tokens = commands::token_pool(a.run.jobs);
    let options = commands::pool_options(&a.run, tokens.jobs(), err);
    let worker = commands::worker_command(&a.run)?;
    let input = MapInput {
        store: &store,
        plan_id: s.plan_id,
        plan: &s.plan,
        selected: &s.selected,
        transform_id: s.transform_id,
        transform: &request,
        round: s.round,
        pool: &options,
        worker: &worker,
        tokens: &tokens,
    };
    let mapped = map(&input, &mut record.steps, out, err);
    let published_record = record.publish(&store, s.plan_id, s.round, s.transform_id);
    drop(published);
    let (_, counts) = mapped.map_err(failure)?;
    published_record.map_err(failure)?;
    Ok(status_of_map(&counts).max(s.plan_code))
}

/// `map`'s status (§10.5): 0 when every selected observer is `ok` and no
/// run of the transform failed (§4.6), else 1.
fn status_of_map(counts: &MapCounts) -> u8 {
    if counts.not_ok == 0 && counts.failed_runs == 0 { status::OK } else { status::FINDINGS }
}

#[cfg(test)]
mod tests {
    use super::*;

    // §10.5 (WP-076 fix round, F1): a failed run of a programmable
    // transform makes `map` status 1, as a not-`ok` observer does. (The
    // shipped `slip` runs no programmable transform: tested here.)
    #[test]
    fn s10_5_map_status() {
        let c =
            |not_ok, failed_runs| MapCounts { selected: 3, ok: 3 - not_ok, not_ok, failed_runs };
        assert_eq!(status_of_map(&c(0, 0)), status::OK);
        assert_eq!(status_of_map(&c(1, 0)), status::FINDINGS);
        assert_eq!(status_of_map(&c(0, 1)), status::FINDINGS);
        assert_eq!(status_of_map(&c(1, 1)), status::FINDINGS);
    }
}
