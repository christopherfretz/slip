//! `slip migrate survey` (`docs/design/09-namespace-migration.md` §3.1, §11.1,
//! `spec/migrate.md` §10, work package WP-192).
//!
//! Runs round 0 alone: parses the selected observers, extracts raw facts
//! (`1..=6`, `16..=29`, `32`, `33`) into content-addressed `FactBlob`s in shard section 40,
//! folds to `<store>/basis.0`, writes the WP-166 census record
//! `<store>/census.json`, and prints the 12-section survey report in text or
//! `--format json`.
//!
//! Because raw facts are pure functions of one translation unit and the rule
//! (never of the stay set or policy), a second `slip migrate survey` on the
//! same store with a changed `--policy` reuses round-0 shards when all inputs
//! and negative inputs are unchanged on disk.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use slip_exec::pool::{self, JobExtra, PoolError};
use slip_exec::process::ProcSampler;
use slip_exec::signals;
use slip_exec::store::{Access, Store};
use slip_model::migrate::{MigrateRule, Policy};
use slip_model::transform::{FileClass, Ownership};
use slip_model::{Digest, Observer, Phase, Plan, RunRecord};
use slip_reduce::fold::{BlobStore, Derived, FileSource, FoldOptions, Wraps, fold};
use slip_reduce::survey::{SurveyCollector, SurveyHandle, build_report, collect_census};

use crate::args::{MigrateSurveyArgs, PlanSource, SurveyFormat};
use crate::commands::{self, Failure, Result};
use crate::skipped_includes::closed_world_holds;
use crate::status;
use crate::survey_key::{self, Key, KeyedShards, MapGateError, Memo, Stale};

/// Entry point for `slip migrate survey`.
pub(crate) fn main(a: &MigrateSurveyArgs, out: &mut dyn Write, err: &mut dyn Write) -> Result<u8> {
    let from_str =
        a.from.to_str().ok_or_else(|| Failure::Usage("`--from` must be valid UTF-8".to_owned()))?;
    let to_str =
        a.to.to_str().ok_or_else(|| Failure::Usage("`--to` must be valid UTF-8".to_owned()))?;
    let rule = MigrateRule::parse(from_str, to_str)
        .map_err(|e| Failure::Usage(format!("migrate survey: {e}")))?;

    // Check `--policy` before opening the store or running any parse (`09` §3.1:
    // unknown entry exits 3 with `slip: policy: <trimmed-line>: unknown entry`).
    let policy = match &a.policy {
        None => Policy::empty(),
        Some(path) => {
            let text = fs::read_to_string(path)
                .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
            Policy::parse(&text).map_err(|e| Failure::Input(e.to_string()))?
        }
    };

    let ownership = commands::ownership(&a.owned, &a.readonly, &a.rebuilt)?
        .ok_or_else(|| Failure::Usage("`migrate survey` needs `--owned`".to_owned()))?;

    let relative_to: Option<Vec<u8>> = match &a.relative_to {
        None => None,
        Some(p) => {
            let real = slip_spelling::real_path(p)
                .map_err(|e| Failure::Input(format!("{}: {}", p.display(), e.detail())))?;
            Some(real.as_os_str().as_bytes().to_vec())
        }
    };

    let store = commands::open_store(&a.run.store, Access::Exclusive)?;
    signals::install(Box::new(pool::cleanup_on_signal(&store)));

    // Build or load the plan quietly (stdout is reserved for the survey report).
    let (plan, plan_id) = match &a.source {
        PlanSource::Db(dbs) => {
            let mut sink = std::io::sink();
            let (plan, id, _) =
                commands::build_and_publish(dbs, false, a.run.jobs, &store, &mut sink)?;
            (plan, id)
        }
        PlanSource::Plan(x) => commands::load_plan_for_kiln(&store, x)?,
    };

    let selected_indices = selected_indices(&plan, &a.run, err);
    let selected: Vec<Observer> =
        selected_indices.iter().map(|&i| plan.observers[i].clone()).collect();

    let files_bytes = ownership.to_bytes();
    let files_id =
        store.publish_blob(&files_bytes).map_err(|e| commands::store_failure(store.root(), &e))?;

    let tool = commands::tool();
    // Design 254r2 §1.2 to §1.4 (class D): the key is in every shard, written by its
    // producer; the meta file of earlier rounds is never read, and is removed.
    remove_survey_meta(&store, &plan_id)?;
    let key = Key {
        plan: plan_id,
        rule: rule.clone(),
        files: files_id,
        cover_records: false,
        tool: survey_key::require_running_image("migrate survey")?,
    };
    let (expected, _) = round0_shards(&store, &key, &selected, &a.run, err)?;
    let shards = KeyedShards::new(&store, plan_id, &plan, &selected_indices, expected);

    // Collect WP-166 census record and write `<store>/census.json` even if
    // fold subsequently fails on observer errors.
    let census = collect_census(&shards, relative_to.as_deref())
        .map_err(|e| Failure::Input(format!("census: {e}")))?;
    let census_json = census
        .render_json(&plan_id, &tool.slip, &tool.kiln)
        .map_err(|e| Failure::Input(format!("census json: {e}")))?;
    write_store_file_atomic(&store, "census.json", census_json.as_bytes())?;

    // Fold raw facts (`1..=6`, `16..=28`, `32`, `33`) into `basis.0`.
    let handle = SurveyHandle::new();
    let mut fold_opts =
        FoldOptions::new(rule.clone(), ownership.clone(), Wraps::Wired, Derived::Unwired);
    fold_opts.unlisted_readonly = a.unlisted_readonly;
    fold_opts.closed_world = closed_world_holds(&plan, selected.len());
    fold_opts.policy = policy;
    fold_opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));

    let blob_store = StoreFactBlobs(&store);
    let file_source = DiskFileSource;
    let fold_out = fold(&shards, &blob_store, &file_source, &mut fold_opts)
        .map_err(|e| Failure::Input(e.to_string()))?;

    // Publish all basis part blobs and write `<store>/basis.0` atomically.
    for (id, bytes) in &fold_out.parts_bytes {
        if !store.blob_path(id).is_file() {
            let stored =
                store.publish_blob(bytes).map_err(|e| commands::store_failure(store.root(), &e))?;
            debug_assert_eq!(stored, *id);
        }
    }
    let basis_bytes = fold_out.basis.to_bytes();
    write_store_file_atomic(&store, "basis.0", &basis_bytes)?;

    let snap = handle.take().unwrap_or_default();
    let mut read_owned_files = snap.read_owned_files().clone();
    for path in census.observer_file_counts.keys() {
        read_owned_files.insert(path.clone());
    }
    let unread_owned_files = find_unread_owned_files(&ownership, &read_owned_files);

    let report =
        build_report(&fold_out, &snap, census, &unread_owned_files, relative_to.as_deref());

    match a.format {
        SurveyFormat::Text => {
            let text = report.render_text();
            let _ = out.write_all(text.as_bytes());
        }
        SurveyFormat::Json => {
            let json = report.render_json().map_err(|e| Failure::Input(format!("json: {e}")))?;
            let _ = out.write_all(json.as_bytes());
        }
    }
    Ok(status::OK)
}

/// The largest per-worker peak and the peak combined worker RSS estimate.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WorkerPeaks {
    pub(crate) max: u64,
    pub(crate) sum: u64,
}

impl WorkerPeaks {
    pub(crate) fn from_run(run: &RunRecord) -> Self {
        let max = run.jobs.iter().map(|job| job.peak_rss).max().unwrap_or(0);
        // A worker can reach its own peak between samples of the group.
        Self { max, sum: run.run.peak_rss_sum.max(max) }
    }
}

/// Outcome of a survey pool pass, carrying `lost_workers` so callers cannot
/// drop a worker loss silently.
#[must_use = "inspect SurveyMap::lost_workers so a lost worker cannot change a result silently"]
pub(crate) struct SurveyMap {
    pub(crate) expected: Vec<Option<Digest>>,
    pub(crate) peaks: WorkerPeaks,
    pub(crate) lost_workers: Vec<Digest>,
}

/// The content ids the read gate expects (design 254r2 §1.4): with every selected
/// observer's stored shard valid under rule R, the ids R accepted (no map); otherwise
/// the pool maps all selected observers and the ids are this run's own shards.
///
/// A lost worker here writes a failed round-0 shard, so downstream `fold`
/// refuses the run as `fold_error` (exit 1) before any plan or patch.
pub(crate) fn round0_shards(
    store: &Store,
    key: &Key,
    selected: &[Observer],
    run: &crate::args::RunArgs,
    err: &mut dyn Write,
) -> Result<(Vec<Option<Digest>>, WorkerPeaks)> {
    let mut memo = Memo::default();
    let mut expected = Vec::with_capacity(selected.len());
    let mut stale: Vec<(&Observer, Stale)> = Vec::new();
    for o in selected {
        match survey_key::valid(store, key, o, &mut memo) {
            Ok((_, id)) => expected.push(Some(id)),
            Err(why) => stale.push((o, why)),
        }
    }
    if stale.is_empty() {
        return Ok((expected, WorkerPeaks::default()));
    }
    // A count of the observers whose stored shard was stale, with the first reason; an
    // observer with no shard at all is not counted (a cold store says nothing).
    let present: Vec<&(&Observer, Stale)> =
        stale.iter().filter(|(_, why)| *why != Stale::Absent).collect();
    if let Some((o, why)) = present.first() {
        let _ =
            write!(err, "slip: migrate survey: {} stale round-0 shard(s), first ", present.len());
        let _ = err.write_all(&o.main.path);
        let _ = writeln!(err, ": {why}; round 0 is mapped again");
    }
    let mapped = run_survey_map(store, key, selected, 0, None, run, err)?;
    // Round-0 worker losses write failed shards that fold refuses as fold_error (exit 1).
    let _ = mapped.lost_workers;
    Ok((mapped.expected, mapped.peaks))
}

/// Reads back the exact shards produced by a survey pool. Placement closure uses
/// separate rounds so it never replaces the reusable, assumption-free survey.
pub(crate) fn run_survey_map(
    store: &Store,
    key: &Key,
    selected: &[Observer],
    round: u64,
    sites: Option<&Path>,
    run_args: &crate::args::RunArgs,
    err: &mut dyn Write,
) -> Result<SurveyMap> {
    let summary = run_survey_pool(store, key, selected, round, sites, run_args, err)?;
    let peaks = WorkerPeaks::from_run(&summary.run);
    let expected = survey_key::expected_after_map(store, key, selected, &summary.run, round)
        .map_err(|e| match e {
            MapGateError::OtherTool { observer } => Failure::Input(format!(
                "migrate survey: workers ran another slip binary (the shard of observer {observer} \
             was made by another image)"
            )),
        })?;
    Ok(SurveyMap { expected, peaks, lost_workers: summary.lost_workers })
}

/// Runs the survey map pool over all selected observers.
pub(crate) fn run_survey_pool(
    store: &Store,
    key: &Key,
    selected: &[Observer],
    round: u64,
    sites: Option<&Path>,
    run_args: &crate::args::RunArgs,
    err: &mut dyn Write,
) -> Result<pool::Summary> {
    let tokens = commands::token_pool(run_args.jobs);
    let mut options = commands::pool_options(run_args, tokens.jobs(), err);
    options.image_identity = survey_key::coordinator_image_identity();
    let mut worker = commands::worker_command(run_args)?;
    worker.args.push("--survey-from".into());
    worker.args.push(MigrateRule::format_path(&key.rule.from).into());
    worker.args.push("--survey-to".into());
    worker.args.push(MigrateRule::format_path(&key.rule.to).into());
    // Cover records attest the unchanged source and live in the round-zero shard.
    if key.cover_records && sites.is_none() {
        worker.args.push("--survey-cover-records".into());
    }
    if let Some(sites) = sites {
        worker.args.push("--migrate-sites-dir".into());
        worker.args.push(sites.as_os_str().to_owned());
    }
    let extra = JobExtra { transform: None, post: None, files: Some(key.files), base_image: None };
    let run = pool::run_with(
        store,
        &key.plan,
        selected,
        Phase::Map,
        round,
        &extra,
        &worker,
        &options,
        &tokens,
        &ProcSampler,
    );
    let summary = match run {
        Ok(summary) => summary,
        Err(PoolError::Cancelled) => return Err(Failure::Interrupted),
        Err(PoolError::Store(e)) => return Err(commands::store_failure(store.root(), &e)),
        Err(PoolError::Io(e)) => return Err(Failure::Input(format!("migrate survey: {e}"))),
        Err(PoolError::Refused(what)) => {
            return Err(Failure::Input(format!("migrate survey: worker refused job: {what}")));
        }
    };
    commands::report_not_ok(&summary, selected, err);
    Ok(summary)
}

/// Selected observer indices of `plan.observers`, ascending.
pub(crate) fn selected_indices(
    plan: &Plan,
    run: &crate::args::RunArgs,
    err: &mut dyn Write,
) -> Vec<usize> {
    let limit = run.limit.map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX));
    let indices: Vec<usize> = plan
        .observers
        .iter()
        .enumerate()
        .filter(|(_, o)| {
            run.only.is_empty() || run.only.iter().any(|s| commands::contains(&o.main.path, s))
        })
        .take(limit)
        .map(|(i, _)| i)
        .collect();
    if indices.is_empty() && !plan.observers.is_empty() {
        let _ = writeln!(
            err,
            "slip: warning: the selection keeps none of the plan's {} observer(s); the phase \
             runs over nothing",
            plan.observers.len()
        );
    }
    indices
}

// ---------------------------------------------------------------------------
// The meta file of fix rounds 1 and 2

/// Removes `<store>/survey.<plan>.meta` by its exact path if the store has one (design
/// 254r2 §1.2): no round-0 key is kept outside the shards, and a meta file is never read.
pub(crate) fn remove_survey_meta(store: &Store, plan_id: &Digest) -> Result<()> {
    let path = store.root().join(format!("survey.{plan_id}.meta"));
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Failure::Input(format!("{}: {e}", path.display()))),
    }
}

// ---------------------------------------------------------------------------
// Atomic store file writer

pub(crate) fn write_store_file_atomic(store: &Store, name: &str, bytes: &[u8]) -> Result<()> {
    let tmp_dir = store.root().join("tmp");
    if !tmp_dir.exists() {
        fs::create_dir_all(&tmp_dir)
            .map_err(|e| Failure::Input(format!("{}: {e}", tmp_dir.display())))?;
    }
    // test-scratch: one case owner: the CLI test supplies a private output tree.
    let tmp_path = tmp_dir.join(format!("{}.{name}", std::process::id()));
    let final_path = store.root().join(name);
    fs::write(&tmp_path, bytes)
        .map_err(|e| Failure::Input(format!("{}: {e}", tmp_path.display())))?;
    if let Err(e) = fs::rename(&tmp_path, &final_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(Failure::Input(format!("{}: {e}", final_path.display())));
    }
    Ok(())
}

/// Like [`write_store_file_atomic`], for content written as it is produced
/// rather than held whole.
pub(crate) fn write_store_file_streamed(
    store: &Store,
    name: &str,
    write: impl FnOnce(&mut dyn Write) -> Result<()>,
) -> Result<()> {
    let tmp_dir = store.root().join("tmp");
    if !tmp_dir.exists() {
        fs::create_dir_all(&tmp_dir)
            .map_err(|e| Failure::Input(format!("{}: {e}", tmp_dir.display())))?;
    }
    // test-scratch: one case owner: the CLI test supplies a private output tree.
    let tmp_path = tmp_dir.join(format!("{}.{name}", std::process::id()));
    let final_path = store.root().join(name);
    let written = (|| {
        let file = fs::File::create(&tmp_path)
            .map_err(|e| Failure::Input(format!("{}: {e}", tmp_path.display())))?;
        let mut out = std::io::BufWriter::new(file);
        write(&mut out)?;
        out.flush().map_err(|e| Failure::Input(format!("{}: {e}", tmp_path.display())))
    })();
    if let Err(err) = written.and_then(|()| {
        fs::rename(&tmp_path, &final_path)
            .map_err(|e| Failure::Input(format!("{}: {e}", final_path.display())))
    }) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Store adapters for `slip_reduce::fold::fold`

pub(crate) struct StoreFactBlobs<'a>(pub(crate) &'a Store);

impl BlobStore for StoreFactBlobs<'_> {
    fn get(&self, id: &Digest) -> std::result::Result<Option<Vec<u8>>, String> {
        self.0.read_blob(id).map_err(|e| e.to_string())
    }
}

pub(crate) struct DiskFileSource;

impl FileSource for DiskFileSource {
    fn read_file(&self, path: &[u8]) -> std::result::Result<Option<Vec<u8>>, String> {
        let p = Path::new(OsStr::from_bytes(path));
        match fs::read(p) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// Unread owned C/C++ files on disk (`09` §11.1 section 7)

fn is_cpp_source_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext,
        "c" | "cc"
            | "cpp"
            | "cxx"
            | "c++"
            | "cp"
            | "C"
            | "h"
            | "hh"
            | "hpp"
            | "hxx"
            | "h++"
            | "H"
            | "inc"
            | "inl"
            | "ipp"
            | "tpp"
            | "txx"
            | "ixx"
            | "cppm"
            | "ccm"
    )
}

fn find_unread_owned_files(ownership: &Ownership, read_owned: &BTreeSet<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut found: BTreeSet<Vec<u8>> = BTreeSet::new();
    for entry in &ownership.owned {
        let path = PathBuf::from(OsStr::from_bytes(entry));
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_file() {
            if ownership.class(entry) == FileClass::Owned && !read_owned.contains(entry) {
                found.insert(entry.clone());
            }
        } else if meta.is_dir() {
            walk_owned_dir(&path, ownership, read_owned, &mut found);
        }
    }
    found.into_iter().collect()
}

fn walk_owned_dir(
    dir: &Path,
    ownership: &Ownership,
    read_owned: &BTreeSet<Vec<u8>>,
    out: &mut BTreeSet<Vec<u8>>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk_owned_dir(&path, ownership, read_owned, out);
        } else if meta.is_file() && is_cpp_source_extension(&path) {
            let bytes = path.as_os_str().as_bytes();
            if ownership.class(bytes) == FileClass::Owned && !read_owned.contains(bytes) {
                out.insert(bytes.to_vec());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use slip_model::hash::content_digest;
    use slip_model::{End, Job, Run};

    use super::*;

    #[test]
    fn worker_peaks_include_a_peak_between_group_samples() {
        let mut record = RunRecord {
            run: Run {
                tool_slip: String::new(),
                tool_kiln: String::new(),
                plan: content_digest(b"plan"),
                phase: Phase::Map,
                round: 1,
                started_unix_ns: 0,
                wall_ns: 1,
                cores: 2,
                workers_max: 2,
                memory_budget: 0,
                peak_rss_sum: 80,
            },
            jobs: [(b"first".as_slice(), 96), (b"second".as_slice(), 64)]
                .into_iter()
                .map(|(name, peak_rss)| Job {
                    observer: content_digest(name),
                    attempt: 1,
                    end: End::Completed,
                    shard: None,
                    queued_ns: 0,
                    wall_ns: 1,
                    cpu_ns: 1,
                    peak_rss,
                    estimate: 0,
                    verify: None,
                })
                .collect(),
        };
        let peaks = WorkerPeaks::from_run(&record);
        assert_eq!((peaks.max, peaks.sum), (96, 96));

        record.run.peak_rss_sum = 128;
        let peaks = WorkerPeaks::from_run(&record);
        assert_eq!((peaks.max, peaks.sum), (96, 128));
    }
}
