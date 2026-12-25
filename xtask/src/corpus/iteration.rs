//! Iteration mode (`--iteration`) and round-0 survey store reuse
//! (`--reuse-store <dir>`) for `cargo xtask corpus migrate` and
//! `cargo xtask corpus target run` (`spec/harness.md` §6.6, WP-480).
//!
//! - `--iteration` skips the harness's independent step 2b (`slip parse` +
//!   `slip verify` in a clean store) and reads the per-command verify results
//!   from the tool's own last judge verify pass already stored in the migrate
//!   store. Every line and record it writes carries `audit=skipped`,
//!   `verify_source=tool_judge`, and `met=false`, and it never writes to a
//!   run-of-record result file or appends to `bench/history/`.
//! - `--reuse-store <dir>` keeps the migrate store at `<dir>` across runs so
//!   `slip migrate run` reuses valid round-0 survey shards through its own
//!   content keys, and counts exact reused vs recomputed round-0 survey
//!   entries from the store's `runs/` and `shards/` before and after the run.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use slip_exec::store::{Access, Object, Store};
use slip_model::declared::Declared;
use slip_model::json::Value;
use slip_model::overlay::Overlay;
use slip_model::{Digest, Observer, Phase, Plan, RunRecord, Shard, Status};
use slip_verify::run::{Header, MapShard, Report};

use crate::corpus::accepted_sites::last_shards;

/// Fixed field value written on every iteration run line and record.
pub const AUDIT_SKIPPED: &str = "skipped";

/// Fixed field value naming the verify source in iteration mode.
pub const VERIFY_SOURCE_TOOL_JUDGE: &str = "tool_judge";

/// Round number `slip migrate run` uses for its internal judge pre-image map
/// shards (`crates/slip_cli/src/migrate_run/judge.rs`: `FIRST_JUDGE_ROUND`).
pub const TOOL_JUDGE_PRE_ROUND: u64 = 1 << 63;

/// Default findings and locate limits matching `slip migrate run`'s internal
/// verify passes (`crates/slip_cli/src/args.rs`: `DEFAULT_FINDINGS = 64`,
/// `DEFAULT_LOCATE = 16`).
const TOOL_JUDGE_FINDINGS: u64 = 64;
const TOOL_JUDGE_LOCATE: u64 = 16;

/// Maps a run-of-record result file path (`foo.json` or `foo.tests.json`) to
/// its iteration sibling (`foo.iteration.json` or `foo.iteration.tests.json`)
/// so an iteration run never overwrites a record of record.
pub fn iteration_result_path(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("result.json");
    let new_name = if let Some(stem) = name.strip_suffix(".tests.json") {
        format!("{stem}.iteration.tests.json")
    } else if let Some(stem) = name.strip_suffix(".json") {
        format!("{stem}.iteration.json")
    } else {
        format!("{name}.iteration")
    };
    path.with_file_name(new_name)
}

/// Resolves `--reuse-store <dir>`: absolute paths as given, relative paths
/// under `repo`.
pub fn resolve_reuse_store(repo: &Path, dir: &Path) -> PathBuf {
    if dir.is_absolute() { dir.to_path_buf() } else { repo.join(dir) }
}

/// Round-0 survey entries reused from the store vs recomputed by workers in
/// this invocation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SurveyReuse {
    pub reused: u64,
    pub recomputed: u64,
}

/// Snapshot of round-0 map run records and shards present in a store before
/// `slip migrate run` executes.
#[derive(Debug, Default)]
pub struct SurveySnapshot {
    pre_runs: BTreeSet<PathBuf>,
    pre_shards: BTreeSet<PathBuf>,
}

impl SurveySnapshot {
    /// Captures existing `runs/*/map.0.*.run` and `shards/*/map.0/*.shard`
    /// paths under `store_dir`. Missing subdirectories yield an empty set.
    pub fn capture(store_dir: &Path) -> Self {
        Self {
            pre_runs: list_runs_under(&store_dir.join("runs"), "map.0."),
            pre_shards: list_shards_under(&store_dir.join("shards"), "map.0"),
        }
    }

    /// Counts how many `selected` observers reused their round-0 survey shard
    /// vs ran a round-0 map worker job in this invocation.
    ///
    /// An observer is counted as recomputed if a new `runs/<plan>/map.0.*.run`
    /// record written during this invocation names a job for it, OR if its
    /// `shards/<plan>/map.0/<observer>.shard` file did not exist before the
    /// run. Otherwise it was already present and no round-0 worker ran for it,
    /// so it was reused.
    pub fn measure(
        &self,
        store_dir: &Path,
        plan_id: Digest,
        selected: &BTreeSet<Digest>,
    ) -> Result<SurveyReuse, String> {
        let plan_hex = plan_id.to_string();
        let runs_dir = store_dir.join("runs").join(&plan_hex);
        let mut recomputed_obs = BTreeSet::new();
        if let Ok(entries) = fs::read_dir(&runs_dir) {
            let mut paths: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| has_name_parts(p, "map.0.", "run"))
                .filter(|p| !self.pre_runs.contains(p))
                .collect();
            paths.sort();
            for path in paths {
                let bytes = fs::read(&path).map_err(|e| {
                    format!("cannot read survey run record {}: {e}", path.display())
                })?;
                let record = RunRecord::from_bytes(&bytes)
                    .map_err(|e| format!("invalid survey run record {}: {e}", path.display()))?;
                if record.run.plan != plan_id
                    || record.run.phase != Phase::Map
                    || record.run.round != 0
                {
                    continue;
                }
                for job in &record.jobs {
                    if selected.contains(&job.observer) {
                        recomputed_obs.insert(job.observer);
                    }
                }
            }
        }
        let shards_dir = store_dir.join("shards").join(&plan_hex).join("map.0");
        let mut reused = 0u64;
        let mut recomputed = 0u64;
        for obs in selected {
            let shard_path = shards_dir.join(format!("{obs}.shard"));
            if recomputed_obs.contains(obs) || !self.pre_shards.contains(&shard_path) {
                recomputed += 1;
            } else {
                reused += 1;
            }
        }
        Ok(SurveyReuse { reused, recomputed })
    }
}

fn has_name_parts(path: &Path, prefix: &str, ext: &str) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(prefix))
        && path.extension().and_then(|e| e.to_str()) == Some(ext)
}

fn list_runs_under(root: &Path, prefix: &str) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    let Ok(plans) = fs::read_dir(root) else {
        return out;
    };
    for plan_entry in plans.filter_map(Result::ok) {
        let Ok(files) = fs::read_dir(plan_entry.path()) else {
            continue;
        };
        for file_entry in files.filter_map(Result::ok) {
            let path = file_entry.path();
            if has_name_parts(&path, prefix, "run") {
                out.insert(path);
            }
        }
    }
    out
}

fn list_shards_under(root: &Path, phase_round: &str) -> BTreeSet<PathBuf> {
    let mut out = BTreeSet::new();
    let Ok(plans) = fs::read_dir(root) else {
        return out;
    };
    for plan_entry in plans.filter_map(Result::ok) {
        let Ok(files) = fs::read_dir(plan_entry.path().join(phase_round)) else {
            continue;
        };
        for file_entry in files.filter_map(Result::ok) {
            let path = file_entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("shard") {
                out.insert(path);
            }
        }
    }
    out
}

/// Finds the tool's own last verify round number for the published `overlay_hex`
/// from `summary.json`'s `rounds` array:
/// 1. The last round's `publication` gate if `checked == true`;
/// 2. Else the last non-preview entry of `judge_passes` whose `overlay` equals
///    `overlay_hex`.
///
/// Returns `None` if the driver produced no judge verify pass for this overlay.
pub fn tool_judge_verify_round(rounds_raw: &Value, overlay_hex: &str) -> Option<u64> {
    let last = rounds_raw.as_array()?.last()?;
    if let Some(pub_gate) = last.get("publication")
        && pub_gate.get("checked") == Some(&Value::Bool(true))
        && let Some(round) = pub_gate.get("verify_round").and_then(Value::as_u64)
    {
        return Some(round);
    }
    if let Some(passes) = last.get("judge_passes").and_then(Value::as_array) {
        for pass in passes.iter().rev() {
            if pass.get("preview") == Some(&Value::Bool(false))
                && pass.get("overlay").and_then(Value::as_str) == Some(overlay_hex)
                && let Some(round) = pass.get("verify_round").and_then(Value::as_u64)
            {
                return Some(round);
            }
        }
    }
    None
}

/// Reconstructs the JSON verify report of the tool's own judge verify pass at
/// `verify_round` directly from `store_dir`, without running `slip parse` or
/// `slip verify` again.
///
/// Fails closed if the run record, overlay, declared file, or required shards
/// are absent or do not match `(plan_id, verify_round, ov_id)`.
pub fn read_tool_judge_report(
    store_dir: &Path,
    plan: &Plan,
    plan_id: Digest,
    ov_id: Digest,
    decl_path: &Path,
    verify_round: u64,
    selected: &[&Observer],
) -> Result<Value, String> {
    let store = Store::open(store_dir, Access::Shared)
        .map_err(|e| format!("--iteration: cannot open migrate store: {e}"))?;
    let (run_path, run_record) = tool_judge_run(store_dir, plan_id, verify_round)?;
    let last_shards = last_shards(&run_record);

    let decl_bytes = fs::read(decl_path)
        .map_err(|e| format!("--iteration: cannot read {}: {e}", decl_path.display()))?;
    let (declared, declared_id) = Declared::from_bytes_with_id(&decl_bytes)
        .map_err(|e| format!("--iteration: invalid DECL {}: {e}", decl_path.display()))?;

    let ov_bytes = store
        .read_object(Object::Overlay, &ov_id)
        .map_err(|e| format!("--iteration: cannot read overlay {ov_id}: {e}"))?
        .ok_or_else(|| format!("--iteration: overlay {ov_id} missing from migrate store"))?;
    let overlay = Overlay::from_bytes(&ov_bytes)
        .map_err(|e| format!("--iteration: invalid overlay {ov_id}: {e}"))?;

    let header = Header {
        plan: plan_id,
        round: verify_round,
        declared: declared_id,
        rules: declared.rules_id(),
        image: Vec::new(),
        limit: TOOL_JUDGE_FINDINGS,
        locate: TOOL_JUDGE_LOCATE,
        plan_observers: plan.observers.len() as u64,
        run: run_path.as_os_str().as_encoded_bytes().to_vec(),
    };
    let mut report = Report::new(header, &declared);
    report.pre_round(TOOL_JUDGE_PRE_ROUND);
    report.enable_migration_verdicts();
    // `slip migrate run`'s internal judge and publication-gate verify passes
    // run with `strict_patterns: true` (`judge.rs`, `publication.rs`), under
    // which `verify_pass` (`verify_cmd.rs`) never requests the closed-world
    // pattern premise (`requested = false`).
    report.set_pattern_premise(plan.closed_world, false, true);
    report.overlay(ov_id, &overlay);

    let positions: BTreeMap<Digest, u64> =
        plan.observers.iter().enumerate().map(|(i, o)| (o.id, i as u64)).collect();
    let mut ownership_lists: BTreeMap<Digest, (slip_model::ownership::OwnershipList, u64, u64)> =
        BTreeMap::new();
    let mut folded_observers = 0u64;

    for obs in selected {
        let pos = *positions
            .get(&obs.id)
            .ok_or_else(|| format!("--iteration: observer {} missing from plan", obs.id))?;
        let verify_shard =
            read_verified_shard(&store, &plan_id, verify_round, obs.id, last_shards.get(&obs.id))?;
        reject_diagnosed_shard(obs, verify_shard.as_ref())?;
        let needs_map = report.has_residue_paths()
            || verify_shard.as_ref().is_some_and(|s| {
                matches!(s.outcome.status, Status::Ok | Status::Diagnosed | Status::Rejected)
            });
        let (map, pre_shard) = if needs_map {
            read_pre_map_shard(&store, &plan_id, obs.id, &mut report)?
        } else {
            (None, None)
        };
        add_tool_judge_observer(
            &store,
            &mut report,
            pos,
            obs,
            verify_shard.as_ref(),
            map,
            pre_shard.as_ref(),
            &mut ownership_lists,
            &mut folded_observers,
        )?;
        report.directory_at(pos, &obs.command.directory);
    }
    if report.has_rules() {
        finish_ownership_fold(&mut report, plan, ownership_lists, folded_observers);
    }

    let mut doc = report.to_json();
    attach_harness_selection_fields(
        &mut doc,
        &report,
        selected,
        &overlay,
        plan_id,
        declared_id,
        verify_round,
        ov_id,
    )?;
    Ok(doc)
}

/// The run record of the tool's own judge verify pass at `verify_round`, and
/// its path.
pub(super) fn tool_judge_run(
    store_dir: &Path,
    plan_id: Digest,
    verify_round: u64,
) -> Result<(PathBuf, RunRecord), String> {
    let run_path = latest_verify_run_record(store_dir, plan_id, verify_round)?;
    let run_bytes = fs::read(&run_path)
        .map_err(|e| format!("--iteration: cannot read {}: {e}", run_path.display()))?;
    let run_record = RunRecord::from_bytes(&run_bytes).map_err(|e| {
        format!("--iteration: invalid verify run record {}: {e}", run_path.display())
    })?;
    if run_record.run.plan != plan_id
        || run_record.run.phase != Phase::Verify
        || run_record.run.round != verify_round
    {
        return Err(format!(
            "--iteration: verify run record {} does not match plan {plan_id} round {verify_round}",
            run_path.display()
        ));
    }
    Ok((run_path, run_record))
}

fn reject_diagnosed_shard(obs: &Observer, verify_shard: Option<&Shard>) -> Result<(), String> {
    if let Some(shard) = verify_shard
        && shard.outcome.status == Status::Diagnosed
        && shard.outcome.errors > 0
    {
        return Err(format!(
            "--iteration: tool judge verify shard for {} ({}) is Diagnosed ({} error(s)), and \
             migration diagnostic sidecars are not kept in the store after `slip migrate run` \
             exits; rerun without `--iteration` for audited counts",
            String::from_utf8_lossy(&obs.main.path),
            obs.id,
            shard.outcome.errors,
        ));
    }
    Ok(())
}

fn finish_ownership_fold(
    report: &mut Report,
    plan: &Plan,
    ownership_lists: BTreeMap<Digest, (slip_model::ownership::OwnershipList, u64, u64)>,
    folded_observers: u64,
) {
    let lists: Vec<_> = ownership_lists.into_values().collect();
    let folded = slip_verify::ownership::fold_lists(
        &lists,
        folded_observers,
        usize::try_from(TOOL_JUDGE_FINDINGS).unwrap_or(usize::MAX),
        &|pos| {
            usize::try_from(pos)
                .ok()
                .and_then(|i| plan.observers.get(i))
                .map_or_else(Vec::new, |o| o.main.path.clone())
        },
    );
    report.set_ownership(folded);
}

#[allow(clippy::too_many_arguments)]
fn attach_harness_selection_fields(
    doc: &mut Value,
    report: &Report,
    selected: &[&Observer],
    overlay: &Overlay,
    plan_id: Digest,
    declared_id: Digest,
    verify_round: u64,
    ov_id: Digest,
) -> Result<(), String> {
    let Value::Object(fields) = doc else {
        return Err("--iteration: the rebuilt verify report is not an object".to_owned());
    };
    fields.push((
        "selected_observers".to_owned(),
        Value::Array(selected.iter().map(|o| Value::Str(o.id.to_string())).collect()),
    ));
    let accepted = report.accepting_observers();
    fields.push((
        "accepting_observers".to_owned(),
        Value::Array(accepted.iter().map(|id| Value::Str(id.to_string())).collect()),
    ));
    fields.push(("run_wide_failure".to_owned(), Value::Bool(report.run_wide_failure())));
    // As `slip verify`: the scoped grades are never left out silently.
    let sites = slip_verify::run::migration::final_sites(overlay)
        .ok_or("--iteration: the overlay has an invalid migration spelling scope")?;
    let scoped = report
        .migration_verdicts(slip_verify::run::migration::JudgeInput {
            plan: plan_id,
            declared: declared_id,
            round: verify_round,
            overlay: ov_id,
            sites: &sites,
        })
        .ok_or("--iteration: the rebuilt report has no migration verification scope")?;
    fields.push(("migration_verdicts".to_owned(), scoped.verdicts_json()));
    Ok(())
}

fn read_verified_shard(
    store: &Store,
    plan_id: &Digest,
    verify_round: u64,
    observer: Digest,
    expected: Option<&Option<Digest>>,
) -> Result<Option<Shard>, String> {
    let Some(expected_id) = expected.copied().flatten() else {
        return Ok(None);
    };
    let bytes = store
        .read_shard(plan_id, Phase::Verify, verify_round, &observer)
        .map_err(|e| format!("--iteration: cannot read verify shard: {e}"))?;
    Ok(bytes.and_then(|b| match Shard::from_bytes_with_id(&b) {
        Ok((s, id))
            if id == expected_id
                && s.observer == observer
                && s.phase == Phase::Verify
                && s.round == verify_round =>
        {
            Some(s)
        }
        _ => None,
    }))
}

#[allow(clippy::too_many_arguments)]
fn add_tool_judge_observer(
    store: &Store,
    report: &mut Report,
    pos: u64,
    obs: &Observer,
    verify: Option<&Shard>,
    map: Option<MapShard>,
    pre: Option<&Shard>,
    ownership_lists: &mut BTreeMap<Digest, (slip_model::ownership::OwnershipList, u64, u64)>,
    folded_observers: &mut u64,
) -> Result<(), String> {
    let add = |report: &mut Report| match pre {
        Some(pre) => {
            report.add_unchanged_with_job_at(pos, &obs.id, &obs.main.path, verify, map, pre);
        }
        None => report.add_at(pos, &obs.id, &obs.main.path, verify, map),
    };
    let Some(will_fold) = report.preview_ownership(&obs.id, verify, map) else {
        add(report);
        return Ok(());
    };
    let ids = verify.and_then(|s| s.ownership.as_deref()).unwrap_or(&[]);
    let mut bad_reason = None;
    for id in ids {
        if ownership_lists.contains_key(id) {
            continue;
        }
        match store.read_blob(id) {
            Ok(Some(bytes)) => match slip_model::ownership::OwnershipList::from_bytes(&bytes) {
                Ok(list) => {
                    ownership_lists.insert(*id, (list, u64::MAX, 0));
                }
                Err(e) => {
                    if bad_reason.is_none() {
                        bad_reason = Some(format!("ownership blob {id} is invalid: {e}"));
                    }
                }
            },
            Ok(None) => {
                if bad_reason.is_none() {
                    bad_reason = Some(format!("ownership blob {id} is missing from store"));
                }
            }
            Err(e) => return Err(format!("--iteration: cannot read ownership blob {id}: {e}")),
        }
    }
    if let Some(reason) = bad_reason {
        if let Some(shard) = verify {
            report.record_residue_inputs(&obs.id, shard);
        }
        report.add_failed_at(pos, &obs.id, &obs.main.path, reason);
        return Ok(());
    }
    add(report);
    if will_fold {
        *folded_observers += 1;
        for id in ids {
            if let Some((_, first, count)) = ownership_lists.get_mut(id) {
                *first = (*first).min(pos);
                *count += 1;
            }
        }
    }
    Ok(())
}

fn read_pre_map_shard(
    store: &Store,
    plan_id: &Digest,
    observer: Digest,
    report: &mut Report,
) -> Result<(Option<MapShard>, Option<Shard>), String> {
    let bytes = store
        .read_shard(plan_id, Phase::Map, TOOL_JUDGE_PRE_ROUND, &observer)
        .map_err(|e| format!("--iteration: cannot read pre-image map shard: {e}"))?;
    Ok(match bytes {
        None => (None, None),
        Some(b) => match Shard::from_bytes_with_id(&b) {
            Ok((s, id))
                if s.observer == observer
                    && s.phase == Phase::Map
                    && s.round == TOOL_JUDGE_PRE_ROUND =>
            {
                report.record_residue_inputs(&observer, &s);
                (Some(MapShard::Read { status: s.outcome.status, id }), Some(s))
            }
            _ => (Some(MapShard::Unusable), None),
        },
    })
}

fn latest_verify_run_record(
    store_dir: &Path,
    plan_id: Digest,
    verify_round: u64,
) -> Result<PathBuf, String> {
    let dir = store_dir.join("runs").join(plan_id.to_string());
    let prefix = format!("verify.{verify_round}.");
    let entries = fs::read_dir(&dir).map_err(|e| {
        format!(
            "--iteration: no tool judge verify run record for round {verify_round} under {}: {e}",
            dir.display()
        )
    })?;
    let paths = entries.map(|entry| entry.map(|e| e.path())).collect::<Result<Vec<_>, _>>();
    let mut matches =
        paths.map_err(|e| format!("--iteration: cannot list {}: {e}", dir.display()))?;
    matches.retain(|p| has_name_parts(p, &prefix, "run"));
    matches.sort();
    matches.pop().ok_or_else(|| {
        format!(
            "--iteration: missing tool judge verify run record `verify.{verify_round}.*.run` under {}",
            dir.display()
        )
    })
}
