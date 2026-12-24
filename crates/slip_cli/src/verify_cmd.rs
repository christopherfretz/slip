//! `slip verify` (`spec/exec.md` §8.7; `spec/verify.md` §7, §7.1): the
//! verify phase of one round over the observers of a plan, and the run's
//! report. Work package WP-053.
//!
//! The verdict, the states and the exit status are the report's
//! (`slip_verify::run::Report`, trusted base): this module decides which
//! shard is this run's (§7 "This run's shard") and prints what the report
//! says, nothing more.

use std::collections::{BTreeSet, HashMap};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use slip_exec::pool::{self, JobExtra, PoolError};
use slip_exec::process::ProcSampler;
use slip_exec::signals;
use slip_exec::store::{Access, Store};
use slip_exec::worker::{Post, PostImage};
use slip_model::declared::Declared;
use slip_model::formats::content_id;
use slip_model::owned_lists::ExistingRecord;
use slip_model::result::RunVerdict;
use slip_model::text_escape::escape;
use slip_model::{Digest, End, Observer, Phase, RunRecord, Shard, Status, json};
use slip_verify::run::{Header, MapShard, Report};

use crate::args::{self, VerifyArgs};
use crate::commands::{self, Failure, Result};
use crate::image::Image;
use crate::ownership_fold::OwnershipFolder;
use crate::status;

/// Select exact observer IDs for the migration harness, including distinct
/// configurations of the same source file.
fn harness_observers(plan: &slip_model::Plan, path: &Path) -> Result<Vec<Observer>> {
    let text =
        std::fs::read_to_string(path).map_err(|e| input(format!("{}: {e}", path.display())))?;
    let mut ids = BTreeSet::new();
    for line in text.lines() {
        let id = Digest::from_hex(line)
            .ok_or_else(|| input("invalid observer id in harness selection"))?;
        if !ids.insert(id) {
            return Err(input(format!("duplicate observer {id} in harness selection")));
        }
    }
    let selected: Vec<_> = plan.observers.iter().filter(|o| ids.contains(&o.id)).cloned().collect();
    if selected.len() != ids.len() {
        return Err(input("harness selection contains an observer outside the verify plan"));
    }
    Ok(selected)
}

/// `slip verify` (§8.7).
pub fn main(args: &VerifyArgs, out: &mut dyn Write, err: &mut dyn Write) -> ExitCode {
    let result = verify(args, out, err);
    commands::finish(result, out, err)
}

/// `slip: verify: <message>` (§8.7's table).
fn input(message: impl std::fmt::Display) -> Failure {
    Failure::Input(format!("verify: {message}"))
}

/// Checks that `plan_id` has a map run record in `store` and that its
/// `tool_kiln` matches this binary's [`slip_kiln::kiln_version`] (naming both
/// Kiln identities on mismatch), returning the map run record's content id.
fn check_map_run(store: &Store, plan_id: &Digest) -> Result<Digest> {
    let Some(map_bytes) = store
        .latest_run(plan_id, Phase::Map)
        .map_err(|e| commands::store_failure(store.root(), &e))?
    else {
        return Err(input(format!(
            "plan {plan_id} has no map run in the store {}; run slip parse first",
            store.root().display()
        )));
    };
    let map_run = RunRecord::from_bytes(&map_bytes)
        .map_err(|e| input(format!("plan {plan_id}'s latest map run record: {e}")))?;
    let current_kiln = slip_kiln::kiln_version();
    if map_run.run.tool_kiln != current_kiln {
        return Err(input(format!(
            "plan {plan_id}'s latest map run was made with kiln {}, but this slip links \
             kiln {current_kiln}; run slip parse again with this slip",
            map_run.run.tool_kiln,
        )));
    }
    content_id(&map_bytes)
        .map_err(|e| input(format!("plan {plan_id}'s latest map run record: {e}")))
}

/// Checks `<store>/existing/<declared id>` (WP-172, `spec/exec.md` §8.7):
/// if a staleness record exists for this `DECL`, it must decode and name the
/// plan's latest map run `map_run_id`. A `DECL` with no record runs as it is.
fn check_existing_staleness(
    store: &Store,
    declared_id: &Digest,
    declared_path: Option<&Path>,
    map_run_id: &Digest,
) -> Result<()> {
    let Some(bytes) =
        store.read_existing(declared_id).map_err(|e| commands::store_failure(store.root(), &e))?
    else {
        return Ok(());
    };
    let rec = ExistingRecord::from_bytes(&bytes).map_err(|e| {
        input(format!(
            "{}: invalid existing record: {e}",
            store.existing_path(declared_id).display()
        ))
    })?;
    if rec.map_run != *map_run_id {
        let shown =
            declared_path.map_or_else(|| declared_id.to_string(), |p| p.display().to_string());
        return Err(input(format!(
            "the existing entries of {shown} were enumerated from map run {}; \
             the plan's latest map run is {map_run_id}; run slip declare again",
            rec.map_run
        )));
    }
    Ok(())
}

#[allow(clippy::too_many_lines, reason = "one linear command: plan, run, fold, report")]
fn verify(a: &VerifyArgs, out: &mut dyn Write, err: &mut dyn Write) -> Result<u8> {
    // The store, exclusively, and at once the signal handling (§8.2).
    let store = commands::open_store(&a.run.store, Access::Exclusive)?;
    signals::install(Box::new(pool::cleanup_on_signal(&store)));

    let (plan, plan_id) = commands::load_plan_for_kiln(&store, &a.plan)?;

    let (declared_id, declared) = publish_declared(&store, a.declared.as_deref())?;

    let image = match a.overlay {
        Some(ov_id) => Image::from_post(&store, &PostImage::Overlay(ov_id)).map_err(input)?,
        None => Image::from_args(&a.image).map_err(input)?,
    };

    let map_run_id = check_map_run(&store, &plan_id)?;
    check_existing_staleness(&store, &declared_id, a.declared.as_deref(), &map_run_id)?;
    if store
        .is_transform_round(&plan_id, a.round)
        .map_err(|e| commands::store_failure(store.root(), &e))?
    {
        return Err(input(format!(
            "round {} of plan {plan_id} is the round of a transform's run; slip verify does not \
             replace its shards",
            a.round
        )));
    }

    let selected = match &a.harness_selection {
        Some(path) => harness_observers(&plan, path)?,
        None => commands::select_for_phase(&plan, &a.run, err),
    };
    let migration = a.harness_selection.is_some()
        && image.overlay_of().is_some_and(|(_, o)| !o.spelling_roles.is_empty());
    let (summary, report, _) = verify_pass(
        a,
        &store,
        (&plan, plan_id),
        (&declared, declared_id),
        &image,
        &selected,
        0,
        migration,
        None,
        None,
        err,
    )?;

    if let Some(path) = &a.report {
        let mut doc = report.to_json();
        if a.harness_selection.is_some()
            && let json::Value::Object(fields) = &mut doc
        {
            fields.push((
                "selected_observers".to_owned(),
                json::Value::Array(
                    selected.iter().map(|o| json::Value::Str(o.id.to_string())).collect(),
                ),
            ));
            let accepted = report.accepting_observers();
            fields.push((
                "accepting_observers".to_owned(),
                json::Value::Array(
                    accepted.iter().map(|id| json::Value::Str(id.to_string())).collect(),
                ),
            ));
            fields.push((
                "run_wide_failure".to_owned(),
                json::Value::Bool(report.run_wide_failure()),
            ));
            if migration && let Some((overlay, image)) = image.overlay_of() {
                use slip_verify::run::migration::{JudgeInput, final_sites};
                let sites =
                    final_sites(image).ok_or_else(|| input("invalid migration spelling scope"))?;
                let scoped = report
                    .migration_verdicts(JudgeInput {
                        plan: plan_id,
                        declared: declared_id,
                        round: a.round,
                        overlay,
                        sites: &sites,
                    })
                    .ok_or_else(|| input("missing migration verification scope"))?;
                fields.push(("migration_verdicts".to_owned(), scoped.verdicts_json()));
            }
        }
        write_report(path, &doc)?;
    }

    print(&report, &summary, &selected, a.report.as_deref(), out, err);
    Ok(match report.verdict() {
        RunVerdict::Verified => status::OK,
        RunVerdict::NotVerified => status::FINDINGS,
        RunVerdict::Incomplete => status::INCOMPLETE,
    })
}

fn observation_args(
    args: &mut Vec<OsString>,
    store: &Store,
    round: u64,
    observe: Option<&slip_model::migrate::MigrateRule>,
) -> Result<()> {
    if let Some(rule) = observe {
        use slip_model::migrate::MigrateRule;
        let dir = crate::migrate_run::observations(store, round)?;
        std::fs::create_dir(&dir).map_err(|e| input(format!("{}: {e}", dir.display())))?;
        args.extend(["--migrate-sites-dir".into(), dir.into_os_string()]);
        args.extend([
            "--survey-from".into(),
            MigrateRule::format_path(&rule.from).into(),
            "--survey-to".into(),
            MigrateRule::format_path(&rule.to).into(),
        ]);
    }
    Ok(())
}

/// Runs the verifier on an already-bound plan and image. The caller owns the
/// store and has checked map provenance and that this round can store verify
/// shards. The set has the readers whose evidence was lost
/// ([`lost_evidence`]).
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines, reason = "one verify pool run and its report and evidence join")]
pub(crate) fn verify_pass(
    a: &VerifyArgs,
    store: &Store,
    (plan, plan_id): (&slip_model::Plan, Digest),
    (declared, declared_id): (&Declared, Digest),
    image: &Image,
    selected: &[Observer],
    pre_round: u64,
    migration: bool,
    mut evidence: Option<&mut crate::verify_diagnostics::Evidence>,
    observe: Option<&slip_model::migrate::MigrateRule>,
    err: &mut dyn Write,
) -> Result<(pool::Summary, Report, BTreeSet<Digest>)> {
    let closed_world = plan.closed_world
        && !a.strict_patterns
        && selected.len() == plan.observers.len()
        && plan.excluded.iter().all(|x| x.reason == slip_model::Reason::NotACompile);
    let tokens = commands::token_pool(a.run.jobs);
    let mut options = commands::pool_options(&a.run, tokens.jobs(), err);
    options.image_identity = crate::survey_key::cached_coordinator_image_identity();
    let mut worker = commands::worker_command(&a.run)?;
    worker.args.extend(worker_options(a.findings, a.locate));
    if closed_world {
        worker.args.push("--closed-world".into());
    }
    push_declared_world(&mut worker.args, plan);
    if let Some(evidence) = &mut evidence {
        let inputs = evidence.inputs.is_some().then(Default::default);
        **evidence = crate::verify_diagnostics::Evidence {
            inputs,
            ..crate::verify_diagnostics::Evidence::new()
        };
        worker.args.push("--verify-ladders".into());
    }
    observation_args(&mut worker.args, store, a.round, observe)?;
    let wanted = migration || evidence.is_some();
    let diagnostics = diagnostic_dir(store, &mut worker.args, wanted);
    let extra = JobExtra {
        post: Some(Post { pre: pre_round, declared: declared_id, image: image.to_post() }),
        ..JobExtra::default()
    };

    let summary = match pool::run_with(
        store,
        &plan_id,
        selected,
        Phase::Verify,
        a.round,
        &extra,
        &worker,
        &options,
        &tokens,
        &ProcSampler,
    ) {
        Ok(summary) => summary,
        Err(PoolError::Cancelled) => return Err(Failure::Interrupted),
        Err(PoolError::Store(e)) => return Err(commands::store_failure(store.root(), &e)),
        Err(PoolError::Io(e)) => return Err(Failure::Input(format!("verify: {e}"))),
        Err(PoolError::Refused(what)) => {
            unreachable!("verify gives every job a post and no transform: {what}")
        }
    };

    // The report (§7.1), observer by observer in plan order.
    let mut report = report_for_pass(
        a,
        (plan, plan_id),
        (declared, declared_id),
        image,
        &summary,
        pre_round,
        closed_world,
    );
    if evidence.is_some() {
        report.enable_ladder_findings();
    } else if migration {
        report.enable_migration_verdicts();
    }
    let positions: HashMap<Digest, u64> =
        plan.observers.iter().enumerate().map(|(i, o)| (o.id, i as u64)).collect();
    let last = last_shards(&summary.run);
    let sidecars = diagnostics.as_deref().map(|dir| Sidecars::new(dir, plan_id, &summary.run));
    let mut ownership_fold = OwnershipFolder::new(store);
    let mut incomplete = BTreeSet::new();
    for o in selected {
        let mut verify = this_runs_shard(store, &plan_id, a.round, o, &last)?;
        if wanted
            && let (Some(shard), Some(&Some(id))) = (&verify, last.get(&o.id))
            && lost_evidence(sidecars.as_ref(), id, shard, evidence.is_some())
        {
            incomplete.insert(o.id);
        }
        if let Some(evidence) = &mut evidence {
            let overlay = image.overlay_id();
            let binding = slip_model::Binding { overlay, declared: declared_id, pre: pre_round };
            let expected = (o.id, a.round, binding);
            collect_ladder(evidence, sidecars.as_ref(), &last, expected, verify.as_mut());
        }
        // The comparison needs a map for parsed or diagnosed post-images.
        // Residue grading also uses the pre-image when the post job failed.
        let map = if report.has_residue_paths()
            || verify.as_ref().is_some_and(|s| {
                matches!(s.outcome.status, Status::Ok | Status::Diagnosed | Status::Rejected)
            }) {
            map_status(store, &plan_id, pre_round, &o.id, Some(&mut report))?
        } else {
            None
        };
        let position = positions[&o.id];
        ownership_fold
            .add_observer(&mut report, position, &o.id, &o.main.path, verify.as_ref(), map)
            .map_err(input)?;
        if let (None, Some(sidecars), Some(shard)) = (&evidence, &sidecars, &verify)
            && let Some(diagnostics) = sidecars.read(&last, &o.id, shard)
        {
            let pre = diagnostic_pre(store, plan_id, pre_round, &o.id, map, &diagnostics)?;
            report.migration_diagnostics(position, shard, pre.as_deref(), &diagnostics);
        }
        report.directory_at(position, &o.command.directory);
    }
    let peak = ownership_fold
        .finish(&mut report, ownership_limit(a, migration), &|pos| {
            plan.observers.get(pos as usize).map_or_else(Vec::new, |o| o.main.path.clone())
        })
        .map_err(input)?;
    if report.has_rules() {
        report.set_ownership_counters(peak.counters());
    }

    Ok((summary, report, incomplete))
}

/// Tells the verify workers that the plan declares its closed world
/// (`spec/verify.md` §2.1 limit (iii); WP-242).
pub(crate) fn push_declared_world(args: &mut Vec<OsString>, plan: &slip_model::Plan) {
    if crate::skipped_includes::declares_closed_world(plan) {
        args.push("--closed-world-declared".into());
    }
}

/// Set up common report policy before the first observer is added.
fn report_for_pass(
    a: &VerifyArgs,
    (plan, plan_id): (&slip_model::Plan, Digest),
    (declared, declared_id): (&Declared, Digest),
    image: &Image,
    summary: &pool::Summary,
    pre_round: u64,
    closed_world: bool,
) -> Report {
    let header = Header {
        plan: plan_id,
        round: a.round,
        declared: declared_id,
        rules: declared.rules_id(),
        image: image.maps().iter().map(|m| (m.subject.clone(), m.post.clone())).collect(),
        limit: a.findings,
        locate: a.locate,
        plan_observers: plan.observers.len() as u64,
        run: args::os_bytes(summary.run_path.as_os_str()).into_owned(),
    };
    let mut report = Report::new(header, declared);
    report.pre_round(pre_round);
    report.set_pattern_premise(plan.closed_world, closed_world, a.strict_patterns);
    crate::skipped_includes::tell_left_out(&mut report, plan);
    if let Some((ov_id, ov)) = image.overlay_of() {
        report.overlay(ov_id, ov);
    }
    if a.strict_names {
        // `--strict-names` (`spec/verify.md` §7.1): before the first `add`.
        report.strict_names();
    }
    if a.strict_strings {
        // `--strict-strings` (`spec/verify.md` §7.1, WP-188): before the first `add`.
        report.strict_strings();
    }
    report
}

/// A reader contributes only evidence bound to its exact round, shard
/// and image. A missing, incomplete or ambiguous transport gives no verdict.
fn collect_ladder(
    evidence: &mut crate::verify_diagnostics::Evidence,
    sidecars: Option<&Sidecars<'_>>,
    last: &HashMap<Digest, Option<Digest>>,
    (observer, round, binding): (Digest, u64, slip_model::Binding),
    verify: Option<&mut Shard>,
) {
    let Some(shard) = verify else { return };
    let exact = shard.observer == observer
        && shard.round == round
        && shard.phase == Phase::Verify
        && shard.binding == Some(binding);
    if exact
        && matches!(shard.outcome.status, Status::Ok | Status::Diagnosed | Status::Rejected)
        && let (Some(read), Some(files)) = (&mut evidence.inputs, &shard.inputs)
    {
        read.insert(observer, files.iter().map(|f| f.path.clone()).collect());
    }
    let bound = sidecars
        .filter(|s| exact && s.completed.get(&observer) == Some(&true))
        .zip(last.get(&observer).copied().flatten());
    if let Some(verdict) = &mut shard.verdict {
        let sides = bound
            .and_then(|(s, id)| crate::verify_diagnostics::read_placement(s.dir, s.plan, id))
            .map(|p| {
                evidence.created.extend(p.created);
                evidence.renamed.extend(p.renamed);
                p.sides.into_iter().collect()
            });
        evidence.observe(sides);
        if !verdict.findings.is_empty()
            && let Some((s, id)) = bound
        {
            crate::verify_diagnostics::restore_sources(s.dir, s.plan, id, verdict);
        }
        return;
    }
    if !matches!(shard.outcome.status, Status::Diagnosed | Status::Rejected) {
        return;
    }
    let data = bound
        .and_then(|(s, id)| crate::verify_diagnostics::read_ladder(s.dir, s.plan, id, shard))
        .unwrap_or_else(|| crate::verify_diagnostics::unavailable(shard));
    evidence.diagnosed.insert(observer, data);
}

// The in-process planner needs every made key for repair. Standalone
// verify (including harness selections) retains its display limit.
fn ownership_limit(a: &VerifyArgs, migration: bool) -> usize {
    if migration && a.harness_selection.is_none() { usize::MAX } else { a.findings as usize }
}

// An unchanged candidate outside the overlay needs the exact pre-shard
// file identity. Re-read the shard only for diagnostics with candidate notes.
fn diagnostic_pre(
    store: &Store,
    plan: Digest,
    round: u64,
    observer: &Digest,
    map: Option<MapShard>,
    diagnostics: &[slip_model::MigrationDiagnostic],
) -> Result<Option<Box<Shard>>> {
    if diagnostics.iter().any(|diag| !diag.candidates.is_empty())
        && let Some(MapShard::Read { status: Status::Ok, id }) = map
        && let Some(MapRead::Shard(pre, current)) = read_map_shard(store, &plan, round, observer)?
        && current == id
    {
        return Ok(Some(pre));
    }
    Ok(None)
}

/// The declared changes of `--declared` (or none): read, validated (a
/// `DECL` container whose rule table holds no rule §2.1 refuses, and
/// whose `files` exist and are spelled on disk,
/// [`crate::commands::entries_on_disk`]) and published to the store;
/// their content id and their decoding.
fn publish_declared(store: &Store, path: Option<&Path>) -> Result<(Digest, Declared)> {
    let bytes = match path {
        Some(path) => {
            let bytes = std::fs::read(path)
                .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
            let declared = Declared::from_bytes(&bytes)
                .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
            // `spec/verify.md` §2.1 (WP-103): a table that holds a rule
            // §2.1 refuses keys nothing; it is an input error before any
            // job is planned, naming the rule (its index in the table)
            // and why, in the form of the container's own rule errors.
            if let Some((index, what)) = declared.rules().refused() {
                return Err(Failure::Input(format!("{}: rule {index}: {what}", path.display())));
            }
            // `spec/edits.md` §2.1 (WP-151): the run's files exist and are
            // spelled on disk, before the file is published or a job runs.
            if let Some(files) = declared.files() {
                commands::entries_on_disk(files)
                    .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
            }
            bytes
        }
        None => Declared::none().to_bytes(),
    };
    let id =
        store.publish_declared(&bytes).map_err(|e| commands::store_failure(store.root(), &e))?;
    let declared = Declared::from_bytes(&bytes)
        .unwrap_or_else(|e| unreachable!("the declared changes were validated: {e}"));
    Ok((id, declared))
}

/// Standard output (§8.7): the report's text, the run's `wall`, `peak_rss`
/// and `run` lines, the `report` line, the verdict line; standard error:
/// the report's error lines.
fn print(
    report: &Report,
    summary: &pool::Summary,
    selected: &[Observer],
    path: Option<&Path>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) {
    let _ = out.write_all(report.to_text().as_bytes());
    commands::print_run(summary, selected, out);
    if let Some(path) = path {
        let _ = writeln!(out, "report {}", escape(&args::os_bytes(path.as_os_str())));
    }
    let _ = writeln!(out, "{}", report.verdict_line());
    let _ = out.flush();
    let _ = err.write_all(report.error_lines().as_bytes());
}

/// What `verify` appends to the worker command of `parse` (§8.7): both
/// always passed.
pub(crate) fn worker_options(findings: u64, locate: u64) -> [OsString; 4] {
    ["--findings".into(), findings.to_string().into(), "--locate".into(), locate.to_string().into()]
}

/// The `shard` of each observer's last `Job` entry in the run record (the
/// entries are in completion order; `None`: the last attempt wrote none).
pub(crate) fn last_shards(record: &RunRecord) -> HashMap<Digest, Option<Digest>> {
    record.jobs.iter().map(|j| (j.observer, j.shard)).collect()
}

/// The observer's shard of phase `verify` and `round`, if it is this run's
/// (`spec/verify.md` §7): there is one in the store, it decodes, and its
/// content id is the `shard` of the observer's last entry in the run
/// record. Anything else is no shard (`Report::add` with `None`: the
/// observer is `failed`).
pub(crate) fn this_runs_shard(
    store: &Store,
    plan: &Digest,
    round: u64,
    o: &Observer,
    last: &HashMap<Digest, Option<Digest>>,
) -> Result<Option<Shard>> {
    let Some(Some(expected)) = last.get(&o.id) else { return Ok(None) };
    let bytes = store
        .read_shard(plan, Phase::Verify, round, &o.id)
        .map_err(|e| commands::store_failure(store.root(), &e))?;
    Ok(bytes.and_then(|b| ours(&b, expected)))
}

/// The shard in `bytes`, if they decode and their content id is
/// `expected`.
fn ours(bytes: &[u8], expected: &Digest) -> Option<Shard> {
    match Shard::from_bytes_with_id(bytes) {
        Ok((s, id)) if id == *expected => Some(s),
        _ => None,
    }
}

/// What is at the address of an observer's map shard of a round.
pub(crate) enum MapRead {
    /// A valid shard of phase `map`, that round and the observer, and its
    /// content id.
    Shard(Box<Shard>, Digest),
    /// Bytes that are not that.
    Unusable,
}

/// The observer's map shard of `round` as read from the store, from one
/// decode (`None`: absent). Shared by `slip verify` (round 0) and `slip check` (the
/// transform's round, WP-076).
pub(crate) fn read_map_shard(
    store: &Store,
    plan: &Digest,
    round: u64,
    observer: &Digest,
) -> Result<Option<MapRead>> {
    let bytes = store
        .read_shard(plan, Phase::Map, round, observer)
        .map_err(|e| commands::store_failure(store.root(), &e))?;
    Ok(bytes.map(|b| match Shard::from_bytes_with_id(&b) {
        Ok((s, id)) if s.observer == *observer && s.phase == Phase::Map && s.round == round => {
            MapRead::Shard(Box::new(s), id)
        }
        _ => MapRead::Unusable,
    }))
}

/// The observer's map shard of `round` as the run reads it: its status and
/// content id (`None`: absent; `MapShard::Unusable`: bytes that are not a
/// valid shard of phase `map`, that round and this observer). The id is
/// what a `verified` or `mismatch` verdict must name as its `pre`
/// (`spec/verify.md` §9.3, WP-114).
pub(crate) fn map_status(
    store: &Store,
    plan: &Digest,
    round: u64,
    observer: &Digest,
    report: Option<&mut Report>,
) -> Result<Option<MapShard>> {
    Ok(map_status_and_shard(store, plan, round, observer, report)?.0)
}

/// [`map_status`] and, when it is a valid map shard of the observer, the
/// shard itself, from one read: the shard whose content id the status
/// carries (Rule U, `spec/verify.md` §5.5).
pub(crate) fn map_status_and_shard(
    store: &Store,
    plan: &Digest,
    round: u64,
    observer: &Digest,
    report: Option<&mut Report>,
) -> Result<(Option<MapShard>, Option<Box<Shard>>)> {
    Ok(match read_map_shard(store, plan, round, observer)? {
        Some(MapRead::Shard(s, id)) => {
            if let Some(report) = report {
                report.record_residue_inputs(observer, &s);
            }
            (Some(MapShard::Read { status: s.outcome.status, id }), Some(s))
        }
        Some(MapRead::Unusable) => (Some(MapShard::Unusable), None),
        None => (None, None),
    })
}

/// The JSON report, written to a file beside `path` and renamed over it
/// (§8.7), so that a reader sees no report or a whole one.
pub(crate) fn write_report(path: &Path, report: &json::Value) -> Result<()> {
    let failure = |e: &dyn std::fmt::Display| Failure::Input(format!("{}: {e}", path.display()));
    let mut text = json::write_pretty(report).map_err(|e| failure(&e))?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    let tmp = beside(path);
    if let Err(e) = std::fs::write(&tmp, text.as_bytes()) {
        let _ = std::fs::remove_file(&tmp);
        return Err(failure(&e));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(failure(&e));
    }
    Ok(())
}

/// The migration diagnostics the verify workers of one run wrote beside
/// their shards (`--verify-diagnostics-dir`), for `slip verify` and for
/// `check`'s verify phase alike.
pub(crate) struct Sidecars<'a> {
    dir: &'a Path,
    plan: Digest,
    completed: HashMap<Digest, bool>,
}

impl<'a> Sidecars<'a> {
    pub(crate) fn new(dir: &'a Path, plan: Digest, run: &RunRecord) -> Sidecars<'a> {
        Sidecars { dir, plan, completed: last_start_completed(&run.jobs) }
    }

    /// The diagnostics of `observer`'s verify `shard`, the one its last
    /// entry in `last` names; none unless that entry is completed (see
    /// [`last_start_completed`]).
    pub(crate) fn read(
        &self,
        last: &HashMap<Digest, Option<Digest>>,
        observer: &Digest,
        shard: &Shard,
    ) -> Option<Vec<slip_model::MigrationDiagnostic>> {
        if self.completed.get(observer) != Some(&true) {
            return None;
        }
        let id = (*last.get(observer)?)?;
        crate::verify_diagnostics::read(self.dir, self.plan, id, shard)
    }
}

/// Whether the worker of `shard`, whose content id is `id`, wrote evidence
/// that this run cannot use because it was lost on the way: a file is not
/// there, or the observer's last start did not complete. A file that is
/// there and does not decode is unusable, not lost. A `failed` shard has no
/// evidence: the comparison itself is incomplete.
fn lost_evidence(
    sidecars: Option<&Sidecars<'_>>,
    id: Digest,
    shard: &Shard,
    ladders: bool,
) -> bool {
    let expected = match (&shard.verdict, shard.outcome.status) {
        (Some(verdict), _) if ladders => {
            let points = (!verdict.findings.is_empty()).then(|| format!("{id}.points"));
            [Some(format!("{id}.placement")), points]
        }
        (None, Status::Diagnosed | Status::Rejected) if ladders => {
            [Some(format!("{id}.ladder")), None]
        }
        (_, Status::Diagnosed) if !ladders => [Some(id.to_string()), None],
        _ => return false,
    };
    sidecars.is_none_or(|s| {
        s.completed.get(&shard.observer) != Some(&true)
            || expected.iter().flatten().any(|name| !s.dir.join(name).exists())
    })
}

/// Whether the last start of each observer completed. Its evidence files are
/// then that start's, whatever ended the ones before (a crash, a kill for
/// memory), though their names do not say which start wrote them:
///
/// - No earlier start writes any more. The pool starts an observer again once
///   the worker is reaped, or once it said that it failed. Such a worker can
///   still be there, but the thread that ran its job, and wrote the files, has
///   ended: `run_one` in `slip_exec::worker` joins it before the answer is
///   sent. A worker starts no process of its own.
/// - A start removes what an earlier one left before it writes.
fn last_start_completed(jobs: &[slip_model::Job]) -> HashMap<Digest, bool> {
    jobs.iter().map(|job| (job.observer, job.end == End::Completed)).collect()
}

pub(crate) fn diagnostic_dir(
    store: &Store,
    worker_args: &mut Vec<OsString>,
    enabled: bool,
) -> Option<PathBuf> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    if !enabled {
        return None;
    }
    let scratch = store.scratch_dir().ok()?;
    let dir = new_dir(|| {
        scratch.join(format!("verify-diagnostics-{}", NEXT.fetch_add(1, Ordering::Relaxed)))
    })?;
    worker_args.extend(["--verify-diagnostics-dir".into(), dir.clone().into_os_string()]);
    Some(dir)
}

/// Creates the first directory of `names` that is not there. The scratch
/// directory has the process id in its name, and another run on this store
/// can have or have had the same one: killed at once, or alive in another
/// container. Its directory is neither used nor removed.
fn new_dir(mut names: impl FnMut() -> PathBuf) -> Option<PathBuf> {
    loop {
        let dir = names();
        match std::fs::create_dir(&dir) {
            Ok(()) => return Some(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return None,
        }
    }
}

/// A temporary file in the directory of `path`: `.<name>.<pid>.tmp`.
pub(crate) fn beside(path: &Path) -> PathBuf {
    let name = path.file_name().map_or_else(|| "report".into(), |n| n.to_string_lossy());
    // test-scratch: one case owner: the CLI test supplies a private output tree.
    let tmp = format!(".{name}.{}.tmp", std::process::id());
    match path.parent() {
        Some(dir) => dir.join(tmp),
        None => PathBuf::from(tmp),
    }
}

#[cfg(test)]
use crate::case_scratch;

#[cfg(test)]
mod tests {
    //! `spec/verify.md` §7 "This run's shard", which the executable cannot
    //! reach (between the pool's return and the reading of the shards
    //! nothing else writes to an exclusive store).

    use super::*;
    use slip_model::formats::content_id;
    use slip_model::{End, Outcome, Run};

    fn shard(observer: Digest, message: &str) -> Vec<u8> {
        Shard {
            observer,
            phase: Phase::Verify,
            round: 0,
            outcome: Outcome {
                status: Status::Failed,
                errors: 0,
                warnings: 0,
                message: message.to_owned(),
            },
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
            rebuilt_use: None,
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
            pins: None,
            cmdline_skipped: None,
            read_only_cuts: None,
            made_by: None,
            token_homes: None,
            by_outcome: None,
            causes: None,
            blame: None,
            one_sided_derived: None,
            base_image: None,
        }
        .to_bytes()
    }

    fn record(jobs: Vec<slip_model::Job>) -> RunRecord {
        let run = Run {
            tool_slip: String::new(),
            tool_kiln: String::new(),
            plan: Digest([0; 32]),
            phase: Phase::Verify,
            round: 0,
            started_unix_ns: 0,
            wall_ns: 0,
            cores: 1,
            workers_max: 1,
            memory_budget: 0,
            peak_rss_sum: 0,
        };
        RunRecord { run, jobs }
    }

    fn job(observer: Digest, shard: Option<Digest>) -> slip_model::Job {
        slip_model::Job {
            observer,
            attempt: 1,
            end: End::Completed,
            shard,
            queued_ns: 0,
            wall_ns: 0,
            cpu_ns: 0,
            peak_rss: 0,
            estimate: 0,
            verify: None,
        }
    }

    #[test]
    fn diagnostic_sidecar_requires_that_the_last_start_completed() {
        let good = Digest([1; 32]);
        let evicted = Digest([2; 32]);
        let retried = Digest([3; 32]);
        let twice = Digest([4; 32]);
        let stopped = Digest([5; 32]);
        let id = Some(Digest([9; 32]));
        let jobs = [
            job(good, id),
            slip_model::Job { end: End::KilledMemory, ..job(evicted, None) },
            job(evicted, id),
            slip_model::Job { attempt: 2, ..job(retried, id) },
            job(twice, id),
            job(twice, id),
            job(stopped, id),
            slip_model::Job { end: End::KilledMemory, ..job(stopped, None) },
        ];
        let completed = last_start_completed(&jobs);
        for observer in [good, evicted, retried, twice] {
            assert!(completed[&observer], "{observer}");
        }
        assert!(!completed[&stopped]);
    }

    // The fold (`slip verify` and `check`'s verify phase, both through
    // `Sidecars`) reads the sidecar of an observer whose last start
    // completed, also after an eviction restarted the job, or a retry.
    #[test]
    fn sidecar_read_only_after_a_last_start_that_completed() {
        use slip_model::{DiagnosticPoint, FileRef, MigrationDiagnostic};

        let dir = case_scratch::Scratch::in_temp("slip-sidecar-single-job").unwrap();
        let plan = Digest([9; 32]);
        let observer = Digest([1; 32]);
        let mut diagnosed = Shard::from_bytes(&shard(observer, "a.cpp:1:1: error: x")).unwrap();
        diagnosed.outcome.status = Status::Diagnosed;
        diagnosed.outcome.errors = 1;
        diagnosed.inputs =
            Some(vec![FileRef { path: b"/s/a.cpp".to_vec(), size: 8, content: Digest([7; 32]) }]);
        let id = content_id(&diagnosed.to_bytes()).unwrap();
        let entries = [MigrationDiagnostic {
            primary: DiagnosticPoint { input: 0, offset: 3 },
            candidates: vec![],
        }];
        crate::verify_diagnostics::write(&dir, plan, &diagnosed, &entries).unwrap();
        let read = |jobs: Vec<slip_model::Job>| {
            let run = record(jobs);
            Sidecars::new(&dir, plan, &run).read(&last_shards(&run), &observer, &diagnosed)
        };

        assert_eq!(read(vec![job(observer, Some(id))]).as_deref(), Some(&entries[..]));
        let evicted = slip_model::Job { end: End::KilledMemory, ..job(observer, None) };
        let restarted = read(vec![evicted.clone(), job(observer, Some(id))]);
        assert_eq!(restarted.as_deref(), Some(&entries[..]), "restarted after eviction");
        let retried = slip_model::Job { attempt: 2, ..job(observer, Some(id)) };
        assert_eq!(read(vec![retried]).as_deref(), Some(&entries[..]), "a second attempt");
        // It names the shard, so nothing but its end speaks against it.
        let stopped = slip_model::Job { shard: Some(id), ..evicted };
        assert_eq!(read(vec![job(observer, Some(id)), stopped]), None, "evicted last");
        assert_eq!(read(vec![]), None, "no job");
    }

    #[test]
    fn wp465_finding_points_require_a_matching_attempt_and_a_whole_sidecar() {
        use crate::verify_diagnostics::{Evidence, UnitEvidence, write_ladder};
        use slip_model::overlay::Content;
        use slip_model::verdict::{
            Finding, FindingKind, Site, SourcePoint, Verdict, VerdictKind, Where,
        };
        let dir = case_scratch::Scratch::in_temp("wp465-points").unwrap();
        let plan = Digest([9; 32]);
        let observer = Digest([1; 32]);
        let binding = slip_model::Binding {
            overlay: Some(Digest([2; 32])),
            declared: Digest([3; 32]),
            pre: 1,
        };
        let mut parsed = Shard::from_bytes(&shard(observer, "unused")).unwrap();
        parsed.binding = Some(binding);
        parsed.outcome =
            Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() };
        parsed.inputs = Some(vec![]);
        parsed.names = Some(slip_model::names::Names::default());
        parsed.digests = Some(slip_model::digests::Digests {
            scheme: slip_model::digests::SCHEME,
            tu: slip_model::digests::tu_digest(&[]),
            groups: vec![],
            alt: None,
        });
        let site = |offset, byte| Site {
            file: b"/src/u.cpp".to_vec(),
            line: 1,
            column: 99,
            source: Some(SourcePoint {
                directive: Some((12, true)),
                spelled: Some(offset + 1),
                offset,
                buffer: Content { size: 50, content: Digest([byte; 32]) },
            }),
            ..Site::default()
        };
        let place = Where { pre: site(3, 5), post: site(0, 6) };
        parsed.verdict = Some(Verdict {
            kind: VerdictKind::Mismatch,
            pre: plan,
            rules: plan,
            reason: String::new(),
            only_pre: 0,
            only_post: 0,
            used: vec![],
            total: 1,
            findings: vec![Finding {
                kind: FindingKind::Changed,
                key: Some(Digest([0x10; 32])),
                file: b"/src/u.cpp".to_vec(),
                name: String::new(),
                pre: Some(plan),
                post: Some(observer),
                location: Some(place.clone()),
            }],
        });
        let bytes = parsed.to_bytes();
        let id = content_id(&bytes).unwrap();
        let read = |jobs, expected| {
            let run = record(jobs);
            let mut decoded = Shard::from_bytes(&bytes).unwrap();
            let sidecars = Sidecars::new(&dir, plan, &run);
            collect_ladder(
                &mut Evidence::new(),
                Some(&sidecars),
                &last_shards(&run),
                (observer, 0, expected),
                Some(&mut decoded),
            );
            assert_eq!(decoded.to_bytes(), bytes);
            decoded.verdict.unwrap().findings.remove(0).location.unwrap()
        };
        let good = || vec![job(observer, Some(id))];
        let empty = read(good(), binding);
        assert!(empty.pre.source.is_none() && empty.post.source.is_none());
        write_ladder(&dir, plan, &parsed, &UnitEvidence::default()).unwrap();
        assert_eq!(read(good(), binding), place);
        assert_eq!(read(good(), slip_model::Binding { pre: 2, ..binding }), empty);
        assert_eq!(read(vec![job(observer, Some(id)), job(observer, Some(id))], binding), place);
        // WP-603: a token's written place lies inside its buffer of 50 bytes.
        for (at, inside) in [(49, true), (50, false)] {
            let mut moved = place.clone();
            moved.pre.source.as_mut().unwrap().spelled = Some(at);
            parsed.verdict.as_mut().unwrap().findings[0].location = Some(moved.clone());
            write_ladder(&dir, plan, &parsed, &UnitEvidence::default()).unwrap();
            assert_eq!(read(good(), binding), if inside { moved } else { empty.clone() });
        }
        let path = dir.join(format!("{id}.points"));
        let mut encoded = std::fs::read(&path).unwrap();
        encoded.pop();
        std::fs::write(&path, encoded).unwrap();
        assert_eq!(read(good(), binding), empty);
    }

    #[test]
    fn wp465_ladder_sidecar_binds_the_image_attempt_and_each_input() {
        use crate::verify_diagnostics::{
            Diagnostic, Evidence, Kind, Site, UnitEvidence, write_ladder,
        };
        use slip_model::{Binding, FileRef};

        let dir = case_scratch::Scratch::in_temp("slip-ladder-sidecar").unwrap();
        let plan = Digest([9; 32]);
        let observer = Digest([1; 32]);
        let binding = Binding { overlay: Some(Digest([2; 32])), declared: Digest([3; 32]), pre: 1 };
        let file = FileRef { path: b"/s/a.cpp".to_vec(), size: 8, content: Digest([7; 32]) };
        let mut diagnosed = Shard::from_bytes(&shard(observer, "first error")).unwrap();
        diagnosed.outcome.status = Status::Diagnosed;
        diagnosed.outcome.errors = 2;
        diagnosed.binding = Some(binding);
        diagnosed.inputs = Some(vec![file.clone()]);
        let id = content_id(&diagnosed.to_bytes()).unwrap();
        let first = Site { kind: Kind::Frame, file, lo: 4, hi: 8 };
        let mut unit = UnitEvidence {
            openings: std::collections::BTreeMap::from([(
                "legacy".into(),
                (b"/s/a.cpp".to_vec(), 2),
            )]),
            cut_short: false,
            diagnostics: vec![
                Diagnostic { message: "first error".into(), sites: vec![first] },
                Diagnostic { message: "locationless".into(), sites: vec![] },
            ],
        };
        let read = |jobs, expected| {
            let run = record(jobs);
            let sidecars = Sidecars::new(&dir, plan, &run);
            let mut evidence = Evidence::new();
            collect_ladder(
                &mut evidence,
                Some(&sidecars),
                &last_shards(&run),
                (observer, 0, expected),
                Some(&mut diagnosed.clone()),
            );
            evidence.diagnosed.remove(&observer).unwrap()
        };
        let good = || vec![job(observer, Some(id))];
        let lost = |data: UnitEvidence| {
            assert!(data.cut_short);
            assert_eq!(data.diagnostics.len(), 2);
            assert!(data.diagnostics.iter().all(|diagnostic| diagnostic.sites.is_empty()));
        };

        lost(read(good(), binding));
        write_ladder(&dir, plan, &diagnosed, &unit).unwrap();
        assert_eq!(read(good(), binding), unit);
        lost(read(good(), Binding { overlay: None, ..binding }));
        let evicted = slip_model::Job { end: End::KilledMemory, ..job(observer, None) };
        assert_eq!(read(vec![evicted, job(observer, Some(id))], binding), unit);
        // An interrupted parse never ran the opening walk. Reject a
        // contradictory record, but retain its diagnostic sites when
        // the opening list is correctly empty.
        unit.cut_short = true;
        write_ladder(&dir, plan, &diagnosed, &unit).unwrap();
        lost(read(good(), binding));
        unit.openings.clear();
        write_ladder(&dir, plan, &diagnosed, &unit).unwrap();
        assert_eq!(read(good(), binding), unit);
        unit.diagnostics[0].sites[0].hi = 9;
        write_ladder(&dir, plan, &diagnosed, &unit).unwrap();
        lost(read(good(), binding));
        unit.diagnostics[0].sites[0].file.content = Digest([8; 32]);
        assert!(write_ladder(&dir, plan, &diagnosed, &unit).is_err());
        unit.diagnostics.remove(0);
        write_ladder(&dir, plan, &diagnosed, &unit).unwrap();
        lost(read(good(), binding));
    }

    /// WP-751: a reader that answered and whose evidence is gone is lost. One
    /// whose file does not decode is not, nor one with nothing to say. WP-762:
    /// nor one that was started again and completed.
    #[test]
    fn wp751_lost_is_no_file_or_a_last_start_cut_short_and_not_an_unusable_file() {
        use crate::verify_diagnostics::{
            Diagnostic, Kind, Placement, Site, UnitEvidence, read, read_ladder, read_placement,
            write, write_ladder, write_placement,
        };
        use slip_model::FileRef;
        use slip_model::verdict::{Verdict, VerdictKind};

        let scratch = case_scratch::Scratch::in_temp("wp751-lost").unwrap();
        let (dir, plan) = (&*scratch, Digest([9; 32]));
        let observer = Digest([1; 32]);
        let file = FileRef { path: b"/s/a.cpp".to_vec(), size: 8, content: Digest([7; 32]) };
        let mut diagnosed = Shard::from_bytes(&shard(observer, "error")).unwrap();
        diagnosed.outcome.status = Status::Diagnosed;
        diagnosed.outcome.errors = 1;
        diagnosed.inputs = Some(vec![file]);
        let id = content_id(&diagnosed.to_bytes()).unwrap();
        let lost = |jobs: Vec<slip_model::Job>, shard: &Shard, ladders| {
            let id = content_id(&shard.to_bytes()).unwrap();
            lost_evidence(Some(&Sidecars::new(dir, plan, &record(jobs))), id, shard, ladders)
        };
        let once = || vec![job(observer, None)];
        let twice = || {
            let crashed = slip_model::Job { end: End::Crashed, ..job(observer, None) };
            vec![crashed, slip_model::Job { attempt: 2, ..job(observer, None) }]
        };
        let cut_short = || twice().into_iter().rev().collect();

        // The ordinary comparison: the file is named by the shard alone.
        assert!(lost(once(), &diagnosed, false), "no file");
        assert!(lost_evidence(None, id, &diagnosed, false), "no directory");
        write(dir, plan, &diagnosed, &[]).unwrap();
        assert_eq!(read(dir, plan, id, &diagnosed), None);
        assert!(!lost(once(), &diagnosed, false), "a diagnosis without a place");
        assert!(!lost(twice(), &diagnosed, false), "a second start");
        assert!(lost(cut_short(), &diagnosed, false), "it did not complete");
        std::fs::write(dir.join(id.to_string()), b"cut").unwrap();
        assert!(!lost(once(), &diagnosed, false), "an unusable file");

        // Ladders, a reader that refuses. Its site is in no input.
        assert!(lost(once(), &diagnosed, true), "no file");
        let elsewhere = FileRef { path: b"/s/b.cpp".to_vec(), size: 8, content: plan };
        let sites = vec![Site { kind: Kind::Frame, file: elsewhere, lo: 0, hi: 1 }];
        let unit = UnitEvidence {
            diagnostics: vec![Diagnostic { message: "error".into(), sites }],
            ..UnitEvidence::default()
        };
        assert!(write_ladder(dir, plan, &diagnosed, &unit).is_err());
        assert_eq!(read_ladder(dir, plan, id, &diagnosed), None);
        assert!(!lost(once(), &diagnosed, true), "an unusable file");
        assert!(!lost(twice(), &diagnosed, true), "a second start");
        assert!(lost(cut_short(), &diagnosed, true), "it did not complete");
        let rejected = Outcome { status: Status::Rejected, ..diagnosed.outcome.clone() };
        let rejected = Shard { outcome: rejected, ..diagnosed.clone() };
        assert!(lost(once(), &rejected, true) && !lost(once(), &rejected, false));

        // Ladders, a reader that accepts.
        let verdict = Verdict {
            kind: VerdictKind::Verified,
            pre: plan,
            rules: plan,
            reason: String::new(),
            only_pre: 0,
            only_post: 0,
            used: vec![],
            total: 0,
            findings: vec![],
        };
        let mut accepted = diagnosed.clone();
        accepted.outcome =
            Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() };
        accepted.binding =
            Some(slip_model::Binding { overlay: None, declared: Digest([3; 32]), pre: 1 });
        accepted.names = Some(slip_model::names::Names::default());
        accepted.digests = Some(slip_model::digests::Digests {
            scheme: slip_model::digests::SCHEME,
            tu: slip_model::digests::tu_digest(&[]),
            groups: vec![],
            alt: None,
        });
        accepted.verdict = Some(verdict);
        let id = content_id(&accepted.to_bytes()).unwrap();
        assert!(lost(once(), &accepted, true), "no file");
        assert!(!lost(cut_short(), &accepted, false), "the ordinary gate asks nothing of it");
        write_placement(dir, plan, &accepted, &Placement::default()).unwrap();
        assert!(!lost(once(), &accepted, true), "no row");
        assert!(!lost(twice(), &accepted, true), "a second start");
        assert!(lost(cut_short(), &accepted, true), "it did not complete");
        std::fs::write(dir.join(format!("{id}.placement")), b"cut").unwrap();
        assert!(read_placement(dir, plan, id).is_none());
        assert!(!lost(once(), &accepted, true), "an unusable file");

        // A reader that never answered left nothing to lose.
        let failed = Shard::from_bytes(&shard(observer, "gone")).unwrap();
        assert!(!lost(cut_short(), &failed, true) && !lost(cut_short(), &failed, false));
    }

    /// WP-762: a second start that cannot write leaves no file of the first.
    #[test]
    fn wp762_a_start_that_cannot_write_removes_the_file_of_an_earlier_one() {
        use crate::verify_diagnostics::{
            Placement, UnitEvidence, write, write_ladder, write_placement,
        };
        use slip_model::verdict::{Finding, FindingKind, Verdict, VerdictKind};

        let scratch = case_scratch::Scratch::in_temp("wp762-writers").unwrap();
        let (dir, plan) = (&*scratch, Digest([9; 32]));
        let mut diagnosed = Shard::from_bytes(&shard(Digest([1; 32]), "error")).unwrap();
        diagnosed.outcome.status = Status::Diagnosed;
        diagnosed.outcome.errors = 1;
        diagnosed.inputs = Some(vec![]);
        let mut found = diagnosed.clone();
        found.outcome =
            Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() };
        found.binding =
            Some(slip_model::Binding { overlay: None, declared: Digest([3; 32]), pre: 1 });
        found.names = Some(slip_model::names::Names::default());
        found.digests = Some(slip_model::digests::Digests {
            scheme: slip_model::digests::SCHEME,
            tu: slip_model::digests::tu_digest(&[]),
            groups: vec![],
            alt: None,
        });
        found.verdict = Some(Verdict {
            kind: VerdictKind::Mismatch,
            pre: plan,
            rules: plan,
            reason: String::new(),
            only_pre: 0,
            only_post: 0,
            used: vec![],
            total: 1,
            findings: vec![Finding {
                kind: FindingKind::Changed,
                key: Some(plan),
                file: b"/s/a.cpp".to_vec(),
                name: String::new(),
                pre: Some(plan),
                post: Some(Digest([1; 32])),
                location: None,
            }],
        });

        type Writer<'a> = &'a dyn Fn(&Shard) -> std::io::Result<()>;
        let ladder: Writer<'_> = &|s| write_ladder(dir, plan, s, &UnitEvidence::default());
        let writers: [(&str, &Shard, Writer<'_>); 4] = [
            ("", &diagnosed, &|s| write(dir, plan, s, &[])),
            (".ladder", &diagnosed, ladder),
            (".points", &found, ladder),
            (".placement", &found, &|s| write_placement(dir, plan, s, &Placement::default())),
        ];
        for (ends, shard, write) in writers {
            let path = dir.join(format!("{}{ends}", content_id(&shard.to_bytes()).unwrap()));
            std::fs::write(&path, b"the first start's").unwrap();
            write(shard).unwrap();
            assert_ne!(std::fs::read(&path).unwrap(), b"the first start's", "{ends}");
            std::fs::create_dir(beside(&path)).unwrap();
            assert!(write(shard).is_err(), "{ends}");
            assert!(!path.exists(), "{ends}");
        }
    }

    /// WP-762: the directory of another run with the same process id is
    /// passed over as it is.
    #[test]
    fn wp762_the_evidence_directory_is_new_and_leaves_an_older_one_alone() {
        let scratch = case_scratch::Scratch::in_temp("wp762-directory").unwrap();
        let names = |n: usize| scratch.join(format!("verify-diagnostics-{n}"));
        for n in [0, 1] {
            std::fs::create_dir(names(n)).unwrap();
            std::fs::write(names(n).join("reader"), b"old").unwrap();
        }
        let mut next = 0..;
        let made = new_dir(|| names(next.next().unwrap())).unwrap();
        assert_eq!(made, names(2));
        assert_eq!(std::fs::read_dir(&made).unwrap().count(), 0);
        for n in [0, 1] {
            assert_eq!(std::fs::read(names(n).join("reader")).unwrap(), b"old");
        }
        assert_eq!(new_dir(|| scratch.join("none").join("0")), None);
    }

    /// The files that a reader opened are known only from a finished shard of
    /// this comparison. Otherwise there is no list, not an empty one.
    #[test]
    fn wp584_the_files_of_a_reader_come_from_its_own_finished_shard() {
        use crate::verify_diagnostics::Evidence;
        use slip_model::{Binding, FileRef};
        use std::collections::BTreeMap;

        let observer = Digest([1; 32]);
        let binding = Binding { overlay: Some(Digest([2; 32])), declared: Digest([3; 32]), pre: 1 };
        let file = FileRef { path: b"/s/a.h".to_vec(), size: 8, content: Digest([7; 32]) };
        let mut good = Shard::from_bytes(&shard(observer, "")).unwrap();
        good.outcome.status = Status::Diagnosed;
        good.binding = Some(binding);
        good.inputs = Some(vec![file]);
        let read = |change: &dyn Fn(&mut Shard)| {
            let mut shard = good.clone();
            change(&mut shard);
            let mut evidence = Evidence { inputs: Some(BTreeMap::new()), ..Evidence::new() };
            let expected = (observer, 0, binding);
            collect_ladder(&mut evidence, None, &HashMap::new(), expected, Some(&mut shard));
            evidence.inputs.unwrap()
        };
        let known = BTreeMap::from([(observer, BTreeSet::from([b"/s/a.h".to_vec()]))]);
        for status in [Status::Diagnosed, Status::Rejected, Status::Ok] {
            assert_eq!(read(&|s| s.outcome.status = status), known, "{status:?}");
        }
        let another = Binding { pre: 2, ..binding };
        let changes: [&dyn Fn(&mut Shard); 6] = [
            &|s| s.outcome.status = Status::Failed,
            &|s| s.round = 1,
            &|s| s.phase = Phase::Map,
            &|s| s.observer = Digest([4; 32]),
            &|s| s.binding = Some(another),
            &|s| s.inputs = None,
        ];
        for (i, change) in changes.iter().enumerate() {
            assert!(read(change).is_empty(), "{i}");
        }
    }

    // §7: a shard is this run's only if its content id is the `shard` of
    // the observer's last entry; another run's (or one put there since) is
    // no shard.
    #[test]
    fn s7_this_runs_shard_by_the_last_entry() {
        let o = Digest([1; 32]);
        let mine = shard(o, "this run");
        let other = shard(o, "another run");
        let mine_id = content_id(&mine).unwrap();
        let other_id = content_id(&other).unwrap();
        assert!(ours(&mine, &mine_id).is_some());
        assert!(ours(&other, &mine_id).is_none(), "a stale shard is not this run's");
        assert!(ours(b"not a shard", &mine_id).is_none());

        // The last entry decides: a retry's shard replaces the first's.
        let r = record(vec![job(o, Some(other_id)), job(o, Some(mine_id))]);
        assert_eq!(last_shards(&r)[&o], Some(mine_id));
        let r = record(vec![job(o, Some(mine_id)), job(o, None)]);
        assert_eq!(last_shards(&r)[&o], None, "a last attempt without a shard");
    }

    #[test]
    fn wp438_ambiguity_note_requires_the_original_pre_shard() {
        use slip_model::{DiagnosticPoint, MigrationDiagnostic};

        let dir = case_scratch::Scratch::in_temp("slip-wp438-diagnostic-map").unwrap();
        let store = Store::open(&dir, Access::Exclusive).unwrap();
        let plan = Digest([9; 32]);
        let observer = Digest([1; 32]);
        let map = |warnings| {
            let mut shard = Shard::from_bytes(&shard(observer, "")).unwrap();
            shard.phase = Phase::Map;
            shard.outcome.status = Status::Ok;
            shard.outcome.warnings = warnings;
            shard.to_bytes()
        };
        let original = map(0);
        let id = content_id(&original).unwrap();
        let path = store.shard_path(&plan, Phase::Map, 0, &observer);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, original).unwrap();
        let bound = Some(MapShard::Read { status: Status::Ok, id });
        let point = DiagnosticPoint { input: 0, offset: 1 };
        let notes = [MigrationDiagnostic { primary: point, candidates: vec![point] }];
        assert!(diagnostic_pre(&store, plan, 0, &observer, bound, &notes).unwrap().is_some());

        std::fs::write(path, map(1)).unwrap();
        assert!(diagnostic_pre(&store, plan, 0, &observer, bound, &notes).unwrap().is_none());
    }

    // §7's map shard: one of the observer, phase `map` and round 0, else
    // unusable (WP-114 review F3: not "absent"). Through the executable the task refuses such a pre shard first
    // (the verify shard is then `failed` and no map shard is read), so the
    // filter is tested here, over a store whose files are put in place.
    #[test]
    fn s7_map_shard_of_the_observer_phase_and_round() {
        let dir = case_scratch::Scratch::in_temp("slip-wp053-map").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir, Access::Exclusive).unwrap();
        let plan = Digest([9; 32]);
        let (a, b) = (Digest([1; 32]), Digest([2; 32]));
        let at = |observer: &Digest, bytes: &[u8]| {
            let path = store.shard_path(&plan, Phase::Map, 0, observer);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        };
        let map = |observer: Digest, phase: Phase, round: u64| {
            let mut bytes = Shard::from_bytes(&shard(observer, "")).unwrap();
            bytes.phase = phase;
            bytes.round = round;
            bytes.outcome.status = Status::Ok;
            bytes.to_bytes()
        };
        assert_eq!(map_status(&store, &plan, 0, &a, None).unwrap(), None, "absent");
        let ok = map(a, Phase::Map, 0);
        at(&a, &ok);
        let want = MapShard::Read { status: Status::Ok, id: content_id(&ok).unwrap() };
        assert_eq!(map_status(&store, &plan, 0, &a, None).unwrap(), Some(want));
        for (wrong, why) in [
            (map(b, Phase::Map, 0), "another observer's"),
            (map(a, Phase::Verify, 0), "another phase's"),
            (map(a, Phase::Map, 1), "another round's"),
            (b"not a shard".to_vec(), "not a shard"),
        ] {
            at(&a, &wrong);
            assert_eq!(
                map_status(&store, &plan, 0, &a, None).unwrap(),
                Some(MapShard::Unusable),
                "{why}"
            );
        }
        drop(store);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
