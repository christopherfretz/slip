//! Round 0 of `slip migrate run`, the survey (`spec/migrate.md` §10): the raw facts of
//! every selected observer, read back from the store where rule R accepts the stored shard
//! and mapped otherwise. It also holds what the later phases share with it: the
//! selection, the atomic writers of store files and the adapters of the fold.

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use slip_exec::pool::{self, JobExtra, PoolError};
use slip_exec::process::ProcSampler;
use slip_exec::progress;
use slip_exec::store::Store;
use slip_model::migrate::MigrateRule;
use slip_model::{Digest, Observer, Phase, Plan, RunRecord};
use slip_reduce::fold::{BlobStore, FileSource};

use crate::commands::{self, Failure, Result};
use crate::survey_key::{self, Key, MapGateError, Memo, Stale};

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

/// The content ids the read gate expects (design 254r2 §1.4), one for each of `selected`
/// in its order. Rule R is about one shard, so each unit is decided alone (WP-1031): a
/// stored shard that R accepts is not made again, and its id is the one R accepted. The
/// pool maps the other units, and their ids are those of this run's shards. The peaks are
/// those of the units that were mapped.
pub(crate) fn round0_shards(
    store: &Store,
    key: &Key,
    selected: &[Observer],
    run: &crate::args::RunArgs,
    err: &mut dyn Write,
) -> Result<(Vec<Option<Digest>>, WorkerPeaks)> {
    let mut memo = Memo::default();
    let mut expected = Vec::with_capacity(selected.len());
    // The place of each unit to map in `selected`, and why.
    let mut stale: Vec<(usize, Stale)> = Vec::new();
    for (place, o) in selected.iter().enumerate() {
        match survey_key::valid(store, key, o, &mut memo) {
            Ok((_, id)) => expected.push(Some(id)),
            Err(why) => {
                expected.push(None);
                stale.push((place, why));
            }
        }
    }
    progress::note(|| {
        let valid = selected.len() - stale.len();
        format!("{valid} of the stored shards are of this survey")
    });
    if stale.is_empty() {
        return Ok((expected, WorkerPeaks::default()));
    }
    // A count of the observers whose stored shard was stale, with the first reason; an
    // observer with no shard at all is not counted (a cold store says nothing).
    let mut present = stale.iter().filter(|(_, why)| *why != Stale::Absent);
    if let Some((first, why)) = present.next() {
        let count = 1 + present.count();
        let _ = write!(err, "slip: migrate survey: {count} stale round-0 shard(s), first ");
        let _ = err.write_all(&selected[*first].main.path);
        let (mapped, all) = (stale.len(), selected.len());
        let _ = writeln!(err, ": {why}; {mapped} of {all} units are mapped again");
    }
    let mapped: Vec<Observer> = stale.iter().map(|&(place, _)| selected[place].clone()).collect();
    let (made, peaks) = run_survey_map(store, key, &mapped, 0, None, run, err)?;
    for ((place, _), id) in stale.into_iter().zip(made) {
        expected[place] = id;
    }
    Ok((expected, peaks))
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
) -> Result<(Vec<Option<Digest>>, WorkerPeaks)> {
    let summary = run_survey_pool(store, key, selected, round, sites, run_args, err)?;
    let peaks = WorkerPeaks::from_run(&summary.run);
    let expected = survey_key::expected_after_map(store, key, selected, &summary.run, round)
        .map_err(|e| match e {
            MapGateError::OtherTool { observer } => Failure::Input(format!(
                "migrate survey: workers ran another slip binary (the shard of observer {observer} \
             was made by another image)"
            )),
        })?;
    Ok((expected, peaks))
}

/// Runs the survey map pool over `selected`.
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
    if key.closed_world {
        worker.args.push("--closed-world-declared".into());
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
