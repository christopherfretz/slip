//! Hidden harness-only `slip migrate run` (`docs/wp/WP-272.md`, `spec/migrate.md`
//! §9 N-D2).
//!
//! Runs the product's own migration planning path across rounds without writing
//! to the working tree:
//!
//! 1. Round 0 survey map (`migrate_survey::round0_shards`), collecting raw facts.
//! 2. Round loop (`max_rounds` rounds, plus one for each round that grows the
//!    directive fallback set, WP-361): fold -> publish basis -> map with
//!    `slip_refactor::relocate::harness::plan_unit_for_harness` -> `verify_basis`
//!    -> `reduce_round` -> join refusal pins and newly failed maps, then replan.
//!    If enabled, a separate forwarder lift follows the committed floor.
//! 3. Writes per-round JSON records (when `--rounds-dir` is set), final round's
//!    unified patch (`--patch`), clang VFS overlay JSON (`--vfs`), `DECL`
//!    container (`--declared`), and run summary JSON (`--summary`).
//!
//! Never takes `--write`, never appears in `--help`, and refuses to start unless
//! `SLIP_HARNESS=1` is set (naming N-D2). Contains zero new planning logic.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

use slip_apply::Blobs as _;
use slip_apply::PreHead;
use slip_exec::pool::{self, JobExtra, PoolError};
use slip_exec::process::{self, ProcSampler};
use slip_exec::signals;
use slip_exec::store::{Access, Object, Store};
use slip_model::declared::{Declared, ExistingLocal};
use slip_model::edits::{Place, Stance};
use slip_model::editset::{Cause, EditSet, SetState};
use slip_model::forwarders::ForwarderState;
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::keys::RuleTable;
use slip_model::migrate::{
    BasisPartLoader, DirectiveFallback, MigrateRule, Policy, local_unit_key,
};
use slip_model::overlay::{HeadMember, ResidueSite};
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::{Digest, Observer, Phase, Shard, Status};
use slip_reduce::fold::{
    BasisCheckOutcome, Derived, FailedMapSurveys, FoldOptions, FoldOutput, FrozenExplain,
    FrozenMapFailure, Wraps, fold, verify_basis_with_surveys,
};
use slip_reduce::{ResidueOptions, ResidueRange};
use slip_refactor::relocate::harness::{
    PinSplit, RefusalPins, collect_refusal_pins_deferring, count_edit_set_refusals,
    directive_contests, macro_edits_by_tier, pins_by_class_deferring, require_harness_gate,
};
use slip_refactor::relocate::requalify::{ContestTally, SiteProposal};

use crate::args::{MigrateRunArgs, PlanSource};
use crate::commands::{self, Failure, Result};
use crate::migrate_survey::{
    DiskFileSource, StoreFactBlobs, WorkerPeaks, remove_survey_meta, round0_shards, run_survey_map,
    selected_indices, write_store_file_atomic,
};
use crate::status;
use crate::survey_key::{self, Key, KeyedShards};
use crate::transform::apply::write_patch;
use crate::transform::reduce::{reduce_round, reduce_round_with_residue};
use crate::transform::store::{DiskFiles, StoreBlobs, StoreShards};

mod forwarders;
mod judge;
mod judge_pairs;
pub(crate) mod judge_sites;
pub(crate) mod placement;
pub(crate) mod placement_census;
mod stage_verify;

/// [`BasisPartLoader`] reading basis parts from a [`Store`].
struct StoreBasisParts<'a>(&'a Store);

impl BasisPartLoader for StoreBasisParts<'_> {
    fn load_part(&self, digest: &Digest) -> std::result::Result<Vec<u8>, String> {
        self.0
            .read_blob(digest)
            .map_err(|e| format!("cannot read basis part {digest}: {e}"))?
            .ok_or_else(|| format!("missing basis part {digest}"))
    }
}

/// Phase timing and peak RSS measurement.
#[derive(Clone, Debug, Default)]
struct PhaseMetrics {
    wall_ns: u64,
    peaks: WorkerPeaks,
}

impl PhaseMetrics {
    fn add(&mut self, other: &Self) {
        self.wall_ns += other.wall_ns;
        self.peaks.max = self.peaks.max.max(other.peaks.max);
        self.peaks.sum = self.peaks.sum.max(other.peaks.sum);
    }
}

/// One round's recorded outcome for `--rounds-dir` and `--summary`.
#[derive(Clone, Debug, Default)]
struct RoundSummary {
    round: u64,
    stop_reason: String,
    planned: u64,
    unparsed: u64,
    edits: u64,
    edit_set_state: Option<String>,
    edit_set_id: Option<String>,
    basis_id: Option<String>,
    basis_verified: bool,
    stay_set_size: u64,
    pins_added: u64,
    /// The pins in force after this round (WP-295, D-C).
    pins_total: u64,
    /// Observers added to the frozen set after this round, and its resulting size.
    frozen_added: u64,
    frozen_total: u64,
    /// WP-361: directives added to the plan's directive fallback set after this
    /// round (contests over a directive's image, never pinned), and its resulting size.
    fallback_added: u64,
    fallback_total: u64,
    /// S8-only stayers in this round's basis, before joining new failures.
    s8_units: u64,
    /// Owned units under `--from` the round's basis moves, resp. keeps
    /// (`m4.fold.movers`, `m4.fold.stayers`; WP-295, D-C).
    movers: u64,
    stayers: u64,
    forwarder_declarations: u64,
    forwarder_names: u64,
    forwarder_entities: u64,
    forwarder_sites: u64,
    forwarder_routes: u64,
    forwarder_reinstated: u64,
    forwarder_poi_before_seam: u64,
    /// Distinct pairs tied by the physical text of a friend declaration (WP-304).
    physical_friend_links: u64,
    /// The stay set's entries by their first rule (`S2`, `S7`, ...; WP-295, D-C).
    stay_seeds_by_rule: BTreeMap<String, u64>,
    t2_entities: Vec<slip_reduce::fold::T2Entity>,
    /// The round's blocking refused sites by class (a site refusal's reason, any
    /// other refusal's cause), those of them with `pin none`, and the files of the
    /// latter (WP-295, conv-plan-2 §2: the last round's are the floor).
    sites_by_reason: BTreeMap<String, u64>,
    pin_none_by_reason: BTreeMap<String, u64>,
    pin_none_files: u64,
    /// The pin split (WP-295, conv-plan-2 §2): the round's new pins that a class
    /// other than rule H-F's pins, those only H-F pins, and H-F's roots (sites).
    pins_per_use: u64,
    pins_hf_only: u64,
    hf_roots: u64,
    hf_uncovered_stayers: u64,
    hf_uncovered_macro_stayers: u64,
    hf_span_roots: u64,
    /// M-0 (macro viability §3.5): of the pins this round added, those only refused
    /// macro sites pin (`macro=true` in `pins-explain.<round>`); the round's refused
    /// macro sites with `pin none`, by class (as `pin_none_by_reason`); and its
    /// accepted edits at a macro site by tier (1 = argument, 2 = replacement list).
    macro_held: u64,
    macro_block_new_pins: BTreeMap<String, u64>,
    macro_pin_none: BTreeMap<String, u64>,
    macro_edited_t1: u64,
    macro_edited_t2: u64,
    block_refusals: BTreeMap<String, u64>,
    requalify_refusals: BTreeMap<String, u64>,
    contested: BTreeMap<String, u64>,
    indeterminate: BTreeMap<String, u64>,
    h_violation: u64,
    stay_not_honoured: u64,
    wraps: u64,
    /// The wrap refusals by cause note (WP-300, design 194r §2.6).
    wrap_causes: BTreeMap<String, u64>,
    /// Kiln placement assumptions on successful wrap and forwarder cut queries.
    placement_assumptions: BTreeMap<String, u64>,
    /// Full placement hazard census summary, when diagnostics were requested.
    placement_hazards: Option<Value>,
    judge: Option<judge::Counts>,
    fold_error: Option<String>,
    /// The fold error's own text (WP-378): `fold_error` is its stable kind, this
    /// names the cause (the unit key, the file) so a corpus log and the round record
    /// show why the round stopped.
    fold_error_detail: Option<String>,
    blocked_by_fold: u64,
    wall_ns: u64,
    peaks: WorkerPeaks,
}

/// Per-observer tracking across rounds for `--summary`.
#[derive(Clone, Debug)]
struct UnitTrack {
    observer: Digest,
    main_path: Vec<u8>,
    round0_status: Status,
    inputs: BTreeSet<Vec<u8>>,
    refusal_reasons: BTreeSet<String>,
    proposed_edits_last_round: bool,
    survey_indeterminate: BTreeMap<String, u64>,
    /// The round-0 survey's `m4.survey.paired_routes` (WP-406).
    paired_routes: u64,
    rounds: Vec<UnitRound>,
}

type RetainedSpellings = BTreeSet<(Vec<u8>, u64, u64, Digest)>;

/// Kiln-derived associations for the final residue worklist.
#[derive(Default)]
struct ResidueProposals {
    expected: BTreeMap<ResidueRange, BTreeSet<Digest>>,
    dropped: BTreeSet<ResidueRange>,
}

/// The members of the head obligations of a round's head-site edits
/// (design macro-viability §3.4): `(path, carrier end, spelling, key)`.
type HeadObligations = BTreeSet<(Vec<u8>, u64, Vec<u8>, Digest)>;

#[derive(Clone, Debug, Default)]
struct UnitRound {
    round: u64,
    refusal_reasons: BTreeSet<String>,
    map_failure: Option<String>,
    rq_emitted: BTreeMap<String, u64>,
    rq_retained: BTreeMap<String, u64>,
    rq_dropped: BTreeMap<String, u64>,
    digest_indeterminate: BTreeMap<String, u64>,
    h_violation: u64,
}

impl UnitTrack {
    fn decode_plan_shard(&mut self, round: u64, shard: Option<Vec<u8>>) -> Result<Option<Shard>> {
        let Some(bytes) = shard else {
            self.map_failed("map_missing", "missing map shard".to_owned());
            return Ok(None);
        };
        Shard::from_bytes(&bytes).map(Some).map_err(|e| {
            Failure::Input(format!("migrate run: shard {} round {round}: {e}", self.observer))
        })
    }

    fn final_refusal_reasons(&self) -> Option<&BTreeSet<String>> {
        self.rounds.last().map(|round| &round.refusal_reasons)
    }

    fn final_map_failure(&self) -> Option<&str> {
        self.rounds.last()?.map_failure.as_deref()
    }

    fn mark_withheld_edits(&mut self, cause: &str) {
        if self.proposed_edits_last_round
            && self.final_refusal_reasons().is_some_and(BTreeSet::is_empty)
        {
            self.refuse(format!("edit_set_refused:{cause}"));
        }
    }

    fn refuse(&mut self, reason: String) {
        self.refusal_reasons.insert(reason.clone());
        if let Some(round) = self.rounds.last_mut() {
            round.refusal_reasons.insert(reason);
        }
    }

    fn map_failed(&mut self, cause: &str, message: String) {
        self.refuse(cause.to_owned());
        if let Some(round) = self.rounds.last_mut() {
            round.map_failure = Some(message);
        }
    }
}

/// Entry point for hidden harness-only `slip migrate run`.
#[allow(clippy::too_many_lines)]
pub(crate) fn main(a: &MigrateRunArgs, out: &mut dyn Write, err: &mut dyn Write) -> Result<u8> {
    let coordinator_start = Instant::now();
    // Defense-in-depth gate check (also enforced in `lib.rs::run` before arg parsing).
    if let Err(msg) = require_harness_gate() {
        return Err(Failure::Input(format!("migrate run: {msg}")));
    }

    let from_str =
        a.from.to_str().ok_or_else(|| Failure::Usage("`--from` must be valid UTF-8".to_owned()))?;
    let to_str =
        a.to.to_str().ok_or_else(|| Failure::Usage("`--to` must be valid UTF-8".to_owned()))?;
    let rule = MigrateRule::parse(from_str, to_str)
        .map_err(|e| Failure::Usage(format!("migrate run: {e}")))?;

    let policy = match &a.policy {
        None => Policy::empty(),
        Some(path) => {
            let text = fs::read_to_string(path)
                .map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
            Policy::parse(&text).map_err(|e| Failure::Input(e.to_string()))?
        }
    };

    let ownership = commands::ownership(&a.owned, &a.readonly, &a.rebuilt)?
        .ok_or_else(|| Failure::Usage("`migrate run` needs `--owned`".to_owned()))?;

    let store = commands::open_store(&a.run.store, Access::Exclusive)?;
    signals::install(Box::new(pool::cleanup_on_signal(&store)));

    let (plan, plan_id) = match &a.source {
        PlanSource::Db(dbs) => {
            let mut sink = std::io::sink();
            let (plan, id, _) =
                commands::build_and_publish(dbs, a.closed_world, a.run.jobs, &store, &mut sink)?;
            (plan, id)
        }
        PlanSource::Plan(x) => commands::load_plan_for_kiln(&store, x)?,
    };

    let sel_indices = selected_indices(&plan, &a.run, err);
    let selected: Vec<Observer> = sel_indices.iter().map(|&i| plan.observers[i].clone()).collect();

    let files_bytes = ownership.to_bytes();
    let files_id =
        store.publish_blob(&files_bytes).map_err(|e| commands::store_failure(store.root(), &e))?;

    let tool = commands::tool();
    remove_survey_meta(&store, &plan_id)?;
    let key = Key {
        plan: plan_id,
        rule: rule.clone(),
        files: files_id,
        cover_records: a.declared.is_some() || a.judge_rounds > 0,
        forwarders: a.forwarders,
        tool: survey_key::require_running_image("migrate run")?,
    };

    // ----- Phase 1: round-0 survey -------------------------------------------
    let survey_start = Instant::now();
    let (expected, mut survey_peaks) = round0_shards(&store, &key, &selected, &a.run, err)?;
    let strict_surveys = KeyedShards::new(&store, plan_id, &plan, &sel_indices, expected);

    // Initialise per-observer tracking from round-0 shards.
    let mut tracks: Vec<UnitTrack> = Vec::with_capacity(selected.len());
    for (pos, obs) in selected.iter().enumerate() {
        let mut track = UnitTrack {
            observer: obs.id,
            main_path: obs.main.path.clone(),
            round0_status: Status::Failed,
            inputs: BTreeSet::new(),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            rounds: Vec::new(),
        };
        track.inputs.insert(obs.main.path.clone());
        if let Ok(Some(bytes)) = slip_reduce::Shards::open(&strict_surveys, pos)
            && let Ok(shard) = Shard::from_bytes(&bytes)
        {
            track.round0_status = shard.outcome.status;
            if let Some(inputs) = &shard.inputs {
                for f in inputs {
                    track.inputs.insert(f.path.clone());
                }
            }
            record_indeterminate_counters(&shard, &mut track.survey_indeterminate);
            track.paired_routes = shard
                .counters
                .iter()
                .filter(|c| c.name == "m4.survey.paired_routes")
                .map(|c| c.value)
                .sum();
        }
        tracks.push(track);
    }

    let complete_placement_population = plan.closed_world
        && plan.excluded.is_empty()
        && !selected.is_empty()
        && selected.len() == plan.observers.len()
        && tracks.iter().all(|track| track.round0_status == Status::Ok);
    let mut placement_report =
        placement::Report::new(a.placement_assumptions, complete_placement_population);
    let mut fact_placement = placement::Prepared::default();
    let mut qualified_surveys = None;
    let mut survey_round = 0;
    if placement_report.enabled() {
        let scratch = store.scratch_dir().map_err(|e| commands::store_failure(store.root(), &e))?;
        let sites = scratch.join("migrate-fact-placements");
        fs::create_dir(&sites).map_err(|e| Failure::Input(format!("{}: {e}", sites.display())))?;
        let result = (|| {
            let mut survey = |round, sites: &Path| {
                let (shards, peaks) =
                    run_survey_map(&store, &key, &selected, round, Some(sites), &a.run, err)?;
                survey_peaks.max = survey_peaks.max.max(peaks.max);
                survey_peaks.sum = survey_peaks.sum.max(peaks.sum);
                Ok::<_, Failure>(shards)
            };
            fact_placement = placement_report
                .prepare(0, &sites, &selected, |round, dir| survey(round, dir).map(drop))?;
            if fact_placement.uses_assumptions() {
                // The two preliminary passes use the reserved discovery lane.
                survey_round = 1 << 61;
                let expected = survey(survey_round, &sites)?;
                placement_report.validate_plan(&sites, &selected, &fact_placement)?;
                if expected.iter().any(Option::is_none) {
                    return Err(Failure::Input(
                        "migrate run: a qualified survey shard is missing".to_owned(),
                    ));
                }
                qualified_surveys = Some(
                    KeyedShards::new(&store, plan_id, &plan, &sel_indices, expected)
                        .with_round(survey_round),
                );
            }
            Ok(())
        })();
        let _ = fs::remove_dir_all(&sites);
        result?;
    }
    let survey_shards = qualified_surveys.as_ref().unwrap_or(&strict_surveys);
    let survey_metrics = PhaseMetrics { wall_ns: elapsed_ns(survey_start), peaks: survey_peaks };

    // Synthetic transform request shared across rounds (all rounds share rule & ownership).
    let transform = Transform {
        kind: TransformKind::Script,
        ownership: ownership.clone(),
        indivisible: true,
        rename: None,
        script: Some(Script {
            id: content_digest(
                format!(
                    "migrate-run:{}:{}",
                    MigrateRule::format_path(&rule.from),
                    MigrateRule::format_path(&rule.to)
                )
                .as_bytes(),
            ),
            file: b"<migrate>".to_vec(),
            options: vec![
                MigrateRule::format_path(&rule.from).into_bytes(),
                MigrateRule::format_path(&rule.to).into_bytes(),
            ],
            steps: 1,
            bytes: 1,
            depth: 1,
        }),
    };
    let transform_id = store
        .publish_object(Object::Transform, &transform.to_bytes())
        .map_err(|e| commands::store_failure(store.root(), &e))?;

    if let Some(dir) = &a.rounds_dir {
        fs::create_dir_all(dir).map_err(|e| Failure::Input(format!("{}: {e}", dir.display())))?;
    }

    let planner = Planner {
        args: a,
        store: &store,
        plan: &plan,
        plan_id,
        selected: &selected,
        sel_indices: &sel_indices,
        rule: &rule,
        ownership: &ownership,
        survey_shards,
        strict_surveys: &strict_surveys,
        survey_round,
        fact_placement: &fact_placement,
        policy: &policy,
        files_id,
        transform_id,
        transform: &transform,
    };
    let floor_tracks = if a.forwarders { tracks.clone() } else { std::mem::take(&mut tracks) };
    let Some(mut floor) =
        run_stage(&planner, floor_tracks, StageStart::default(), &mut placement_report, err)?
    else {
        return Ok(status::USAGE);
    };
    let mut comparison = a.forwarders.then(|| StageComparison {
        floor: StageSummary::of(&floor, None),
        lift: StageSummary::unavailable("floor_unavailable"),
        result: "floor",
    });
    let mut advertisement = forwarders::Advertisement::default();
    if a.forwarders && floor.accepted() {
        let image = build_stage_image(&store, &mut floor)?;
        let mut floor_summary = StageSummary::of(&floor, Some(image.0));
        floor.final_judged = Some(image);
        write_store_file_atomic(
            &store,
            &format!("migrate-floor.{plan_id}.json"),
            json::write_pretty(&floor_summary.json())
                .map_err(|e| Failure::Input(format!("migrate run: floor json: {e}")))?
                .as_bytes(),
        )?;

        let lift_start = StageStart {
            kind: StageKind::Lift,
            round_offset: floor.rounds.last().map_or(0, |round| round.round),
            judge: std::mem::take(&mut floor.judge).next_stage(),
            pins: if a.lift_start == crate::args::LiftStart::FloorPins {
                floor.pins.clone()
            } else {
                BTreeSet::new()
            },
        };
        let lift = match run_stage(&planner, tracks, lift_start, &mut placement_report, err) {
            Ok(lift) => lift,
            Err(Failure::Interrupted) => return Err(Failure::Interrupted),
            Err(e) => {
                writeln!(err, "slip: migrate run: lift failed: {e:?}").ok();
                None
            }
        };
        let mut lift_summary = lift.as_ref().map_or_else(
            || StageSummary::unavailable("lift_failed"),
            |stage| StageSummary::of(stage, stage.final_judged.as_ref().map(|image| image.0)),
        );
        let mut result = "floor";
        if let Some(mut lift) = lift {
            floor.plan_metrics.add(&lift.plan_metrics);
            if lift.accepted() && lift.movers() > floor.movers() {
                match build_stage_image(&store, &mut lift) {
                    Ok(image) => {
                        lift_summary.overlay = Some(image.0);
                        let mut driver = std::mem::take(&mut lift.judge);
                        let check = stage_verify::compare(
                            &planner,
                            &floor,
                            &lift,
                            &image,
                            &mut driver,
                            err,
                        );
                        match check {
                            Ok(check) => {
                                floor.plan_metrics.add(&check.metrics);
                                floor_summary.verdicts = check.floor.verdicts_json();
                                lift_summary.verdicts = check.lift.verdicts_json();
                                lift_summary.regressed = check.lost.iter().copied().collect();
                                let owned = lift.final_fold.as_ref().map_or(0, |fold| {
                                    (fold.mover_units.len() + fold.stayer_units.len()) as u64
                                });
                                lift_summary.statements = check.advertisement.json(owned);
                                if check.keeps_floor()
                                    && check.advertisement.entities.len() as u64 * 10 <= owned
                                {
                                    advertisement = check.advertisement;
                                    lift.final_judged = Some(image);
                                    lift.plan_metrics = floor.plan_metrics;
                                    floor = lift;
                                    result = "lift";
                                } else {
                                    lift_summary.accepted = false;
                                    let reason = if check.missing_receipts {
                                        "lift_receipt_missing"
                                    } else if check.keeps_floor() {
                                        "forwarder_kill"
                                    } else {
                                        "floor_verdict_regressed"
                                    };
                                    reason.clone_into(&mut lift_summary.stop_reason);
                                }
                            }
                            Err(Failure::Interrupted) => return Err(Failure::Interrupted),
                            Err(e) => {
                                writeln!(
                                    err,
                                    "slip: migrate run: lift certification failed: {e:?}"
                                )
                                .ok();
                                lift_summary.accepted = false;
                                "lift_verification_failed"
                                    .clone_into(&mut lift_summary.stop_reason);
                            }
                        }
                    }
                    Err(e) => {
                        writeln!(err, "slip: migrate run: lift image failed: {e:?}").ok();
                        "lift_failed".clone_into(&mut lift_summary.stop_reason);
                        lift_summary.accepted = false;
                    }
                }
            }
        }
        comparison = Some(StageComparison { floor: floor_summary, lift: lift_summary, result });
    }
    if a.forwarders {
        write_store_file_atomic(&store, "forwarders.tsv", advertisement.tsv().as_bytes())?;
    }
    let StagePlan {
        rounds,
        mut tracks,
        final_stop_reason,
        final_edit_set,
        final_fold,
        final_retained,
        final_heads,
        final_judged,
        frozen,
        pinned_by,
        plan_metrics,
        ..
    } = floor;

    // ----- Phase 3: final overlay, patch, VFS overlay, DECL, summary ---------
    let apply_start = Instant::now();
    let mut overlay_id: Option<Digest> = None;
    let mut changed_files: BTreeSet<Vec<u8>> = BTreeSet::new();
    // What apply did to line numbers (`spec/landed/edits/WP-390.md` §3, §4).
    let mut line_counts = slip_apply::LineCounts::default();

    if let Some((set_id, edit_set)) = &final_edit_set {
        if edit_set.state == SetState::Accepted {
            if let Some(fold) = &final_fold
                && let Some(file) = unvouched_edit(edit_set, &fold.frozen_explain, &tracks)
            {
                let file = String::from_utf8_lossy(file);
                let _ = writeln!(
                    err,
                    "slip: migrate run: internal error: edit in unvouched file {file} whose readers failed their maps"
                );
                return Ok(status::USAGE);
            }
            let declared = a
                .declared
                .as_ref()
                .zip(final_fold.as_ref())
                .map(|(path, fold)| {
                    let forwarders = forwarders::Forwarders::from_fold(fold, &rule)?;
                    build_declared(&rule, &ownership, fold, &store, &strict_surveys, &forwarders)
                        .map(|decl| (path, decl))
                })
                .transpose()?;
            let (ov_id, built, counts) = if let Some(judged) = final_judged {
                judged
            } else {
                build_final_image(&store, *set_id, edit_set, final_retained, &final_heads)?
            };
            line_counts = counts;
            overlay_id = Some(ov_id);
            let mut vfs_entries: Vec<(Vec<u8>, PathBuf)> = Vec::new();
            for f in &built.files {
                if f.post.content != f.pre.content {
                    changed_files.insert(f.path.clone());
                    let blob_path = store.blob_path(&f.post.content);
                    let real_blob = slip_spelling::real_path(&blob_path).map_err(|e| {
                        Failure::Input(format!("{}: {}", blob_path.display(), e.detail()))
                    })?;
                    vfs_entries.push((f.path.clone(), real_blob));
                }
            }
            if let Some(patch_path) = &a.patch
                && let Some(refused) =
                    write_patch(&store, &built, patch_path, a.relative_to.as_deref())
                        .map_err(crate::transform::failure)?
            {
                let (name, _) = crate::transform::apply::refused_name(&refused);
                return Err(Failure::Input(format!("migrate run: patch refused ({name})")));
            }
            if let Some(vfs_path) = &a.vfs {
                let text = format_vfs_overlay(&vfs_entries)?;
                write_file_atomic(vfs_path, text.as_bytes())?;
            }
            if let Some((decl_path, decl)) = declared {
                write_file_atomic(decl_path, &decl.to_bytes())?;
            }
        } else {
            // Final EditSet was refused: write empty patch / empty VFS overlay if requested,
            // and mark any observer whose edits were withheld by the refused set.
            if let Some(patch_path) = &a.patch {
                write_file_atomic(patch_path, b"")?;
            }
            if let Some(vfs_path) = &a.vfs {
                let text = format_vfs_overlay(&[])?;
                write_file_atomic(vfs_path, text.as_bytes())?;
            }
            let fallback_cause = first_edit_set_refusal_name(edit_set);
            for t in &mut tracks {
                t.mark_withheld_edits(&fallback_cause);
            }
        }
    } else {
        if let Some(patch_path) = &a.patch {
            write_file_atomic(patch_path, b"")?;
        }
        if let Some(vfs_path) = &a.vfs {
            let text = format_vfs_overlay(&[])?;
            write_file_atomic(vfs_path, text.as_bytes())?;
        }
    }

    let apply_metrics =
        PhaseMetrics { wall_ns: elapsed_ns(apply_start), peaks: WorkerPeaks::default() };

    let unfrozen_failed = tracks
        .iter()
        .filter(|t| {
            t.round0_status != Status::Ok
                || (t.final_map_failure().is_some() && !frozen.contains_key(&t.observer))
        })
        .count();
    let plan_state = plan_state(
        &final_stop_reason,
        final_edit_set.as_ref().map(|(_, set)| set),
        unfrozen_failed,
        !frozen.is_empty(),
    );
    if let Some(summary_path) = &a.summary {
        let coordinator_peak = self_hwm();
        let coordinator_metrics = PhaseMetrics {
            wall_ns: elapsed_ns(coordinator_start),
            peaks: WorkerPeaks { max: coordinator_peak, sum: coordinator_peak },
        };
        let doc = render_summary_json(
            &plan_id,
            plan.closed_world,
            &placement_report,
            &tool,
            &rule,
            a.max_rounds,
            &final_stop_reason,
            plan_state,
            overlay_id,
            &changed_files,
            line_counts,
            &rounds,
            &survey_metrics,
            &plan_metrics,
            &apply_metrics,
            &coordinator_metrics,
            &tracks,
            &frozen,
            final_fold.as_ref(),
            &pinned_by,
            final_edit_set.as_ref().map_or(&[], |(_, set)| set.residue.as_slice()),
            comparison.as_ref(),
        );
        let text = json::write_pretty(&doc)
            .map_err(|e| Failure::Input(format!("migrate run: summary json: {e}")))?;
        write_file_atomic(summary_path, text.as_bytes())?;
    }

    let _ = writeln!(
        out,
        "migrate run: {} round(s) ({final_stop_reason}), plan {plan_state}, {} changed file(s), {} #line, {} line-shifting edit(s), {} frozen, {unfrozen_failed} unfrozen-failed, closed_world {}",
        rounds.len(),
        changed_files.len(),
        line_counts.directives,
        line_counts.shifted_edits,
        frozen.len(),
        plan.closed_world,
    );
    Ok(if final_stop_reason == "fold_error" { status::FINDINGS } else { status::OK })
}

type JudgedImage = (Digest, std::sync::Arc<slip_model::overlay::Overlay>, slip_apply::LineCounts);

struct StagePlan {
    rounds: Vec<RoundSummary>,
    tracks: Vec<UnitTrack>,
    final_stop_reason: String,
    final_edit_set: Option<(Digest, EditSet)>,
    final_fold: Option<FoldOutput>,
    final_retained: RetainedSpellings,
    final_heads: HeadObligations,
    final_judged: Option<JudgedImage>,
    frozen: BTreeMap<Digest, FrozenMapFailure>,
    pinned_by: BTreeMap<Digest, BTreeSet<String>>,
    plan_metrics: PhaseMetrics,
    pins: BTreeSet<Digest>,
    judge: judge::Driver,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum StageKind {
    #[default]
    Floor,
    Lift,
}

#[derive(Default)]
struct StageStart {
    kind: StageKind,
    round_offset: u64,
    judge: judge::Driver,
    pins: BTreeSet<Digest>,
}

impl StagePlan {
    fn movers(&self) -> u64 {
        self.rounds.last().map_or(0, |last| last.movers)
    }

    fn accepted(&self) -> bool {
        matches!(self.final_stop_reason.as_str(), "refusal_free" | "residue")
            && self.final_edit_set.as_ref().is_some_and(|(_, set)| {
                set.state == SetState::Accepted
                    && self.final_fold.as_ref().is_some_and(|fold| {
                        unvouched_edit(set, &fold.frozen_explain, &self.tracks).is_none()
                    })
            })
    }
}

struct StageSummary {
    moved: u64,
    plan_wall_ns: u64,
    round_details: Vec<Value>,
    forwarders: Value,
    accepted: bool,
    stop_reason: String,
    overlay: Option<Digest>,
    verdicts: Value,
    statements: Value,
    regressed: Vec<Digest>,
}

impl StageSummary {
    fn of(stage: &StagePlan, overlay: Option<Digest>) -> Self {
        Self {
            moved: stage.movers(),
            plan_wall_ns: stage.plan_metrics.wall_ns,
            round_details: stage.rounds.iter().map(round_to_json).collect(),
            forwarders: stage.final_fold.as_ref().map_or(Value::Null, |fold| {
                let owned = (fold.mover_units.len() + fold.stayer_units.len()) as u64;
                forwarder_summary(fold, stage.rounds.last(), true, owned)
            }),
            accepted: stage.accepted(),
            stop_reason: stage.final_stop_reason.clone(),
            overlay,
            verdicts: Value::Null,
            statements: Value::Null,
            regressed: Vec::new(),
        }
    }

    fn unavailable(reason: &str) -> Self {
        Self {
            moved: 0,
            plan_wall_ns: 0,
            round_details: Vec::new(),
            forwarders: Value::Null,
            accepted: false,
            stop_reason: reason.to_owned(),
            overlay: None,
            verdicts: Value::Null,
            statements: Value::Null,
            regressed: Vec::new(),
        }
    }

    fn json(&self) -> Value {
        json_obj(vec![
            ("moved", json_u64(self.moved)),
            ("plan_wall_ns", json_u64(self.plan_wall_ns)),
            ("rounds", json_u64(self.round_details.len() as u64)),
            ("round_details", Value::Array(self.round_details.clone())),
            ("forwarders", self.forwarders.clone()),
            ("accepted", Value::Bool(self.accepted)),
            ("stop_reason", Value::Str(self.stop_reason.clone())),
            ("overlay", self.overlay.map_or(Value::Null, |id| Value::Str(id.to_string()))),
            ("verdicts", self.verdicts.clone()),
            ("advertisement", self.statements.clone()),
            (
                "regressed",
                Value::Array(self.regressed.iter().map(|id| Value::Str(id.to_string())).collect()),
            ),
        ])
    }
}

struct StageComparison {
    floor: StageSummary,
    lift: StageSummary,
    result: &'static str,
}

fn build_stage_image(store: &Store, stage: &mut StagePlan) -> Result<JudgedImage> {
    if let Some(image) = stage.final_judged.take() {
        return Ok(image);
    }
    let (id, set) = stage.final_edit_set.as_ref().expect("accepted stage has an edit set");
    build_final_image(
        store,
        *id,
        set,
        std::mem::take(&mut stage.final_retained),
        &stage.final_heads,
    )
}

fn build_final_image(
    store: &Store,
    set_id: Digest,
    edit_set: &EditSet,
    retained: RetainedSpellings,
    heads: &HeadObligations,
) -> Result<JudgedImage> {
    let blobs = StoreBlobs(store);
    let kept = kept_spellings(edit_set, retained)?;
    let heads = head_obligations(edit_set, heads)?;
    let (built, counts) =
        slip_apply::build_counted(edit_set, set_id, &DiskFiles, &kept, &heads, &mut |_, bytes| {
            blobs.put(bytes).map(|_| ())
        })
        .map_err(|e| Failure::Input(format!("migrate run: build overlay: {e:?}")))?;
    let id = store
        .publish_object(Object::Overlay, &built.to_bytes())
        .map_err(|e| commands::store_failure(store.root(), &e))?;
    Ok((id, std::sync::Arc::new(built), counts))
}

struct Planner<'a> {
    args: &'a MigrateRunArgs,
    store: &'a Store,
    plan: &'a slip_model::Plan,
    plan_id: Digest,
    selected: &'a [Observer],
    sel_indices: &'a [usize],
    rule: &'a MigrateRule,
    ownership: &'a Ownership,
    survey_shards: &'a KeyedShards<'a>,
    strict_surveys: &'a KeyedShards<'a>,
    survey_round: u64,
    fact_placement: &'a placement::Prepared,
    policy: &'a Policy,
    files_id: Digest,
    transform_id: Digest,
    transform: &'a Transform,
}

#[allow(
    clippy::too_many_lines,
    reason = "keeps the existing fold, map, reduce and adopt cycle together"
)]
fn run_stage(
    context: &Planner<'_>,
    mut tracks: Vec<UnitTrack>,
    start: StageStart,
    placement_report: &mut placement::Report,
    err: &mut dyn Write,
) -> Result<Option<StagePlan>> {
    let &Planner {
        args: a,
        store,
        plan,
        plan_id,
        selected,
        sel_indices,
        rule,
        ownership,
        survey_shards,
        strict_surveys,
        survey_round,
        fact_placement,
        policy,
        files_id,
        transform_id,
        transform,
    } = context;
    // ----- Phase 2: multi-round fold -> plan -> reduce -> pin loop -----------
    let plan_start = Instant::now();
    let mut plan_peaks = WorkerPeaks::default();
    let mut pins = RunPins { adopted: start.pins, ..RunPins::default() };
    // WP-404: per pin, the classes of the sites that pinned it in the round it joined
    // (`PinsByClass::key_classes`), for the stayer census.
    let mut pinned_by: BTreeMap<Digest, BTreeSet<String>> = BTreeMap::new();
    let mut frozen = BTreeMap::new();
    // WP-361: the directive fallback set, by real path and offset. It only grows.
    let mut fallback: BTreeSet<(Vec<u8>, u64)> = BTreeSet::new();
    let mut rounds: Vec<RoundSummary> = Vec::new();
    let mut final_stop_reason = "no_rounds".to_owned();
    let mut final_edit_set: Option<(Digest, EditSet)> = None;
    let mut final_fold: Option<FoldOutput> = None;
    let mut final_retained = RetainedSpellings::new();
    let mut final_heads = HeadObligations::new();
    let mut final_judged = None;
    let mut judge_driver = start.judge;
    let lift = start.kind == StageKind::Lift;
    let mut forwarder_state = lift.then(ForwarderState::default);

    let blob_store = StoreFactBlobs(store);
    let file_source = DiskFileSource;
    let part_loader = StoreBasisParts(store);

    // The floor may refold after growing the directive fallback set (WP-361).
    // The lift may refold after an exact judge pass restores a forwarder tie
    // within its separate forwarder budget.
    let mut growth_rounds = 0u64;
    let census_requested = std::env::var_os("SLIP_PLACEMENT_HAZARD_CENSUS").as_deref()
        == Some(std::ffi::OsStr::new("1"));
    let mut stage_round = 0u64;
    while stage_round < a.max_rounds.saturating_add(growth_rounds) {
        stage_round += 1;
        let round = start
            .round_offset
            .checked_add(stage_round)
            .ok_or_else(|| Failure::Input("migrate run: round exceeds u64".into()))?;
        let round_start = Instant::now();
        for track in &mut tracks {
            track.rounds.push(UnitRound { round, ..UnitRound::default() });
        }
        let mut fold_opts =
            FoldOptions::new(rule.clone(), ownership.clone(), Wraps::Wired, Derived::Unwired);
        fold_opts.unlisted_readonly = a.unlisted_readonly;
        fold_opts.policy = policy.clone();
        fold_opts.pins = pins.adopted.iter().copied().collect();
        fold_opts.frozen.clone_from(&frozen);
        fold_opts.forwarders.clone_from(&forwarder_state);
        fold_opts.directive_fallback = DirectiveFallback {
            sites: fallback
                .iter()
                .chain(judge_driver.pair_origins())
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        };

        let fold_out = match fold(survey_shards, &blob_store, &file_source, &mut fold_opts) {
            Ok(fo) => fo,
            Err(e @ slip_reduce::fold::FoldError::UnlistedDeclaringFiles { .. }) => {
                let _ = writeln!(err, "slip: migrate run: {e}");
                return Ok(None);
            }
            Err(e) => {
                let reason = fold_kind(&e).to_owned();
                let _ = writeln!(err, "slip: migrate run: {e}");
                let rs = RoundSummary {
                    round,
                    stop_reason: "fold_error".to_owned(),
                    planned: 0,
                    unparsed: tracks.iter().filter(|t| t.round0_status != Status::Ok).count()
                        as u64,
                    edits: 0,
                    edit_set_state: None,
                    edit_set_id: None,
                    basis_id: None,
                    basis_verified: false,
                    stay_set_size: 0,
                    pins_added: 0,
                    pins_total: pins.adopted.len() as u64,
                    frozen_added: 0,
                    frozen_total: frozen.len() as u64,
                    fallback_added: 0,
                    fallback_total: fallback.len() as u64,
                    s8_units: 0,
                    movers: 0,
                    stayers: 0,
                    forwarder_declarations: 0,
                    forwarder_names: 0,
                    forwarder_entities: 0,
                    forwarder_sites: 0,
                    forwarder_routes: 0,
                    forwarder_reinstated: 0,
                    forwarder_poi_before_seam: 0,
                    physical_friend_links: 0,
                    stay_seeds_by_rule: BTreeMap::new(),
                    t2_entities: Vec::new(),
                    sites_by_reason: BTreeMap::new(),
                    pin_none_by_reason: BTreeMap::new(),
                    pin_none_files: 0,
                    pins_per_use: 0,
                    pins_hf_only: 0,
                    hf_roots: 0,
                    hf_uncovered_stayers: 0,
                    hf_uncovered_macro_stayers: 0,
                    hf_span_roots: 0,
                    macro_held: 0,
                    macro_block_new_pins: BTreeMap::new(),
                    macro_pin_none: BTreeMap::new(),
                    macro_edited_t1: 0,
                    macro_edited_t2: 0,
                    block_refusals: BTreeMap::from([(reason.clone(), tracks.len() as u64)]),
                    requalify_refusals: BTreeMap::new(),
                    contested: BTreeMap::new(),
                    indeterminate: BTreeMap::new(),
                    h_violation: 0,
                    stay_not_honoured: 0,
                    wraps: 0,
                    wrap_causes: BTreeMap::new(),
                    placement_assumptions: BTreeMap::new(),
                    placement_hazards: None,
                    judge: (a.judge_rounds > 0).then(judge::Counts::default),
                    fold_error: Some(reason.clone()),
                    fold_error_detail: Some(e.to_string()),
                    blocked_by_fold: tracks.len() as u64,
                    wall_ns: elapsed_ns(round_start),
                    peaks: WorkerPeaks::default(),
                };
                for t in &mut tracks {
                    t.refuse(reason.clone());
                }
                write_round_record(a.rounds_dir.as_deref(), &rs)?;
                rounds.push(rs);
                "fold_error".clone_into(&mut final_stop_reason);
                final_edit_set = None;
                final_fold = None;
                break;
            }
        };
        forwarder_state.clone_from(&fold_opts.forwarders);
        let forwarders = forwarders::Forwarders::from_fold(&fold_out, rule)?;

        // Publish basis parts and basis root.
        for (id, bytes) in &fold_out.parts_bytes {
            if !store.blob_path(id).is_file() {
                let stored = store
                    .publish_blob(bytes)
                    .map_err(|e| commands::store_failure(store.root(), &e))?;
                debug_assert_eq!(stored, *id);
            }
        }
        let basis_bytes = fold_out.basis.to_bytes();
        let basis_id = store
            .publish_blob(&basis_bytes)
            .map_err(|e| commands::store_failure(store.root(), &e))?;
        write_store_file_atomic(store, &format!("basis.{round}"), &basis_bytes)?;
        write_store_file_atomic(
            store,
            &format!("stay-explain.{round}"),
            stay_explain_text(&fold_out).as_bytes(),
        )?;
        write_store_file_atomic(
            store,
            &format!("frozen-explain.{round}"),
            fold_out.frozen_explain.to_text().as_bytes(),
        )?;

        // Scratch directory for per-observer requalify site proposals (`ContestTally`).
        let scratch = store.scratch_dir().map_err(|e| commands::store_failure(store.root(), &e))?;
        let sites_dir = scratch.join(format!("migrate-sites-r{round}"));
        fs::create_dir(&sites_dir)
            .map_err(|e| Failure::Input(format!("{}: {e}", sites_dir.display())))?;
        let census_enabled = if census_requested {
            match fs::File::create(sites_dir.join(placement_census::MARKER)) {
                Ok(_) => true,
                Err(e) => {
                    let _ = writeln!(err, "slip: placement census: {e}");
                    false
                }
            }
        } else {
            false
        };

        let mut map = |round, dir: &Path, judge| {
            run_plan_map(
                store,
                &plan_id,
                selected,
                round,
                rule,
                files_id,
                basis_id,
                transform_id,
                dir,
                judge,
                &a.run,
                err,
            )
        };
        let planned = (|| {
            let allowed = placement_report.prepare(round, &sites_dir, selected, |probe, dir| {
                map(probe, dir, false).map(drop)
            })?;
            if placement_report.enabled() {
                fact_placement.write_for_map(&sites_dir)?;
            }
            let summary = map(round, &sites_dir, a.judge_rounds > 0)?;
            placement_report.validate_plan(&sites_dir, selected, &allowed)?;
            Ok(summary)
        })();
        let map_summary = match planned {
            Ok(s) => s,
            Err(e) => {
                let _ = fs::remove_dir_all(&sites_dir);
                return Err(e);
            }
        };

        let round_peaks = WorkerPeaks::from_run(&map_summary.run);
        plan_peaks.max = plan_peaks.max.max(round_peaks.max);
        plan_peaks.sum = plan_peaks.sum.max(round_peaks.sum);

        // Collect per-observer shards, requalify counters, indeterminate causes, and ContestTally.
        let mut tally = ContestTally::default();
        let mut retained = RetainedSpellings::new();
        let mut heads = HeadObligations::new();
        let mut planned = 0u64;
        let mut unparsed = 0u64;
        let mut h_violation = 0u64;
        let mut indeterminate: BTreeMap<String, u64> = BTreeMap::new();
        let mut placement_assumptions = BTreeMap::new();
        let mut requalify_refusals: BTreeMap<String, u64> = BTreeMap::new();
        let mut t2_sites = BTreeSet::new();
        let mut residue_proposals =
            (a.residue_budget != 0 || a.judge_rounds > 0).then(ResidueProposals::default);
        let mut judge_offers = (a.judge_rounds > 0).then(judge_sites::Offers::default);

        for (obs, track) in selected.iter().zip(tracks.iter_mut()) {
            track.proposed_edits_last_round = false;
            let shard_bytes = store
                .read_shard(&plan_id, Phase::Map, round, &obs.id)
                .map_err(|e| commands::store_failure(store.root(), &e))?;
            let shard_id = judge_offers
                .as_ref()
                .and(shard_bytes.as_deref())
                .map(slip_model::formats::content_id)
                .transpose()
                .map_err(|e| Failure::Input(format!("migrate run: map shard id: {e}")))?;
            let Some(shard) = track.decode_plan_shard(round, shard_bytes)? else {
                unparsed += 1;
                continue;
            };
            if shard.outcome.status == Status::Ok {
                if !fact_placement.survey_inputs_match(&obs.id, shard.inputs.as_deref()) {
                    return Err(Failure::Input(format!(
                        "migrate run: qualified survey inputs changed for observer {}",
                        obs.id,
                    )));
                }
                planned += 1;
                let sites_file = sites_dir.join(format!("{}.sites", obs.id));
                let raw = fs::read(&sites_file)
                    .map_err(|e| Failure::Input(format!("{}: {e}", sites_file.display())))?;
                let sites = crate::worker::decode_site_proposals(&raw).map_err(Failure::Input)?;
                if let (Some(offers), Some(id)) = (&mut judge_offers, shard_id) {
                    let path = sites_dir.join(format!("{}.judge", obs.id));
                    match fs::read(&path) {
                        Ok(raw) => offers.add(&shard, id, &raw).map_err(Failure::Input)?,
                        // This reader remains in the input set but offers no rung.
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => {
                            return Err(Failure::Input(format!("{}: {e}", path.display())));
                        }
                    }
                }
                tally.add(&sites);
                if let Some(evidence) = track.rounds.last_mut() {
                    record_proposals(
                        &sites,
                        shard.edits.as_ref(),
                        evidence,
                        &mut retained,
                        &mut heads,
                        residue_proposals.as_mut(),
                    );
                    let dropped = evidence.rq_dropped.values().sum::<u64>();
                    if dropped != 0 {
                        *requalify_refusals.entry("rq_unemitted".to_owned()).or_insert(0) +=
                            dropped;
                        track.refuse("rq_unemitted".to_owned());
                    }
                }
            } else {
                unparsed += 1;
                let cause = if shard.outcome.message.starts_with("unplanned_refusal:") {
                    "unplanned_refusal"
                } else {
                    "map_failed"
                };
                track.map_failed(cause, shard.outcome.message.clone());
            }
            if let Some(inputs) = &shard.inputs {
                for f in inputs {
                    track.inputs.insert(f.path.clone());
                }
            }
            for c in &shard.counters {
                if c.name == "m4.rq.h_violation" {
                    h_violation += c.value;
                    if let Some(evidence) = track.rounds.last_mut() {
                        evidence.h_violation = c.value;
                    }
                } else if let Some(cause) = c.name.strip_prefix("digest.indeterminate.") {
                    if c.value > 0 {
                        *indeterminate.entry(cause.to_owned()).or_insert(0) += c.value;
                        if let Some(evidence) = track.rounds.last_mut() {
                            evidence.digest_indeterminate.insert(cause.to_owned(), c.value);
                        }
                    }
                } else if let Some(name) = c.name.strip_prefix("m4.w1.placement_assumption.") {
                    let tag = match name {
                        "a1_a3_unresolvable" => "A1/A3'-unresolvable",
                        "a2_platform" => "A2'-platform",
                        "r1_transitive_lex" => "R1-transitive-lex",
                        "a4_guard_reentry" => "A4-guard-reentry",
                        "a6_observed_configurations" => "A6-observed-configurations",
                        _ => name,
                    };
                    *placement_assumptions.entry(tag.to_owned()).or_insert(0) += c.value;
                } else if (c.name == "m4.rq.p0_split"
                    || c.name == "m4.rq.p0_view_split"
                    || c.name == "m4.rq.pin_none.no_unit_holder"
                    || c.name == "m4.rq.pin_none.units_stay")
                    && c.value > 0
                {
                    *requalify_refusals.entry(c.name.clone()).or_insert(0) += c.value;
                } else if let Some(cause) = c.name.strip_prefix("m4.rq.t2.")
                    && !T2_TALLIES.contains(&cause)
                    && c.value > 0
                {
                    // A tier-2 site refused by its fates or a guard (WP-373).
                    *requalify_refusals.entry(c.name.clone()).or_insert(0) += c.value;
                }
            }
            if let Some(edits) = &shard.edits {
                t2_sites.extend(slip_refactor::relocate::harness::t2_claim_sites([edits]));
                for claim in &edits.claims {
                    match claim.stance {
                        Stance::Replace => {
                            track.proposed_edits_last_round = true;
                        }
                        Stance::Refuse => {
                            track.refuse(claim.reason.name().to_owned());
                        }
                        Stance::Keep | Stance::Unresolved => {}
                    }
                }
            }
        }
        let placement_hazards = if census_enabled {
            match placement_census::collect(store, &sites_dir, round, selected) {
                Ok(summary) => Some(summary),
                Err(e) => {
                    let _ = writeln!(err, "slip: placement census: {e}");
                    None
                }
            }
        } else {
            None
        };
        let _ = fs::remove_dir_all(&sites_dir);

        let failed: BTreeSet<_> = tracks
            .iter()
            .filter(|track| track.final_map_failure().is_some())
            .map(|track| track.observer)
            .collect();
        let newly_failed = failed.iter().any(|id| !frozen.contains_key(id));
        let round_shards = StoreShards::new(store, plan_id, plan, round, sel_indices);
        match verify_basis_with_surveys(
            &fold_out.basis,
            &part_loader,
            &round_shards,
            FailedMapSurveys { shards: survey_shards, round: survey_round, failed: &failed },
            &blob_store,
            &mut fold_opts,
        ) {
            Ok(BasisCheckOutcome::Fresh(_)) => {}
            Ok(BasisCheckOutcome::Stale(detail)) => {
                return Err(Failure::Input(format!(
                    "migrate run: round {round} basis stale: {detail}"
                )));
            }
            Err(e) => {
                return Err(Failure::Input(format!(
                    "migrate run: round {round} verify_basis: {e}"
                )));
            }
        }

        // Reduce round shards into an EditSet via product reduce_round.
        let threads = a.run.jobs.unwrap_or(1).max(1);
        let (mut edit_set_id, mut edit_set, _) = reduce_round(
            store,
            plan_id,
            plan,
            round,
            sel_indices,
            (transform_id, transform),
            threads,
        )
        .map_err(crate::transform::failure)?;

        let mut judge_counts = judge::Counts {
            forwarder_refusals: forwarders.map_refusals(&edit_set),
            ..judge::Counts::default()
        };
        final_judged = None;
        if (lift || judge_offers.is_some())
            && judge_counts.forwarder_refusals.is_empty()
            && failed.is_empty()
            && selected.len() == plan.observers.len()
            && tracks.iter().all(|t| t.round0_status == Status::Ok)
        {
            let mut offers = judge_offers.unwrap_or_default();
            let empty = BTreeSet::new();
            offers.add_readers(&tracks);
            let observed = selected.iter().map(|o| o.id).collect();
            let basis = judge::Basis {
                store,
                plan,
                plan_id,
                selected,
                selection: sel_indices,
                request: (transform_id, transform),
                round,
                args: a,
                ordinary: &edit_set,
                directive_fallback: &fallback,
                tracks: &tracks,
                retained: &retained,
                heads: &heads,
                forwarders: &forwarders,
            };
            let (winner, metrics) = basis.run(
                &offers,
                &observed,
                residue_proposals.as_ref().map_or(&empty, |p| &p.dropped),
                || build_declared(rule, ownership, &fold_out, store, strict_surveys, &forwarders),
                &mut judge_driver,
                err,
            )?;
            judge_counts = metrics;
            if let Some(winner) = winner {
                edit_set_id = winner.set_id;
                edit_set = winner.set;
                final_judged = winner.final_image;
                if final_judged.is_some() {
                    requalify_refusals.remove("rq_unemitted");
                    for track in &mut tracks {
                        if let Some(evidence) = track.rounds.last_mut()
                            && winner.sites.iter().any(|s| track.inputs.contains(&s.file.path))
                        {
                            evidence.refusal_reasons.remove("rq_unemitted");
                        }
                    }
                }
            }
        }

        if final_judged.is_some() {
            fallback.extend(judge_driver.accept_pairs());
        } else if judge_counts.pair_fallback.is_empty() {
            judge_driver.pin_unchecked_pairs(&mut judge_counts);
        }

        let mut counts = count_edit_set_refusals(&edit_set);
        for (k, v) in requalify_refusals {
            *counts.requalify_refusals.entry(k).or_insert(0) += v;
        }
        if tally.contested() > 0 {
            *counts.contested.entry("rq_contested".to_owned()).or_insert(0) += tally.contested();
        }
        if tally.contested_h() > 0 {
            *counts.contested.entry("rq_contested_h".to_owned()).or_insert(0) +=
                tally.contested_h();
        }
        let t2_contested = slip_refactor::relocate::harness::t2_contested(&edit_set, &t2_sites);
        if t2_contested > 0 {
            *counts.contested.entry("m4.rq.t2.contested".to_owned()).or_insert(0) += t2_contested;
        }

        // Attribute edit-set refusals to every observer whose inputs contain the refused file.
        attribute_edit_set_refusals(&edit_set, &mut tracks);

        // WP-361: a contest over a directive's image adds the directive to the
        // fallback set and pins nothing.
        let mut contests = directive_contests(&edit_set)
            .new_only(&fallback.iter().chain(judge_driver.pair_origins()).cloned().collect());
        contests.sites.retain(|site| !judge_counts.pair_fallback.contains(site));
        let mut deferred = judge::places(&edit_set, &judge_counts.deferred);
        deferred.extend(forwarders.refused_sites(&edit_set, &judge_counts.forwarder_refusals));
        let mut refusal_pins = collect_refusal_pins_deferring(&edit_set, &contests, &deferred);
        let pair_blocked = pins.collect_judge_pair_pins(&mut refusal_pins, &judge_counts);
        let lift_unchecked = lift && final_judged.is_none();
        let at_limit = stage_round == a.max_rounds.saturating_add(growth_rounds);
        let dropped = counts.requalify_refusals.contains_key("rq_unemitted");
        if lift
            && !judge_counts.diagnosed_readers.is_empty()
            && judge_counts.forwarder_refusals.is_empty()
            && !matches!(
                next_stage_step(
                    &refusal_pins,
                    &pins.adopted,
                    newly_failed,
                    dropped,
                    at_limit,
                    a.max_pins,
                    start.kind,
                ),
                Step::Continue(_)
            )
        {
            // Ordinary repairs have had their turn. Only the undecided
            // reader or the diagnosed file can request additional ties.
            judge_counts.forwarder_refusals =
                forwarders.pairs_in_files(&judge_counts.diagnosed_files);
            if judge_counts.forwarder_refusals.is_empty() {
                judge_counts.forwarder_refusals =
                    forwarders.pairs_seen_by(&judge_counts.diagnosed_readers, &tracks);
            }
        }
        let reinstated = forwarder_state.as_mut().map_or(0, |state| {
            state.reinstate(judge_counts.forwarder_refusals.iter().map(|(&pair, &why)| (pair, why)))
        }) as u64;
        refusal_pins.fallback_grows |= reinstated > 0;
        let forwarder_refold =
            reinstated > 0 && (1..=a.forwarder_rounds).contains(&judge_counts.forwarder_passes);
        if let Some(state) = &forwarder_state {
            write_store_file_atomic(
                store,
                &format!("forwarders-explain.{round}"),
                forwarders
                    .record(
                        &judge_counts.forwarder_refusals,
                        final_judged.is_some(),
                        &judge_counts.forwarder_uses,
                        &tracks,
                        state,
                        &judge_counts.forwarder_targets,
                    )
                    .as_bytes(),
            )?;
        }
        let [
            forwarder_declarations,
            forwarder_names,
            forwarder_entities,
            forwarder_sites,
            forwarder_routes,
        ] = forwarders.counts(&judge_counts.forwarder_uses);
        let by_class = pins_by_class_deferring(&edit_set, &contests, &deferred);
        let split = if !lift && refusal_pins.fallback_grows {
            PinSplit::default()
        } else {
            by_class.split(&pins.adopted)
        };
        write_store_file_atomic(
            store,
            &format!("pins-explain.{round}"),
            pins_explain_text(&edit_set, &by_class).as_bytes(),
        )?;
        let mut pins_added = 0u64;
        let mut macro_held = 0u64;
        let mut macro_block_new_pins = BTreeMap::new();
        let mut frozen_added = 0u64;
        let mut fallback_added = 0u64;
        let owned = fold_out.mover_units.len() as u64 + fold_out.stayer_units.len() as u64;
        let kill = lift && forwarder_entities.saturating_mul(10) > owned;
        let step = if kill {
            Step::Stop("forwarder_limit")
        } else {
            next_stage_step(
                &refusal_pins,
                &pins.adopted,
                newly_failed,
                dropped,
                at_limit && !forwarder_refold,
                a.max_pins,
                start.kind,
            )
        };
        let step = match step {
            Step::Stop("refusal_free" | "stuck" | "pin_none" | "rq_unemitted")
                if lift && (lift_unchecked || !judge_counts.diagnosed_readers.is_empty()) =>
            {
                Step::Stop("lift_blocked")
            }
            other => other,
        };
        let stop_reason = match step {
            Step::Stop("pin_none")
                if a.residue_budget != 0
                    && judge_counts.deferred.is_empty()
                    && let Some(proposals) = &residue_proposals =>
            {
                let readers = residue_readers(&edit_set, &tracks);
                let (id, candidate, _) = reduce_round_with_residue(
                    store,
                    plan_id,
                    plan,
                    round,
                    sel_indices,
                    (transform_id, transform),
                    threads,
                    Some(&ResidueOptions {
                        budget: a.residue_budget,
                        readers: &readers,
                        expected: &proposals.expected,
                        dropped: &proposals.dropped,
                    }),
                )
                .map_err(crate::transform::failure)?;
                if candidate.residue.is_empty() {
                    "pin_none".to_owned()
                } else {
                    edit_set_id = id;
                    edit_set = candidate;
                    "residue".to_owned()
                }
            }
            Step::Stop(reason) => reason.to_owned(),
            Step::Continue(new_pins) => {
                pins_added = new_pins.len() as u64;
                macro_held = new_pins.iter().filter(|k| by_class.macro_only(k)).count() as u64;
                for (&cause, keys) in &fold_out.macro_block_pins {
                    let held = new_pins.iter().filter(|key| keys.contains(key)).count() as u64;
                    if held > 0 {
                        macro_block_new_pins.insert(cause.to_owned(), held);
                    }
                }
                for k in &new_pins {
                    pinned_by.entry(*k).or_insert_with(|| {
                        let mut classes = by_class.key_classes(k);
                        if pins.pairs.contains(k) {
                            classes.insert("directive_visibility_unknown".to_owned());
                        }
                        classes
                    });
                }
                pins.adopted.extend(new_pins);
                if lift || !refusal_pins.fallback_grows {
                    pins.pairs.clear();
                }
                let before = fallback.len();
                fallback.extend(contests.sites);
                fallback_added =
                    (fallback.len() - before + judge_counts.pair_fallback.len()) as u64;
                if forwarder_refold || (!lift && fallback_added > 0) {
                    growth_rounds += 1;
                }
                frozen_added = join_failed_maps(&mut frozen, &tracks, round);
                "continue".to_owned()
            }
        };
        let macro_edits = macro_edits_by_tier(&edit_set);
        let fold_count =
            |name: &str| fold_out.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value);

        let rs = RoundSummary {
            round,
            stop_reason: stop_reason.clone(),
            planned,
            unparsed,
            edits: edit_set.edits.len() as u64,
            edit_set_state: Some(edit_set.state.name().to_owned()),
            edit_set_id: Some(edit_set_id.to_string()),
            basis_id: Some(basis_id.to_string()),
            basis_verified: true,
            stay_set_size: fold_out.stay_set.entries.len() as u64,
            pins_added,
            pins_total: pins.adopted.len() as u64,
            frozen_added,
            frozen_total: frozen.len() as u64,
            fallback_added,
            fallback_total: (fallback.len() + judge_driver.pair_origins().count()) as u64,
            s8_units: fold_out.frozen_explain.s8_units,
            movers: fold_count("m4.fold.movers"),
            stayers: fold_count("m4.fold.stayers"),
            forwarder_declarations,
            forwarder_names,
            forwarder_entities,
            forwarder_sites,
            forwarder_routes,
            forwarder_reinstated: reinstated,
            forwarder_poi_before_seam: fold_count("forwarders.poi_before_seam"),
            physical_friend_links: fold_out.physical_friend_links,
            stay_seeds_by_rule: stay_seeds_by_rule(&fold_out.stay_set),
            t2_entities: fold_out.t2_entities.clone(),
            // WP-404: the `spell_rejected` sites by code beside the class's total.
            sites_by_reason: by_class
                .classes
                .iter()
                .map(|(c, e)| (c.clone(), e.0))
                .chain(by_class.spell.iter().map(|(c, n)| (c.clone(), *n)))
                .collect(),
            pin_none_by_reason: by_class
                .classes
                .iter()
                .filter(|(_, e)| e.1 > 0)
                .map(|(c, e)| (c.clone(), e.1))
                .collect(),
            pin_none_files: by_class.pin_none_files.len() as u64,
            pins_per_use: split.per_use,
            pins_hf_only: split.hf_only,
            hf_roots: split.hf_roots,
            hf_uncovered_stayers: fold_count("m4.fold.hf_uncovered_stayers"),
            hf_uncovered_macro_stayers: fold_count("m4.fold.hf_uncovered_macro_stayers"),
            hf_span_roots: fold_count("m4.fold.hf_span_roots"),
            macro_held,
            macro_block_new_pins,
            macro_pin_none: by_class.macro_pin_none.clone(),
            macro_edited_t1: macro_edits.tier1,
            macro_edited_t2: macro_edits.tier2,
            block_refusals: counts.block_refusals,
            requalify_refusals: counts.requalify_refusals,
            contested: counts.contested,
            indeterminate,
            h_violation,
            stay_not_honoured: counts.stay_not_honoured,
            wraps: counts.wraps,
            wrap_causes: counts.wrap_causes,
            placement_assumptions,
            placement_hazards,
            judge: (a.judge_rounds > 0 || lift).then_some(judge_counts),
            fold_error: None,
            fold_error_detail: None,
            blocked_by_fold: 0,
            wall_ns: elapsed_ns(round_start),
            peaks: round_peaks,
        };
        write_round_record(a.rounds_dir.as_deref(), &rs)?;
        rounds.push(rs);

        // Pair pins must be adopted and re-folded before this image may be
        // applied. On a pin or round limit report the stop with an empty image.
        final_edit_set = if (pair_blocked || lift_unchecked || kill) && stop_reason != "continue" {
            for track in &mut tracks {
                let reason =
                    if lift_unchecked { "lift_unchecked" } else { "directive_visibility_unknown" };
                track.mark_withheld_edits(reason);
            }
            None
        } else {
            Some((edit_set_id, edit_set))
        };
        final_fold = Some(fold_out);
        final_retained = retained;
        final_heads = heads;
        final_stop_reason = stop_reason;

        if final_stop_reason != "continue" {
            break;
        }
    }

    let plan_metrics = PhaseMetrics { wall_ns: elapsed_ns(plan_start), peaks: plan_peaks };

    Ok(Some(StagePlan {
        rounds,
        tracks,
        final_stop_reason,
        final_edit_set,
        final_fold,
        final_retained,
        final_heads,
        final_judged,
        frozen,
        pinned_by,
        plan_metrics,
        pins: pins.adopted,
        judge: judge_driver,
    }))
}

fn plan_state(
    stop: &str,
    final_set: Option<&EditSet>,
    unfrozen_failed: usize,
    has_frozen: bool,
) -> &'static str {
    let reducer_refused = final_set.is_some_and(|set| {
        if set.state != SetState::Refused {
            return false;
        }
        // Reduce represents an empty edit set with one NoEdit sentinel.
        // A refusal-free freeze may leave no files to edit.
        let mut causes = set
            .refusals
            .iter()
            .map(|r| r.cause)
            .chain(set.insertions.refusals.iter().map(|r| r.cause));
        !(has_frozen
            && stop == "refusal_free"
            && causes.next() == Some(Cause::NoEdit)
            && causes.next().is_none())
    });
    if stop == "fold_error" || reducer_refused {
        "refused"
    } else if !matches!(stop, "refusal_free" | "residue") || unfrozen_failed != 0 {
        "incomplete"
    } else if stop == "residue" {
        "residue"
    } else if has_frozen {
        "partial"
    } else {
        "complete"
    }
}

/// What the pin loop does after a round (design 09 §11.3, R-loop; WP-295).
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// The run stops for this reason.
    Stop(&'static str),
    /// The run joins these pins (none of them in force yet) and plans again.
    Continue(Vec<Digest>),
}

/// R-loop (WP-295; design 09 §11.3, `spec/migrate.md` §8.3): a round with
/// blocking refusals joins every pin its refusals offer and runs again. It
/// stops with `pin_none` only when no pin is new and some refusal is `pin none`,
/// with `stuck` when no pin is new and none is, with `max_pins` when `max_pins`
/// is given and the new pins would take the pins in force past it, and with
/// `max_rounds` in the last round. A stop with a blocking refusal never applies
/// the set: only an accepted set is applied.
///
/// WP-361: a round whose contests add directives to the fallback set
/// (`RefusalPins::fallback_grows`) takes none of its pins and runs again, even
/// in what would be its last round (it does not count toward `max_rounds`). Its
/// other contests may be the fallback directives' own effects (a use the
/// includers spell differently only because they disagree about a pair), so it
/// re-plans with the grown set first; a pin is taken only in a round where the
/// set does not grow.
#[cfg(test)]
fn next_step(
    refusal_pins: &RefusalPins,
    pins: &BTreeSet<Digest>,
    newly_failed: bool,
    rq_unemitted: bool,
    last_round: bool,
    max_pins: Option<u64>,
) -> Step {
    next_stage_step(
        refusal_pins,
        pins,
        newly_failed,
        rq_unemitted,
        last_round,
        max_pins,
        StageKind::Floor,
    )
}

fn next_stage_step(
    refusal_pins: &RefusalPins,
    pins: &BTreeSet<Digest>,
    newly_failed: bool,
    rq_unemitted: bool,
    last_round: bool,
    max_pins: Option<u64>,
    stage: StageKind,
) -> Step {
    if refusal_pins.fallback_grows && stage == StageKind::Floor {
        return Step::Continue(Vec::new());
    }
    if newly_failed && last_round {
        return Step::Stop("map_incomplete");
    }
    let new_pins: Vec<Digest> = refusal_pins.pin_keys.difference(pins).copied().collect();
    if !new_pins.is_empty() && max_pins.is_some_and(|m| (pins.len() + new_pins.len()) as u64 > m) {
        return Step::Stop("max_pins");
    }
    if refusal_pins.fallback_grows {
        return if last_round { Step::Stop("max_rounds") } else { Step::Continue(new_pins) };
    }
    if newly_failed {
        return Step::Continue(new_pins);
    }
    if !refusal_pins.has_blocking_refusal {
        return Step::Stop(if rq_unemitted { "rq_unemitted" } else { "refusal_free" });
    }
    if new_pins.is_empty() {
        return Step::Stop(if refusal_pins.has_pin_none { "pin_none" } else { "stuck" });
    }
    if last_round {
        return Step::Stop("max_rounds");
    }
    Step::Continue(new_pins)
}

#[derive(Default)]
struct RunPins {
    adopted: BTreeSet<Digest>,
    pairs: BTreeSet<Digest>,
    pair_pin_none: bool,
}

impl RunPins {
    fn collect_judge_pair_pins(
        &mut self,
        refusal_pins: &mut RefusalPins,
        judge_counts: &judge::Counts,
    ) -> bool {
        self.pairs.extend(&judge_counts.pair_pins);
        self.pair_pin_none |= judge_counts.pair_pin_none
            || (!judge_counts.pair_pins.is_empty()
                && judge_counts.pair_pins.is_subset(&self.adopted));
        refusal_pins.fallback_grows |= !judge_counts.pair_fallback.is_empty();
        let pair_blocked = self.pair_pin_none || !self.pairs.is_empty();
        if pair_blocked {
            refusal_pins.has_blocking_refusal = true;
            refusal_pins.has_pin_none |= self.pair_pin_none;
            refusal_pins.pin_keys.extend(self.pairs.iter().copied());
        }
        pair_blocked
    }
}

fn join_failed_maps(
    frozen: &mut BTreeMap<Digest, FrozenMapFailure>,
    tracks: &[UnitTrack],
    round: u64,
) -> u64 {
    let before = frozen.len();
    for track in tracks {
        if let Some(cause) = track.final_map_failure() {
            frozen.entry(track.observer).or_insert_with(|| FrozenMapFailure {
                main_file: track.main_path.clone(),
                round,
                cause: cause.to_owned(),
            });
        }
    }
    (frozen.len() - before) as u64
}

/// Recorded pre-image readers of the refused files in this round.
fn residue_readers(set: &EditSet, tracks: &[UnitTrack]) -> BTreeMap<Vec<u8>, BTreeSet<Digest>> {
    set.refusals
        .iter()
        .filter_map(|r| r.file)
        .chain(set.insertions.refusals.iter().map(|r| r.file))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|i| {
            let path = &set.files[i as usize].path;
            let readers = tracks.iter().filter(|t| t.inputs.contains(path)).map(|t| t.observer);
            (path.clone(), readers.collect())
        })
        .collect()
}

/// Every reader of each listed file is in the final fold's frozen set.
/// A recovered map may contribute claims there. A file read only by failed
/// maps has no legitimate claimant.
fn unvouched_edit<'a>(
    set: &'a EditSet,
    explanation: &FrozenExplain,
    tracks: &[UnitTrack],
) -> Option<&'a [u8]> {
    if explanation.observers.is_empty() {
        return None;
    }
    let mapped: BTreeSet<_> =
        tracks.iter().filter(|t| t.final_map_failure().is_none()).map(|t| t.observer).collect();
    let all: BTreeSet<_> = explanation
        .observers
        .iter()
        .flat_map(|observer| observer.files.iter().map(|f| f.path.as_slice()))
        .collect();
    let vouched: BTreeSet<_> = explanation
        .observers
        .iter()
        .filter(|observer| mapped.contains(&observer.observer))
        .flat_map(|observer| observer.files.iter().map(|f| f.path.as_slice()))
        .collect();
    set.edits
        .iter()
        .map(|edit| edit.file)
        .chain(set.insertions.edits.iter().map(|edit| edit.file))
        .map(|file| set.files[file as usize].path.as_slice())
        .find(|path| all.contains(path) && !vouched.contains(path))
}

/// The pin budget of a run (design 09 §11.3: `--max-pins` defaults to 2% of the
/// movers; WP-295, D-C): the harness records it and keeps measuring past it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PinBudget {
    /// The pins every round added.
    pins_added: u64,
    /// 2% of round 1's movers, rounded up.
    budget: u64,
}

impl PinBudget {
    fn of(rounds: &[RoundSummary]) -> Self {
        let movers = rounds.first().map_or(0, |r| r.movers);
        PinBudget {
            pins_added: rounds.iter().map(|r| r.pins_added).sum(),
            budget: movers.div_ceil(50),
        }
    }

    const fn over(self) -> bool {
        self.pins_added > self.budget
    }
}

/// The macro line of a run (M-0, macro viability §3.5): the entities refused macro
/// sites alone keep in the old root (the pins every round added that only such sites
/// pin), and the last round's refused macro sites with `pin none` (by class) and
/// accepted edits at a macro site by tier (the last round's edit set is the one
/// applied).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct MacroLine {
    held: u64,
    pin_none: BTreeMap<String, u64>,
    edited_t1: u64,
    edited_t2: u64,
}

impl MacroLine {
    fn of(rounds: &[RoundSummary]) -> Self {
        let last = rounds.last();
        MacroLine {
            held: rounds.iter().map(|r| r.macro_held).sum(),
            pin_none: last.map(|r| r.macro_pin_none.clone()).unwrap_or_default(),
            edited_t1: last.map_or(0, |r| r.macro_edited_t1),
            edited_t2: last.map_or(0, |r| r.macro_edited_t2),
        }
    }
}

/// The stay explanation of one round, `stay-explain.<round>` in the store
/// (`spec/harness.md` §6.6; WP-295): a line per file whose use record is incomplete,
/// then a line per lost potential argument-dependent reach (WP-407) as
/// `adl_reach_lost TAB <function name> TAB <function key|pinned> TAB from=<name>=<key>
/// TAB at=<file>@<offset>`, then a line per stay-set entry, sorted by rule, arm, name
/// and key, as
/// `rule TAB arm TAB name TAB key TAB via=<count>:<name>=<key>;… TAB at=<file>@<offset>`.
fn stay_explain_text(fold_out: &FoldOutput) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for f in &fold_out.incomplete_use_files {
        let _ = writeln!(out, "incomplete_use\t{}", String::from_utf8_lossy(f));
    }
    for r in &fold_out.adl_reach_lost {
        let function = match r.function {
            slip_model::migrate::UnitRef::Keyed(k) => k.to_string(),
            slip_model::migrate::UnitRef::Pinned => "pinned".to_owned(),
            slip_model::migrate::UnitRef::Fixed => "fixed".to_owned(),
        };
        let _ = writeln!(
            out,
            "adl_reach_lost\t{}\t{function}\tfrom={}={}\tat={}@{}",
            r.function_name,
            r.from_name,
            r.from,
            String::from_utf8_lossy(&r.file),
            r.site,
        );
    }
    let mut rows: Vec<_> = fold_out.stay_why.iter().collect();
    rows.sort_by(|a, b| (a.rule, &a.arm, &a.name, a.key).cmp(&(b.rule, &b.arm, &b.name, b.key)));
    for w in rows {
        let via: Vec<String> = w
            .via
            .iter()
            .map(|(k, n)| if n.is_empty() { k.to_string() } else { format!("{n}={k}") })
            .collect();
        let at =
            w.at.as_ref()
                .map(|(f, o)| format!("{}@{o}", String::from_utf8_lossy(f)))
                .unwrap_or_default();
        let _ = writeln!(
            out,
            "{}\t{}\t{}\t{}\tvia={}:{}\tat={at}",
            w.rule.map_or("-", stay_rule_name),
            w.arm,
            w.name,
            w.key,
            w.via_count,
            via.join(";"),
        );
    }
    out
}

/// The pin explanation of one round, `pins-explain.<round>` in the store
/// (`spec/harness.md` §6.6; WP-295): a line per refusal class
/// (`class TAB sites=… TAB pin_none=… TAB pins=… TAB only=…`, `only` counting the keys
/// no other class pins), then a line per blocking refused site in the set's order
/// (`site TAB cause TAB reason TAB file TAB lo TAB hi TAB name TAB pins=… TAB obs=… TAB
/// macro=true|false TAB none=… TAB spell=…`, an insertion site's `lo` and `hi` both its
/// offset; WP-295, conv-plan-2 §2; `none` the causes a site with no pin was noted with,
/// comma-separated, else empty, WP-378; `spell` a `spell_rejected` site's codes,
/// comma-separated, else empty, WP-404), then a line per pinned key (`pin TAB key
/// TAB sites=… TAB classes=a,b`), by key.
fn pins_explain_text(
    edit_set: &EditSet,
    p: &slip_refactor::relocate::harness::PinsByClass,
) -> String {
    use slip_model::edits::{PinSite, Place};
    use slip_model::editset::InsertSite;
    use std::fmt::Write as _;
    let mut out = String::new();
    let causes = slip_refactor::relocate::harness::pin_none_causes(edit_set);
    let codes = slip_refactor::relocate::harness::spell_rejected_codes(edit_set);
    for (class, (sites, none, keys)) in &p.classes {
        let only = keys.iter().filter(|k| p.keys.get(*k).is_some_and(|e| e.0.len() == 1)).count();
        let _ = writeln!(
            out,
            "class\t{class}\tsites={sites}\tpin_none={none}\tpins={}\tonly={only}",
            keys.len()
        );
    }
    let mut site_line = |r: SiteRow<'_>, site: Option<PinSite>| {
        let file = r
            .file
            .and_then(|fi| usize::try_from(fi).ok())
            .and_then(|i| edit_set.files.get(i))
            .map_or(String::new(), |f| String::from_utf8_lossy(&f.path).into_owned());
        let pins = site.and_then(|s| edit_set.pins_of(s)).map_or(0, <[_]>::len);
        let none = match r.file {
            Some(file) if pins == 0 => causes
                .get(&Place { file, lo: r.lo, hi: r.hi })
                .map(|c| c.iter().map(String::as_str).collect::<Vec<_>>().join(","))
                .unwrap_or_default(),
            _ => String::new(),
        };
        let spell = spell_column(&codes, &r);
        let _ = writeln!(
            out,
            "site\t{}\t{}\t{file}\t{}\t{}\t{}\tpins={pins}\tobs={}\tmacro={}\tnone={none}\
             \tspell={spell}",
            r.cause.name(),
            r.reason.name(),
            r.lo,
            r.hi,
            r.display.map_or("", String::as_str),
            r.observers,
            r.in_macro,
        );
    };
    for r in edit_set.refusals.iter().filter(|r| r.cause != Cause::NoEdit) {
        let row = SiteRow {
            cause: r.cause,
            reason: r.reason,
            file: r.file,
            lo: r.lo,
            hi: r.hi,
            display: r.display.as_ref(),
            observers: r.observers,
            in_macro: r.macro_site.is_some(),
        };
        site_line(row, r.file.map(|file| PinSite::Range(Place { file, lo: r.lo, hi: r.hi })));
    }
    for r in edit_set.insertions.refusals.iter().filter(|r| r.cause != Cause::NoEdit) {
        let row = SiteRow {
            cause: r.cause,
            reason: r.reason,
            file: Some(r.file),
            lo: r.at,
            hi: r.at,
            display: r.display.as_ref(),
            observers: r.observers,
            in_macro: r.macro_site.is_some(),
        };
        let at = InsertSite { file: r.file, at: r.at, side: r.side, rank: r.rank };
        site_line(row, Some(PinSite::Insert(at)));
    }
    for (k, (classes, sites)) in &p.keys {
        let classes: Vec<&str> = classes.iter().map(String::as_str).collect();
        let _ = writeln!(out, "pin\t{k}\tsites={sites}\tclasses={}", classes.join(","));
    }
    // The refused sites in macros, by macro (design macro-sites §7: "1 macro,
    // 40 sites", not 40 lines): sites, those `pin none`, and their reasons.
    let mut by_macro: BTreeMap<&[u8], (u64, u64, BTreeSet<&str>)> = BTreeMap::new();
    for r in edit_set.refusals.iter().filter(|r| r.cause != Cause::NoEdit) {
        let Some(m) = &r.macro_site else { continue };
        let e = by_macro.entry(m.name.as_slice()).or_default();
        e.0 += 1;
        let site = r.file.map(|file| PinSite::Range(Place { file, lo: r.lo, hi: r.hi }));
        if site.and_then(|s| edit_set.pins_of(s)).is_none_or(<[_]>::is_empty) {
            e.1 += 1;
        }
        let why = if r.cause == Cause::SiteRefused { r.reason.name() } else { r.cause.name() };
        e.2.insert(why);
    }
    for (name, (sites, none, why)) in &by_macro {
        let why: Vec<&str> = why.iter().copied().collect();
        let _ = writeln!(
            out,
            "macro\t{}\tsites={sites}\tpin_none={none}\treasons={}",
            String::from_utf8_lossy(name),
            why.join(",")
        );
    }
    out
}

/// WP-404: a `spell_rejected` site's codes, comma-separated; else empty.
fn spell_column(codes: &BTreeMap<Place, BTreeSet<String>>, r: &SiteRow<'_>) -> String {
    match r.file {
        Some(file) if r.reason == slip_model::edits::Reason::SpellRejected => codes
            .get(&Place { file, lo: r.lo, hi: r.hi })
            .map(|c| c.iter().map(String::as_str).collect::<Vec<_>>().join(","))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// One refused site's columns in `pins-explain.<round>` (see [`pins_explain_text`]).
struct SiteRow<'a> {
    cause: Cause,
    reason: slip_model::edits::Reason,
    file: Option<u64>,
    lo: u64,
    hi: u64,
    display: Option<&'a String>,
    observers: u64,
    in_macro: bool,
}

/// The stay set's entries counted once each, by their first (lowest) rule.
fn stay_seeds_by_rule(stay_set: &slip_model::migrate::StaySetPart) -> BTreeMap<String, u64> {
    let mut out: BTreeMap<String, u64> = BTreeMap::new();
    for e in &stay_set.entries {
        if let Some(&r) = e.reasons.first() {
            *out.entry(stay_rule_name(r).to_owned()).or_insert(0) += 1;
        }
    }
    out
}

/// The `m4.rq.t2.*` counters that tally sites and landings rather than name a
/// refusal's cause (`spec/landed/migrate/WP-373.md`); the rest are causes.
const T2_TALLIES: [&str; 4] = ["landings", "sites", "rung3", "stringized"];

/// The rule's name in the history (`spec/migrate.md` §4.3).
const fn stay_rule_name(r: slip_model::migrate::StayReason) -> &'static str {
    use slip_model::migrate::StayReason;
    match r {
        StayReason::S1Dependency => "S1",
        StayReason::S2DeclaredOnly => "S2",
        StayReason::S3Policy => "S3",
        StayReason::S4Adl => "S4",
        StayReason::S5Collision => "S5",
        StayReason::S6Pin => "S6",
        StayReason::S7Primary => "S7",
        StayReason::S1gGenerated => "S1g",
        StayReason::PhysicalFriend => "PhysicalFriend",
        StayReason::S8Frozen => "S8",
    }
}

/// Runs one round >= 1 map pool under `basis_id` and `transform_id`.
#[allow(clippy::too_many_arguments)]
fn run_plan_map(
    store: &Store,
    plan_id: &Digest,
    selected: &[Observer],
    round: u64,
    rule: &MigrateRule,
    files_id: Digest,
    basis_id: Digest,
    transform_id: Digest,
    sites_dir: &Path,
    collect_judge: bool,
    run_args: &crate::args::RunArgs,
    err: &mut dyn Write,
) -> Result<pool::Summary> {
    let tokens = commands::token_pool(run_args.jobs);
    let options = commands::pool_options(run_args, tokens.jobs(), err);
    let mut worker = commands::worker_command(run_args)?;
    worker.args.push("--survey-from".into());
    worker.args.push(MigrateRule::format_path(&rule.from).into());
    worker.args.push("--survey-to".into());
    worker.args.push(MigrateRule::format_path(&rule.to).into());
    worker.args.push("--migrate-basis".into());
    worker.args.push(basis_id.to_string().into());
    worker.args.push("--migrate-transform".into());
    worker.args.push(transform_id.to_string().into());
    worker.args.push("--migrate-sites-dir".into());
    worker.args.push(sites_dir.as_os_str().to_owned());
    if collect_judge {
        worker.args.push("--migrate-judge-sites".into());
    }

    let extra = JobExtra { transform: None, post: None, files: Some(files_id) };
    let run = pool::run_with(
        store,
        plan_id,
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
        Ok(s) => s,
        Err(PoolError::Cancelled) => return Err(Failure::Interrupted),
        Err(PoolError::Store(e)) => return Err(commands::store_failure(store.root(), &e)),
        Err(PoolError::Io(e)) => return Err(Failure::Input(format!("migrate run: {e}"))),
        Err(PoolError::Refused(what)) => {
            return Err(Failure::Input(format!("migrate run: worker refused job: {what}")));
        }
    };
    commands::report_not_ok(&summary, selected, err);
    Ok(summary)
}

/// Builds a `DECL` container directly from the final round's [`FoldOutput`].
fn build_declared(
    rule: &MigrateRule,
    ownership: &Ownership,
    fold_out: &FoldOutput,
    store: &Store,
    survey: &KeyedShards<'_>,
    forwarders: &forwarders::Forwarders,
) -> Result<Declared> {
    let stayers = fold_out
        .stay_set
        .kept
        .iter()
        .copied()
        .chain(
            fold_out
                .stay_set
                .local_kept
                .iter()
                .map(|local| local_unit_key(&local.key, &local.file)),
        )
        .collect();

    let mut existing = fold_out.residents.existing.clone();
    existing.sort();
    existing.dedup();

    let mut existing_local: Vec<ExistingLocal> = fold_out
        .residents
        .existing_local
        .iter()
        .map(|l| ExistingLocal { key: l.key, file: l.file.clone() })
        .collect();
    existing_local.sort();
    existing_local.dedup();

    // `slip verify` maps post-image keys back to pre-image keys (`spec/verify.md` §2):
    // `parent`/`name` name the post-image (`--to`) and `to_parent`/`to_name` name the
    // pre-image (`--from`), which is the inverse of `MigrateRule::to_key_rule()`.
    let verify_rule = MigrateRule { from: rule.to.clone(), to: rule.from.clone() }.to_key_rule();
    let rules = RuleTable::new(vec![verify_rule.clone()])
        .map_err(|e| Failure::Input(format!("migrate run: declared rule: {e}")))?;
    let kept = crate::declare::cover_records::kept(store, survey, &stayers, &rules)?;
    let decl = Declared::new(vec![verify_rule], Vec::new(), Vec::new(), Vec::new())
        .and_then(|d| d.with_kept(kept))
        .map(|d| d.with_files(Some(ownership.clone())))
        .and_then(|d| d.with_existing(existing, existing_local))
        .and_then(|d| d.with_forwarders(forwarders.declarations()))
        .map_err(|e| Failure::Input(format!("migrate run: declared: {e}")))?;
    decl.validate().map_err(|e| Failure::Input(format!("migrate run: declared invalid: {e}")))?;
    Ok(decl)
}

fn attribute_edit_set_refusals(edit_set: &EditSet, tracks: &mut [UnitTrack]) {
    for r in &edit_set.refusals {
        if r.cause == Cause::NoEdit {
            continue;
        }
        let label = if r.cause == Cause::SiteRefused {
            r.reason.name().to_owned()
        } else {
            r.cause.name().to_owned()
        };
        if let Some(fi) = r.file
            && let Some(file_ref) = edit_set.files.get(fi as usize)
        {
            for t in tracks.iter_mut() {
                if t.inputs.contains(&file_ref.path) {
                    t.refuse(label.clone());
                }
            }
        }
    }
    for r in &edit_set.insertions.refusals {
        if r.cause == Cause::NoEdit {
            continue;
        }
        let label = if r.cause == Cause::SiteRefused {
            r.reason.name().to_owned()
        } else {
            r.cause.name().to_owned()
        };
        if let Some(file_ref) = edit_set.files.get(r.file as usize) {
            for t in tracks.iter_mut() {
                if t.inputs.contains(&file_ref.path) {
                    t.refuse(label.clone());
                }
            }
        }
    }
}

fn first_edit_set_refusal_name(edit_set: &EditSet) -> String {
    for r in &edit_set.refusals {
        if r.cause != Cause::NoEdit {
            return if r.cause == Cause::SiteRefused {
                r.reason.name().to_owned()
            } else {
                r.cause.name().to_owned()
            };
        }
    }
    for r in &edit_set.insertions.refusals {
        if r.cause != Cause::NoEdit {
            return if r.cause == Cause::SiteRefused {
                r.reason.name().to_owned()
            } else {
                r.cause.name().to_owned()
            };
        }
    }
    "refused".to_owned()
}

fn record_indeterminate_counters(shard: &Shard, out: &mut BTreeMap<String, u64>) {
    for c in &shard.counters {
        if let Some(cause) = c.name.strip_prefix("digest.indeterminate.")
            && c.value > 0
        {
            out.insert(cause.to_owned(), c.value);
        }
    }
}

/// The report only needs a stable, path-free kind. Keep the detailed
/// diagnostic on stderr.
fn fold_kind(error: &slip_reduce::fold::FoldError) -> &'static str {
    use slip_reduce::fold::FoldError;
    match error {
        FoldError::InvalidOptions(_) => "invalid_options",
        FoldError::ObserverErrors { .. } => "observer_errors",
        FoldError::MissingObserver { .. } => "missing_observer",
        FoldError::BadShard { .. } => "bad_shard",
        FoldError::RuleMismatch { .. } => "rule_mismatch",
        FoldError::BadBlob { .. } => "bad_blob",
        FoldError::BlobWithoutDesignators { .. } => "blob_without_designators",
        FoldError::PolicyNamesNothing { .. } => "policy_names_nothing",
        FoldError::PolicyAmbiguous { .. } => "policy_ambiguous",
        FoldError::RuleError { .. } => "rule_error",
        FoldError::FixedPointLimit { .. } => "fixed_point_limit",
        FoldError::UnitUnknown { .. } | FoldError::MoverUnknown { .. } => "unit_unknown",
        FoldError::FileRead { .. } => "file_read",
        FoldError::FriendFirstDeclaration { .. } => "friend_first_declaration",
        FoldError::AdlHold { .. } => "adl_hold",
        FoldError::ToNotNamespace { .. } => "to_not_namespace",
        FoldError::ToIsMacro { .. } => "to_is_macro",
        FoldError::ToTail { .. } => "to_tail",
        FoldError::ToParent { .. } => "to_parent",
        FoldError::MissingReading { .. } => "missing_reading",
        FoldError::UnlistedDeclaringFiles { .. } => "unlisted_declaring_file",
        FoldError::ContentKeySplit { .. } => "content_key_split",
        FoldError::RetryForwarders(_) => "forwarder_retry",
    }
}

fn record_proposals(
    sites: &[SiteProposal],
    edits: Option<&slip_model::edits::Edits>,
    round: &mut UnitRound,
    retained: &mut RetainedSpellings,
    heads: &mut HeadObligations,
    mut residue: Option<&mut ResidueProposals>,
) {
    let has_retained = sites.iter().any(|site| site.retained_spelling.is_some());
    let claims: BTreeSet<_> = edits
        .into_iter()
        .flat_map(|edits| {
            edits.claims.iter().filter_map(|claim| {
                let file = edits.files.get(claim.file as usize)?;
                let counts = claim.stance == Stance::Replace
                    || (has_retained && claim.stance == Stance::Keep);
                counts.then_some(((file.path.as_slice(), claim.lo, claim.hi), claim.stance))
            })
        })
        .collect();
    for site in sites {
        let kind = site.proposal.split_whitespace().next().unwrap_or("");
        let target = (site.path.as_slice(), u64::from(site.lo), u64::from(site.hi));
        if let Some(residue) = residue.as_deref_mut()
            && site.found.iter().any(|(key, _)| key.is_some())
        {
            residue
                .expected
                .entry((site.path.clone(), target.1, target.2))
                .or_default()
                .extend(site.found.iter().filter_map(|(key, _)| *key));
        }
        // A head site whose claim is a `replace` carries the member of every
        // landing (design macro-viability §3.4): the head is written for each,
        // a keep raised to the rooted head by rule 3 included, whatever this
        // landing's own proposal.
        if let Some(h) = &site.head
            && claims.contains(&(target, Stance::Replace))
        {
            heads.insert((site.path.clone(), u64::from(h.hi), h.ident.clone(), h.key));
        }
        if kind == "reroot" || kind.starts_with("spell_") {
            let counts = if claims.contains(&(target, Stance::Replace)) {
                &mut round.rq_emitted
            } else if let Some(key) = site.retained_spelling
                && kind.starts_with("spell_")
                && claims.contains(&(target, Stance::Keep))
            {
                retained.insert((site.path.clone(), target.1, target.2, key));
                &mut round.rq_retained
            } else {
                if let Some(residue) = residue.as_deref_mut() {
                    residue.dropped.insert((site.path.clone(), target.1, target.2));
                }
                &mut round.rq_dropped
            };
            *counts.entry(kind.to_owned()).or_insert(0) += 1;
        }
    }
}

fn kept_spellings(set: &EditSet, retained: RetainedSpellings) -> Result<Vec<(Place, Digest)>> {
    retained
        .into_iter()
        .map(|(path, lo, hi, key)| {
            let file = set.files.binary_search_by(|file| file.path.cmp(&path)).map_err(|_| {
                Failure::Input(format!(
                    "migrate run: retained spelling missing file {}",
                    String::from_utf8_lossy(&path)
                ))
            })?;
            Ok((Place { file: file as u64, lo, hi }, key))
        })
        .collect()
}

/// The head obligations of the accepted set's head-site edits, by file and
/// carrier end (`slip_apply::build_into_with_obligations` merges the members
/// of one `(file, hi)`).
fn head_obligations(set: &EditSet, heads: &HeadObligations) -> Result<Vec<PreHead>> {
    let mut out: BTreeMap<(u64, u64), Vec<HeadMember>> = BTreeMap::new();
    for (path, hi, ident, key) in heads {
        let file = set.files.binary_search_by(|file| file.path.cmp(path)).map_err(|_| {
            Failure::Input(format!(
                "migrate run: head obligation missing file {}",
                String::from_utf8_lossy(path)
            ))
        })?;
        out.entry((file as u64, *hi))
            .or_default()
            .push(HeadMember { ident: ident.clone(), key: *key });
    }
    Ok(out.into_iter().map(|((file, hi), members)| PreHead { file, hi, members }).collect())
}

/// Formats clang's `-ivfsoverlay` JSON in the exact shape of `corpus rename`
/// (`spec/harness.md` §6.5).
fn format_vfs_overlay(files: &[(Vec<u8>, PathBuf)]) -> Result<String> {
    let utf8 = |b: &[u8]| {
        std::str::from_utf8(b).map(str::to_owned).map_err(|_| {
            Failure::Input(format!(
                "{} cannot be written in a VFS overlay: not UTF-8",
                String::from_utf8_lossy(b)
            ))
        })
    };
    let mut dirs: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (path, blob) in files {
        let p = utf8(path)?;
        let (dir, base) = p
            .rsplit_once('/')
            .filter(|(_, b)| !b.is_empty())
            .ok_or_else(|| Failure::Input(format!("{p}: not an absolute path of a file")))?;
        let dir = if dir.is_empty() { "/".to_owned() } else { dir.to_owned() };
        let blob_str = utf8(blob.as_os_str().as_bytes())?;
        dirs.entry(dir).or_default().push(json_obj(vec![
            ("name", Value::Str(base.to_owned())),
            ("type", Value::Str("file".to_owned())),
            ("external-contents", Value::Str(blob_str)),
        ]));
    }
    let roots = dirs
        .into_iter()
        .map(|(dir, contents)| {
            json_obj(vec![
                ("name", Value::Str(dir)),
                ("type", Value::Str("directory".to_owned())),
                ("contents", Value::Array(contents)),
            ])
        })
        .collect();
    let doc = json_obj(vec![
        ("version", Value::Int(0)),
        ("case-sensitive", Value::Str("true".to_owned())),
        ("use-external-names", Value::Bool(false)),
        ("roots", Value::Array(roots)),
    ]);
    json::write_pretty(&doc).map_err(|e| Failure::Input(format!("vfs overlay: {e}")))
}

fn write_round_record(rounds_dir: Option<&Path>, rs: &RoundSummary) -> Result<()> {
    let Some(dir) = rounds_dir else { return Ok(()) };
    let path = dir.join(format!("round-{}.json", rs.round));
    let doc = round_to_json(rs);
    let text = json::write_pretty(&doc)
        .map_err(|e| Failure::Input(format!("round {} json: {e}", rs.round)))?;
    write_file_atomic(&path, text.as_bytes())
}

fn round_to_json(rs: &RoundSummary) -> Value {
    let mut fields = vec![
        ("round", json_u64(rs.round)),
        ("stop_reason", Value::Str(rs.stop_reason.clone())),
        ("planned", json_u64(rs.planned)),
        ("unparsed", json_u64(rs.unparsed)),
        ("edits", json_u64(rs.edits)),
        ("edit_set_state", opt_str(rs.edit_set_state.as_deref())),
        ("edit_set_id", opt_str(rs.edit_set_id.as_deref())),
        ("basis_id", opt_str(rs.basis_id.as_deref())),
        ("basis_verified", Value::Bool(rs.basis_verified)),
        ("stay_set_size", json_u64(rs.stay_set_size)),
        ("pins_added", json_u64(rs.pins_added)),
        ("pins_total", json_u64(rs.pins_total)),
        ("frozen_added", json_u64(rs.frozen_added)),
        ("frozen_total", json_u64(rs.frozen_total)),
        ("fallback_added", json_u64(rs.fallback_added)),
        ("fallback_total", json_u64(rs.fallback_total)),
        ("s8_units", json_u64(rs.s8_units)),
        ("movers", json_u64(rs.movers)),
        ("stayers", json_u64(rs.stayers)),
        ("forwarder_declarations", json_u64(rs.forwarder_declarations)),
        ("forwarder_names", json_u64(rs.forwarder_names)),
        ("forwarder_entities", json_u64(rs.forwarder_entities)),
        ("forwarder_bridged_sites", json_u64(rs.forwarder_sites)),
        ("forwarder_observed_sites", json_u64(rs.forwarder_routes)),
        ("forwarder_reinstated", json_u64(rs.forwarder_reinstated)),
        ("forwarders.poi_before_seam", json_u64(rs.forwarder_poi_before_seam)),
        ("stay_seeds_by_rule", map_to_json(&rs.stay_seeds_by_rule)),
        (
            "t2_entities",
            Value::Array(
                rs.t2_entities
                    .iter()
                    .map(|entity| {
                        json_obj(vec![
                            ("key", Value::Str(entity.key.to_string())),
                            ("name", Value::Str(entity.name.clone())),
                            (
                                "declaration",
                                Value::Str(
                                    String::from_utf8_lossy(&entity.declaration).into_owned(),
                                ),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("sites_by_reason", map_to_json(&rs.sites_by_reason)),
        ("pin_none_by_reason", map_to_json(&rs.pin_none_by_reason)),
        ("pin_none_files", json_u64(rs.pin_none_files)),
        ("pins_per_use", json_u64(rs.pins_per_use)),
        ("pins_hf_only", json_u64(rs.pins_hf_only)),
        ("hf_roots", json_u64(rs.hf_roots)),
        ("hf_uncovered_stayers", json_u64(rs.hf_uncovered_stayers)),
        ("hf_uncovered_macro_stayers", json_u64(rs.hf_uncovered_macro_stayers)),
        ("hf_span_roots", json_u64(rs.hf_span_roots)),
        ("macro_held", json_u64(rs.macro_held)),
        ("macro_block_new_pins_by_cause", map_to_json(&rs.macro_block_new_pins)),
        ("macro_pin_none", json_u64(rs.macro_pin_none.values().sum())),
        ("macro_pin_none_by_reason", map_to_json(&rs.macro_pin_none)),
        ("macro_edited_t1", json_u64(rs.macro_edited_t1)),
        ("macro_edited_t2", json_u64(rs.macro_edited_t2)),
        ("block_refusals", map_to_json(&rs.block_refusals)),
        ("requalify_refusals", map_to_json(&rs.requalify_refusals)),
        ("contested", map_to_json(&rs.contested)),
        ("indeterminate", map_to_json(&rs.indeterminate)),
        ("h_violation", json_u64(rs.h_violation)),
        ("stay_not_honoured", json_u64(rs.stay_not_honoured)),
        ("wraps", json_u64(rs.wraps)),
        ("wrap_causes", map_to_json(&rs.wrap_causes)),
        ("placement_assumptions", map_to_json(&rs.placement_assumptions)),
        ("fold_error", opt_str(rs.fold_error.as_deref())),
        ("fold_error_detail", opt_str(rs.fold_error_detail.as_deref())),
        ("blocked_by_fold", json_u64(rs.blocked_by_fold)),
        ("wall_ns", json_u64(rs.wall_ns)),
        ("peak_rss_max", json_u64(rs.peaks.max)),
        ("peak_rss_sum", json_u64(rs.peaks.sum)),
    ];
    if rs.physical_friend_links > 0 {
        fields.push(("physical_friend_links", json_u64(rs.physical_friend_links)));
    }
    if let Some(census) = &rs.placement_hazards {
        fields.push(("placement_hazards", census.clone()));
    }
    if let Some(judge) = &rs.judge {
        fields.extend(judge_fields(judge));
    }
    json_obj(fields)
}

fn judge_fields(judge: &judge::Counts) -> [(&'static str, Value); 16] {
    let observers = |ids: &BTreeSet<Digest>| {
        Value::Array(ids.iter().map(|id| Value::Str(id.to_string())).collect())
    };
    let passes = judge.passes.iter().map(|pass| {
        json_obj(vec![
            ("verify_round", json_u64(pass.verify_round)),
            ("overlay", Value::Str(pass.overlay.to_string())),
            ("preview", Value::Bool(pass.preview)),
            ("sites_by_class", map_to_json(&pass.classes)),
            ("m4.rq.cert.plan", json_u64(pass.plan)),
            ("m4.rq.cert.post", json_u64(pass.post)),
            ("m4.rq.judge.refuted", json_u64(pass.refuted)),
            ("m4.rq.judge.unobserved", json_u64(pass.unobserved)),
            ("m4.rq.judge.blinded", json_u64(pass.blinded)),
            ("judge_unattributed", json_u64(pass.unattributed.len() as u64)),
            ("judge_unattributed_observers", observers(&pass.unattributed)),
        ])
    });
    [
        ("m4.rq.judge.offered_refusals", json_u64(judge.offered_refusals)),
        ("m4.rq.judge.joined", json_u64(judge.joined)),
        ("judge_ladder_passes", json_u64(judge.ladder_passes)),
        ("judge_forwarder_passes", json_u64(judge.forwarder_passes)),
        ("m4.rq.cert.plan", json_u64(judge.plan)),
        ("m4.rq.cert.post", json_u64(judge.post)),
        ("m4.rq.judge.refuted", json_u64(judge.refuted)),
        ("m4.rq.judge.unobserved", json_u64(judge.unobserved)),
        ("m4.rq.judge.blinded", json_u64(judge.blinded)),
        ("m4.rq.judge.pre_pin", map_to_json(&judge.pre_pin)),
        ("m4.rq.judge.pair_fallback", json_u64(judge.pair_fallback.len() as u64)),
        ("m4.rq.judge.pair_pins", json_u64(judge.pair_pins.len() as u64)),
        ("m4.rq.judge.passes", json_u64(judge.passes.len() as u64)),
        ("judge_passes", Value::Array(passes.collect())),
        ("judge_unattributed", json_u64(judge.unattributed.len() as u64)),
        ("judge_unattributed_observers", observers(&judge.unattributed)),
    ]
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines, reason = "records the migration summary schema")]
fn render_summary_json(
    plan_id: &Digest,
    closed_world: bool,
    placement: &placement::Report,
    tool: &slip_cdb::plan::Tool,
    rule: &MigrateRule,
    max_rounds: u64,
    stop_reason: &str,
    plan_state: &str,
    overlay_id: Option<Digest>,
    changed_files: &BTreeSet<Vec<u8>>,
    line_counts: slip_apply::LineCounts,
    rounds: &[RoundSummary],
    survey: &PhaseMetrics,
    plan: &PhaseMetrics,
    apply: &PhaseMetrics,
    coordinator: &PhaseMetrics,
    tracks: &[UnitTrack],
    frozen: &BTreeMap<Digest, FrozenMapFailure>,
    final_fold: Option<&FoldOutput>,
    pinned_by: &BTreeMap<Digest, BTreeSet<String>>,
    residue: &[ResidueSite],
    comparison: Option<&StageComparison>,
) -> Value {
    let frozen_explain = final_fold.map(|fold| &fold.frozen_explain);
    let changed_json: Vec<Value> =
        changed_files.iter().map(|p| Value::Str(String::from_utf8_lossy(p).into_owned())).collect();
    let units_json: Vec<Value> = tracks
        .iter()
        .map(|t| {
            let edited = overlay_id.is_some() && t.inputs.iter().any(|p| changed_files.contains(p));
            unit_summary_json(t, edited, frozen.get(&t.observer))
        })
        .collect();

    let phase_val = |m: &PhaseMetrics| {
        json_obj(vec![
            ("wall_ns", json_u64(m.wall_ns)),
            ("peak_rss_max", json_u64(m.peaks.max)),
            ("peak_rss_sum", json_u64(m.peaks.sum)),
        ])
    };

    let budget = PinBudget::of(rounds);
    let macro_line = MacroLine::of(rounds);
    let mut fields = vec![
        ("plan", Value::Str(plan_id.to_string())),
        ("closed_world", Value::Bool(closed_world)),
        ("assumptions", placement.json()),
        ("tool_slip", Value::Str(tool.slip.clone())),
        ("tool_kiln", Value::Str(tool.kiln.clone())),
        ("from", Value::Str(MigrateRule::format_path(&rule.from))),
        ("to", Value::Str(MigrateRule::format_path(&rule.to))),
        ("max_rounds", json_u64(max_rounds)),
        ("rounds_run", json_u64(rounds.len() as u64)),
        ("stop_reason", Value::Str(stop_reason.to_owned())),
        ("plan_state", Value::Str(plan_state.to_owned())),
        ("frozen_observers", frozen_observers_json(frozen_explain)),
        ("pins_added", json_u64(budget.pins_added)),
        ("pin_budget", json_u64(budget.budget)),
        ("pins_over_budget", Value::Bool(budget.over())),
        ("macro_held", json_u64(macro_line.held)),
        ("macro_pin_none", json_u64(macro_line.pin_none.values().sum())),
        ("macro_pin_none_by_reason", map_to_json(&macro_line.pin_none)),
        ("macro_edited_t1", json_u64(macro_line.edited_t1)),
        ("macro_edited_t2", json_u64(macro_line.edited_t2)),
        ("policy", final_fold.map_or(Value::Null, policy_report_json)),
        ("sides", final_fold.map_or(Value::Null, sides_json)),
        ("stayer_census", final_fold.map_or(Value::Null, |f| stayer_census_json(f, pinned_by))),
        // WP-407: the lost potential argument-dependent reaches of the last round (the
        // `adl_reach_lost` lines of its `stay-explain`).
        (
            "adl_reach_lost",
            final_fold.map_or(Value::Null, |f| json_u64(f.adl_reach_lost.len() as u64)),
        ),
        ("overlay", opt_str(overlay_id.map(|d| d.to_string()).as_deref())),
        ("changed_files", Value::Array(changed_json)),
        ("line_directives", json_u64(line_counts.directives)),
        ("line_shifting_edits", json_u64(line_counts.shifted_edits)),
        ("paired_routes", json_u64(tracks.iter().map(|t| t.paired_routes).sum())),
        (
            "phases",
            json_obj(vec![
                ("survey", phase_val(survey)),
                ("plan", phase_val(plan)),
                ("apply", phase_val(apply)),
                ("coordinator", phase_val(coordinator)),
            ]),
        ),
        ("rounds", Value::Array(rounds.iter().map(round_to_json).collect())),
        ("units", Value::Array(units_json)),
    ];
    if !residue.is_empty() {
        fields.push(("residue", Value::Array(residue.iter().map(residue_json).collect())));
    }
    if let Some(stages) = comparison {
        fields.extend([
            ("floor", stages.floor.json()),
            ("lift", stages.lift.json()),
            ("result", json_obj(vec![("stage", Value::Str(stages.result.to_owned()))])),
        ]);
    }
    if let Some(fold) = final_fold {
        let movers = fold.mover_units.len() as u64;
        let stayers = fold.stayer_units.len() as u64;
        let owned = movers + stayers;
        let movable_stayers = stayers.saturating_sub(fold.structurally_held);
        fields.push(("moved_pct", moved_pct_json(movers, stayers)));
        fields.push(("moved_pct_movable", moved_pct_json(movers, movable_stayers)));
        fields.push(("owned_units", json_u64(owned)));
        fields.push(("movable_units", json_u64(movers + movable_stayers)));
        fields.push((
            "forwarders",
            forwarder_summary(fold, rounds.last(), overlay_id.is_some(), owned),
        ));
    }
    if let Some((last, previous)) = rounds.split_last()
        && let Some(mut total) = last.judge.clone()
    {
        let final_passes = std::mem::take(&mut total.passes);
        for round in previous.iter().filter_map(|round| round.judge.as_ref()) {
            total.passes.extend(round.passes.iter().cloned());
            total.ladder_passes = total.ladder_passes.max(round.ladder_passes);
            total.forwarder_passes = total.forwarder_passes.max(round.forwarder_passes);
            total.refuted += round.refuted;
            total.unobserved += round.unobserved;
            total.blinded += round.blinded;
            total.pair_fallback.extend(round.pair_fallback.iter().cloned());
            total.pair_pins.extend(&round.pair_pins);
            for (class, n) in &round.pre_pin {
                *total.pre_pin.entry(class.clone()).or_default() += n;
            }
        }
        total.passes.extend(final_passes);
        fields.extend(judge_fields(&total));
    }
    json_obj(fields)
}

fn forwarder_summary(
    fold: &FoldOutput,
    last: Option<&RoundSummary>,
    applied: bool,
    owned: u64,
) -> Value {
    use slip_model::forwarders::BASIS_EXT_FORWARDER_STATE;
    let state = fold
        .basis
        .extensions
        .iter()
        .find(|ext| ext.kind == BASIS_EXT_FORWARDER_STATE)
        .and_then(|ext| ForwarderState::from_bytes(&ext.payload).ok());
    let mut reinstated = BTreeMap::new();
    if let Some(state) = state {
        for (_, reason) in state.reinstated {
            *reinstated.entry(reason.name().to_owned()).or_default() += 1;
        }
    }
    let mut limits = BTreeMap::new();
    let mut requested_pairs = 0;
    let mut poi_before_seam = 0;
    for counter in &fold.counters {
        if counter.name == "forwarders.requested_pairs" {
            requested_pairs = counter.value;
        } else if counter.name == "forwarders.poi_before_seam" {
            poi_before_seam = counter.value;
        } else if let Some(reason) = counter.name.strip_prefix("forwarders.fold_limit.") {
            limits.insert(reason.to_owned(), counter.value);
        }
    }
    let image = last.filter(|_| applied);
    let count = |f: fn(&RoundSummary) -> u64| image.map_or(0, f);
    let declarations = count(|r| r.forwarder_declarations);
    let entities = count(|r| r.forwarder_entities);
    json_obj(vec![
        ("declarations", json_u64(declarations)),
        ("names", json_u64(count(|r| r.forwarder_names))),
        ("entities", json_u64(entities)),
        ("bridged_sites", json_u64(count(|r| r.forwarder_sites))),
        ("observed_sites", json_u64(count(|r| r.forwarder_routes))),
        ("requested_pairs", json_u64(requested_pairs)),
        ("poi_before_seam", json_u64(poi_before_seam)),
        ("fold_limits", map_to_json(&limits)),
        ("reinstated", map_to_json(&reinstated)),
        ("kill", Value::Bool(entities.saturating_mul(10) > owned)),
    ])
}

fn residue_json(site: &ResidueSite) -> Value {
    let digests =
        |ids: &[Digest]| Value::Array(ids.iter().map(|id| Value::Str(id.to_string())).collect());
    json_obj(vec![
        ("path", Value::Str(String::from_utf8_lossy(&site.path).into_owned())),
        ("lo", json_u64(site.lo)),
        ("hi", json_u64(site.hi)),
        ("expected_entities", digests(&site.expected_entities)),
        ("reasons", Value::Array(site.reasons.iter().cloned().map(Value::Str).collect())),
        ("observers", digests(&site.observers)),
    ])
}

/// The policy asked against achieved (WP-397; design breadth-plan §4.3 (c), not a claim of
/// verify): per `stay`, `moves` or `only` entry of the last round's fold (an `only` entry
/// asks its units to move, as `moves` does), in policy order, its bound units
/// (`FoldOutput::bindings`), how many ended on the side asked, and for each of the others
/// the first rule and arm of the stay explanation that held it
/// (`FoldOutput::stay_why`, the lines of `stay-explain.<round>`). A unit ends kept when
/// the stay set holds it and moved when it is one of the fold's movers; a unit neither
/// (no owned unit under `--from`) is held by no rule, `-` and arm `outside`.
fn policy_report_json(fold: &FoldOutput) -> Value {
    use slip_model::migrate::PolicyKind;
    use slip_reduce::fold::PolicyTargetForm;
    let why: BTreeMap<Digest, &slip_reduce::fold::StayWhy> =
        fold.stay_why.iter().map(|w| (w.key, w)).collect();
    let movers: BTreeSet<Digest> = fold.mover_units.iter().copied().collect();
    let entries = fold
        .bindings
        .iter()
        .map(|b| {
            let stay = match b.entry.kind {
                PolicyKind::Stay => true,
                PolicyKind::Moves | PolicyKind::Only => false,
                PolicyKind::AdlHook => {
                    unreachable!("an adl-hook entry binds no unit (spec/migrate.md §4.2)")
                }
            };
            let held: Vec<Value> = b
                .units
                .iter()
                .filter(|u| if stay { !why.contains_key(*u) } else { !movers.contains(*u) })
                .map(|u| {
                    let w = why.get(u);
                    json_obj(vec![
                        ("unit", Value::Str(u.to_string())),
                        ("name", Value::Str(w.map_or_else(String::new, |w| w.name.clone()))),
                        (
                            "rule",
                            Value::Str(
                                w.and_then(|w| w.rule).map_or("-", stay_rule_name).to_owned(),
                            ),
                        ),
                        ("arm", Value::Str(w.map_or("outside", |w| w.arm.as_str()).to_owned())),
                    ])
                })
                .collect();
            let form = match b.form {
                PolicyTargetForm::Key => "key",
                PolicyTargetForm::Wildcard => "wildcard",
                PolicyTargetForm::Name => "name",
                PolicyTargetForm::Label => "label",
            };
            json_obj(vec![
                ("entry", Value::Str(b.entry.to_string())),
                ("form", Value::Str(form.to_owned())),
                ("asked", Value::Str(if stay { "stay" } else { "move" }.to_owned())),
                ("units", json_u64(b.units.len() as u64)),
                (
                    "bound",
                    Value::Array(b.units.iter().map(|u| Value::Str(u.to_string())).collect()),
                ),
                ("achieved", json_u64((b.units.len() - held.len()) as u64)),
                ("held", Value::Array(held)),
            ])
        })
        .collect();
    Value::Array(entries)
}

/// The stayer census of the last round (WP-404; diagnostic): its `movers` and
/// `stayers` (`m4.fold.movers`, `m4.fold.stayers`), `moved_pct` (movers over both, in
/// percent), the stayers by the first rule and arm of their stay explanation
/// (`by_rule`, `<rule>:<arm>`, as `stay-explain.<round>` without an arm's bracketed
/// detail), and the stayers held by a pin
/// (rule S6, arm `pin`) by the classes of the sites that pinned them in the round the
/// pin joined (`pinned_by_class`; a `spell_rejected` site's class names its code,
/// classes comma-separated when sites of several pinned it). `by_rule` sums to
/// `stayers`, `pinned_by_class` to `by_rule["S6:pin"]`.
fn stayer_census_json(fold: &FoldOutput, pinned_by: &BTreeMap<Digest, BTreeSet<String>>) -> Value {
    let why: BTreeMap<Digest, &slip_reduce::fold::StayWhy> =
        fold.stay_why.iter().map(|w| (w.key, w)).collect();
    let mut by_rule: BTreeMap<String, u64> = BTreeMap::new();
    let mut pinned: BTreeMap<String, u64> = BTreeMap::new();
    for u in &fold.stayer_units {
        let (rule, arm) = why
            .get(u)
            .map_or(("-", "unrecorded"), |w| (w.rule.map_or("-", stay_rule_name), w.arm.as_str()));
        // The arm without its bracketed per-unit detail (`member[virtual=0,…]`).
        let arm = arm.split_once('[').map_or(arm, |(a, _)| a);
        *by_rule.entry(format!("{rule}:{arm}")).or_default() += 1;
        if (rule, arm) == ("S6", "pin") {
            let class = pinned_by.get(u).filter(|c| !c.is_empty()).map_or_else(
                || "unattributed".to_owned(),
                |c| c.iter().map(String::as_str).collect::<Vec<_>>().join(","),
            );
            *pinned.entry(class).or_default() += 1;
        }
    }
    let (movers, stayers) = (fold.mover_units.len() as u64, fold.stayer_units.len() as u64);
    json_obj(vec![
        ("movers", json_u64(movers)),
        ("stayers", json_u64(stayers)),
        ("moved_pct", moved_pct_json(movers, stayers)),
        ("by_rule", map_to_json(&by_rule)),
        ("pinned_by_class", map_to_json(&pinned)),
    ])
}

/// `movers / (movers + stayers)` in percent, to one decimal (WP-404); null with neither.
#[allow(clippy::cast_precision_loss, reason = "a display share of unit counts")]
fn moved_pct_json(movers: u64, stayers: u64) -> Value {
    let all = movers + stayers;
    if all == 0 {
        return Value::Null;
    }
    Value::Float((movers as f64 * 1000.0 / all as f64).round() / 10.0)
}

/// The last round's movers and stayers by unit id (WP-397): what the harness looks a
/// witness's units up in. The movers are `FoldOutput::mover_units`; the stayers are every
/// unit the stay set holds (`FoldOutput::stay_why`, the keys of `stay-explain.<round>`),
/// read-only dependencies (S1) included, as the policy report counts a `stay` achieved.
fn sides_json(fold: &FoldOutput) -> Value {
    let ids =
        |keys: &[Digest]| Value::Array(keys.iter().map(|k| Value::Str(k.to_string())).collect());
    let stayers: Vec<Digest> =
        fold.stay_why.iter().map(|w| w.key).collect::<BTreeSet<_>>().into_iter().collect();
    json_obj(vec![("movers", ids(&fold.mover_units)), ("stayers", ids(&stayers))])
}

fn frozen_observers_json(explain: Option<&FrozenExplain>) -> Value {
    let Some(explain) = explain else { return Value::Array(Vec::new()) };
    Value::Array(
        explain
            .observers
            .iter()
            .map(|observer| {
                let files = observer
                    .files
                    .iter()
                    .map(|file| {
                        json_obj(vec![
                            ("path", Value::Str(String::from_utf8_lossy(&file.path).into_owned())),
                            (
                                "incomplete_blobs",
                                Value::Array(
                                    file.incomplete_blobs
                                        .iter()
                                        .map(|id| Value::Str(id.to_string()))
                                        .collect(),
                                ),
                            ),
                        ])
                    })
                    .collect();
                let units = observer
                    .units
                    .iter()
                    .map(|(key, name)| {
                        json_obj(vec![
                            ("key", Value::Str(key.to_string())),
                            ("name", Value::Str(name.clone())),
                        ])
                    })
                    .collect();
                json_obj(vec![
                    ("observer", Value::Str(observer.observer.to_string())),
                    (
                        "main_path",
                        Value::Str(
                            String::from_utf8_lossy(&observer.failure.main_file).into_owned(),
                        ),
                    ),
                    ("first_failed_round", json_u64(observer.failure.round)),
                    ("cause", Value::Str(observer.failure.cause.clone())),
                    ("unvouched_files", Value::Array(files)),
                    ("pins", Value::Array(units)),
                    ("marginal_units", json_u64(observer.marginal_units as u64)),
                ])
            })
            .collect(),
    )
}

fn unit_summary_json(t: &UnitTrack, edited: bool, frozen: Option<&FrozenMapFailure>) -> Value {
    json_obj(vec![
        ("observer", Value::Str(t.observer.to_string())),
        ("main_path", Value::Str(String::from_utf8_lossy(&t.main_path).into_owned())),
        ("round0_status", Value::Str(status_name(t.round0_status).to_owned())),
        ("edited", Value::Bool(edited)),
        ("frozen", Value::Bool(frozen.is_some())),
        ("frozen_round", frozen.map_or(Value::Null, |failure| json_u64(failure.round + 1))),
        (
            "refusal_reasons",
            Value::Array(t.refusal_reasons.iter().cloned().map(Value::Str).collect()),
        ),
        (
            "final_refusal_reasons",
            Value::Array(
                t.final_refusal_reasons().into_iter().flatten().cloned().map(Value::Str).collect(),
            ),
        ),
        ("final_map_failed", Value::Bool(t.final_map_failure().is_some())),
        ("survey_digest_indeterminate", map_to_json(&t.survey_indeterminate)),
        ("round_evidence", Value::Array(t.rounds.iter().map(unit_round_json).collect())),
    ])
}

fn unit_round_json(round: &UnitRound) -> Value {
    json_obj(vec![
        ("round", json_u64(round.round)),
        (
            "refusal_reasons",
            Value::Array(round.refusal_reasons.iter().cloned().map(Value::Str).collect()),
        ),
        ("map_failure", opt_str(round.map_failure.as_deref())),
        ("rq_emitted", map_to_json(&round.rq_emitted)),
        ("rq_retained", map_to_json(&round.rq_retained)),
        ("rq_dropped", map_to_json(&round.rq_dropped)),
        ("digest_indeterminate", map_to_json(&round.digest_indeterminate)),
        ("h_violation", json_u64(round.h_violation)),
    ])
}

fn status_name(s: Status) -> &'static str {
    match s {
        Status::Ok => "ok",
        Status::Diagnosed => "diagnosed",
        Status::Rejected => "rejected",
        Status::Failed => "failed",
    }
}

fn json_obj(entries: Vec<(&str, Value)>) -> Value {
    Value::Object(entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn json_u64(v: u64) -> Value {
    Value::Int(i128::from(v))
}

fn opt_str(s: Option<&str>) -> Value {
    match s {
        Some(v) => Value::Str(v.to_owned()),
        None => Value::Null,
    }
}

fn map_to_json(m: &BTreeMap<String, u64>) -> Value {
    Value::Object(m.iter().map(|(k, &v)| (k.clone(), json_u64(v))).collect())
}

fn elapsed_ns(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn self_hwm() -> u64 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .map_or(0, |t| process::Sample::from_proc_status(&t).hwm)
}

fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| Failure::Input(format!("{}: {e}", parent.display())))?;
    }
    let name = path
        .file_name()
        .ok_or_else(|| Failure::Input(format!("{}: not a file path", path.display())))?;
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(format!(".slip-tmp.{}", std::process::id()));
    let tmp = path.with_file_name(tmp_name);
    fs::write(&tmp, bytes).map_err(|e| Failure::Input(format!("{}: {e}", tmp.display())))?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(Failure::Input(format!("{}: {e}", path.display())));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> UnitTrack {
        UnitTrack {
            observer: content_digest(b"observer"),
            main_path: b"a.cpp".to_vec(),
            round0_status: Status::Ok,
            inputs: BTreeSet::new(),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            rounds: vec![UnitRound { round: 1, ..UnitRound::default() }],
        }
    }

    #[test]
    fn wp438_pair_without_a_new_pin_stops_as_pin_none() {
        let subject = content_digest(b"already pinned");
        let no_subjects = judge::Counts { pair_pin_none: true, ..judge::Counts::default() };
        let repeated =
            judge::Counts { pair_pins: BTreeSet::from([subject]), ..judge::Counts::default() };
        for (counts, adopted) in
            [(no_subjects, BTreeSet::new()), (repeated, BTreeSet::from([subject]))]
        {
            let mut pins = RunPins { adopted, ..RunPins::default() };
            let mut refusals = RefusalPins::default();
            assert!(pins.collect_judge_pair_pins(&mut refusals, &counts));
            let step = next_step(&refusals, &pins.adopted, false, false, false, None);
            assert_eq!(step, Step::Stop("pin_none"));
        }
    }

    #[test]
    fn unvouched_edit_requires_a_successful_final_reader() {
        use slip_model::FileRef;
        use slip_model::edits::{Piece, tiers};
        use slip_model::editset::{Edit, SCHEME, SetInsertions};
        use slip_reduce::fold::{FrozenFile, FrozenObserver};

        let path = b"/src/reading-only.h";
        let mut failed = track();
        failed.inputs.insert(path.to_vec());
        failed.map_failed("map_failed", "qualifier chain forks".to_owned());
        let mut frozen = BTreeMap::new();
        assert_eq!(join_failed_maps(&mut frozen, std::slice::from_ref(&failed), 2), 1);
        let frozen_reader = FrozenObserver {
            observer: failed.observer,
            failure: frozen[&failed.observer].clone(),
            files: vec![FrozenFile { path: path.to_vec(), incomplete_blobs: BTreeSet::new() }],
            units: BTreeMap::new(),
            marginal_units: 0,
        };
        let mut explanation =
            FrozenExplain { observers: vec![frozen_reader.clone()], ..FrozenExplain::default() };
        let key = content_digest(b"test");
        let set = EditSet {
            scheme: SCHEME,
            plan: key,
            round: 2,
            transform: key,
            basis: key,
            state: SetState::Accepted,
            files: vec![FileRef { path: path.to_vec(), size: 1, content: content_digest(b"x") }],
            subjects: Vec::new(),
            rules: Vec::new(),
            edits: vec![Edit {
                file: 0,
                lo: 0,
                hi: 1,
                pieces: vec![Piece::Literal(b"y".to_vec())],
                subjects: Vec::new(),
                tiers: tiers::T0,
                macro_site: None,
                notes: Vec::new(),
                observers: 1,
                votes: 1,
                first: vec![failed.observer],
            }],
            groups: Vec::new(),
            changed: Vec::new(),
            kept: Vec::new(),
            unresolved: Vec::new(),
            refusals: Vec::new(),
            reports: Vec::new(),
            failures: Vec::new(),
            unparsed: vec![failed.observer],
            counters: Vec::new(),
            instances: Vec::new(),
            unresolved_reasons: Vec::new(),
            insertions: SetInsertions::default(),
            pins: Vec::new(),
            residue: Vec::new(),
        };
        assert_eq!(
            unvouched_edit(&set, &explanation, std::slice::from_ref(&failed)),
            Some(&path[..])
        );

        let mut recovered = failed.clone();
        recovered.rounds.push(UnitRound { round: 2, ..UnitRound::default() });
        assert_eq!(unvouched_edit(&set, &explanation, std::slice::from_ref(&recovered)), None);

        recovered.observer = content_digest(b"other reader");
        explanation
            .observers
            .push(FrozenObserver { observer: recovered.observer, ..frozen_reader });
        assert_eq!(unvouched_edit(&set, &explanation, &[failed, recovered]), None);
    }

    #[test]
    fn wp304_round_summary_reports_physical_friend_holds_separately() {
        use slip_model::migrate::{StayEntry, StayReason, StaySetPart};

        let mut round = RoundSummary::default();
        assert!(round_to_json(&round).get("physical_friend_links").is_none());
        let stay_set = StaySetPart {
            entries: vec![StayEntry {
                key: content_digest(b"class"),
                reasons: vec![StayReason::PhysicalFriend],
            }],
            kept: Vec::new(),
            local_kept: Vec::new(),
        };
        round.physical_friend_links = 2;
        round.stay_seeds_by_rule = stay_seeds_by_rule(&stay_set);
        let report = round_to_json(&round);
        assert_eq!(report.get("physical_friend_links").and_then(Value::as_u64), Some(2));
        let seeds = report.get("stay_seeds_by_rule").unwrap();
        assert_eq!(seeds.get("PhysicalFriend").and_then(Value::as_u64), Some(1));
        assert!(seeds.get("S7").is_none());
    }

    #[test]
    fn missing_plan_shard_records_a_final_map_failure() {
        let mut missing = track();
        assert!(missing.decode_plan_shard(1, None).unwrap().is_none());
        let report = unit_summary_json(&missing, false, None);
        assert_eq!(report.get("final_map_failed"), Some(&Value::Bool(true)));
        let reasons = Value::Array(vec![Value::Str("map_missing".to_owned())]);
        assert_eq!(report.get("refusal_reasons"), Some(&reasons));
        assert_eq!(report.get("final_refusal_reasons"), Some(&reasons));
        let Some(Value::Array(rounds)) = report.get("round_evidence") else {
            panic!("expected round evidence")
        };
        assert_eq!(rounds[0].get("map_failure"), Some(&Value::Str("missing map shard".to_owned())));

        let mut malformed = track();
        assert!(malformed.decode_plan_shard(1, Some(Vec::new())).is_err());
        assert!(malformed.final_refusal_reasons().unwrap().is_empty());
    }

    #[test]
    fn unit_summary_distinguishes_resolved_map_failure_and_final_withheld_edits() {
        let mut track = track();
        track.map_failed("unplanned_refusal", "refuse(include_split)".to_owned());
        let failed = unit_summary_json(&track, false, None);
        assert_eq!(failed.get("final_map_failed").unwrap(), &Value::Bool(true));

        track.rounds.push(UnitRound { round: 2, ..UnitRound::default() });
        let recovered = unit_summary_json(&track, true, None);
        assert_eq!(recovered.get("final_map_failed").unwrap(), &Value::Bool(false));
        assert_eq!(recovered.get("final_refusal_reasons").unwrap(), &Value::Array(vec![]));
        assert_eq!(
            recovered.get("refusal_reasons").unwrap(),
            &Value::Array(vec![Value::Str("unplanned_refusal".to_owned())])
        );

        let mut already_refused = track.clone();
        already_refused.refuse("rq_unemitted".to_owned());
        for (unit, expected) in
            [(&mut track, "edit_set_refused:contested"), (&mut already_refused, "rq_unemitted")]
        {
            unit.proposed_edits_last_round = true;
            unit.mark_withheld_edits("contested");
            let summary = unit_summary_json(unit, false, None);
            assert_eq!(summary.get("final_map_failed").unwrap(), &Value::Bool(false));
            assert_eq!(
                summary.get("final_refusal_reasons").unwrap(),
                &Value::Array(vec![Value::Str(expected.to_owned())])
            );
            assert_eq!(
                summary.get("refusal_reasons").unwrap(),
                &Value::Array(vec![
                    Value::Str(expected.to_owned()),
                    Value::Str("unplanned_refusal".to_owned()),
                ])
            );
        }
    }

    fn refusals(blocking: bool, pin_none: bool, keys: &[&[u8]]) -> RefusalPins {
        RefusalPins {
            has_blocking_refusal: blocking,
            has_pin_none: pin_none,
            pin_keys: keys.iter().map(|k| content_digest(k)).collect(),
            fallback_grows: false,
        }
    }

    /// R-loop (WP-295): a `pin none` site does not stop a round that still
    /// offers a new pin; the loop joins the new pins only.
    #[test]
    fn next_step_continues_past_pin_none_with_new_pins() {
        let pins: BTreeSet<Digest> = [content_digest(b"m")].into_iter().collect();
        let r = refusals(true, true, &[b"m", b"n"]);
        assert_eq!(
            next_step(&r, &pins, false, false, false, None),
            Step::Continue(vec![content_digest(b"n")])
        );
    }

    /// R-loop (WP-295): no new pin stops `pin_none` if some site is `pin none`,
    /// `stuck` if none is.
    #[test]
    fn next_step_stops_pin_none_or_stuck_without_new_pins() {
        let pins: BTreeSet<Digest> = [content_digest(b"m")].into_iter().collect();
        assert_eq!(
            next_step(&refusals(true, true, &[b"m"]), &pins, false, false, false, None),
            Step::Stop("pin_none")
        );
        assert_eq!(
            next_step(&refusals(true, true, &[]), &pins, false, false, false, None),
            Step::Stop("pin_none")
        );
        assert_eq!(
            next_step(&refusals(true, false, &[b"m"]), &pins, false, false, false, None),
            Step::Stop("stuck")
        );
    }

    /// WP-361: a round whose contests grow the directive fallback set takes none
    /// of its pins and runs again: never `pin_none`, `stuck`, `max_pins` or
    /// `max_rounds` (it does not count toward the limit), even with a new map
    /// failure in what would be the last round.
    #[test]
    fn next_step_continues_without_pins_when_the_fallback_set_grows() {
        let pins: BTreeSet<Digest> = BTreeSet::new();
        let grows = RefusalPins {
            has_blocking_refusal: true,
            fallback_grows: true,
            ..RefusalPins::default()
        };
        let r = RefusalPins { has_blocking_refusal: true, ..RefusalPins::default() };
        assert_eq!(next_step(&grows, &pins, false, false, false, None), Step::Continue(vec![]));
        assert_eq!(next_step(&r, &pins, false, false, false, None), Step::Stop("stuck"));
        assert_eq!(next_step(&grows, &pins, false, false, true, None), Step::Continue(vec![]));
        assert_eq!(next_step(&grows, &pins, true, false, true, None), Step::Continue(vec![]));
        let pinning = RefusalPins {
            has_pin_none: true,
            pin_keys: [content_digest(b"m")].into_iter().collect(),
            ..grows
        };
        assert_eq!(next_step(&pinning, &pins, false, false, false, None), Step::Continue(vec![]));
        assert_eq!(
            next_step(&pinning, &pins, false, false, false, Some(0)),
            Step::Continue(vec![])
        );
        let mut no_growth = pinning.clone();
        no_growth.fallback_grows = false;
        assert_eq!(
            next_step(&no_growth, &pins, false, false, false, None),
            Step::Continue(vec![content_digest(b"m")])
        );
    }

    #[test]
    fn d2r1_lift_reinstates_a_tie_and_adopts_an_independent_pin() {
        let pins = BTreeSet::new();
        let mut refusal = refusals(true, false, &[b"separate ordinary refusal"]);
        refusal.fallback_grows = true;
        let adopted = vec![content_digest(b"separate ordinary refusal")];
        assert_eq!(
            next_stage_step(&refusal, &pins, false, false, false, None, StageKind::Lift),
            Step::Continue(adopted)
        );
        assert_eq!(
            next_stage_step(&refusal, &pins, false, false, true, None, StageKind::Lift),
            Step::Stop("max_rounds")
        );
    }

    /// The refusal-free stops keep their order: an unparsed unit, then
    /// `rq_unemitted`, then `refusal_free`; and the round cap and `--max-pins`.
    #[test]
    fn next_step_other_stops() {
        let none = BTreeSet::new();
        let free = refusals(false, false, &[]);
        assert_eq!(next_step(&free, &none, true, false, true, None), Step::Stop("map_incomplete"));
        assert_eq!(next_step(&free, &none, false, true, false, None), Step::Stop("rq_unemitted"));
        assert_eq!(
            next_step(&free, &none, false, false, true, Some(0)),
            Step::Stop("refusal_free")
        );
        let two = refusals(true, false, &[b"a", b"b"]);
        assert_eq!(next_step(&two, &none, false, false, true, None), Step::Stop("max_rounds"));
        assert_eq!(next_step(&two, &none, false, false, false, Some(1)), Step::Stop("max_pins"));
        let mut both = vec![content_digest(b"a"), content_digest(b"b")];
        both.sort();
        assert_eq!(next_step(&two, &none, false, false, false, Some(2)), Step::Continue(both));
    }

    /// D-C (WP-295): the budget is 2% of round 1's movers, rounded up; over it
    /// only when the pins added pass it.
    #[test]
    fn pin_budget_is_two_percent_of_round_one_movers() {
        let r = |movers, pins_added| RoundSummary { pins_added, movers, ..RoundSummary::default() };
        let b = PinBudget::of(&[r(101, 2), r(99, 1)]);
        assert_eq!(b, PinBudget { pins_added: 3, budget: 3 });
        assert!(!b.over());
        assert!(PinBudget::of(&[r(50, 2)]).over());
        assert_eq!(PinBudget::of(&[]), PinBudget { pins_added: 0, budget: 0 });
    }

    /// M-0 (macro viability §3.5; WP-382): the run's macro line sums the pins each
    /// round added that macro sites alone hold, and takes `pin none` and the edits by
    /// tier from the last round, whose edit set is the one applied.
    #[test]
    fn wp382_macro_line_sums_held_and_reads_the_last_round() {
        let r = |held, pin_none: u64, t1, t2| RoundSummary {
            macro_held: held,
            macro_pin_none: BTreeMap::from([("macro_body".to_owned(), pin_none)]),
            macro_edited_t1: t1,
            macro_edited_t2: t2,
            ..RoundSummary::default()
        };
        let line = MacroLine::of(&[r(5, 2, 0, 0), r(7, 3, 0, 0), r(0, 1, 4, 6)]);
        let pin_none = BTreeMap::from([("macro_body".to_owned(), 1)]);
        assert_eq!(line, MacroLine { held: 12, pin_none, edited_t1: 4, edited_t2: 6 });
        assert_eq!(MacroLine::of(&[]), MacroLine::default());
    }
}
