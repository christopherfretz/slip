//! `slip check` (`spec/exec.md` §8.13, `spec/edits.md` §8, §10.2): from an
//! edit set to a published result. Steps apply, verify, scan, conclude.
//! Work package WP-076; its choices are `spec/landed/edits/WP-076.md`.
//!
//! The verdict and the state are the trusted base's: the run report
//! (`slip_verify::run::Report`) decides each observer's state, including
//! `unchanged` (`Report::add_unchanged_at` for an observer with no job,
//! `Report::add_unchanged_with_job_at`, Rule U, for one with a job), and conclude
//! (`slip_verify::conclude`) the result's. This module decides which
//! observers get a verify job (§8.2) and gathers what they need.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use slip_apply::{ApplyError, Blobs as _};
use slip_exec::jobserver::Pool;
use slip_exec::pool::{self, JobExtra, Options, WorkerCommand};
use slip_exec::process::ProcSampler;
use slip_exec::store::{Access, Object, Store};
use slip_exec::worker::{Post, PostImage};
use slip_model::declared::Declared;
use slip_model::editset::{EditSet, SetState};
use slip_model::result::{Residue, SCHEME, State, TransformResult};
use slip_model::transform::{Transform, TransformKind};
use slip_model::transform_run::StepName;
use slip_model::{Digest, Overlay, Phase, Plan, Shard, Status};
use slip_verify::conclude::{Concluded, Facts, Scan, conclude};
use slip_verify::run::{FileId, Header, Report};

use super::lines::edit_set_summary;
use super::map::{observers_at, pool_error, selection};
use super::report::{Details, details, result_summary};
use super::residue::{extensions, not_instantiated, residue};
use super::run_record::{Clock, Record, install_signals, interrupted, run_id};
use super::store::{
    DiskFiles, StoreBlobs, StoreShards, map_phase_finished, map_shard_of_round, request_of_round,
    selected_of_round,
};
use super::unjudged::Places;
use super::{CommandError, command_error, failure, read_checked, store_error};
use crate::args::{self, CheckArgs, TransformOptions};
use crate::commands::{self, open_store};
use crate::ownership_fold::OwnershipFolder;
use crate::status;
use crate::verify_cmd;

/// What [`check`] runs.
#[derive(Debug)]
pub struct CheckInput<'a> {
    pub store: &'a Store,
    pub plan_id: Digest,
    pub plan: &'a Plan,
    pub round: u64,
    /// The observers the round's map phase selected: indices of the plan,
    /// ascending.
    pub selected: &'a [usize],
    /// Fewer observers selected than the plan has.
    pub partial: bool,
    pub transform_id: Digest,
    pub transform: &'a Transform,
    pub set_id: Digest,
    pub set: &'a EditSet,
    /// `--declared`, published; `None`: derived from the set (§6.2).
    pub declared: Option<(Digest, Declared)>,
    /// `--allow-unparsed`, `--residue-ext`.
    pub options: &'a TransformOptions,
    /// What the readers say of the places no claim covers, when the run is
    /// over every build there is (`spec/edits.md` §8.4, WP-947): the residue
    /// then has their classes. One for each rename of the request.
    pub places: Option<&'a [Places]>,
    /// `--report`, `--findings`, `--locate` (`spec/exec.md` §8.7).
    pub report: Option<&'a Path>,
    pub findings: u64,
    pub locate: u64,
    pub pool: &'a Options,
    /// `parse`'s worker command; the verify phase appends `--findings`
    /// and `--locate`.
    pub worker: &'a WorkerCommand,
    pub tokens: &'a Pool,
}

/// What [`check`] made.
#[derive(Debug)]
pub struct Checked {
    pub result_id: Digest,
    pub result: TransformResult,
    pub declared: Option<Declared>,
    pub overlay: Option<Overlay>,
    /// The verify phase's report, if the phase finished.
    pub report: Option<Report>,
    /// The scan step ran.
    pub scanned: bool,
}

/// The declared changes of an accepted set when `--declared` is not given
/// (§10.2): derived from the set and the request's ownership
/// (`slip_reduce::declared`) and published. `None` for a refused set.
pub fn derived_declared(
    store: &Store,
    set: &EditSet,
    transform: &Transform,
) -> Result<Option<(Digest, Declared)>, CommandError> {
    let declared = slip_reduce::declared(set, &transform.ownership)
        .map_err(|e| CommandError::Input(format!("the edit set's declared changes: {e}")))?;
    match declared {
        None => Ok(None),
        Some(d) => {
            let id = store.publish_declared(&d.to_bytes()).map_err(|e| store_error(store, &e))?;
            Ok(Some((id, d)))
        }
    }
}

/// An `ApplyError` of `build` (WP-076): every one is an input error; a set
/// reduce would not have made is not turned into a `refused` result.
fn apply_error(e: ApplyError) -> CommandError {
    let path = |p: &[u8]| String::from_utf8_lossy(p).into_owned();
    CommandError::Input(match e {
        ApplyError::StaleFile(p) => {
            format!("{}: stale file: not the file the edit set names", path(&p))
        }
        ApplyError::TooLarge(p) => format!("{}: the post-image is too large", path(&p)),
        ApplyError::NotAccepted => "the edit set is refused".to_owned(),
        ApplyError::Invalid(why) => format!("the edit set cannot be applied: {why}"),
        ApplyError::Io(p, why) => format!("{}: {why}", path(&p)),
    })
}

/// What one pass over the round's map shards says of the selected
/// observers (WP-076): by selected position, whether the shard is `ok`
/// and whether it read an overlay file (§8.2, by identity); the owned
/// paths some `ok` shard read, sorted; the main files of the others; and
/// the identity of every file found, for the report.
#[derive(Debug, Default)]
struct Pass {
    ok: Vec<bool>,
    read_overlay: Vec<bool>,
    read_by_some: Vec<Vec<u8>>,
    unparsed_mains: Vec<Vec<u8>>,
    identities: BTreeMap<Vec<u8>, FileId>,
}

/// The observer's map shard of the round, if it is one: present, decoded,
/// of this observer, phase and round (`verify_cmd::read_map_shard`).
fn map_shard(
    store: &Store,
    plan_id: &Digest,
    round: u64,
    observer: &Digest,
) -> Result<Option<Shard>, CommandError> {
    let read =
        verify_cmd::read_map_shard(store, plan_id, round, observer).map_err(command_error)?;
    Ok(match read {
        Some(verify_cmd::MapRead::Shard(s, _)) => Some(*s),
        _ => None,
    })
}

/// The identity of the file at `path` (device, inode; links followed),
/// each distinct path looked up once a run (WP-076 fix round, B2).
#[derive(Default)]
pub(crate) struct Identities(HashMap<Vec<u8>, Option<FileId>>);

impl Identities {
    pub(crate) fn of(&mut self, path: &[u8]) -> Option<FileId> {
        if let Some(id) = self.0.get(path) {
            return *id;
        }
        let id =
            std::fs::metadata(std::ffi::OsStr::from_bytes(path)).ok().map(|m| (m.dev(), m.ino()));
        self.0.insert(path.to_vec(), id);
        id
    }

    /// Each of `paths` that has an identity, with it.
    pub(crate) fn of_each<'a>(
        &mut self,
        paths: impl Iterator<Item = &'a Vec<u8>>,
    ) -> impl Iterator<Item = (Vec<u8>, FileId)> {
        paths.filter_map(|p| Some((p.clone(), self.of(p)?)))
    }

    /// Every identity found, by path.
    pub(crate) fn found(self) -> BTreeMap<Vec<u8>, FileId> {
        self.0.into_iter().filter_map(|(p, id)| Some((p, id?))).collect()
    }
}

/// §8.2 and WP-076 decision 2: every selected observer has a map shard
/// of the round, `ok` or not; one with none, or with bytes that are not
/// its shard, did not finish the map phase and is not an unparsed
/// observer (`--allow-unparsed` accepts those, not these): the error of
/// `store::map_shard_of_round`, which `reduce` gives too (WP-157).
fn map_pass(input: &CheckInput<'_>, overlay: &Overlay) -> Result<Pass, CommandError> {
    let mut pass = Pass::default();
    let mut read = BTreeSet::new();
    let mut ids = Identities::default();
    // An overlay file with no identity now could be read under any
    // spelling: every `ok` observer then gets a job.
    let mut overlaid = BTreeSet::new();
    let mut all_read = false;
    for f in &overlay.files {
        match ids.of(&f.path) {
            Some(id) => {
                overlaid.insert(id);
            }
            None => all_read = true,
        }
    }
    for &i in input.selected {
        let o = &input.plan.observers[i];
        let shard = map_shard_of_round(input.store, &input.plan_id, input.round, o)?;
        let ok = shard.outcome.status == Status::Ok;
        let inputs = if ok { shard.inputs.as_deref().unwrap_or(&[]) } else { &[] };
        pass.ok.push(ok);
        // By path, or else by identity; an input that cannot be looked up
        // gets a job, which reads it itself (WP-076 decision 2).
        pass.read_overlay.push(
            ok && (all_read
                || inputs.iter().any(|f| {
                    overlay.find(&f.path).is_some()
                        || ids.of(&f.path).is_none_or(|id| overlaid.contains(&id))
                })),
        );
        if !ok {
            pass.unparsed_mains.push(o.main.path.clone());
        }
        for f in inputs {
            if input.transform.ownership.is_owned(&f.path) {
                read.insert(f.path.clone());
            }
        }
    }
    pass.read_by_some = read.into_iter().collect();
    pass.identities = ids.found();
    Ok(pass)
}

/// §8.2: an observer whose map shard is `ok` gets a verify job when the
/// declared rules are not empty; with no rules, only one that read an
/// overlay file. The others are `unchanged`, which the report decides.
pub fn gets_job(ok: bool, has_rules: bool, read_overlay: bool) -> bool {
    ok && (has_rules || read_overlay)
}

/// Plan observer `i`, which had a verify job, into the report: its shard of
/// this run, and its map shard as the store has it now, read again after
/// the phase. A verdict is believed only against the one whose content id
/// it names as its `pre` (verify.md §9.3, WP-114); the shard of that one
/// read goes with it, and the report decides Rule U from it (verify.md
/// §5.5, edits.md §8.2). With the run's diagnostic `sidecars`, a
/// `not_parsed` observer's first error point is recorded for the
/// `not_parsed at residue` line (edits.md §10.5).
fn add_jobbed(
    input: &CheckInput<'_>,
    report: &mut Report,
    ownership_fold: &mut OwnershipFolder<'_>,
    i: usize,
    last: &HashMap<Digest, Option<Digest>>,
    sidecars: Option<&verify_cmd::Sidecars<'_>>,
) -> Result<(), CommandError> {
    let store = input.store;
    let (o, position) = (&input.plan.observers[i], i as u64);
    let shard = verify_cmd::this_runs_shard(store, &input.plan_id, input.round, o, last)
        .map_err(command_error)?;
    let (map, pre) = verify_cmd::map_status_and_shard(
        store,
        &input.plan_id,
        input.round,
        &o.id,
        Some(&mut *report),
    )
    .map_err(command_error)?;
    ownership_fold
        .add_observer_with_pre(
            report,
            position,
            &o.id,
            &o.main.path,
            shard.as_ref(),
            map,
            pre.as_deref(),
        )
        .map_err(|e| CommandError::Input(format!("check: {e}")))?;
    if let (Some(sidecars), Some(shard)) = (sidecars, &shard)
        && let Some(diagnostics) = sidecars.read(last, &o.id, shard)
    {
        report.record_first_error_point(position, shard, &diagnostics);
    }
    report.directory_at(position, &o.command.directory);
    Ok(())
}

/// The verify phase over the overlay and its report (§8.2, §8.3); `None`
/// when it was interrupted.
fn verify(
    input: &CheckInput<'_>,
    overlay: (Digest, &Overlay),
    declared: (Digest, &Declared),
    pass: &Pass,
    record: &mut Record,
    err: &mut dyn Write,
) -> Result<Option<Report>, CommandError> {
    let store = input.store;
    let clock = Clock::start(StepName::Verify);
    let has_rules = !declared.1.rules().rules().is_empty();
    let jobbed: Vec<bool> = (0..input.selected.len())
        .map(|k| gets_job(pass.ok[k], has_rules, pass.read_overlay[k]))
        .collect();
    let chosen: Vec<usize> =
        input.selected.iter().zip(&jobbed).filter(|(_, j)| **j).map(|(&i, _)| i).collect();
    let mut worker = input.worker.clone();
    worker.args.extend(verify_cmd::worker_options(input.findings, input.locate));
    verify_cmd::push_declared_world(&mut worker.args, input.plan);
    if input.transform.kind == TransformKind::Rename {
        worker.args.push("--rename-request".into());
    }
    let diagnostics = verify_cmd::diagnostic_dir(
        store,
        &mut worker.args,
        input.transform.kind == TransformKind::Rename,
    );
    let extra = JobExtra {
        transform: None,
        post: Some(Post {
            pre: input.round,
            declared: declared.0,
            image: PostImage::Overlay(overlay.0),
        }),
        files: None,
        base_image: None,
    };
    slip_exec::progress::begin("judgment", chosen.len(), "readers");
    let run = pool::run_with(
        store,
        &input.plan_id,
        &observers_at(input.plan, &chosen),
        Phase::Verify,
        input.round,
        &extra,
        &worker,
        input.pool,
        input.tokens,
        &ProcSampler,
    );
    let summary = match run {
        Ok(s) => s,
        Err(e) => {
            record.steps.push(clock.end(None));
            return match pool_error(store, e, "verify") {
                CommandError::Interrupted => Ok(None),
                e => Err(e),
            };
        }
    };
    let header = Header {
        plan: input.plan_id,
        round: input.round,
        declared: declared.0,
        rules: declared.1.rules_id(),
        image: Vec::new(),
        limit: input.findings,
        locate: input.locate,
        plan_observers: input.plan.observers.len() as u64,
        run: args::os_bytes(summary.run_path.as_os_str()).into_owned(),
    };
    let mut report = Report::new(header, declared.1);
    report.set_pattern_premise(input.plan.closed_world, false, false);
    // WP-948: one rename request, with nothing exempted.
    report.set_fresh_name_premise(is_fresh_name_run(input.transform, declared.1));
    crate::skipped_includes::tell_left_out(&mut report, input.plan);
    report.overlay(overlay.0, overlay.1);
    report.pre_round(input.round);
    report.identities(pass.identities.clone());
    fold_verify_observers(input, pass, &jobbed, &summary.run, diagnostics.as_deref(), &mut report)?;
    record.steps.push(clock.end(run_id(&summary.run_path)));
    let _ = err.write_all(report.error_lines().as_bytes());
    if let Some(path) = input.report {
        verify_cmd::write_report(path, &report.to_json()).map_err(command_error)?;
    }
    Ok(Some(report))
}

fn fold_verify_observers(
    input: &CheckInput<'_>,
    pass: &Pass,
    jobbed: &[bool],
    run: &slip_model::RunRecord,
    diagnostics: Option<&Path>,
    report: &mut Report,
) -> Result<(), CommandError> {
    let store = input.store;
    let last = verify_cmd::last_shards(run);
    let sidecars = diagnostics.map(|dir| verify_cmd::Sidecars::new(dir, input.plan_id, run));
    let mut ownership_fold = OwnershipFolder::new(store);
    slip_exec::progress::begin("judgment, read", input.selected.len(), "readers");
    let read = slip_exec::progress::counter();
    for (k, &i) in input.selected.iter().enumerate() {
        read.add();
        if !pass.ok[k] {
            // Unparsed: counted by the result, no state in the report.
            continue;
        }
        let (o, position) = (&input.plan.observers[i], i as u64);
        if jobbed[k] {
            add_jobbed(input, report, &mut ownership_fold, i, &last, sidecars.as_ref())?;
        } else {
            match map_shard(store, &input.plan_id, input.round, &o.id)? {
                Some(map) => report.add_unchanged_at(position, &o.id, &o.main.path, &map),
                None => report.add_at(position, &o.id, &o.main.path, None, None),
            }
        }
    }
    let peak = ownership_fold
        .finish(report, input.findings as usize, &|pos| {
            input.plan.observers.get(pos as usize).map_or_else(Vec::new, |o| o.main.path.clone())
        })
        .map_err(|e| CommandError::Input(format!("check: {e}")))?;
    if report.has_rules() {
        report.set_ownership_counters(peak.counters());
    }
    Ok(())
}

/// Guard G1 (`spec/edits.md` §4.2; WP-174 I0), at the start of [`check`]:
/// every path to apply's build passes there (`check`, and `rename` after
/// `reduce_round`; `apply` writes only an overlay `check` built). A set
/// reduced from shards is already refused by G1 (`reduce_round`); one given
/// whole that G1 would refuse is an input error here, before apply builds
/// anything.
fn guard_g1(input: &CheckInput<'_>) -> Result<(), CommandError> {
    match super::guard::refuses_set(input.plan, input.set) {
        Some(why) => {
            Err(CommandError::Input(format!("plan {} round {}: {why}", input.plan_id, input.round)))
        }
        None => Ok(()),
    }
}

/// The effective declaration published to workers, including the origin
/// of changed keys. Even a caller-supplied subset is bound to the set.
fn check_declaration(input: &CheckInput<'_>) -> Result<Option<(Digest, Declared)>, CommandError> {
    let store = input.store;
    let set = input.set;
    Ok(match (&input.declared, set.state) {
        (_, SetState::Refused) => None,
        // A supplied list may narrow the edit set. It must never turn
        // its remaining site declarations into whole-entity exemptions.
        (Some((_, d)), _) if !d.changed().is_empty() && !d.site_scoped() => {
            let scoped = d.clone().at_edit_sites();
            let id =
                store.publish_declared(&scoped.to_bytes()).map_err(|e| store_error(store, &e))?;
            Some((id, scoped))
        }
        (Some(d), _) => Some(d.clone()),
        (None, _) => derived_declared(store, set, input.transform)?,
    })
}

/// The result `check` stores (`spec/edits.md` §8.5): the request's ids
/// and options, and what conclude decided over the run.
fn stored_result(
    input: &CheckInput<'_>,
    declared: Option<&(Digest, Declared)>,
    overlay: Option<Digest>,
    c: Concluded,
    residue: Vec<Residue>,
) -> TransformResult {
    TransformResult {
        scheme: SCHEME,
        plan: input.plan_id,
        round: input.round,
        transform: input.transform_id,
        edits: input.set_id,
        declared: declared.map(|d| d.0),
        overlay,
        state: c.state,
        partial: input.partial,
        allow_unparsed: input.options.allow_unparsed,
        verdict: c.verdict,
        tally: c.tally,
        agreement: c.agreement,
        unused: c.unused,
        spellings: c.spellings,
        residue,
        exempt: declared.map(|d| d.1.changed().to_vec()).unwrap_or_default(),
        tokens: c.tokens,
        unwitnessed_patterns: c.unwitnessed_patterns,
        run_reasons: c.run_reasons,
        limits: c.limits,
    }
}

/// Steps apply, verify, scan and conclude (§8.1) over an edit set of the
/// round; publishes the overlay, its blobs, the declared changes when
/// derived, and the result, and prints from the `overlay` line to the
/// `state` line of §10.5. A refused set runs none of apply, verify and
/// scan (§8.1). An interruption (`spec/exec.md` §7) skips verify and scan:
/// the result is concluded without a report, `incomplete` (§10.6).
/// The residue scan of a rename (`spec/edits.md` §8.4), then, WP-294,
/// residue `not_instantiated` for the declared tokens no observer
/// instantiates and no verified observer vouches (the run's cover check),
/// at the pre-image site of each edit they landed from.
fn scan(
    input: &CheckInput<'_>,
    pass: &Pass,
    d: &Declared,
    report: Option<&Report>,
) -> Result<Vec<Residue>, CommandError> {
    let set = input.set;
    let mains: &[Vec<u8>] = if input.options.allow_unparsed { &pass.unparsed_mains } else { &[] };
    let ext = extensions(input.options.residue_ext.as_deref());
    let (mut found, mut names) = (Vec::new(), BTreeSet::new());
    for (i, line) in input.transform.lines().iter().enumerate() {
        // Two renames of a batch may have one old last name: its places are
        // looked for once.
        let name = line.rename.as_ref().and_then(|r| r.target.last().cloned());
        if !names.insert(name) {
            continue;
        }
        let mut of_line = commands::with_threads(input.tokens, |threads| {
            residue(line, set, &pass.read_by_some, mains, &ext, threads)
        })
        .map_err(|e| CommandError::Input(format!("residue: {e}")))?;
        if let Some(places) = input.places.and_then(|p| p.get(i)) {
            places.classify(&mut of_line);
        }
        found.extend(of_line);
    }
    if names.len() > 1 {
        found.sort_by(|a, b| (&a.file, a.lo).cmp(&(&b.file, b.lo)));
        found.dedup_by(|a, b| a.file == b.file && a.lo == b.lo);
    }
    let Some(r) = report else {
        return Ok(found);
    };
    let tokens: Vec<u64> = r.not_instantiated_tokens().into_iter().map(|(t, _)| t).collect();
    let more = not_instantiated(set, d.tokens(), &tokens)
        .map_err(|e| CommandError::Input(format!("residue: {e}")))?;
    if !more.is_empty() {
        found.extend(more);
        found.sort_by(|a, b| (&a.file, a.lo).cmp(&(&b.file, b.lo)));
        found.dedup_by(|a, b| a.file == b.file && a.lo == b.lo);
    }
    Ok(found)
}

pub fn check(
    input: &CheckInput<'_>,
    record: &mut Record,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Checked, CommandError> {
    let store = input.store;
    let set = input.set;
    guard_g1(input)?;
    let declared = check_declaration(input)?;
    record.declared = declared.as_ref().map(|d| d.0);

    let mut overlay: Option<(Digest, Overlay)> = None;
    let mut report = None;
    let mut found = Vec::new();
    let mut scanned = false;
    if let Some((declared_id, d)) = &declared {
        let clock = Clock::start(StepName::Apply);
        let blobs = StoreBlobs(store);
        let built = slip_apply::build_into(set, input.set_id, &DiskFiles, &mut |_, bytes| {
            blobs.put(bytes).map(|_| ())
        })
        .map_err(apply_error)?;
        let id = store
            .publish_object(Object::Overlay, &built.to_bytes())
            .map_err(|e| store_error(store, &e))?;
        record.overlay = Some(id);
        record.steps.push(clock.end(None));
        let _ = writeln!(
            out,
            "overlay {id}: files {}, spellings {}",
            built.files.len(),
            built.spellings.len()
        );
        let _ = out.flush();
        let pass = map_pass(input, &built)?;
        if !interrupted() {
            report = verify(input, (id, &built), (*declared_id, d), &pass, record, err)?;
        }
        if report.is_some() && input.transform.kind == TransformKind::Rename && !interrupted() {
            let clock = Clock::start(StepName::Scan);
            found = scan(input, &pass, d, report.as_ref())?;
            record.steps.push(clock.end(None));
            scanned = true;
        }
        overlay = Some((id, built));
    }

    let clock = Clock::start(StepName::Conclude);
    let facts = Facts {
        set,
        selected: input.selected.len() as u64,
        report: report.as_ref(),
        allow_unparsed: input.options.allow_unparsed,
        // Whether the scan ran is a value (WP-076 fix round, B1): a rename
        // whose scan did not run concludes as a run cut short.
        scan: match (input.transform.kind, scanned) {
            (TransformKind::Rename, true) => Scan::Done(&found),
            (TransformKind::Rename, false) => Scan::NotRun,
            _ => Scan::NotApplicable,
        },
    };
    let c = conclude(&facts, overlay.as_ref().map(|o| &o.1));
    let result = stored_result(input, declared.as_ref(), overlay.as_ref().map(|o| o.0), c, found);
    let result_id = store
        .publish_object(Object::Result, &result.to_bytes())
        .map_err(|e| store_error(store, &e))?;
    record.result = Some(result_id);
    record.steps.push(clock.end(None));
    result_summary(result_id, &result, report.as_ref(), scanned, out);
    let _ = out.flush();
    Ok(Checked {
        result_id,
        result,
        declared: declared.map(|d| d.1),
        overlay: overlay.map(|o| o.1),
        report,
        scanned,
    })
}

/// The exit status of `rename` and `check` (§10.5) for a result of
/// `set`: `wrote` says whether what `--write` or `--patch` asked was done
/// (`true` when nothing was asked). A `verified_by_outcome` result is 0
/// as a `verified` one is, unless it has a reason a
/// `verified_with_residue` has (WP-284).
pub fn status_of(result: &TransformResult, set: &EditSet, wrote: bool) -> u8 {
    status_with(result, set, wrote, false)
}

/// [`status_of`]; `listed`: the residue is all text that no build compiles,
/// in a run over every build there is (`spec/edits.md` §8.4, WP-947), and is
/// no reason for another status.
pub(crate) fn status_with(
    result: &TransformResult,
    set: &EditSet,
    wrote: bool,
    listed: bool,
) -> u8 {
    let reason = || {
        (!listed && result.residue.iter().any(|r| !r.is_label()))
            || !result.unwitnessed_patterns.is_empty()
            || set.has_refusals()
            || result.tally.failed_runs != 0
            || result.tally.error_reports != 0
    };
    match result.state {
        State::Incomplete => status::INCOMPLETE,
        State::Verified if wrote => status::OK,
        // Only labels (WP-294): a token `not_instantiated` exits as a mention.
        State::VerifiedWithResidue | State::VerifiedByOutcome if wrote && !reason() => status::OK,
        State::Verified
        | State::VerifiedWithResidue
        | State::VerifiedByOutcome
        | State::NotVerified
        | State::Refused => status::FINDINGS,
    }
}

/// `--edits <id or file>` or `--declared <id or file>` (§10): an id
/// prefix of 4 to 64 hexadecimal digits, which must match exactly one
/// file of its kind in the store, or else a file, which is read, checked
/// and published.
/// Reads a file given for an object, checks and publishes it.
type FromFile<'a, T> = dyn Fn(&[u8]) -> Result<(Digest, T), String> + 'a;

fn id_or_file<T>(
    store: &Store,
    x: &OsString,
    what: &str,
    find: &dyn Fn(&str) -> Result<Vec<Digest>, CommandError>,
    by_id: &dyn Fn(&Digest) -> Result<T, CommandError>,
    by_file: &FromFile<'_, T>,
) -> Result<(Digest, T), CommandError> {
    if let Some(prefix) = x
        .to_str()
        .filter(|t| (4..=64).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        let prefix = prefix.to_ascii_lowercase();
        let ids = find(&prefix)?;
        return match ids.as_slice() {
            [id] => Ok((*id, by_id(id)?)),
            [] => Err(CommandError::Input(format!(
                "{what} {prefix}: none in the store {} has an id starting with it",
                store.root().display()
            ))),
            several => Err(CommandError::Input(format!(
                "{what} {prefix}: {} have an id starting with it",
                several.len()
            ))),
        };
    }
    let path = PathBuf::from(x);
    let bytes = std::fs::read(&path)
        .map_err(|e| CommandError::Input(format!("{}: {e}", path.display())))?;
    by_file(&bytes).map_err(|e| CommandError::Input(format!("{}: {e}", path.display())))
}

fn load_edits(store: &Store, x: &OsString) -> Result<(Digest, EditSet), CommandError> {
    id_or_file(
        store,
        x,
        "edit set",
        &|p| store.find_object(Object::EditSet, p).map_err(|e| store_error(store, &e)),
        &|id| read_checked(store, Object::EditSet, id, "the edit set", EditSet::from_bytes),
        &|bytes| {
            let set = EditSet::from_bytes(bytes).map_err(|e| e.to_string())?;
            let id = store.publish_object(Object::EditSet, bytes).map_err(|e| e.to_string())?;
            Ok((id, set))
        },
    )
}

/// WP-076 fix round, should-fix 3: every key a given `--declared` exempts
/// from comparison (its `changed`, `created` and `removed`) must be one
/// the set derives (`slip_reduce::declared`) in the same list: a given
/// declaration may narrow what the set exempts, never widen it. Its
/// rules, its `kept` and its `files` are not checked: the agreement check
/// and the ownership are what a caller may give that the set cannot say.
pub fn given_within(
    given: &Declared,
    set: &EditSet,
    transform: &Transform,
) -> Result<(), CommandError> {
    let derived = slip_reduce::declared(set, &transform.ownership)
        .map_err(|e| CommandError::Input(format!("the edit set's declared changes: {e}")))?
        .unwrap_or_else(Declared::none);
    let lists: [(&str, &[Digest], &[Digest]); 3] = [
        ("changed", given.changed(), derived.changed()),
        ("created", given.created(), derived.created()),
        ("removed", given.removed(), derived.removed()),
    ];
    for (name, given, derived) in lists {
        if let Some(key) = given.iter().find(|k| derived.binary_search(k).is_err()) {
            return Err(CommandError::Input(format!(
                "--declared: `{name}` exempts key {key}, which the edit set does not derive \
                 (a given declaration may exempt only what the set's own does)"
            )));
        }
    }
    Ok(())
}

fn load_declared(store: &Store, x: &OsString) -> Result<(Digest, Declared), CommandError> {
    let decode = |bytes: &[u8]| -> Result<Declared, String> {
        let d = Declared::from_bytes(bytes).map_err(|e| e.to_string())?;
        // As `verify --declared` (`spec/verify.md` §2.1).
        if let Some((index, why)) = d.rules().refused() {
            return Err(format!("rule {index}: {why}"));
        }
        // The run's files, as a request's ownership (`spec/edits.md`
        // §2.1, WP-151): before the file is published.
        if let Some(files) = d.files() {
            commands::entries_on_disk(files)?;
        }
        Ok(d)
    };
    id_or_file(
        store,
        x,
        "declared changes",
        &|p| store.find_declared(p).map_err(|e| store_error(store, &e)),
        &|id| {
            let path = store.declared_path(id);
            let bytes =
                store.read_declared(id).map_err(|e| store_error(store, &e))?.ok_or_else(|| {
                    CommandError::Input(format!("{}: not in the store", path.display()))
                })?;
            let d = decode(&bytes)
                .map_err(|e| CommandError::Input(format!("{}: {e}", path.display())))?;
            // Declared changes stored under another's id (`spec/exec.md`
            // §2.1 "Which reads are checked").
            if slip_model::formats::content_id(&bytes).ok() != Some(*id) {
                return Err(CommandError::Input(format!(
                    "{}: the file's content id is not its name",
                    path.display()
                )));
            }
            Ok(d)
        },
        &|bytes| {
            let d = decode(bytes)?;
            let id = store.publish_declared(bytes).map_err(|e| e.to_string())?;
            Ok((id, d))
        },
    )
}

/// What [`prepare`] gives.
struct Prepared {
    set_id: Digest,
    set: EditSet,
    declared: Option<(Digest, Declared)>,
    worker: WorkerCommand,
}

/// `check`'s inputs after the round's request (decision 1: an error here
/// still publishes the record): the selection, the edit set and its
/// plan, round and transform, the declared changes, the worker command.
fn prepare(
    a: &CheckArgs,
    store: &Store,
    (plan, plan_id): (&Plan, Digest),
    selected: &[usize],
    (transform_id, transform): (Digest, &Transform),
    err: &mut dyn Write,
) -> commands::Result<Prepared> {
    if (!a.run.only.is_empty() || a.run.limit.is_some()) && selection(plan, &a.run, err) != selected
    {
        return Err(commands::Failure::Input(format!(
            "plan {plan_id} round {}: `--only` and `--limit` select other observers than the \
             round's map phase did",
            a.round
        )));
    }
    let (set_id, set) = load_edits(store, &a.edits).map_err(failure)?;
    let mismatch = [
        ("plan", set.plan != plan_id),
        ("round", set.round != a.round),
        ("transform", set.transform != transform_id),
    ]
    .into_iter()
    .find(|(_, differs)| *differs);
    if let Some((field, _)) = mismatch {
        return Err(commands::Failure::Input(format!(
            "edit set {set_id}: its {field} is not the round's (plan {plan_id}, round {}, \
             transform {transform_id})",
            a.round
        )));
    }
    if set.state == SetState::Refused {
        // WP-157: a refused set is concluded with no apply step, so the
        // map pass of `check` (`map_pass`) never reads the round; the
        // round is refused here instead, with the same error, rather than
        // concluded with its missing observers taken for unparsed ones.
        map_phase_finished(store, plan_id, plan, a.round, selected, 1).map_err(failure)?;
    }
    let declared = match (&a.declared, set.state) {
        (Some(x), SetState::Accepted) => {
            let given = load_declared(store, x).map_err(failure)?;
            given_within(&given.1, &set, transform).map_err(failure)?;
            Some(given)
        }
        (_, SetState::Accepted) => derived_declared(store, &set, transform).map_err(failure)?,
        (_, SetState::Refused) => None,
    };
    let worker = commands::worker_command(&a.run)?;
    Ok(Prepared { set_id, set, declared, worker })
}

/// `slip check` (§10.2, §10.5).
pub(crate) fn main(
    a: &CheckArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> commands::Result<u8> {
    let store = open_store(&a.run.store, Access::Exclusive)?;
    let published = install_signals(&store, super::apply::remove_patch_tmp);
    let mut record = Record::new();
    let (plan, plan_id) = commands::load_plan_for_kiln(&store, &a.plan)?;
    let selected = selected_of_round(&store, plan_id, &plan, a.round).map_err(failure)?;
    if let Some(map_bytes) = store
        .latest_run_of_round(&plan_id, Phase::Map, a.round)
        .map_err(|e| commands::store_failure(store.root(), &e))?
        && let Ok(map_run) = slip_model::RunRecord::from_bytes(&map_bytes)
    {
        commands::check_kiln_version(
            &format!("plan {plan_id} round {}'s map run", a.round),
            &map_run.run.tool_kiln,
        )?;
    }
    let shards = StoreShards::new(&store, plan_id, &plan, a.round, &selected);
    let (transform_id, transform) =
        request_of_round(&store, plan_id, a.round, &shards).map_err(failure)?;
    // From here the round and its transform are known: an error publishes
    // the record too, with no step (WP-076 decision 1).
    let prepared = prepare(a, &store, (&plan, plan_id), &selected, (transform_id, &transform), err);
    let Prepared { set_id, set, declared, worker } = match prepared {
        Ok(p) => p,
        Err(e) => {
            let _ = record.publish(&store, plan_id, a.round, transform_id);
            drop(published);
            return Err(e);
        }
    };

    let _ = writeln!(out, "transform {transform_id}");
    let _ = writeln!(out, "round {}", a.round);
    edit_set_summary(
        set_id,
        &set,
        declared.as_ref().map(|(id, d)| (*id, d)),
        transform.indivisible,
        out,
    );
    let tokens = commands::token_pool(a.run.jobs);
    let options = commands::pool_options(&a.run, tokens.jobs(), err);
    record.edits = Some(set_id);
    let input = CheckInput {
        store: &store,
        plan_id,
        plan: &plan,
        round: a.round,
        selected: &selected,
        partial: selected.len() < plan.observers.len(),
        transform_id,
        transform: &transform,
        set_id,
        set: &set,
        declared,
        options: &a.options,
        places: None,
        report: a.report.as_deref(),
        findings: a.findings,
        locate: a.locate,
        pool: &options,
        worker: &worker,
        tokens: &tokens,
    };
    let checked = check(&input, &mut record, out, err);
    let published_record = record.publish(&store, plan_id, a.round, transform_id);
    // §8.6: the candidate changes no state and not the status.
    if let (Ok(c), Some(file)) = (&checked, &a.candidate_patch)
        && !interrupted()
    {
        let relative_to = a.options.relative_to.as_deref();
        super::apply::write_candidate(&store, c.result_id, file, relative_to, out, err);
    }
    drop(published);
    let checked = checked.map_err(failure)?;
    published_record.map_err(failure)?;
    if interrupted() {
        return Err(commands::Failure::Interrupted);
    }
    details(
        &Details {
            store: &store,
            plan: &plan,
            set: &set,
            set_record: &store.object_path(Object::EditSet, &set_id),
            declared: checked.declared.as_ref(),
            result: &checked.result,
            result_record: &store.object_path(Object::Result, &checked.result_id),
            overlay: checked.overlay.as_ref(),
            report: checked.report.as_ref(),
            report_file: a.report.as_deref(),
            relative_to: None,
            listed: false,
            scanned: checked.scanned,
        },
        out,
    );
    Ok(status_of(&checked.result, &set, true))
}

/// The premise of the fresh-name rule (`spec/landed/verify/WP-948.md`): the
/// run is one rename request, of an entity, an overload set or a namespace, and
/// exempts no key and no token.
///
/// Of a batch of renames (WP-1005) only that no key is exempted: the worker
/// says the rest of each rename in each reader. It does so where the rules
/// have several new names; with one, the premise is that of one rename.
fn is_fresh_name_run(transform: &Transform, declared: &Declared) -> bool {
    let several = !transform.batch.is_empty()
        && slip_model::fresh_name::one_new_name(declared.rules(), true).is_none();
    if several { declared.changed().is_empty() } else { one_rename(transform.kind, declared) }
}

/// [`is_fresh_name_run`] of one rename.
fn one_rename(kind: TransformKind, declared: &Declared) -> bool {
    kind == TransformKind::Rename
        && slip_model::fresh_name::one_new_name(declared.rules(), true).is_some()
        && declared.changed().is_empty()
        && declared.tokens().is_empty()
}

#[cfg(test)]
mod fresh_name_tests {
    use slip_model::keys::{KeyKind, Name, Parent, Rule};

    use super::*;

    /// A function of scope `scope`, from `was` to `now`; `disc` tells the
    /// overloads apart.
    fn rule(scope: Parent, was: &str, now: &str, disc: u8) -> Rule {
        Rule {
            parent: scope,
            kind: KeyKind::Function,
            name: Name::Identifier(now.into()),
            disc: Some(Digest([disc; 32])),
            to_parent: scope,
            to_name: Name::Identifier(was.into()),
        }
    }

    fn declared(rules: Vec<Rule>, changed: Vec<Digest>) -> Declared {
        let rules = slip_model::keys::RuleTable::new(rules).unwrap().rules().to_vec();
        Declared::new(rules, changed, Vec::new(), Vec::new()).unwrap()
    }

    #[test]
    fn wp948_the_premise_is_one_rename_and_nothing_exempted() {
        let (n, m) = (Parent::Unit(Digest([7; 32])), Parent::Unit(Digest([8; 32])));
        let f = |disc| rule(n, "a", "b", disc);
        let one = declared(vec![f(1)], Vec::new());
        assert!(one_rename(TransformKind::Rename, &one));
        // A script with the same row.
        assert!(!one_rename(TransformKind::Script, &one));
        assert!(!one_rename(TransformKind::Rename, &declared(vec![f(1)], vec![Digest([1; 32])])));
        assert!(!one_rename(TransformKind::Rename, &declared(vec![], Vec::new())));
        // An overload set is one request.
        assert!(one_rename(TransformKind::Rename, &declared(vec![f(1), f(2), f(3)], Vec::new())));
        // Another old name, another new name, another scope.
        for other in [rule(n, "c", "b", 2), rule(n, "a", "c", 2), rule(m, "a", "b", 2)] {
            let two = declared(vec![f(1), other], Vec::new());
            assert!(!one_rename(TransformKind::Rename, &two));
        }
    }

    /// WP-998: a migration of the same scope has a rule like the one of a
    /// namespace's rename. Only the request tells them apart.
    #[test]
    fn wp998_the_rule_of_a_namespace_counts_in_a_rename_request() {
        let n = Parent::Unit(Digest([7; 32]));
        let space = Rule { kind: KeyKind::Namespace, disc: None, ..rule(n, "a", "b", 1) };
        let one = declared(vec![space.clone()], Vec::new());
        assert!(one_rename(TransformKind::Rename, &one));
        assert!(!one_rename(TransformKind::Script, &one));
        // Beside another rule it is not that of a rename.
        let two = declared(vec![space, rule(n, "a", "b", 1)], Vec::new());
        assert!(!one_rename(TransformKind::Rename, &two));
    }
}
