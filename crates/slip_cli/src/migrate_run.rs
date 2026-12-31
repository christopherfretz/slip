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
//! 3. Writes per-round JSON records (when `--rounds-dir` is set), final round's
//!    unified patch (`--patch`), clang VFS overlay JSON (`--vfs`), `DECL`
//!    container (`--declared`), and run summary JSON (`--summary`).
//!
//! Never takes `--write`, never appears in `--help`, and refuses to start unless
//! `SLIP_HARNESS=1` is set (naming N-D2). Contains zero new planning logic.

use std::cell::RefCell;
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
use slip_exec::store::{Access, Object, Store};
use slip_exec::{progress, signals};
use slip_model::declared::{Declared, ExistingLocal};
use slip_model::edits::{Place, Stance};
use slip_model::editset::{Cause, EditSet, SetState};
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::keys::RuleTable;
use slip_model::migrate::{
    BasisPartLoader, BringerHolders, DirectiveFallback, MigrateRule, Steps, local_unit_key,
};
use slip_model::overlay::{HeadMember, ResidueSite};
use slip_model::refused_unit;
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::{Digest, Observer, Phase, Shard, Status};
use slip_reduce::fold::{
    BasisCheckOutcome, FailedMapSurveys, FoldOptions, FoldOutput, FrozenExplain, FrozenMapFailure,
    PlanGap, PlanGapKind, Wraps, verify_basis_with_surveys,
};
use slip_reduce::{ResidueOptions, ResidueRange, ordered};
use slip_refactor::relocate::harness::{
    PinSplit, RefusalPins, collect_refusal_pins_deferring, count_edit_set_refusals,
    directive_contests, lookup_retries, macro_edits_by_tier, pins_by_class_deferring,
    require_harness_gate,
};
use slip_refactor::relocate::requalify::{ContestTally, SiteProposal};

use crate::args::{MigrateRunArgs, PlanSource};
use crate::commands::{self, Failure, Result};
use crate::migrate_survey::{
    DiskFileSource, StoreFactBlobs, WorkerPeaks, remove_survey_meta, round0_shards, run_survey_map,
    selected_indices, write_store_file_atomic, write_store_file_streamed,
};
use crate::skipped_includes::closed_world_holds;
use crate::status;
use crate::survey_key::{self, Key, KeyedShards};
use crate::transform::apply::write_patch;
use crate::transform::reduce::reduce_round_with_residue;
use crate::transform::store::{DiskFiles, StoreBlobs, StoreShards};

use census::{StayerCensus, Unpublished, check_mover_writes};

mod blame;
pub(crate) use blame::before;
mod census;
mod issues;
mod judge;
mod judge_pairs;
pub(crate) mod judge_sites;
mod one_pass;
mod passes;
pub(crate) mod pending;
pub(crate) mod placement;
pub mod protocol;
mod publication;
mod renames;

pub(crate) fn pre_lane(pass: u64) -> u64 {
    judge::FIRST_JUDGE_ROUND + pass - 1
}
pub(crate) fn observations(store: &Store, verify: u64) -> Result<PathBuf> {
    Ok(store
        .scratch_dir()
        .map_err(|e| commands::store_failure(store.root(), &e))?
        .join(format!("observations-{verify}")))
}
pub(crate) mod command_files;
mod outside;
mod repairs;
mod requal_chains;
pub(crate) mod reread;
mod rollback;
mod second;
mod spelling_query;
pub(crate) mod steps;
mod sweep;
mod unaccepted;
mod unparsed;
mod waive;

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
    lookup_retries: u64,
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
    /// (`m4.fold.movers`, `m4.fold.stayers`; WP-295, D-C). On a stop
    /// without publication these count the unchanged image (WP-496).
    movers: u64,
    stayers: u64,
    /// Final fold counts when its image was withheld.
    attempted: Option<StayerCensus>,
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
    /// Kiln WP-5271 assumptions on successful W1 cut queries, by root and observer.
    placement_assumptions: BTreeMap<String, u64>,
    judge: Option<judge::Counts>,
    ladder_report: Option<Value>,
    rung_zero_findings: BTreeMap<Digest, (usize, usize)>,
    /// WP-250: the publication gate's reading of a stop's image.
    publication: Option<GateRecord>,
    /// The readers that hold the image back (`reader_not_accepted`).
    not_accepted: Option<unaccepted::Unaccepted>,
    fold_error: Option<String>,
    /// The fold error's own text (WP-378): `fold_error` is its stable kind, this
    /// names the cause (the unit key, the file) so a corpus log and the round record
    /// show why the round stopped.
    fold_error_detail: Option<String>,
    blocked_by_fold: u64,
    wall_ns: u64,
    peaks: WorkerPeaks,
}

/// WP-250: one publication gate. `checked` is false when the pre-image could
/// not be bound and the image was published unverified.
#[derive(Clone, Debug, Default)]
struct GateRecord {
    carried: Vec<Value>,
    skipped_includes: slip_verify::run::skipped_includes::Fold,
    issues: Vec<issues::Issue>,
    issue_pins: BTreeMap<Digest, BTreeSet<String>>,
    checked: bool,
    missing: BTreeMap<Digest, Vec<u8>>,
    verify_round: u64,
    /// Rejected readers, by observer, with their main files.
    rejected: BTreeMap<Digest, Vec<u8>>,
    /// The side effects of rejected readers that nothing places (WP-631).
    unplaced: Vec<Value>,
    /// Readers with no usable pre-image, by observer, with their main files:
    /// frozen, not checked.
    no_pre_image: BTreeMap<Digest, Vec<u8>>,
    /// Readers whose only definite findings are dropped nominations Kiln's
    /// directive witnesses clear (WP-255): published unverified.
    nomination_only: u64,
    /// Neither rejected nor verified: each reader by observer, with its main
    /// file.
    unverified: BTreeMap<Digest, Vec<u8>>,
    /// The part of `unverified` whose image the run published: the readers
    /// that read a file of the patch. Empty until the run is over.
    published: BTreeSet<Digest>,
    /// Why each rejected or unverified reader is not verified.
    why: BTreeMap<Digest, publication::Why>,
    pins_added: u64,
    pins_withdrawn: BTreeSet<Digest>,
    frozen_added: u64,
    /// WP-264: units made bringer holders for the next round.
    holders_added: u64,
}

impl GateRecord {
    /// WP-609: the readers whose image the run published and that verify did
    /// not accept, with their main files.
    fn published_not_verified(&self) -> BTreeMap<Digest, Vec<u8>> {
        let published = |(observer, _): &(&Digest, &Vec<u8>)| self.published.contains(observer);
        self.unverified.iter().filter(published).map(|(&id, main)| (id, main.clone())).collect()
    }
}

/// Per-observer tracking across rounds for `--summary`.
#[derive(Clone, Debug)]
struct UnitTrack {
    pending_sites: Option<pending::Survey>,
    observer: Digest,
    main_path: Vec<u8>,
    round0_status: Status,
    inputs: BTreeSet<Vec<u8>>,
    refusal_reasons: BTreeSet<String>,
    proposed_edits_last_round: bool,
    survey_indeterminate: BTreeMap<String, u64>,
    /// The round-0 survey's `m4.survey.paired_routes` (WP-406).
    paired_routes: u64,
    /// The round-0 survey's `m4.survey.udir_witness.*` (WP-255), by the name after
    /// that prefix.
    udir_witness: BTreeMap<String, u64>,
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
    withdrawal_start: Option<u64>,
    refusal_reasons: BTreeSet<String>,
    map_failure: Option<String>,
    rq_emitted: BTreeMap<String, u64>,
    rq_retained: BTreeMap<String, u64>,
    rq_dropped: BTreeMap<String, u64>,
    digest_indeterminate: BTreeMap<String, u64>,
    h_violation: u64,
}

impl UnitTrack {
    /// The map shard of `round` and its content id, from one decode (WP-1013). A run that
    /// is `judged` names a file without an id as such.
    fn decode_plan_shard(
        observer: Digest,
        round: u64,
        shard: Option<Vec<u8>>,
        judged: bool,
    ) -> Result<Option<(Shard, Digest)>> {
        let Some(bytes) = shard else { return Ok(None) };
        Shard::from_bytes_with_id(&bytes).map(Some).map_err(|e| {
            let no_id = judged.then(|| slip_model::formats::content_id(&bytes).err()).flatten();
            Failure::Input(match no_id {
                Some(e) => format!("migrate run: map shard id: {e}"),
                None => format!("migrate run: shard {observer} round {round}: {e}"),
            })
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

    fn map_missing(&mut self) {
        self.map_failed("map_missing", "missing map shard".to_owned());
    }

    fn map_failed(&mut self, cause: &str, message: String) {
        self.refuse(cause.to_owned());
        if let Some(round) = self.rounds.last_mut() {
            round.map_failure = Some(message);
        }
    }
}

/// Entry point for hidden harness-only `slip migrate run`. The run says where it
/// is while it goes on, and how it ended (`spec/landed/migrate/WP-1009.md`).
pub(crate) fn main(a: &MigrateRunArgs, out: &mut dyn Write, err: &mut dyn Write) -> Result<u8> {
    // Defense-in-depth gate check (also enforced in `lib.rs::run` before arg parsing).
    if let Err(msg) = require_harness_gate() {
        return Err(Failure::Input(format!("migrate run: {msg}")));
    }
    let file = |name: &str| a.rounds_dir.as_ref().map(|dir| dir.join(name));
    let run = progress::Run::start(progress::To {
        quiet: a.quiet,
        verbose: a.verbose,
        log: file("run.log"),
        times: file("run-times.json"),
        first: format!("{}, the database is not read", options_line(a)),
    });
    let result = run_steps(a, &run, out, err);
    if let Err(Failure::Input(why) | Failure::Usage(why)) = &result {
        progress::failed(|| why.clone());
    }
    let ended = |code: &u8| ![status::USAGE, status::INTERNAL].contains(code);
    run.finish(result.as_ref().ok().copied().filter(ended));
    result
}

/// What of the command line changes how long the steps take.
fn options_line(a: &MigrateRunArgs) -> String {
    let jobs = a.run.jobs.map_or_else(|| "default".to_owned(), |n| n.to_string());
    format!("{}, -j {jobs}", crate::version_line())
}

#[allow(clippy::too_many_lines)]
fn run_steps(
    a: &MigrateRunArgs,
    progress_run: &progress::Run,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8> {
    let coordinator_start = Instant::now();
    progress::begin_uncounted("steps file", "lines");
    // Read once: it can be a pipe, or a file of `--rounds-dir` that this run
    // writes again (WP-951).
    let given = a.policy.as_ref().map_or(Ok(String::new()), |path| {
        fs::read_to_string(path).map_err(|e| Failure::Input(format!("{}: {e}", path.display())))
    });
    // Before anything can end the run: a list is of the last run alone (WP-945).
    if let Some(dir) = &a.rounds_dir {
        sweep::control::conflicts::clear(dir, a.policy.as_deref(), given.as_deref().ok())?;
    }
    let given = given?;

    let from_str =
        a.from.to_str().ok_or_else(|| Failure::Usage("`--from` must be valid UTF-8".to_owned()))?;
    let to_str =
        a.to.to_str().ok_or_else(|| Failure::Usage("`--to` must be valid UTF-8".to_owned()))?;
    let rule = MigrateRule::parse(from_str, to_str)
        .map_err(|e| Failure::Usage(format!("migrate run: {e}")))?;

    let Steps { policy, mut renames, waivers, name_text } = {
        let steps = steps::parse(&given)?;
        let waives = !steps.waivers.is_empty() || steps.name_text.is_some();
        if !steps.renames.is_empty() || waives {
            // A line that does not hold ends the run early, and what an earlier
            // run published is not to look like its result.
            for file in [&a.patch, &a.vfs, &a.summary].into_iter().flatten() {
                one_pass::remove_stale(file)?;
            }
        }
        steps::fits(&steps, a)?;
        progress::count(given.lines().count());
        steps
    };

    let ownership = commands::ownership(&a.owned, &a.readonly)?
        .ok_or_else(|| Failure::Usage("`migrate run` needs `--owned`".to_owned()))?;
    let mut unobserved: Vec<Vec<u8>> = a
        .unobserved
        .iter()
        .map(|p| {
            slip_spelling::real_path(p)
                .map(|r| r.as_os_str().as_bytes().to_vec())
                .map_err(|e| Failure::Input(format!("{}: {}", p.display(), e.detail())))
        })
        .collect::<Result<Vec<_>>>()?;
    unobserved.sort();
    unobserved.dedup();

    progress::begin_uncounted("store", "");
    let store = commands::open_store(&a.run.store, Access::Exclusive)?;
    // Not before: a run that has the store can be writing its log there.
    if let Some(dir) = &a.rounds_dir {
        // If this fails, the run says so where it needs the directory.
        let _ = fs::create_dir_all(dir);
    }
    progress_run.write_files();
    let (say, clean) = (progress_run.on_signal(), pool::cleanup_on_signal(&store));
    signals::install(Box::new(|| {
        say();
        clean();
    }));
    progress::begin_uncounted("database", "entries");

    let (plan, plan_id) = match &a.source {
        PlanSource::Db(dbs) => {
            let mut sink = std::io::sink();
            let (plan, id, _) =
                commands::build_and_publish(dbs, a.closed_world, a.run.jobs, &store, &mut sink)?;
            (plan, id)
        }
        PlanSource::Plan(x) => commands::load_plan_for_kiln(&store, x)?,
    };

    let entries = plan.observers.len() + plan.excluded.len();
    progress::count(entries);
    progress::describe(&format!(
        "{}, {} world, {entries} database entries",
        options_line(a),
        if plan.closed_world { "closed" } else { "open" },
    ));
    let command_files = command_files::CommandFiles::default();
    let sel_indices = selected_indices(&plan, &a.run, err);
    let selected: Vec<Observer> = sel_indices.iter().map(|&i| plan.observers[i].clone()).collect();

    let (outside, left_out) = outside::of_plan(&plan, &a.run);
    let released = second::released(a, &selected, &outside)?;
    let with_second = a.site_ladders && !a.records_only;
    let readers = (selected.as_slice(), outside.as_slice());
    progress::begin("compilers", selected.len() + outside.len(), "commands");
    let second = with_second.then(|| second::judge(a, &plan, &store, readers, err)).transpose()?;
    // Without a second judge no compiler is asked anything, and none is named.
    let named = second.as_ref().map(|judge| second::name_compilers(a, &store, &selected, judge));
    let named = named.transpose()?;
    let a = named.as_ref().unwrap_or(a);
    let mut outside = second
        .as_ref()
        .map_or_else(outside::Rows::default, |judge| outside::Rows::ask(judge, &outside, err));
    outside
        .release(&released, &a.compilers.not_asked)
        .map_err(|e| Failure::Input(format!("migrate run: {e}")))?;

    let files_bytes = ownership.to_bytes();
    let files_id =
        store.publish_blob(&files_bytes).map_err(|e| commands::store_failure(store.root(), &e))?;

    let tool = commands::tool();
    remove_survey_meta(&store, &plan_id)?;
    let key = Key {
        plan: plan_id,
        rule: rule.clone(),
        files: files_id,
        // The publication gate verifies every published image (WP-250).
        cover_records: true,
        closed_world: crate::skipped_includes::declares_closed_world(&plan),
        tool: survey_key::require_running_image("migrate run")?,
    };

    // ----- Phase 1: round-0 survey -------------------------------------------
    let survey_start = Instant::now();
    progress::begin("survey", selected.len(), "units");
    let (expected, mut survey_peaks) = round0_shards(&store, &key, &selected, &a.run, err)?;
    let strict_surveys = KeyedShards::new(&store, plan_id, &plan, &sel_indices, expected);

    // Initialise per-observer tracking from round-0 shards.
    let mut ladder_survey = blame::Survey::default();
    ladder_survey.place_spelled = a.judged_control;
    let mut declared = renames::Declared::default();
    // WP-992: whether a unit without a plan is listed. Only a run that lists causes and
    // plans one pass has such units.
    let mut lists_plan_gaps = a.judged_control && !a.back_out && a.passes <= 1;
    // WP-1007, WP-1028: the readers that the plan is made without, if they are listed.
    let mut factless = BTreeSet::new();
    let mut unparsed = unparsed::Unparsed::default();
    let mut entities = second::Entities::default();
    let mut definitions = (!plan.excluded.is_empty()).then(BTreeSet::new);
    let mut tracks: Vec<UnitTrack> = Vec::with_capacity(selected.len());
    progress::begin("survey, read", selected.len(), "readers");
    let read = progress::counter();
    for (pos, obs) in selected.iter().enumerate() {
        let mut track = UnitTrack {
            observer: obs.id,
            main_path: obs.main.path.clone(),
            pending_sites: None,
            round0_status: Status::Failed,
            inputs: BTreeSet::new(),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            udir_witness: BTreeMap::new(),
            rounds: Vec::new(),
        };
        track.inputs.insert(obs.main.path.clone());
        if let Ok(Some(bytes)) = slip_reduce::Shards::open(&strict_surveys, pos)
            && let Ok(shard) = Shard::from_bytes(&bytes)
        {
            track.round0_status = shard.outcome.status;
            if lists_plan_gaps && let Some(why) = slip_reduce::fold::left_out(&shard) {
                factless.insert(obs.id);
                unparsed.observe(why.kind, &shard);
            }
            if !renames.is_empty() {
                declared.observe(&store, &ownership, &shard)?;
            }
            if a.site_ladders && shard.outcome.status == Status::Ok {
                if with_second {
                    entities.observe(&store, &shard)?;
                }
                ladder_survey.observe(&store, &shard)?;
            }
            track.pending_sites = pending::Survey::from_shard(&shard);
            // WP-1028: a listed unit has no such record, and is asked for no evidence.
            if let Some(rows) = definitions.as_mut()
                && !factless.contains(&obs.id)
                && !shard
                    .made_by
                    .as_ref()
                    .and_then(|m| m.cover_records)
                    .and_then(|id| store.read_blob(&id).ok().flatten())
                    .is_some_and(|bytes| {
                        crate::declare::cover_records::definitions(&bytes, rows).unwrap_or(false)
                    })
            {
                definitions = None;
            }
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
            for c in &shard.counters {
                if let Some(name) = c.name.strip_prefix("m4.survey.udir_witness.") {
                    *track.udir_witness.entry(name.to_owned()).or_default() += c.value;
                }
            }
        }
        tracks.push(track);
        read.add();
    }

    // WP-1028: with so many units that did not parse nothing is listed, and the fold fails.
    let too_many = unparsed.too_many(selected.len());
    lists_plan_gaps &= too_many.is_none();

    // Before any judgment: a rename that was not done would be one more cause.
    // With too many such units no line is checked, and none is said to be.
    // Those units are asked for evidence after all, and have no macro definitions.
    if too_many.is_some() {
        renames.clear();
        definitions = None;
    } else {
        declared.check(&renames, (selected.len(), factless.len()), &rule, a)?;
    }

    // Fail closed on owned non-header files read by no unit of the run (from
    // Kiln's per-unit input records), unless explicitly declared `--unobserved`
    // (configurations outside the claim; compile-database units cannot be
    // declared unobserved). `--readonly` does not escape this check: an unread
    // defining file under an owned tree would still go out of sync with moved
    // headers. Unread owned headers are counted and listed in `summary.json`
    // without refusing yet.
    let closure = check_owned_closure(&ownership, &unobserved, store.root(), &plan, &tracks)?;
    progress::note(|| {
        format!("{} owned files, --owned paths: {}", closure.owned_files, ownership.owned.len())
    });
    if !closure.gaps.is_empty() {
        let why = || {
            let files: Vec<_> = closure.gaps.iter().map(|gap| gap.display().to_string()).collect();
            format!("closure_gap: read by no unit of the run: {}", files.join(", "))
        };
        let shown = closure.gaps.len().min(50);
        let _ = writeln!(
            err,
            "slip: migrate run: closure_gap: {} owned file(s) read by no unit of the run:",
            closure.gaps.len(),
        );
        for path in &closure.gaps[..shown] {
            let _ = writeln!(err, "  {}", path.display());
        }
        if closure.gaps.len() > shown {
            let _ = writeln!(err, "  ... and {} more", closure.gaps.len() - shown);
        }
        // WP-1007: what a unit without facts reads can be unrecorded, and such a run
        // publishes nothing.
        if factless.is_empty() {
            progress::failed(why);
            return Ok(status::USAGE);
        }
        progress::note(why);
    }

    // WP-1028: the units that the plan is made without give no placement evidence either.
    let without = |id: &Digest| lists_plan_gaps && factless.contains(id);
    let placed: Vec<_> = selected.iter().filter(|obs| !without(&obs.id)).cloned().collect();
    let round0_statuses: Vec<(&[u8], Status)> = tracks
        .iter()
        .filter(|track| !without(&track.observer))
        .map(|track| (track.main_path.as_slice(), track.round0_status))
        .collect();
    let (excluded, peaks) = placement::excluded::survey(
        &store,
        &key,
        &plan,
        &ownership,
        definitions.as_ref(),
        &a.run,
        err,
    )?;
    survey_peaks.max = survey_peaks.max.max(peaks.max);
    survey_peaks.sum = survey_peaks.sum.max(peaks.sum);
    let population =
        placement::evaluate_population(&plan, selected.len(), &round0_statuses, |row| {
            excluded.get(&placement::excluded::origin(row)).cloned().unwrap_or_default()
        });
    let mut placement_report = placement::Report::new(a.placement_assumptions, population);
    placement_report.write_disabled_notice(err);
    let mut fact_placement = placement::Prepared::default();
    let mut qualified_surveys = None;
    let mut survey_round = 0;
    if placement_report.enabled() {
        let scratch = store.scratch_dir().map_err(|e| commands::store_failure(store.root(), &e))?;
        let sites = scratch.join("migrate-fact-placements");
        fs::create_dir(&sites).map_err(|e| Failure::Input(format!("{}: {e}", sites.display())))?;
        let result = (|| {
            let mut survey = |round, sites: &Path, readers: &[Observer]| {
                let (shards, peaks) =
                    run_survey_map(&store, &key, readers, round, Some(sites), &a.run, err)?;
                survey_peaks.max = survey_peaks.max.max(peaks.max);
                survey_peaks.sum = survey_peaks.sum.max(peaks.sum);
                Ok::<_, Failure>(shards)
            };
            fact_placement =
                placement_report.prepare(0, &sites, &placed, |round, dir, readers| {
                    begin_placements("survey", dir, readers);
                    survey(round, dir, readers).map(drop)
                })?;
            if fact_placement.uses_assumptions() {
                // Preliminary passes use the reserved discovery lane.
                survey_round = 1 << 61;
                progress::begin("survey, with placements", selected.len(), "units");
                let expected = survey(survey_round, &sites, &selected)?;
                placement_report.validate_plan(&sites, &placed, &fact_placement)?;
                write_store_file_streamed(&store, "placement-hazards.0", |out| {
                    placement_report.write_plan_hazards(&sites, out)
                })?;
                if let Some(line) = placement_report.hazard_cost() {
                    let _ = writeln!(err, "{line}");
                }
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
    let initial_surveys = qualified_surveys.as_ref().unwrap_or(&strict_surveys);
    let survey_metrics = PhaseMetrics { wall_ns: elapsed_ns(survey_start), peaks: survey_peaks };

    // Synthetic transform request shared across rounds (all rounds share rule & ownership).
    let transform = Transform {
        kind: TransformKind::Script,
        ownership: ownership.clone(),
        indivisible: true,
        rename: None,
        batch: Vec::new(),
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

    // ----- Phase 2: multi-round fold -> plan -> reduce -> pin loop -----------
    let plan_start = Instant::now();
    let mut plan_peaks = WorkerPeaks::default();
    let mut pins = RunPins::default();
    let mut rollback = rollback::Rollback::default();
    // WP-404: per pin, the classes of the sites that pinned it in the round it joined
    // (`PinsByClass::key_classes`), for the stayer census.
    let mut pinned_by: BTreeMap<Digest, BTreeSet<String>> = BTreeMap::new();
    let mut unwritten_names = BTreeMap::new();
    // WP-726: the movers that stay with such a unit, and what each is tied to.
    let mut follows: BTreeMap<Digest, Option<Digest>> = BTreeMap::new();
    let mut frozen = BTreeMap::new();
    // WP-361: the directive fallback set, by real path and offset. It only grows.
    let mut fallback: BTreeSet<(Vec<u8>, u64)> = BTreeSet::new();
    // WP-264: the bringer holders (basis root extension 34). They only grow.
    let mut bringer_holders: BTreeSet<Digest> = BTreeSet::new();
    let mut rounds: Vec<RoundSummary> = Vec::new();
    let mut final_stop_reason = "no_rounds".to_owned();
    let mut final_edit_set: Option<(Digest, EditSet)> = None;
    let mut final_fold: Option<FoldOutput> = None;
    let mut final_retained = RetainedSpellings::new();
    let mut final_heads = HeadObligations::new();
    let mut final_judged: Option<(
        Digest,
        std::sync::Arc<slip_model::Overlay>,
        slip_apply::LineCounts,
    )> = None;
    let mut sweep_pins = BTreeSet::new();
    let mut sweep_created = BTreeSet::new();
    let mut aliases = BTreeSet::new();
    let mut sweep_trace = sweep::Trace::default();
    // WP-950: the plan that was proposed, while others look past its collisions.
    let mut proposed_plan: Option<Proposed> = None;
    let mut judge_driver = judge::Driver::new(a.site_ladders, a.records_only);
    judge_driver.waivers = waivers;
    judge_driver.name_text = name_text;
    judge_driver.second = second.map(|judge| {
        let digests = second::Use { digest: a.outcome_digest, cross_check: a.cross_check_compiled };
        let how = (a.hold_unseen_rows, digests, judge_driver.name_text.clone());
        second::Second::new(judge, &ownership, entities, released, how)
    });
    judge_driver.images.outside = outside;

    let blob_store = StoreFactBlobs(&store);
    let mut bank: Option<passes::Bank> = None;
    let mut pass_log = passes::Log::default();
    let mut saved_tracks = None;
    let mut frames: Vec<passes::Frame> = Vec::new();
    let mut final_declared = None;
    let part_loader = StoreBasisParts(&store);

    // WP-361: a round that grows the fallback set takes no pins and does not
    // count toward `max_rounds`. Each such round adds at least one of the plan's
    // finitely many directives, so the run takes at most `max_rounds` plus the
    // number of directives in the plan's files.
    let mut growth_rounds = 0u64;
    // WP-250: a round the publication gate sends back adds a pin or a frozen
    // reader (finitely many) and does not count toward `max_rounds`.
    let mut gate_rounds = 0u64;
    let mut round = 0u64;
    // The ladder command has one logical sweep. A change to the pinned
    // input uses a fresh map round and the remaining judge budget.
    let mut sweep_replans = 0u64;
    let mut refolded = None;
    // WP-992: the units that a plan of this run was made without, and the readers among
    // them. Such a run publishes nothing (`may_write`).
    let mut plan_gaps: Vec<PlanGap> = Vec::new();
    let mut refused_surveys = BTreeSet::new();
    let fold = |surveys: &KeyedShards<'_>, files: &passes::Base<'_>, opts: &mut FoldOptions| {
        said_fold(selected.len(), || slip_reduce::fold::fold(surveys, &blob_store, files, opts))
    };
    // WP-1007: whether a line of the steps file is about something that such a reader alone
    // may declare.
    let mut steps_unchecked = !factless.is_empty() && !renames.is_empty();
    while if a.passes > 1 {
        round - sweep_replans < a.passes
    } else {
        round - sweep_replans < a.max_rounds + growth_rounds + gate_rounds
    } {
        round += 1;
        let round_start = if a.site_ladders { plan_start } else { Instant::now() };
        let file_source =
            passes::Base { rule: &rule, bank: bank.as_ref(), pass: round - sweep_replans };
        let surveys = if let Some(b) = &bank {
            survey_round = 0;
            Some(b.observations(&store, &plan, &sel_indices, &mut ladder_survey)?)
        } else {
            None
        };
        let survey_shards = surveys.as_ref().unwrap_or(initial_surveys);
        for track in &mut tracks {
            track.rounds.push(UnitRound { round, ..UnitRound::default() });
        }
        let options = |pins: &BTreeSet<Digest>, judged, driver: &judge::Driver| {
            let mut fold_opts = FoldOptions::new(rule.clone(), ownership.clone(), Wraps::Wired);
            fold_opts.unlisted_readonly = a.unlisted_readonly;
            fold_opts.closed_world = closed_world_holds(&plan, sel_indices.len());
            fold_opts.list_plan_gaps = lists_plan_gaps;
            fold_opts.physical_only = a.site_ladders;
            fold_opts.judged_pins = judged;
            fold_opts.policy = policy.clone();
            fold_opts.pins = pins.iter().copied().collect();
            fold_opts.frozen.clone_from(&frozen);
            let sites: BTreeSet<_> =
                fallback.iter().chain(driver.pair_origins()).cloned().collect();
            fold_opts.directive_fallback = DirectiveFallback { sites: sites.into_iter().collect() };
            fold_opts.bringer_holders =
                BringerHolders { units: bringer_holders.iter().copied().collect() };
            fold_opts
        };
        // WP-636: the fold for a unit that stays was made before the last
        // plan was given up.
        let (mut fold_opts, folded) = refolded.take().map_or_else(
            || {
                let mut opts = options(&pins.adopted, sweep_replans != 0, &judge_driver);
                let folded = fold(survey_shards, &file_source, &mut opts);
                (opts, folded)
            },
            |(opts, folded)| (opts, Ok(folded)),
        );
        let mut fold_out = match folded {
            Ok(fo) => fo,
            Err(e) if bank.is_some() => {
                pass_log.abandon_fold(
                    fold_kind(&e),
                    elapsed_ns(round_start),
                    bank.as_ref().unwrap().id,
                );
                (tracks, frozen) = saved_tracks.take().expect("banked tracks");
                break;
            }
            Err(_) if proposed_plan.is_some() => {
                let ladders = rounds.last_mut().and_then(|last| last.ladder_report.as_mut());
                sweep_trace.end_past().report(ladders.expect("the proposed plan has a report"));
                break;
            }
            Err(e @ slip_reduce::fold::FoldError::UnlistedDeclaringFiles { .. }) => {
                progress::failed(|| e.to_string());
                let _ = writeln!(err, "slip: migrate run: {e}");
                return Ok(status::USAGE);
            }
            Err(e) => {
                progress::failed(|| e.to_string());
                let reason = fold_kind(&e).to_owned();
                let _ = writeln!(err, "slip: migrate run: {e}");
                if let Some(why) = &too_many {
                    progress::note(|| why.clone());
                    let _ = writeln!(err, "slip: migrate run: {why}");
                }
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
                    lookup_retries: 0,
                    pins_total: pins.adopted.len() as u64,
                    frozen_added: 0,
                    frozen_total: frozen.len() as u64,
                    fallback_added: 0,
                    fallback_total: fallback.len() as u64,
                    s8_units: 0,
                    attempted: None,
                    movers: 0,
                    stayers: 0,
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
                    ladder_report: None,
                    rung_zero_findings: BTreeMap::new(),
                    judge: (a.judge_rounds > 0).then(judge::Counts::default),
                    publication: None,
                    not_accepted: None,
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

        steps_unchecked |= !fold_out.unbound.is_empty();
        for gap in &fold_out.plan_gaps {
            if !plan_gaps.iter().any(|old| old.what == gap.what) {
                progress::note(|| format!("plan gap: {}", gap.words));
                // What was said of a reader is printed already, with it.
                if !gap.kind.is_reader() {
                    let _ = writeln!(err, "slip: migrate run: {}", gap.words);
                }
                plan_gaps.push(gap.clone());
                refused_surveys.extend(gap.kind.is_reader().then_some(gap.what));
            }
        }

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
        write_store_file_atomic(&store, &format!("basis.{round}"), &basis_bytes)?;
        write_store_file_atomic(
            &store,
            &format!("stay-explain.{round}"),
            stay_explain_text(&fold_out).as_bytes(),
        )?;
        write_store_file_atomic(
            &store,
            &format!("frozen-explain.{round}"),
            fold_out.frozen_explain.to_text().as_bytes(),
        )?;

        // Scratch directory for per-observer requalify site proposals (`ContestTally`).
        let scratch = store.scratch_dir().map_err(|e| commands::store_failure(store.root(), &e))?;
        let sites_dir = scratch.join(format!("migrate-sites-r{round}"));
        fs::create_dir(&sites_dir)
            .map_err(|e| Failure::Input(format!("{}: {e}", sites_dir.display())))?;

        // The refusal-chain census (`requal-chains.<round>`, §6.6): only the
        // round's own map takes it, never a placement probe.
        let census = requal_chains::enabled();
        let mut map = |round, dir: &Path, (judge, census), readers: &[Observer]| {
            run_plan_map(
                &store,
                &plan_id,
                readers,
                round,
                &rule,
                files_id,
                basis_id,
                transform_id,
                dir,
                (judge, census, a.site_ladders, a.judged_control),
                (a.passes > 1 && judge, bank.as_ref().map(|b| b.id), key.closed_world),
                &a.run,
                err,
            )
        };
        let planned = (|| {
            let allowed =
                placement_report.prepare(round, &sites_dir, &placed, |probe, dir, readers| {
                    begin_placements("plan", dir, readers);
                    map(probe, dir, (false, false), readers).map(drop)
                })?;
            if placement_report.enabled() {
                fact_placement.write_for_map(&sites_dir)?;
            }
            progress::next("plan");
            progress::begin("plan #", selected.len(), "units");
            let summary = map(round, &sites_dir, (a.judge_rounds > 0, census), &selected)?;
            placement_report.validate_plan(&sites_dir, &placed, &allowed)?;
            if placement_report.enabled() {
                write_store_file_streamed(&store, &format!("placement-hazards.{round}"), |out| {
                    placement_report.write_plan_hazards(&sites_dir, out)
                })?;
            }
            Ok(summary)
        })();
        let map_summary = match planned {
            Ok(s) => s,
            Err(e) => {
                let _ = fs::remove_dir_all(&sites_dir);
                return Err(e);
            }
        };
        if let Some(line) = placement_report.hazard_cost() {
            let _ = writeln!(err, "{line}");
        }

        let round_peaks = WorkerPeaks::from_run(&map_summary.run);
        plan_peaks.max = plan_peaks.max.max(round_peaks.max);
        plan_peaks.sum = plan_peaks.sum.max(round_peaks.sum);

        // Collect per-observer shards, requalify counters, indeterminate causes, and ContestTally.
        let mut tally = ContestTally::default();
        let mut retained = RetainedSpellings::new();
        let mut heads = HeadObligations::new();
        let mut brought = publication::BroughtKeeps::new();
        let mut planned = 0u64;
        let mut unparsed = 0u64;
        let mut h_violation = 0u64;
        let mut indeterminate: BTreeMap<String, u64> = BTreeMap::new();
        let mut requalify_refusals: BTreeMap<String, u64> = BTreeMap::new();
        let mut placement_assumptions = BTreeMap::new();
        let mut t2_sites = BTreeSet::new();
        let mut residue_proposals = (a.residue_budget.unwrap_or(0) != 0 || a.judge_rounds > 0)
            .then(ResidueProposals::default);
        let mut sweep =
            a.site_ladders.then(|| sweep::Sweep::new(std::mem::take(&mut ladder_survey)));
        if let Some(pass) = &mut sweep {
            pass.turn_aliases(&fold_out)?;
        }
        let mut judge_offers = (a.judge_rounds > 0).then(judge_sites::Offers::default);
        let mut chains = census.then(requal_chains::Census::default);
        let mut unwritten = census::Unwritten::default();

        progress::begin("plan #, read", selected.len(), "readers");
        let read = progress::counter();
        let judged = judge_offers.is_some();
        let beside = |id: Digest, kind: &str| sites_dir.join(format!("{id}.{kind}"));
        let unread =
            |path: &Path, e: std::io::Error| Failure::Input(format!("{}: {e}", path.display()));
        // A reader's plan, on whichever thread is free.
        let decode = |at: usize| -> Result<Option<ReaderPlan>> {
            let id = selected[at].id;
            let bytes = store
                .read_shard(&plan_id, Phase::Map, round, &id)
                .map_err(|e| commands::store_failure(store.root(), &e))?;
            let Some((shard, shard_id)) = UnitTrack::decode_plan_shard(id, round, bytes, judged)?
            else {
                return Ok(None);
            };
            let mut plan = ReaderPlan { shard, sites: Vec::new(), kept: Vec::new(), offers: None };
            if refused_surveys.contains(&id) || plan.shard.outcome.status != Status::Ok {
                return Ok(Some(plan));
            }
            let path = beside(id, "sites");
            let raw = fs::read(&path).map_err(|e| unread(&path, e))?;
            (plan.sites, plan.kept) =
                crate::worker::decode_site_proposals(&raw).map_err(Failure::Input)?;
            if judged {
                let path = beside(id, "judge");
                match fs::read(&path) {
                    Ok(raw) => {
                        let offers = plan.offers.insert(judge_sites::Offers::default());
                        offers.add(&plan.shard, shard_id, &raw).map_err(Failure::Input)?;
                    }
                    // This reader remains in the input set but offers no rung.
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(unread(&path, e)),
                }
            }
            Ok(Some(plan))
        };
        // The readers' plans in their order. `apart`: each table on a thread of its own.
        let mut join = |at: usize, plan: &mut Result<Option<ReaderPlan>>, apart| -> Result<()> {
            let (obs, track) = (&selected[at], &mut tracks[at]);
            read.add();
            track.proposed_edits_last_round = false;
            if plan.is_err() {
                std::mem::replace(plan, Ok(None))?;
            }
            let Ok(Some(ReaderPlan { shard, sites, kept, offers })) = plan else {
                track.map_missing();
                unparsed += 1;
                return Ok(());
            };
            let (shard, sites) = (&*shard, &**sites);
            if refused_surveys.contains(&obs.id) {
                // Without facts its own text is not edited, though it may have a map.
                unparsed += 1;
                let gap = plan_gaps.iter().find(|gap| gap.what == obs.id);
                let (word, words) = gap.map_or(("", ""), |gap| (gap.word(), &gap.words));
                track.map_failed(word, words.to_owned());
            } else if shard.outcome.status == Status::Ok {
                if !fact_placement.survey_inputs_match(&obs.id, shard.inputs.as_deref()) {
                    return Err(Failure::Input(format!(
                        "migrate run: qualified survey inputs changed for observer {}",
                        obs.id,
                    )));
                }
                planned += 1;
                if let Some(chains) = &mut chains {
                    let path = beside(obs.id, "chains");
                    match fs::read(&path) {
                        Ok(raw) => chains.add(&raw).map_err(Failure::Input)?,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => return Err(Failure::Input(format!("{}: {e}", path.display()))),
                    }
                }
                let (table, mut swept) = (&mut fold_out.physical, Ok(()));
                let mut sweep = || -> Result<()> {
                    let Some(pass) = &mut sweep else { return Ok(()) };
                    pass.observe(shard, sites);
                    let path = beside(obs.id, "written");
                    let raw = fs::read(&path).map_err(|e| unread(&path, e))?;
                    if let Some(table) = table {
                        table.add_written(&raw).map_err(|e| Failure::Input(e.to_string()))?;
                    }
                    if a.judged_control {
                        let path = beside(obs.id, "refused");
                        let raw = fs::read(&path).map_err(|e| unread(&path, e))?;
                        let failed = |e| Failure::Input(format!("{}: {e}", path.display()));
                        pass.refused_names(&raw).map_err(failed)?;
                    }
                    Ok(())
                };
                ordered::all(
                    apart,
                    [
                        Box::new(|| {
                            if let (Some(all), Some(offers)) = (&mut judge_offers, &*offers) {
                                all.absorb(offers);
                            }
                        }),
                        Box::new(|| swept = sweep()),
                        Box::new(|| {
                            tally.add(sites);
                            unwritten.observe(sites, shard.edits.as_ref());
                        }),
                        Box::new(|| {
                            if let Some(evidence) = track.rounds.last_mut() {
                                record_proposals(
                                    sites,
                                    shard.edits.as_ref(),
                                    evidence,
                                    &mut retained,
                                    &mut heads,
                                    residue_proposals
                                        .as_mut()
                                        .filter(|_| !rollback.readers.contains(&obs.id)),
                                );
                            }
                        }),
                    ],
                );
                swept?;
                // A bringer holder keeps no name past a bringer; the filter
                // only makes the set's growth plain.
                let keeps: BTreeSet<Digest> =
                    kept.iter().copied().filter(|u| !bringer_holders.contains(u)).collect();
                if !keeps.is_empty() {
                    brought.insert(obs.id, keeps);
                }
                if let Some(evidence) = track.rounds.last_mut() {
                    let dropped = evidence.rq_dropped.values().sum::<u64>();
                    if dropped != 0 && !rollback.readers.contains(&obs.id) {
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
                track.map_failed(cause, refused_unit::words(&shard.outcome.message).to_owned());
            }
            if let Some(inputs) = &shard.inputs {
                for f in inputs {
                    track.inputs.insert(f.path.clone());
                }
            }
            for c in &shard.counters {
                if let Some(name) = c.name.strip_prefix("m4.w1.placement_assumption.") {
                    let tag = match name {
                        "a1_a3_unresolvable" => "A1/A3'-unresolvable",
                        "a2_platform" => "A2'-platform",
                        "r1_transitive_lex" => "R1-transitive-lex",
                        "a4_guard_reentry" => "A4-guard-reentry",
                        "a6_observed_configurations" => "A6-observed-configurations",
                        "a8_observed_unit" => "A8-observed-unit",
                        _ => name,
                    };
                    *placement_assumptions.entry(tag.to_owned()).or_insert(0) += c.value;
                } else if c.name == "m4.rq.h_violation" {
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
            Ok(())
        };
        commands::with_readers(&a.run, selected.len(), |threads| {
            // The four tables have a thread each, while this one waits.
            let apart = threads > 5;
            let readers = if apart { threads - 3 } else { threads };
            ordered::in_order(readers, selected.len(), decode, |at, plan| join(at, plan, apart))
        })?;
        if let Some(offers) = &judge_offers {
            progress::note(|| format!("{} offers", offers.offered_readings()));
        }
        let _ = fs::remove_dir_all(&sites_dir);
        if let Some(offers) = judge_offers.as_ref().filter(|o| o.offered_readings() > 0) {
            let _ = writeln!(err, "slip: {}", offers.held());
        }

        // A unit that nothing in the plan writes stays, and the rest is planned
        // again. They are movers, so this ends.
        let bodies =
            fold_out.physical.as_ref().filter(|_| sweep.is_some()).map(|table| {
                sweep::Sweep::body_subjects(table, |key| fold_out.stay_set.contains(key))
            });
        let unwritten = unwritten.movers(&fold_out.mover_units, &bodies.unwrap_or_default());
        if !unwritten.is_empty() {
            if let Some(key) = unwritten.keys().find(|key| pins.adopted.contains(*key)) {
                return Err(Failure::Input(format!(
                    "migrate run: internal error: the staying unit {key} moves"
                )));
            }
            if a.judged_control && sweep_trace.began() {
                let table = fold_out.physical.as_ref().expect("ladder fold");
                let kept = sweep_trace.hold_names(round, &unwritten, table)?;
                pins.replace(kept, sweep_trace.causes(), &mut pinned_by, &mut follows);
            } else {
                for &key in unwritten.keys() {
                    pins.adopted.insert(key);
                    pinned_by.entry(key).or_default().insert(sweep::UNWRITTEN_NAME.into());
                }
            }
            unwritten_names.extend(unwritten);
            if let Some(pass) = sweep {
                ladder_survey = pass.into_survey();
            }
            sweep_replans += 1;
            continue;
        }

        progress::next("reduce");
        progress::begin("reduce #", selected.len(), "readers");
        let failed: BTreeSet<_> = tracks
            .iter()
            .filter(|track| track.final_map_failure().is_some())
            .map(|track| track.observer)
            .collect();
        let newly_failed = failed.iter().any(|id| !frozen.contains_key(id));
        let round_shards = StoreShards::new(&store, plan_id, &plan, round, &sel_indices);
        let of_failed =
            FailedMapSurveys { shards: survey_shards, round: survey_round, failed: &failed };
        let (basis, opts) = (&fold_out.basis, &mut fold_opts);
        match commands::with_readers(&a.run, sel_indices.len(), |threads| {
            opts.threads = threads;
            verify_basis_with_surveys(
                basis,
                &part_loader,
                &round_shards,
                of_failed,
                &blob_store,
                opts,
            )
        }) {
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

        // Reduce round shards into an EditSet via product reduce_round. A
        // reader the publication gate froze is read as a failed map: it
        // claims nothing (WP-250).
        let withheld: BTreeSet<Digest> = frozen
            .iter()
            .filter(|(_, f)| publication::withholds(&f.cause))
            .map(|(id, _)| *id)
            .chain(rollback.readers.iter().copied())
            .collect();
        if let Some(mut pass) = sweep {
            let mut offers = judge_offers.take().unwrap_or_default();
            offers.add_readers(&tracks);
            let table = fold_out.physical.as_mut().expect("ladder fold");
            pass.old_spellings(table, !a.no_old_spelling_aliases);
            let table = fold_out.physical.as_ref().expect("ladder fold");
            // The owned census omits dependency primaries. Consult the
            // complete physical stay set for a shared definition.
            pass.bodies(table, &rule.to[0], |key| fold_out.stay_set.contains(key))?;
            let mut projection = pass.finish(&offers, &tally);
            projection.lookup_points(table);
            if a.judged_control {
                sweep_trace.begin(&pins.adopted);
            }
            projection.resume(std::mem::take(&mut sweep_trace));
            let (id, first, _) = sweep::project(
                &store,
                plan_id,
                &plan,
                round,
                &sel_indices,
                (transform_id, &transform),
                &a.run,
                &projection.ladders,
                &refused_surveys,
            )?;
            let next_fold = RefCell::new(None);
            let adopted = &pins.adopted;
            let refold = |pins: &sweep::Pins, driver: &judge::Driver| {
                let pins = pins.over(adopted);
                let mut opts = options(&pins, true, driver);
                let folded = fold(survey_shards, &file_source, &mut opts);
                let folded = folded.map_err(|e| e.to_string())?;
                let follows = census::follows(&fold_out, &folded, &pins);
                next_fold.replace(Some((opts, folded)));
                Ok(follows)
            };
            let basis = judge::Basis {
                command_files: &command_files,
                pass: (a.passes > 1).then_some(&file_source),
                store: &store,
                plan: &plan,
                plan_id,
                selected: &selected,
                selection: &sel_indices,
                withheld: &withheld,
                plan_gaps: &plan_gaps,
                refused_surveys: &refused_surveys,
                steps_unchecked,
                rollback: &rollback,
                request: (transform_id, &transform),
                round,
                args: a,
                given: &given,
                ordinary: &first,
                directive_fallback: &fallback,
                tracks: &tracks,
                fold: &fold_out,
                retained: &retained,
                heads: &heads,
                refold: Some(&refold),
            };
            let (mut result, next) = match projection.run(
                &basis,
                id,
                &mut offers,
                &fold_out,
                repairs::Context { table, rule: &rule },
                |extra, created| {
                    build_declared_with_repairs(
                        &rule,
                        &ownership,
                        &fold_out,
                        // Placement surveys supply fold facts, not cover records.
                        // Cover the input to this pass, original or banked.
                        surveys.as_ref().unwrap_or(&strict_surveys),
                        extra,
                        created,
                    )
                },
                &mut judge_driver,
                basis_id,
                err,
            )? {
                sweep::Outcome::Done(result) => (*result, None),
                sweep::Outcome::LookedPast(past) => {
                    let ladders = rounds.last_mut().and_then(|last| last.ladder_report.as_mut());
                    past.report(ladders.expect("the plan that was proposed has a report"));
                    break;
                }
                sweep::Outcome::Replan(mut next) => {
                    let Some(end) = next.end.take() else {
                        keep_back(&mut next, &mut pins, &mut pinned_by, &mut follows)?;
                        (ladder_survey, sweep_trace) = (next.survey, next.trace);
                        refolded = next_fold.take();
                        sweep_replans += 1;
                        continue;
                    };
                    (*end, Some((next, tracks.clone(), frozen.clone(), pinned_by.clone())))
                }
            };
            let mut advance = false;
            if a.passes > 1 {
                let mut state = "abandoned";
                let mut gained = 0;
                let mut next_bank = None;
                if let Some(winner) = &mut result.winner
                    && winner.set.state == SetState::Accepted
                    && let Some((judged, image, lines)) = &mut winner.final_image
                {
                    let flat = passes::compose(
                        bank.as_ref(),
                        &winner.set,
                        round - sweep_replans,
                        &result.ladders,
                        a.assert_flatten_i4,
                    )?;
                    let stays: BTreeSet<_> = result
                        .pins
                        .union(&result.withdrawn)
                        .copied()
                        .chain(result.held.keys().copied())
                        .collect();
                    let mut cumulative = fold_out.clone();
                    if let Some(first) = &final_fold {
                        cumulative.residents.clone_from(&first.residents);
                    }
                    let pass = round - sweep_replans;
                    let prior = frames.last().map(|f| &f.creations);
                    let prospective = prior
                        .cloned()
                        .unwrap_or_default()
                        .advance(
                            pass,
                            &flat,
                            &result.trials,
                            &result.created,
                            &result.created_units,
                        )
                        .map_err(Failure::Input)
                        .and_then(|creations| {
                            // Local verification covered the entire input to this pass.
                            // Only original units have cover records in T(0).
                            let units = prior.map(passes::Creations::units).unwrap_or_default();
                            cumulative.stay_set.kept.retain(|k| !units.contains(k));
                            let first = |k| bank.as_ref().map_or(k, |b| b.first_key(k));
                            cumulative.stay_set.kept.iter_mut().for_each(|k| *k = first(*k));
                            cumulative.stay_set.kept.sort_unstable();
                            cumulative
                                .stay_set
                                .local_kept
                                .retain(|l| !units.contains(&local_unit_key(&l.key, &l.file)));
                            for l in &mut cumulative.stay_set.local_kept {
                                l.key = first(l.key);
                            }
                            cumulative.stay_set.local_kept.sort();
                            #[cfg(test)]
                            if pass == 2 && std::env::var("WP530_CASE").as_deref() == Ok("abandon")
                            {
                                // Simulate a pass-1 stayer arriving without its creation link.
                                cumulative.stay_set.kept.push(*units.first().unwrap());
                            }
                            let declared = build_declared_with_repairs(
                                &rule,
                                &ownership,
                                &cumulative,
                                &strict_surveys,
                                &stays.difference(&units).map(|&k| first(k)).collect(),
                                &creations.keys(),
                            )?;
                            Ok((creations, declared))
                        });
                    let Some((creations, declared)) =
                        passes::reconcile(pass, prospective, &mut result.stop)?
                    else {
                        pass_log.record(
                            &result,
                            0,
                            elapsed_ns(round_start),
                            "abandoned",
                            bank.as_ref().map(|b| b.id),
                        );
                        if let Some(saved) = saved_tracks.take() {
                            (tracks, frozen) = saved;
                        } else {
                            "verify_rejected".clone_into(&mut final_stop_reason);
                        }
                        break;
                    };
                    let verify = result.gate.as_ref().expect("judged winner").verify_round;
                    let mut accepted = true;
                    let local_id = *judged;
                    let mut published = std::sync::Arc::clone(image);
                    if let Some(prior) = &bank {
                        if image.files.iter().all(|f| f.pre == f.post) {
                            accepted = false;
                            state = "no_advance";
                        } else if let Some(built) =
                            passes::combined(&store, &flat, prior, image, &creations)?
                        {
                            published = built;
                            *judged = store
                                .publish_object(Object::Overlay, &published.to_bytes())
                                .map_err(|e| commands::store_failure(store.root(), &e))?;
                            *image = std::sync::Arc::clone(&published);
                            winner.set_id = image.edits;
                            winner.set = flat.clone();
                            if let Some((_, _, previous)) = &final_judged {
                                lines.directives += previous.directives;
                                lines.shifted_edits += previous.shifted_edits;
                            }
                        } else {
                            accepted = false;
                            result.stop = creations.unprojectable(pass);
                        }
                    }
                    if accepted {
                        next_bank = Some(passes::Bank::publish(
                            &store,
                            round - sweep_replans,
                            bank.as_ref(),
                            flat,
                            published,
                            &declared,
                            verify,
                            local_id,
                            *lines,
                            &result.renamed,
                        )?);
                        frames.push(passes::Frame {
                            map_round: round,
                            base: bank.take(),
                            creations,
                            ladders: std::mem::take(&mut result.ladders),
                            table: fold_out.physical.clone().expect("ladder fold"),
                            offers,
                            retained,
                            heads,
                            declared: declared.clone(),
                            movers: fold_out
                                .mover_units
                                .iter()
                                .filter(|k| !stays.contains(*k))
                                .copied()
                                .collect(),
                            stayed: stays.clone(),
                        });
                        result.created = declared.created().iter().copied().collect();
                        final_declared = Some(declared);
                        state = "banked";
                        gained = fold_out.mover_units.iter().filter(|k| !stays.contains(*k)).count()
                            as u64;
                        advance = round - sweep_replans < a.passes;
                    }
                } else if result.stop == "no_advance" || result.stop == "base_verified" {
                    state = "no_advance";
                }
                pass_log.record(
                    &result,
                    gained,
                    elapsed_ns(round_start),
                    state,
                    next_bank.as_ref().or(bank.as_ref()).map(|b| b.id),
                );
                if bank.is_some() && next_bank.is_none() {
                    (tracks, frozen) = saved_tracks.take().expect("banked tracks");
                    break;
                }
                bank = next_bank;
            }
            let all_movers = (result.stop == "base_verified")
                .then(|| fold_out.mover_units.iter().copied().collect());
            let provisional = fold_out.mover_units.len();
            if let Value::Object(fields) = &mut result.report {
                fields.push(("plan_movers".into(), json_u64(provisional as u64)));
                fields.push(("plan_stayers".into(), json_u64(fold_out.stayer_units.len() as u64)));
            }
            let mut reported = match sweep::record_sides(fold_out, &result, &mut pinned_by, err) {
                Ok(checked) => checked,
                Err(code) => return Ok(code),
            };
            final_stop_reason = result.stop;
            sweep_pins = result.pins;
            sweep_created = result.created;
            aliases.extend(result.aliases);
            // All earlier pins are already stayers in this fold.
            let pin_count = (pins.adopted.len() + sweep_pins.len()) as u64;
            let held = provisional.saturating_sub(reported.mover_units.len()) as u64;
            let frozen_count = result.frozen.len() as u64;
            for row in &result.frozen {
                frozen.insert(row.observer, row.failure.clone());
                if let Some(t) = tracks.iter_mut().find(|t| t.observer == row.observer) {
                    t.refuse(row.failure.cause.clone());
                    if row.failure.cause == publication::WITHDRAWAL_CASCADE {
                        t.rounds.last_mut().expect("current map").withdrawal_start =
                            result.withdrawal_start;
                    }
                }
            }
            let mut rs = RoundSummary {
                round,
                stop_reason: final_stop_reason.clone(),
                planned,
                unparsed,
                basis_id: Some(basis_id.to_string()),
                basis_verified: true,
                movers: reported.mover_units.len() as u64,
                stayers: reported.stayer_units.len() as u64,
                pins_added: pin_count,
                pins_total: pin_count,
                frozen_added: frozen_count,
                frozen_total: frozen.len() as u64,
                s8_units: result.withdrawn.len() as u64,
                stay_set_size: reported.stay_set.entries.len() as u64 + held,
                publication: result.gate.as_ref().map(|v| gate_record(v, &mut tracks)),
                judge: Some(result.counts),
                ladder_report: Some(result.report),
                rung_zero_findings: result.census.findings,
                placement_assumptions,
                indeterminate,
                h_violation,
                peaks: round_peaks,
                wall_ns: elapsed_ns(round_start),
                ..RoundSummary::default()
            };
            if let Some(gate) = &mut rs.publication {
                gate.frozen_added = frozen_count;
                gate.issues = result.refutations;
                for issue in &gate.issues {
                    if let Some(key) =
                        issue.entity.filter(|k| sweep_pins.contains(k) || pins.adopted.contains(k))
                    {
                        gate.issue_pins.entry(key).or_default().insert(issue.cause.to_owned());
                    }
                }
            }
            if let Some(winner) = result.winner.take() {
                rs.edits = winner.set.edits.len() as u64;
                rs.edit_set_id = Some(winner.set_id.to_string());
                rs.edit_set_state = Some(winner.set.state.name().to_owned());
                final_judged = winner.final_image;
                final_edit_set = Some((winner.set_id, winner.set));
            }
            write_store_file_atomic(
                &store,
                &format!("pins-explain.{round}"),
                result.explain.as_bytes(),
            )?;
            rounds.push(rs);
            write_store_file_atomic(
                &store,
                &format!("stay-explain.{round}"),
                stay_explain_text(&reported).as_bytes(),
            )?;
            if !result.frozen.is_empty() {
                let explanation = &mut reported.frozen_explain;
                explanation.observers.extend(result.frozen);
                explanation.s8_units += result.withdrawn.len() as u64;
                explanation.movers = reported.mover_units.len() as u64;
                explanation.stayers = reported.stayer_units.len() as u64;
                write_store_file_atomic(
                    &store,
                    &format!("frozen-explain.{round}"),
                    explanation.to_text().as_bytes(),
                )?;
            }
            // Publish the same stays that the winning comparison judged.
            sweep_pins.extend(result.held.keys().copied());
            sweep_pins.extend(result.withdrawn);
            if let Some(keys) = all_movers {
                sweep_pins = keys;
            }
            if let Some(prior) = &final_fold {
                let last = frames.last().expect("earlier pass");
                passes::include_movers(&mut reported, prior, last, &mut pinned_by);
                reported.residents.clone_from(&prior.residents);
                // The written-declaration denominator stays in T(0) coordinates.
                reported.physical.clone_from(&prior.physical);
                if let Some(last) = rounds.last_mut() {
                    last.movers = reported.mover_units.len() as u64;
                    last.stayers = reported.stayer_units.len() as u64;
                }
            }
            write_round_record(a.rounds_dir.as_deref(), rounds.last().expect("recorded pass"))?;
            final_fold = Some(reported);
            if advance {
                pins = RunPins::default();
                saved_tracks = Some((tracks.clone(), frozen.clone()));
                frozen.clear();
                for t in &mut tracks {
                    t.inputs.clear();
                    t.refusal_reasons.clear();
                }
                fact_placement = placement::Prepared::default();
                continue;
            }
            // WP-950: this is the report of the run. What the next plans do to its
            // state is taken back after them.
            if let Some((mut next, own_tracks, own_frozen, own_pinned)) = next {
                proposed_plan = Some(Proposed {
                    tracks: std::mem::replace(&mut tracks, own_tracks),
                    frozen: std::mem::replace(&mut frozen, own_frozen),
                    pinned_by: std::mem::replace(&mut pinned_by, own_pinned),
                    follows: follows.clone(),
                    unwritten_names: unwritten_names.clone(),
                    images: judge_driver.images.clone(),
                    placement_report: placement_report.clone(),
                });
                keep_back(&mut next, &mut pins, &mut pinned_by, &mut follows)?;
                (ladder_survey, sweep_trace) = (next.survey, next.trace);
                refolded = next_fold.take();
                sweep_replans += 1;
                continue;
            }
            break;
        }
        let (mut edit_set_id, mut edit_set, _) =
            commands::with_reduce_threads(&a.run, sel_indices.len(), |threads| {
                reduce_round_with_residue(
                    &store,
                    plan_id,
                    &plan,
                    round,
                    &sel_indices,
                    (transform_id, &transform),
                    threads,
                    None,
                    Some(&withheld),
                )
            })
            .map_err(crate::transform::failure)?;

        let mut judge_counts = judge::Counts::default();
        let mut carried_gate = None;
        let mut judged_gate: Option<(GateRecord, publication::Repairs)> = None;
        final_judged = None;
        if let (Some(mut offers), Some(proposals)) = (judge_offers, &residue_proposals)
            && failed.is_empty()
            && selected.len() == plan.observers.len()
            && tracks.iter().all(|t| t.round0_status == Status::Ok)
        {
            offers.add_readers(&tracks);
            offers.withhold(&withheld);
            let observed = selected.iter().map(|o| o.id).collect();
            let basis = judge::Basis {
                command_files: &command_files,
                pass: None,
                store: &store,
                plan: &plan,
                plan_id,
                selected: &selected,
                selection: &sel_indices,
                withheld: &withheld,
                plan_gaps: &plan_gaps,
                refused_surveys: &refused_surveys,
                steps_unchecked,
                rollback: &rollback,
                request: (transform_id, &transform),
                round,
                args: a,
                given: &given,
                ordinary: &edit_set,
                directive_fallback: &fallback,
                tracks: &tracks,
                fold: &fold_out,
                retained: &retained,
                heads: &heads,
                refold: None,
            };
            let (mut winner, metrics) = basis.run(
                &offers,
                &observed,
                &proposals.dropped,
                || build_declared(&rule, &ownership, &fold_out, &strict_surveys),
                &mut judge_driver,
                err,
            )?;
            judge_counts = metrics;
            let rejected = winner.as_mut().and_then(|w| w.rejected.take());
            if let (Some(winner), Some((overlay, mut verdict))) = (&winner, rejected) {
                verdict.attribute(&fold_out, &overlay, &winner.set);
                // WP-250: the judged image has a reader rejected outright. It
                // is repaired as a stop's image would be, and its sites wait
                // for the next judge pass rather than being pinned.
                let last_round = round == a.max_rounds + growth_rounds + gate_rounds;
                let repairs = publication::repairs(
                    &winner.set,
                    &overlay,
                    &verdict,
                    (&pins.adopted, &fold_out.stay_set, &rollback.trials),
                    &frozen,
                    (&mains_of(&tracks), &brought),
                    (round, last_round),
                );
                let record = gate_record(&verdict, &mut tracks);
                if !repairs.is_empty() {
                    judge_counts.deferred.extend(winner.sites.iter().cloned());
                }
                judged_gate = Some((record, repairs));
            } else if let Some(winner) = winner {
                edit_set_id = winner.set_id;
                edit_set = winner.set;
                final_judged = winner.final_image;
                carried_gate = winner.carried.as_ref().map(|v| gate_record(v, &mut tracks));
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
        let retries = lookup_retries(&edit_set, &pins.adopted, &pins.retried_openings);
        let mut deferred = judge::places(&edit_set, &judge_counts.deferred);
        deferred.extend(retries.keys().copied());
        let mut refusal_pins = collect_refusal_pins_deferring(&edit_set, &contests, &deferred);
        let pair_blocked = pins.collect_judge_pair_pins(&mut refusal_pins, &judge_counts);
        let stringized_blocked =
            final_judged.is_none() && judge_counts.pin_unchecked_stringized(&edit_set)?;
        if stringized_blocked {
            refusal_pins.has_blocking_refusal = true;
            refusal_pins.pin_keys.extend(&judge_counts.stringized_pins);
        }
        let by_class = pins_by_class_deferring(&edit_set, &contests, &deferred);
        // A round that grows the fallback set takes no pins, so it splits none.
        let split = if refusal_pins.fallback_grows {
            PinSplit::default()
        } else {
            by_class.split(&pins.adopted)
        };
        let mut pins_explain = pins_explain_text(&edit_set, &by_class);
        write_store_file_atomic(&store, &format!("pins-explain.{round}"), pins_explain.as_bytes())?;
        if let Some(chains) = &chains {
            write_store_file_streamed(&store, &format!("requal-chains.{round}"), |out| {
                chains
                    .write(&edit_set, out)
                    .map_err(|e| Failure::Input(format!("requal-chains.{round}: {e}")))
            })?;
        }
        // The pins this round adopts, each with where it came from (the `adopted`
        // lines of `pins-explain.<round>`, `spec/harness.md` §6.6).
        let mut adopted_now: Vec<(Digest, PinSource)> = Vec::new();
        let mut pins_added = 0u64;
        let mut lookup_retries = 0;
        let mut macro_held = 0u64;
        let mut macro_block_new_pins = BTreeMap::new();
        let mut frozen_added = 0u64;
        let mut fallback_added = 0u64;
        // A missing judge reader leaves the original refusals in the edit
        // set. Do not adopt their pins or fallbacks on the way to the stop.
        let step = if judged_gate.as_ref().is_some_and(|(record, _)| !record.missing.is_empty()) {
            Step::Stop("incomplete_verification")
        } else {
            next_step(
                &refusal_pins,
                &pins.adopted,
                newly_failed,
                counts.requalify_refusals.contains_key("rq_unemitted"),
                round == a.max_rounds + growth_rounds + gate_rounds,
                a.max_pins,
            )
        };
        // Try a named subject before moving from a site to its readers.
        // A held reader must also see no surviving write through a shared file.
        let mut bounds = rollback::Bounds::new((pair_blocked, stringized_blocked), deferred);
        if matches!(step, Step::Stop("pin_none" | "stuck")) {
            bounds.collect(&edit_set, &selected, &round_shards.withholding(Some(&withheld)))?;
        }
        let retry = rollback.retry(
            &edit_set,
            &tracks,
            &fold_out.mover_units,
            &step,
            &bounds,
            &pins.adopted,
        );
        let mut stop_reason = match step {
            Step::Stop("pin_none")
                if let Some(budget @ 1..) = a.residue_budget
                    && bounds.deferred.is_empty()
                    && let Some(proposals) = &residue_proposals =>
            {
                let readers = residue_readers(&edit_set, &tracks);
                let residue = ResidueOptions {
                    budget,
                    readers: &readers,
                    expected: &proposals.expected,
                    dropped: &proposals.dropped,
                };
                let (id, candidate, _) =
                    commands::with_reduce_threads(&a.run, sel_indices.len(), |threads| {
                        reduce_round_with_residue(
                            &store,
                            plan_id,
                            &plan,
                            round,
                            &sel_indices,
                            (transform_id, &transform),
                            threads,
                            Some(&residue),
                            Some(&withheld),
                        )
                    })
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
                adopted_now.extend(pin_sources(
                    &new_pins,
                    |k| by_class.origins.contains_key(k),
                    &judge_counts.stringized_pins,
                    &pins.pairs,
                ));
                for k in &new_pins {
                    pinned_by.entry(*k).or_insert_with(|| {
                        let mut classes = by_class.key_classes(k);
                        if judge_counts.stringized_pins.contains(k) {
                            classes.insert("stringized_argument_mismatch".to_owned());
                        }
                        if pins.pairs.contains(k) {
                            classes.insert("directive_visibility_unknown".to_owned());
                        }
                        classes
                    });
                }
                pins.adopted.extend(new_pins);
                if !refusal_pins.fallback_grows {
                    pins.pairs.clear();
                    lookup_retries = retries.len() as u64;
                    pins.retried_openings.extend(retries.into_values().flatten());
                }
                let before = fallback.len();
                fallback.extend(contests.sites);
                fallback_added =
                    (fallback.len() - before + judge_counts.pair_fallback.len()) as u64;
                if fallback_added > 0 {
                    growth_rounds += 1;
                }
                frozen_added = join_failed_maps(&mut frozen, &tracks, round);
                "continue".to_owned()
            }
        };
        // WP-250: a stop that would publish verifies its image first. A
        // rejected reader is not converged: pin the edits that broke it, or
        // freeze it, and plan again. A judged image was verified already.
        let shared = rollback.observed_write(&edit_set, &tracks);
        let blocked = (pair_blocked || stringized_blocked) && stop_reason != "continue";
        let mut gate = carried_gate;
        // A rejected image to repair: the judge's (which never stops the
        // run), or the stop's (which stops it when nothing can be repaired).
        let mut pending = judged_gate.map(|(record, repairs)| (record, repairs, false));
        let original = rollback.identity(&edit_set, &fold_out.mover_units, &withheld, &tracks);
        if pending.is_none()
            && stop_reason != "continue"
            && !blocked
            && (edit_set.state == SetState::Accepted || original)
            && final_judged.is_none()
        {
            #[cfg(test)]
            passes::driver::lose_from(&mut edit_set_id, &mut edit_set);
            let basis = judge::Basis {
                command_files: &command_files,
                pass: None,
                store: &store,
                plan: &plan,
                plan_id,
                selected: &selected,
                selection: &sel_indices,
                withheld: &withheld,
                plan_gaps: &plan_gaps,
                refused_surveys: &refused_surveys,
                steps_unchecked,
                rollback: &rollback,
                request: (transform_id, &transform),
                round,
                args: a,
                given: &given,
                ordinary: &edit_set,
                directive_fallback: &fallback,
                tracks: &tracks,
                fold: &fold_out,
                retained: &retained,
                heads: &heads,
                refold: None,
            };
            let mut checked = basis.publication(
                edit_set_id,
                &edit_set,
                original,
                || build_declared(&rule, &ownership, &fold_out, &strict_surveys),
                &mut judge_driver,
                err,
            )?;
            checked.verdict.attribute(&fold_out, &checked.image.1, &edit_set);
            let verdict = &checked.verdict;
            let decision = publication::decide(
                &verdict.no_pre_image,
                &withheld,
                verdict.checked.then_some(verdict),
            );
            if decision == publication::Decision::Publish && rollback.holds(verdict, original) {
                if original {
                    "base_verified".clone_into(&mut stop_reason);
                }
                gate = Some(gate_record(verdict, &mut tracks));
                final_judged = Some(checked.image);
            } else if decision == publication::Decision::Publish {
                let record = gate_record(verdict, &mut tracks);
                if let Some(repairs) = publication::strict_repair(
                    verdict,
                    &withheld,
                    &mut tracks,
                    round,
                    retry.as_ref(),
                ) {
                    pending = Some((record, repairs, true));
                } else {
                    gate = Some(record);
                }
            } else {
                // A rejected reader, or one with no pre-image to read it by:
                // nothing publishes unchecked.
                let last_round = round == a.max_rounds + growth_rounds + gate_rounds;
                let repairs = publication::repairs(
                    &edit_set,
                    &checked.image.1,
                    verdict,
                    (&pins.adopted, &fold_out.stay_set, &rollback.trials),
                    &frozen,
                    (&mains_of(&tracks), &brought),
                    (round, last_round),
                );
                pending = Some((gate_record(verdict, &mut tracks), repairs, true));
            }
        }
        let repairing_gate = pending.is_some();
        let mut gate_blocked = false;
        if let Some((mut record, repairs, stops)) = pending {
            for key in &repairs.released {
                if pins.adopted.remove(key) {
                    pinned_by.remove(key);
                    record.pins_withdrawn.insert(*key);
                }
            }
            if !record.missing.is_empty() {
                gate_blocked = true;
                "incomplete_verification".clone_into(&mut stop_reason);
            } else if a
                .max_pins
                .is_some_and(|max| (pins.adopted.len() + repairs.pins.len()) as u64 > max)
            {
                "max_pins".clone_into(&mut stop_reason);
                gate_blocked = true;
            } else if repairs.is_empty() {
                if !record.issues.is_empty() {
                    gate_blocked = true;
                    issues::gate_stop(&record.issues).clone_into(&mut stop_reason);
                } else if stops {
                    gate_blocked = true;
                    "verify_rejected".clone_into(&mut stop_reason);
                }
            } else {
                record.pins_added = repairs.pins.len() as u64;
                record.frozen_added = repairs.frozen.len() as u64;
                record.holders_added = repairs.holders.len() as u64;
                pins_added += record.pins_added;
                frozen_added += record.frozen_added;
                for issue in &record.issues {
                    if let Some(key) = issue.entity.filter(|k| repairs.pins.contains(k)) {
                        record.issue_pins.entry(key).or_default().insert(issue.cause.to_owned());
                    }
                }
                for key in &repairs.pins {
                    if !pins.adopted.contains(key) {
                        adopted_now.push((*key, PinSource::VerifyGate));
                    }
                    pinned_by.entry(*key).or_insert_with(|| {
                        record.issue_pins.get(key).cloned().unwrap_or_else(|| {
                            BTreeSet::from([publication::FROZEN_CAUSE.to_owned()])
                        })
                    });
                }
                rollback.record(&repairs, &pins.adopted);
                pins.adopted.extend(repairs.pins);
                frozen.extend(repairs.frozen);
                bringer_holders.extend(repairs.holders);
                gate_rounds += 1;
                "continue".clone_into(&mut stop_reason);
            }
            gate = Some(record);
        }
        // A rejected shared write gets the gate's exact repair first.
        // Even a passing candidate must leave a held reader's inputs alone.
        if let Some(retry) = retry
            && (a.residue_budget.is_none() || retry.shared)
            && !repairing_gate
        {
            if a.max_pins.is_some_and(|max| (pins.adopted.len() + retry.pins.len()) as u64 > max) {
                "max_pins".clone_into(&mut stop_reason);
            } else if round == a.max_rounds + growth_rounds + gate_rounds {
                "max_rounds".clone_into(&mut stop_reason);
            } else {
                pins_added += retry.pins.len() as u64;
                for (&key, &cause) in &retry.pins {
                    adopted_now.push((key, PinSource::Rollback(cause)));
                    pinned_by.entry(key).or_default().insert(cause.into());
                }
                pins.adopted.extend(retry.pins.into_keys());
                frozen_added += retry.readers.len() as u64;
                for (observer, cause) in retry.readers {
                    let track = tracks.iter_mut().find(|t| t.observer == observer).unwrap();
                    track.refuse(cause.to_owned());
                    rollback.readers.insert(observer);
                    frozen.insert(
                        observer,
                        FrozenMapFailure {
                            main_file: track.main_path.clone(),
                            round,
                            cause: cause.into(),
                        },
                    );
                }
                rollback.repaired = true;
                rollback.strict = true;
                pins.pair_pin_none = false;
                pins.pairs.clear();
                "continue".clone_into(&mut stop_reason);
            }
        }
        if !adopted_now.is_empty() {
            pins_explain.push_str(&adopted_lines(&edit_set, &by_class, &adopted_now));
            write_store_file_atomic(
                &store,
                &format!("pins-explain.{round}"),
                pins_explain.as_bytes(),
            )?;
        }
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
            lookup_retries,
            pins_total: pins.adopted.len() as u64,
            frozen_added,
            frozen_total: frozen.len() as u64,
            fallback_added,
            fallback_total: (fallback.len() + judge_driver.pair_origins().count()) as u64,
            s8_units: fold_out.frozen_explain.s8_units,
            attempted: None,
            movers: fold_count("m4.fold.movers"),
            stayers: fold_count("m4.fold.stayers"),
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
            ladder_report: None,
            rung_zero_findings: BTreeMap::new(),
            judge: (a.judge_rounds > 0).then_some(judge_counts),
            publication: gate,
            not_accepted: None,
            fold_error: None,
            fold_error_detail: None,
            blocked_by_fold: 0,
            wall_ns: elapsed_ns(round_start),
            peaks: round_peaks,
        };
        // Preserve the attempt even if building or publishing its image
        // fails. A completed run without changes projects this record below.
        write_round_record(a.rounds_dir.as_deref(), &rs)?;
        rounds.push(rs);

        // Re-fold guard pins before applying the image. On a pin or round
        // limit, report the stop with an empty image.
        final_edit_set = if (blocked || shared) && stop_reason != "continue" || gate_blocked {
            let cause = if gate_blocked {
                publication::FROZEN_CAUSE
            } else if shared {
                "shared_with_held_reader"
            } else if stringized_blocked {
                "stringized_argument_unverified"
            } else {
                "directive_visibility_unknown"
            };
            for track in &mut tracks {
                track.mark_withheld_edits(cause);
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

    let looked_past = proposed_plan.is_some();
    if let Some(first) = proposed_plan {
        (tracks, frozen) = (first.tracks, first.frozen);
        (pinned_by, follows) = (first.pinned_by, first.follows);
        unwritten_names = first.unwritten_names;
        judge_driver.images = first.images;
        placement_report = first.placement_report;
    }
    if frames.len() > 1 {
        #[cfg(test)]
        passes::driver::lose_banked(&store, bank.as_mut().expect("accepted bank"))?;
        let current = bank.as_ref().expect("accepted bank");
        let frame = frames.last().expect("last pass");
        let moved = passes::image_movers(final_fold.as_ref().expect("banked fold"), &frames);
        let basis = judge::Basis {
            command_files: &command_files,
            pass: None,
            rollback: &rollback,
            store: &store,
            plan: &plan,
            plan_id,
            selected: &selected,
            selection: &sel_indices,
            withheld: &BTreeSet::new(),
            plan_gaps: &plan_gaps,
            refused_surveys: &refused_surveys,
            steps_unchecked,
            request: (transform_id, &transform),
            round: frames.len() as u64,
            args: a,
            given: &given,
            ordinary: &current.flat,
            directive_fallback: &fallback,
            tracks: &tracks,
            fold: &moved,
            retained: &RetainedSpellings::default(),
            heads: &HeadObligations::default(),
            refold: None,
        };
        let movers = moved.mover_units.iter().copied().collect();
        let declared = &frame.declared;
        let mut checked =
            passes::gate(&basis, &current.overlay, &movers, declared, &mut judge_driver, err)?;
        #[cfg(test)]
        passes::driver::challenge(
            &basis,
            &mut frames,
            current,
            &mut checked,
            &rule,
            &strict_surveys,
            &mut judge_driver,
        )?;
        pass_log.sweeps += 1;
        if !checked.clean {
            let repaired = passes::replay(
                &basis,
                &mut frames,
                &mut pass_log,
                &mut judge_driver,
                &mut checked,
                &rule,
                &strict_surveys,
                err,
            )?;
            if let Some(repaired) = repaired {
                if repaired.set.state != SetState::Accepted {
                    "base_verified".clone_into(&mut final_stop_reason);
                }
                final_edit_set = Some((repaired.image.edits, repaired.set));
                final_judged = Some((checked.id, repaired.image, repaired.lines));
                final_declared = Some(repaired.declared);
                if let Some(fold) = &mut final_fold {
                    let lost = fold
                        .mover_units
                        .iter()
                        .filter(|k| !repaired.movers.contains(k))
                        .copied()
                        .collect();
                    record_replayed_stayers(fold, &lost, &mut pinned_by);
                }
            } else {
                final_edit_set = None;
                final_judged = None;
                "verify_rejected".clone_into(&mut final_stop_reason);
            }
        }
        if checked.clean
            && let Some(fold) = &mut final_fold
        {
            census::recount(fold, &checked.placement);
        }
        if let Some(last) = rounds.last_mut() {
            // The last round now reports the T(0) comparison. Its
            // placement evidence may differ from the banked pass.
            if checked.clean
                && let Some(Value::Object(fields)) = &mut last.ladder_report
                && let Some((_, missing)) =
                    fields.iter_mut().find(|(k, _)| k == "placement_missing")
            {
                *missing = Value::Bool(checked.placement.missing);
            }
            last.publication = Some(gate_record(&checked.verdict, &mut tracks));
            last.edit_set_id = final_edit_set.as_ref().map(|(id, _)| id.to_string());
            last.edits = final_edit_set.as_ref().map_or(0, |(_, s)| s.edits.len() as u64);
            last.edit_set_state = final_edit_set.as_ref().map(|(_, s)| s.state.name().into());
            last.stop_reason.clone_from(&final_stop_reason);
            if let Some(fold) = &final_fold {
                last.movers = fold.mover_units.len() as u64;
                last.stayers = fold.stayer_units.len() as u64;
            }
            if let Some(report) = last.ladder_report.as_mut() {
                reconcile_published_aliases(
                    report,
                    final_edit_set.is_some(),
                    final_declared.as_ref(),
                    &sweep_created,
                    &pass_log.replays,
                    last.round,
                );
            }
            write_round_record(a.rounds_dir.as_deref(), last)?;
        }
    }
    let judged = final_judged.as_ref().map(|(id, ..)| *id);
    if final_edit_set.as_ref().is_some_and(|(_, set)| judge_driver.withholds(set.state, judged)) {
        final_edit_set = None;
        "reader_not_accepted".clone_into(&mut final_stop_reason);
        for track in &mut tracks {
            track.mark_withheld_edits(publication::FROZEN_CAUSE);
        }
        if let Some(fold) = &mut final_fold {
            let movers = fold.mover_units.iter().copied().collect();
            record_replayed_stayers(fold, &movers, &mut pinned_by);
        }
        if let Some(last) = rounds.last_mut() {
            (last.edit_set_id, last.edit_set_state, last.edits) = (None, None, 0);
            last.not_accepted = judge_driver.holding(judged);
            last.stop_reason.clone_from(&final_stop_reason);
            if let Some(fold) = &final_fold {
                last.movers = fold.mover_units.len() as u64;
                last.stayers = fold.stayer_units.len() as u64;
            }
            if let Some(report) = last.ladder_report.as_mut() {
                reconcile_published_aliases(
                    report,
                    false,
                    final_declared.as_ref(),
                    &sweep_created,
                    &pass_log.replays,
                    last.round,
                );
            }
        }
    }
    let one_pass = a.judged_control && !a.back_out;
    // A plan that looks past a collision keeps back what nobody declared to stay.
    // Nothing of it is published, however it ended (WP-950).
    let mut kept_back = looked_past;
    if !may_write(looked_past, &plan_gaps) {
        kept_back |= final_edit_set.is_some();
        (final_edit_set, final_judged) = (None, None);
    }
    if one_pass
        && final_edit_set.is_none()
        && (kept_back || one_pass::is_conflict(&final_stop_reason))
    {
        one_pass::CONFLICTS.clone_into(&mut final_stop_reason);
        if let Some(last) = rounds.last_mut() {
            last.stop_reason.clone_from(&final_stop_reason);
        }
    }
    let plan_metrics = PhaseMetrics { wall_ns: elapsed_ns(plan_start), peaks: plan_peaks };

    // ----- Phase 3: final overlay, patch, VFS overlay, DECL, summary ---------
    progress::begin_uncounted("publication", "files");
    retain_published_aliases(&mut aliases, final_declared.as_ref(), &sweep_created);
    let apply_start = Instant::now();
    let published_creations =
        final_declared.as_ref().map(|d| d.created().to_vec()).unwrap_or_default();
    // What the listing, the patch and the last line say of it (WP-713).
    let published = judged.filter(|_| final_edit_set.is_some());
    let images = &judge_driver.images;
    let not_compiled = published.map_or_else(Vec::new, |image| images.not_compiled(image));
    let not_confirmed = published.map_or_else(Vec::new, |image| {
        images.not_confirmed(image, &selected, &a.compilers.not_asked)
    });
    let by_another = published.map_or_else(Vec::new, |image| images.compiled_by_another(image));
    let exceptions = [&*not_confirmed, &*not_compiled, &*by_another].concat();
    let not_selected = outside::not_selected(&plan, &selected, &left_out);
    let (emitted_readers, compared) = images.readers(judged, a.records_only, &selected);
    let unnamed = judged.map_or_else(Vec::new, |id| images.no_moved_name_lines(id, &selected));
    let proposed = images.proposed_line(judged);
    let (unconfirmed, doubts) = images.unconfirmed(judged, final_edit_set.is_some(), &selected);
    let (released_rows, released) =
        judged.map_or((Value::Null, Vec::new()), |id| images.released_rows(id, &selected));
    let mut overlay_id: Option<Digest> = None;
    let mut changed_files: BTreeSet<Vec<u8>> = BTreeSet::new();
    // What apply did to line numbers (`spec/landed/edits/WP-390.md` §3, §4).
    let mut line_counts = slip_apply::LineCounts::default();

    if let Some((set_id, edit_set)) = &final_edit_set {
        if edit_set.state == SetState::Accepted
            || (final_stop_reason == "base_verified" && final_judged.is_some())
        {
            if let Some(fold) = &final_fold
                && let Some(file) = unvouched_edit(edit_set, &fold.frozen_explain, &tracks)
            {
                let file = String::from_utf8_lossy(file);
                let why = format!(
                    "migrate run: internal error: edit in unvouched file {file} whose readers failed their maps"
                );
                let _ = writeln!(err, "slip: {why}");
                progress::failed(|| why);
                return Ok(status::USAGE);
            }
            let declared = a
                .declared
                .as_ref()
                .zip(final_fold.as_ref())
                .map(|(path, fold)| {
                    if let Some(decl) = final_declared {
                        return Ok((path, decl));
                    }
                    build_declared_with_repairs(
                        &rule,
                        &ownership,
                        fold,
                        &strict_surveys,
                        &sweep_pins,
                        &sweep_created,
                    )
                    .map(|decl| (path, decl))
                })
                .transpose()?;
            let (ov_id, built, counts) = if let Some(judged) = final_judged {
                judged
            } else {
                let blobs = StoreBlobs(&store);
                let kept = kept_spellings(edit_set, final_retained)?;
                let heads = head_obligations(edit_set, &final_heads)?;
                let (built, counts) = slip_apply::build_counted(
                    edit_set,
                    *set_id,
                    &DiskFiles,
                    &kept,
                    &heads,
                    &mut |_, bytes| blobs.put(bytes).map(|_| ()),
                )
                .map_err(|e| Failure::Input(format!("migrate run: build overlay: {e:?}")))?;
                let id = store
                    .publish_object(Object::Overlay, &built.to_bytes())
                    .map_err(|e| commands::store_failure(store.root(), &e))?;
                (id, std::sync::Arc::new(built), counts)
            };
            line_counts = counts;
            overlay_id = Some(ov_id);
            if a.assert_flatten_i4
                && edit_set.state == SetState::Accepted
                && edit_set.flat.is_none()
            {
                verify_corpus_flatten_i4(&store, edit_set, &built)?;
            }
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
            publish_files(
                edit_set,
                final_fold.as_ref(),
                &frames,
                &vfs_entries,
                a.vfs.as_deref(),
                declared,
                || {
                    if let Some(patch_path) = &a.patch
                        && let Some(refused) = write_patch(
                            &store,
                            &built,
                            patch_path,
                            a.relative_to.as_deref(),
                            &exceptions.iter().flat_map(|l| [l.as_str(), "\n"]).collect::<String>(),
                        )
                        .map_err(crate::transform::failure)?
                    {
                        let (name, _) = crate::transform::apply::refused_name(&refused);
                        return Err(Failure::Input(format!("migrate run: patch refused ({name})")));
                    }
                    Ok(())
                },
            )?;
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
    } else if one_pass {
        // An empty patch would look like a run without anything to do.
        for file in [&a.patch, &a.vfs].into_iter().flatten() {
            one_pass::remove_stale(file)?;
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

    progress::count(changed_files.len());
    // A completed sweep already reconciled even its identity and abandoned
    // images. Without a fold both drivers fall back to survey ownership.
    let unpublished =
        (changed_files.is_empty() && (!a.site_ladders || final_fold.is_none())).then(|| {
            Unpublished::new(
                &final_stop_reason,
                final_fold.as_ref(),
                initial_surveys,
                &blob_store,
                &rule,
            )
        });
    if let Some(last) = rounds.last_mut() {
        if let Some(stopped) = &unpublished {
            stopped.project(last, final_fold.as_ref().map(|f| stayer_census(f, &pinned_by)));
        }
        if let Some(gate) = &mut last.publication {
            let edited = |t: &&UnitTrack| t.inputs.iter().any(|p| changed_files.contains(p));
            gate.published = (tracks.iter().filter(edited).map(|t| t.observer))
                .filter(|observer| gate.unverified.contains_key(observer))
                .collect();
        }
        write_round_record(a.rounds_dir.as_deref(), last)?;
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
        a.site_ladders,
    );
    let share_moved = final_fold.as_ref().map(one_pass::Share::of).unwrap_or_default();
    let plan_state =
        if one_pass { share_moved.plan_state(&final_stop_reason, plan_state) } else { plan_state };
    let decided = judge_driver.images.decided(judged, selected.len());
    let (digest_fields, digest_lines) = judge_driver.images.digests(judged);
    let overruled = judge_driver.images.overruled(judged);
    // An image that is not published can have such readers beside a refused one.
    let asks_texts = judge_driver.images.asks_texts(judged);
    let of_rule = judge_driver.waived(asks_texts);
    let others = asks_texts
        .map_or_else(Vec::new, |image| judge_driver.images.told_texts(image, &selected, of_rule));
    let spelled = asks_texts.map(|_| waive::ByTexts::spelled(of_rule, &others));
    let waived = judge_driver.waived(judged).filter(|_| overlay_id.is_some());
    let name_text = judge_driver.name_text.as_ref().filter(|_| overlay_id.is_some());
    let name_text = name_text.map(|line| waive::ByTexts::name(line, waived));
    // It ends the first line.
    let mut reading_only = judge_driver.images.reading_only(judged);
    let alias_count = published_alias_count(overlay_id, &aliases);
    let unwritten = census::unwritten_names(final_fold.as_ref(), &unwritten_names);
    if let Some(summary_path) = &a.summary {
        let coordinator_peak = self_hwm();
        let coordinator_metrics = PhaseMetrics {
            wall_ns: elapsed_ns(coordinator_start),
            peaks: WorkerPeaks { max: coordinator_peak, sum: coordinator_peak },
        };
        let mut doc = render_summary_json(
            &plan_id,
            plan.closed_world,
            &placement_report,
            &tool,
            &rule,
            a.max_rounds,
            a.site_ladders,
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
            &follows,
            unpublished.as_ref(),
            final_edit_set.as_ref().map_or(&[], |(_, set)| set.residue.as_slice()),
            &closure,
        );
        if !unwritten.is_empty()
            && let Value::Object(fields) = &mut doc
        {
            let rows = unwritten.iter().map(|(name, (path, lo, hi))| {
                json_obj(vec![
                    ("name", Value::Str((*name).into())),
                    ("site", blame::location(&sweep::site(path, *lo, *hi))),
                ])
            });
            fields.push(("unwritten_names".into(), Value::Array(rows.collect())));
        }
        if a.site_ladders
            && let Value::Object(fields) = &mut doc
        {
            fields.push(("old_spelling_aliases".into(), Value::Bool(!a.no_old_spelling_aliases)));
            fields.push(("alias_count".into(), json_u64(alias_count)));
            let emitted = judged.map_or(Value::Null, |id| judge_driver.images.json(id, &selected));
            fields.push(("records_only".into(), Value::Bool(a.records_only)));
            fields.push(("emitted".into(), emitted));
            fields.push(("emitted_readers".into(), emitted_readers));
            let spent = judge_driver.second.as_ref().map_or(Value::Null, second::Second::spent);
            fields.push(("emitted_time".into(), spent));
            fields.push(("released_by_code_comparison".into(), released_rows));
            fields.push(("unconfirmed".into(), unconfirmed));
            let outside = judge_driver.images.outside_json(judged);
            fields.push(("not_taken_by_the_front_end".into(), outside));
            for (name, lines) in [
                ("not_confirmed", &not_confirmed),
                ("not_compiled", &not_compiled),
                ("compiled_by_another", &by_another),
                ("not_selected", &not_selected),
            ] {
                let lines = lines.iter().cloned().map(Value::Str).collect();
                fields.push((name.into(), Value::Array(lines)));
            }
        }
        if a.judged_control
            && let Value::Object(fields) = &mut doc
        {
            let counts = decided.counts().into_iter();
            fields.extend(counts.map(|(name, n)| (name.to_owned(), json_u64(n as u64))));
            fields.extend(digest_fields.into_iter().map(|(name, of)| (name.to_owned(), of)));
            if a.spelling_query.asks() {
                fields.push((
                    "spelling_query".into(),
                    judge_driver.spelling_query.json(a.spelling_query),
                ));
            }
            if one_pass {
                let last = rounds.last().and_then(|round| round.ladder_report.as_ref());
                fields.extend(sweep::unwritten::summary(last));
            }
            if let Some(waived) = waived.and_then(waive::Accepted::json) {
                fields.push(("waived".into(), waived));
            }
            for of in [name_text, spelled].into_iter().flatten() {
                fields.push((of.field().into(), of.json()));
            }
            if !plan_gaps.is_empty() {
                fields.push(("plan_gaps".into(), json_u64(plan_gaps.len() as u64)));
                let unparsed = plan_gaps.iter().filter(|gap| gap.kind == PlanGapKind::Unparsed);
                let unparsed = unparsed.count() as u64;
                if unparsed != 0 {
                    fields.push(("units_not_parsed".into(), json_u64(unparsed)));
                }
            }
            // Of a refused unit no line is checked, and its item says so (WP-1007).
            if !renames.is_empty() && refused_surveys.is_empty() {
                let done = renames.iter().map(|step| Value::Str(steps::checked(step)));
                fields.push(("renames_checked".into(), Value::Array(done.collect())));
            }
        }
        if a.passes > 1 {
            if overlay_id.is_some()
                && let Some(frame) = frames.last()
            {
                frame.creations.report(&mut doc, &published_creations);
            }
            pass_log.append(&mut doc, a.passes, a.judge_rounds);
        }
        let text = json::write_pretty(&doc)
            .map_err(|e| Failure::Input(format!("migrate run: summary json: {e}")))?;
        write_file_atomic(summary_path, text.as_bytes())?;
    }

    if one_pass && overlay_id.is_some() {
        let reading_only = std::mem::take(&mut reading_only);
        let first = share_moved.line(waived, overruled, [name_text, spelled]);
        let _ = writeln!(out, "{first}{reading_only}");
    }
    if !plan_gaps.is_empty() {
        let n = plan_gaps.len();
        let _ = writeln!(
            out,
            "plan gaps {n}: nothing can be published: {n} unit(s) could not be planned"
        );
    }
    let mut share = String::new();
    if a.site_ladders
        && let Some(fold) = &final_fold
    {
        let (m, s) = (fold.mover_units.len(), fold.stayer_units.len());
        share = format!(
            ", {m} movers, {s} stayers, old_spelling_aliases={} alias_count={alias_count}",
            !a.no_old_spelling_aliases
        );
        if let Value::Float(p) = moved_pct_json(m as u64, s as u64) {
            use std::fmt::Write as _;
            let _ = write!(share, ", {p:.1}% moved");
        }
        let census = stayer_census(fold, &pinned_by);
        census::report_defect(out, &census);
    }
    let (ownership_issues, failed_spellings) =
        refutations(&rounds).fold((0u64, 0u64), |(o, s), (_, issue, _)| match issue.class() {
            "ownership" => (o + 1, s),
            "spelling" => (o, s + 1),
            _ => (o, s),
        });
    let assumptions_suffix =
        placement_report.status_tag().map_or_else(String::new, |tag| format!(", {tag}"));
    let held_back = rounds.last().and_then(|r| r.not_accepted.as_ref());
    let held_back = held_back.map_or_else(String::new, unaccepted::Unaccepted::line);
    let _ = writeln!(
        out,
        "migrate run: {} round(s) ({final_stop_reason}), plan {plan_state}, {} changed file(s), {} #line, {} line-shifting edit(s), {} frozen, {unfrozen_failed} unfrozen-failed, closed_world {}, {ownership_issues} ownership issues, {failed_spellings} failed spellings{share}{assumptions_suffix}{held_back}{reading_only}",
        rounds.len(),
        changed_files.len(),
        line_counts.directives,
        line_counts.shifted_edits,
        frozen.len(),
        plan.closed_world,
    );
    if a.site_ladders && a.passes > 1 {
        let _ = writeln!(out, "{}", sweep::unwritten::OFF);
    }
    let left_out = (a.site_ladders && !not_selected.is_empty()).then(|| {
        format!("not compared: {} reader(s) that --only or --limit leaves out", not_selected.len())
    });
    let asked = judge_driver.images.outside.output();
    let not_compared = judge_driver.images.not_compared(judged);
    let lines = compared.iter().chain(&proposed).chain(&not_compared).chain(&left_out);
    let lines = lines.chain(&asked).chain(&unnamed).chain(&released).chain(&doubts);
    for line in lines.chain(&exceptions) {
        let _ = writeln!(out, "{line}");
    }
    if one_pass {
        let _ = writeln!(out, "{}", decided.line());
    }
    for line in digest_lines {
        let _ = writeln!(out, "{line}");
    }
    let of_items = waived.into_iter().flat_map(waive::Accepted::lines);
    let of_texts = [name_text, spelled].into_iter().flatten().flat_map(waive::ByTexts::lines);
    for line in of_items.chain(of_texts) {
        let _ = writeln!(out, "{line}");
    }
    for step in renames.iter().filter(|_| refused_surveys.is_empty()) {
        let _ = writeln!(out, "checked: {}", steps::checked(step));
    }
    if let Some(gate) = rounds.last().and_then(|r| r.publication.as_ref()) {
        let mut lines = String::new();
        gate.skipped_includes.text(&mut lines);
        let _ = out.write_all(lines.as_bytes());
    }
    for ladders in rounds.iter().filter_map(|r| r.ladder_report.as_ref()) {
        sweep::unwritten::text(out, ladders);
        sweep::control::text(out, ladders, changed_files.is_empty());
    }
    for line in &judge_driver.ended {
        let _ = writeln!(out, "{line}");
    }
    for (name, (path, lo, hi)) in unwritten {
        let path = String::from_utf8_lossy(path);
        let _ = writeln!(out, "stays {name}: unwritten_name at {path}+{lo}..{hi}");
    }
    if a.site_ladders
        && unpublished.is_none()
        && let Some(guards) = rounds
            .last()
            .and_then(|r| r.ladder_report.as_ref())
            .and_then(|r| r.get("guards"))
            .and_then(Value::as_array)
            .filter(|guards| !guards.is_empty())
    {
        let _ = writeln!(out, "{} namespace guard(s)", guards.len());
        for item in guards {
            let field = |key| item.get(key).and_then(Value::as_str).unwrap_or_default();
            let lo = item.get("lo").and_then(Value::as_u64).unwrap_or_default();
            let _ = writeln!(
                out,
                "{}:{lo} directive {} guard {}",
                field("file"),
                field("directive"),
                field("namespace")
            );
        }
    }
    placement_report.write_excluded(out);
    if let Some(stopped) = unpublished {
        let _ = writeln!(out, "moved 0/{} ({final_stop_reason})", stopped.owned.len());
    } else if let Some(gate) = rounds.last().and_then(|r| r.publication.as_ref()) {
        write_not_verified(gate, out);
    }
    if final_stop_reason == one_pass::CONFLICTS {
        let line = one_pass::causes_line(&rounds, a.summary.as_deref());
        let _ = writeln!(out, "{line}");
    }
    if let Some(ladders) = rounds.last().and_then(|r| r.ladder_report.as_ref()) {
        sweep::control::conflicts::line(out, ladders);
    }
    let code = if final_stop_reason == "fold_error" || one_pass && overlay_id.is_none() {
        status::FINDINGS
    } else if !not_confirmed.is_empty() {
        status::UNCONFIRMED
    } else if !not_compiled.is_empty() || !by_another.is_empty() {
        status::INCOMPLETE
    } else {
        status::OK
    };
    // The step is done: it wrote what there was to write.
    match code {
        status::OK => {}
        status::FINDINGS => progress::note(|| {
            let gaps = plan_gaps.len();
            format!("exit {code}: nothing is published: {final_stop_reason}, {gaps} plan gaps")
        }),
        _ => progress::note(|| format!("exit {code}: {}", exceptions.join("; "))),
    }
    Ok(code)
}

/// Whether the run may write a file: the patch, the overlay for the compiler and the
/// declaration are all made from the image that is left after this. No option and no
/// verdict is asked, so none lifts it.
fn may_write(looked_past: bool, plan_gaps: &[PlanGap]) -> bool {
    !looked_past && plan_gaps.is_empty()
}

fn alias_key_published(
    key: &Digest,
    final_declared: Option<&Declared>,
    sweep_created: &BTreeSet<Digest>,
) -> bool {
    final_declared.map_or_else(
        || sweep_created.contains(key),
        |decl| decl.created().binary_search(key).is_ok(),
    )
}

// A replay may discard a previously banked insertion. Count only
// imports in the declaration of the published image.
fn retain_published_aliases(
    aliases: &mut BTreeSet<[Digest; 2]>,
    final_declared: Option<&Declared>,
    sweep_created: &BTreeSet<Digest>,
) {
    aliases
        .retain(|keys| keys.iter().all(|k| alias_key_published(k, final_declared, sweep_created)));
}

// A failed final gate can leave the last bank's declaration intact.
fn published_alias_count(overlay_id: Option<Digest>, aliases: &BTreeSet<[Digest; 2]>) -> u64 {
    if overlay_id.is_some() { aliases.len() as u64 } else { 0 }
}

// At publication, keep only insertions present in the published declared set in
// the publishing round's `site_ladders.aliases`. Any alias dropped by a later
// replay is listed apart under `site_ladders.dropped_aliases` with the pass and
// replay that dropped it.
fn reconcile_published_aliases(
    ladder_report: &mut Value,
    published: bool,
    final_declared: Option<&Declared>,
    sweep_created: &BTreeSet<Digest>,
    replays: &[Value],
    round: u64,
) {
    let Value::Object(fields) = ladder_report else { return };
    let Some((_, Value::Array(listed))) = fields.iter_mut().find(|(k, _)| k == "aliases") else {
        return;
    };
    let mut kept = Vec::with_capacity(listed.len());
    let mut dropped = Vec::new();
    for entry in std::mem::take(listed) {
        let keys = entry.get("created").and_then(Value::as_array).and_then(|arr| {
            arr.iter().map(|v| v.as_str().and_then(Digest::from_hex)).collect::<Option<Vec<_>>>()
        });
        let live = published
            && keys.as_deref().is_some_and(|ks| {
                !ks.is_empty()
                    && ks.iter().all(|k| alias_key_published(k, final_declared, sweep_created))
            });
        if live {
            kept.push(entry);
            continue;
        }
        let mut item = entry;
        let (pass, replay_num, action) = find_alias_drop(item.get("insertion"), replays, round);
        if let Value::Object(obj) = &mut item {
            obj.push(("pass".into(), json_u64(pass)));
            if let Some(num) = replay_num {
                obj.push(("replay".into(), json_u64(num)));
            }
            if let Some(act) = action {
                obj.push(("action".into(), Value::Str(act.into())));
            }
        }
        dropped.push(item);
    }
    *listed = kept;
    if !dropped.is_empty() {
        fields.push(("dropped_aliases".into(), Value::Array(dropped)));
    }
}

fn find_alias_drop<'a>(
    insertion: Option<&Value>,
    replays: &'a [Value],
    default_pass: u64,
) -> (u64, Option<u64>, Option<&'a str>) {
    if let Some(slot) = insertion {
        for (idx, replay) in replays.iter().enumerate() {
            if let Some(drops) = replay.get("dropped").and_then(Value::as_array) {
                for d in drops {
                    if d.get("site") == Some(slot) {
                        let pass = d.get("pass").and_then(Value::as_u64).unwrap_or(default_pass);
                        let action = replay.get("action").and_then(Value::as_str);
                        return (pass, Some(idx as u64 + 1), action);
                    }
                }
            }
        }
    }
    (default_pass, None, None)
}

fn record_replayed_stayers(
    fold: &mut FoldOutput,
    lost: &BTreeSet<Digest>,
    pinned_by: &mut BTreeMap<Digest, BTreeSet<String>>,
) {
    for &key in lost {
        pinned_by.entry(key).or_default().insert("judge".into());
        fold.stayer_units.push(key);
        fold.stay_why.push(slip_reduce::fold::StayWhy {
            key,
            name: String::new(),
            rule: Some(slip_model::migrate::StayReason::S6Pin),
            arm: "pin".into(),
            via: Vec::new(),
            via_count: 0,
            at: None,
        });
    }
    fold.stayer_units.sort_unstable();
    fold.stay_why.sort_unstable_by_key(|w| w.key);
    fold.mover_units.retain(|key| !lost.contains(key));
    if let Some(table) = &fold.physical {
        fold.adl_reach_lost = table.reach_lost(&|key| fold.mover_units.binary_search(key).is_err());
    }
}

fn plan_state(
    stop: &str,
    final_set: Option<&EditSet>,
    unfrozen_failed: usize,
    has_frozen: bool,
    site_ladders: bool,
) -> &'static str {
    if stop == "base_verified" && unfrozen_failed == 0 {
        // The ladder sweep already rechecked the unchanged image with all
        // readers. Only the ordinary rollback reports a partial base plan.
        return if has_frozen && !site_ladders { "partial" } else { "complete" };
    }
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
/// offers `pin_none` when no pin is new and some refusal is `pin none`,
/// else `stuck`. WP-474 tries a bounded rollback at both fixed points.
/// The loop stops with `max_pins` when `max_pins`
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
fn next_step(
    refusal_pins: &RefusalPins,
    pins: &BTreeSet<Digest>,
    newly_failed: bool,
    rq_unemitted: bool,
    last_round: bool,
    max_pins: Option<u64>,
) -> Step {
    if refusal_pins.fallback_grows {
        return Step::Continue(Vec::new());
    }
    if newly_failed && last_round {
        return Step::Stop("map_incomplete");
    }
    let new_pins: Vec<Digest> = refusal_pins.pin_keys.difference(pins).copied().collect();
    if !new_pins.is_empty() && max_pins.is_some_and(|m| (pins.len() + new_pins.len()) as u64 > m) {
        return Step::Stop("max_pins");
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

/// Each observer's main file.
fn mains_of(tracks: &[UnitTrack]) -> BTreeMap<Digest, Vec<u8>> {
    tracks.iter().map(|t| (t.observer, t.main_path.clone())).collect()
}

/// The round's gate record of `verdict` (WP-250). Its rejected readers are
/// refused under [`publication::FROZEN_CAUSE`].
fn gate_record(verdict: &publication::Verdict, tracks: &mut [UnitTrack]) -> GateRecord {
    let mut record = GateRecord {
        checked: verdict.checked,
        issues: verdict.issues.clone(),
        carried: verdict.carried.clone(),
        skipped_includes: verdict.skipped_includes.clone(),
        verify_round: verdict.verify_round,
        why: verdict.why.clone(),
        nomination_only: verdict.nomination_only.len() as u64,
        ..GateRecord::default()
    };
    for observer in &verdict.missing {
        let main = tracks
            .iter()
            .find(|t| t.observer == *observer)
            .map(|t| t.main_path.clone())
            .unwrap_or_default();
        record.missing.insert(*observer, main);
    }
    let mains = mains_of(tracks);
    record.unverified = (verdict.unverified.iter())
        .map(|observer| (*observer, mains.get(observer).cloned().unwrap_or_default()))
        .collect();
    for (observer, rejection) in &verdict.rejected {
        if let Some(track) = tracks.iter_mut().find(|t| t.observer == *observer) {
            record.rejected.insert(*observer, track.main_path.clone());
            record.unplaced.extend(rejection.unplaced_json(track));
            track.refuse(publication::FROZEN_CAUSE.to_owned());
        }
    }
    for observer in &verdict.no_pre_image {
        if let Some(track) = tracks.iter().find(|t| t.observer == *observer) {
            record.no_pre_image.insert(*observer, track.main_path.clone());
        }
    }
    record
}

/// WP-950. What the report says of the plan that was proposed and a later plan
/// changes.
struct Proposed {
    tracks: Vec<UnitTrack>,
    frozen: BTreeMap<Digest, FrozenMapFailure>,
    pinned_by: BTreeMap<Digest, BTreeSet<String>>,
    follows: BTreeMap<Digest, Option<Digest>>,
    unwritten_names: BTreeMap<Digest, (Vec<u8>, u64, u64)>,
    images: second::Images,
    placement_report: placement::Report,
}

/// What the next plan keeps back.
fn keep_back(
    next: &mut sweep::Replan,
    pins: &mut RunPins,
    pinned_by: &mut BTreeMap<Digest, BTreeSet<String>>,
    follows: &mut BTreeMap<Digest, Option<Digest>>,
) -> Result<()> {
    match std::mem::replace(&mut next.pins, sweep::Pins::Add(BTreeSet::new())) {
        // These are keys of current movers, so each return to
        // fold strictly grows its input. A judgment names them,
        // or a refusal of the planner (`sweep::unwritten`).
        sweep::Pins::Add(more) => {
            for key in more {
                if !pins.adopted.insert(key) {
                    return Err(Failure::Input(format!(
                        "site ladder: re-pinned a staying unit {key}"
                    )));
                }
                let why = next.trace.causes.get(&key).map_or("judge", String::as_str);
                pinned_by.entry(key).or_default().insert(why.into());
            }
            follows.clone_from(&next.trace.follows);
        }
        // The ledger refuses a step that it has already.
        sweep::Pins::Exactly(all) => {
            pins.replace(all, next.trace.causes(), pinned_by, follows);
        }
    }
    Ok(())
}

#[derive(Default)]
struct RunPins {
    adopted: BTreeSet<Digest>,
    retried_openings: BTreeSet<Digest>,
    pairs: BTreeSet<Digest>,
    pair_pin_none: bool,
    /// The causes in the census that are the ledger's of the judged engine.
    held: BTreeMap<Digest, String>,
}

impl RunPins {
    /// WP-820: the judged engine keeps back `all` that its ledger has. What is no
    /// longer kept loses the cause that a hold gave it.
    fn replace(
        &mut self,
        all: BTreeSet<Digest>,
        kept: sweep::Causes,
        pinned_by: &mut BTreeMap<Digest, BTreeSet<String>>,
        follows: &mut BTreeMap<Digest, Option<Digest>>,
    ) {
        self.adopted = all;
        for (key, cause) in std::mem::take(&mut self.held) {
            if let Some(causes) = pinned_by.get_mut(&key) {
                causes.remove(&cause);
                if causes.is_empty() {
                    pinned_by.remove(&key);
                }
            }
        }
        for (key, cause) in &kept.causes {
            pinned_by.entry(*key).or_default().insert(cause.clone());
        }
        (self.held, *follows) = (kept.causes, kept.follows);
    }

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

/// Verifies Invariant I4 (`spec/edits.md` §8, M4; WP-464) on a corpus run's
/// accepted edit set and built overlay when `--assert-flatten-i4` is set:
/// composes the first pass with F(0), checks sequential apply,
/// and checks every edited file byte for byte against the overlay's blobs.
fn verify_corpus_flatten_i4(
    store: &Store,
    edit_set: &EditSet,
    overlay: &slip_model::Overlay,
) -> Result<()> {
    let base = EditSet::original_image(edit_set.plan, edit_set.transform);
    let flat = slip_apply::flatten::flatten(&base, edit_set, 1, &DiskFiles)
        .map_err(|e| Failure::Input(format!("assert-flatten-i4: flatten failed: {e:?}")))?;
    slip_apply::flatten::assert_i4(&base, edit_set, &flat, &DiskFiles)
        .map_err(|e| Failure::Input(format!("assert-flatten-i4: {e:?}")))?;
    let flat_built = slip_apply::flatten::build_flat(&flat, &DiskFiles)
        .map_err(|e| Failure::Input(format!("assert-flatten-i4: build_flat failed: {e:?}")))?;
    let flat_blobs: BTreeMap<Digest, &[u8]> =
        flat_built.blobs.iter().map(|(id, bytes)| (*id, bytes.as_slice())).collect();
    let flat_by_path: BTreeMap<&[u8], &slip_model::overlay::OverlayFile> =
        flat_built.overlay.files.iter().map(|f| (f.path.as_slice(), f)).collect();
    let ov_by_path: BTreeMap<&[u8], &slip_model::overlay::OverlayFile> =
        overlay.files.iter().map(|f| (f.path.as_slice(), f)).collect();
    let mut all_paths: BTreeSet<&[u8]> = BTreeSet::new();
    all_paths.extend(ov_by_path.keys().copied());
    all_paths.extend(flat_by_path.keys().copied());
    for path in all_paths {
        let ov_bytes: Vec<u8> = match ov_by_path.get(path) {
            Some(ov_file) => store
                .read_blob(&ov_file.post.content)
                .map_err(|e| commands::store_failure(store.root(), &e))?
                .ok_or_else(|| {
                    Failure::Input(format!(
                        "assert-flatten-i4: overlay blob {} for {} missing from store",
                        ov_file.post.content,
                        String::from_utf8_lossy(path)
                    ))
                })?,
            None => fs::read(std::ffi::OsStr::from_bytes(path)).map_err(|e| {
                Failure::Input(format!(
                    "assert-flatten-i4: read {}: {e}",
                    String::from_utf8_lossy(path)
                ))
            })?,
        };
        let flat_bytes: Vec<u8> = match flat_by_path.get(path) {
            Some(ff) => flat_blobs
                .get(&ff.post.content)
                .ok_or_else(|| {
                    Failure::Input(format!(
                        "assert-flatten-i4: flat blob {} missing for {}",
                        ff.post.content,
                        String::from_utf8_lossy(path)
                    ))
                })?
                .to_vec(),
            None => fs::read(std::ffi::OsStr::from_bytes(path)).map_err(|e| {
                Failure::Input(format!(
                    "assert-flatten-i4: read {}: {e}",
                    String::from_utf8_lossy(path)
                ))
            })?,
        };
        if ov_bytes != flat_bytes {
            let diff = ov_bytes
                .iter()
                .zip(&flat_bytes)
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| ov_bytes.len().min(flat_bytes.len()));
            return Err(Failure::Input(format!(
                "assert-flatten-i4: I4 violated on {}: overlay len {}, flat len {}, first diff at byte {diff}",
                String::from_utf8_lossy(path),
                ov_bytes.len(),
                flat_bytes.len()
            )));
        }
    }
    Ok(())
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
        let movers =
            rounds.first().map_or(0, |r| r.attempted.as_ref().map_or(r.movers, |a| a.movers));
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
        let loc = if w.rule == Some(slip_model::migrate::StayReason::S2DeclaredOnly) {
            let decl = w.at.as_ref().map(|(f, _)| String::from_utf8_lossy(f)).unwrap_or_default();
            format!("decl={decl}")
        } else {
            let at =
                w.at.as_ref()
                    .map(|(f, o)| format!("{}@{o}", String::from_utf8_lossy(f)))
                    .unwrap_or_default();
            format!("at={at}")
        };
        let _ = writeln!(
            out,
            "{}\t{}\t{}\t{}\tvia={}:{}\t{loc}",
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

/// Outcome of the run-level owned-file closure check against Kiln's per-unit
/// input records.
#[derive(Clone, Debug, Default)]
struct ClosureCheck {
    /// How many owned files there are that can be code.
    owned_files: usize,
    /// Unread owned non-header code files not covered by `--unobserved` (refuses).
    gaps: Vec<PathBuf>,
    /// Unread owned code files covered by `--unobserved` (outside the claim).
    unobserved_files: Vec<PathBuf>,
    /// Unread owned header files not covered by `--unobserved` (reported, no refusal yet).
    unread_owned_headers: Vec<PathBuf>,
}

fn path_covered_by(canon: &[u8], prefix: &[u8]) -> bool {
    canon == prefix
        || (canon.len() > prefix.len()
            && canon.starts_with(prefix)
            && (prefix == b"/" || canon[prefix.len()] == b'/'))
}

fn is_non_code_artifact(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') {
        return true;
    }
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        // Extensionless files (e.g. LICENSE, Makefile, policy) are build/doc metadata.
        return true;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "txt"
            | "md"
            | "rst"
            | "cmake"
            | "in"
            | "json"
            | "toml"
            | "yaml"
            | "yml"
            | "patch"
            | "diff"
            | "decl"
            | "o"
            | "a"
            | "so"
            | "dylib"
            | "s"
            | "asm"
            | "regex"
            | "py"
            | "sh"
            | "td"
            | "llvm"
            | "lock"
            | "log"
            | "tsv"
            | "jsonl"
            | "png"
            | "svg"
            | "pdf"
            | "html"
            | "xml"
            | "css"
            | "js"
            | "policy"
            | "out"
    )
}

fn is_header_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("h" | "hh" | "hpp" | "hxx" | "h++" | "H" | "def")
    )
}

#[derive(Default)]
struct ClosureSets {
    /// Every file below the owned paths that can be code.
    walked: BTreeSet<PathBuf>,
    gaps: BTreeSet<PathBuf>,
    unobserved_files: BTreeSet<PathBuf>,
    unread_owned_headers: BTreeSet<PathBuf>,
}

fn collect_owned_closure(
    path: &Path,
    owned: &[Vec<u8>],
    unobserved: &[Vec<u8>],
    store_canon: Option<&[u8]>,
    read_files: &BTreeSet<Vec<u8>>,
    db_mains: &BTreeSet<Vec<u8>>,
    out: &mut ClosureSets,
) -> Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Failure::Input(format!("{}: {e}", path.display()))),
    };
    if meta.file_type().is_dir() {
        if path.file_name().is_some_and(|n| n == ".git") {
            return Ok(());
        }
        if let Some(store_dir) = store_canon {
            let dir_canon = slip_spelling::real_path(path).unwrap_or_else(|_| path.to_path_buf());
            if dir_canon.as_os_str().as_bytes() == store_dir {
                return Ok(());
            }
        }
        let entries =
            fs::read_dir(path).map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
        for entry in entries {
            let entry = entry.map_err(|e| Failure::Input(format!("{}: {e}", path.display())))?;
            collect_owned_closure(
                &entry.path(),
                owned,
                unobserved,
                store_canon,
                read_files,
                db_mains,
                out,
            )?;
        }
        return Ok(());
    }
    if !meta.file_type().is_file() && !meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.file_type().is_symlink() {
        // Avoid walking symlinked directories; check only symlinks resolving to regular files.
        let Ok(target_meta) = fs::metadata(path) else {
            return Ok(());
        };
        if !target_meta.is_file() {
            return Ok(());
        }
    }
    if is_non_code_artifact(path) {
        return Ok(());
    }
    let canon = slip_spelling::real_path(path).unwrap_or_else(|_| path.to_path_buf());
    out.walked.insert(canon.clone());
    let canon_bytes = canon.as_os_str().as_bytes();
    if read_files.contains(canon_bytes) || read_files.contains(path.as_os_str().as_bytes()) {
        return Ok(());
    }
    // A compile-database unit's main file belongs to an observed configuration
    // (whether deselected, e.g. by `--only`, or excluded by the plan, e.g. a
    // `clang-cl` entry, rather than absent from the database), so `--unobserved`
    // cannot waive it. Files already compiled by this run returned early above,
    // so a portable directory prefix like `BLAKE3` still covers only the
    // non-host files absent from the database.
    let is_db_unit =
        db_mains.contains(canon_bytes) || db_mains.contains(path.as_os_str().as_bytes());
    let under = |p: &[u8], prefixes: &[Vec<u8>]| prefixes.iter().any(|x| path_covered_by(p, x));
    // A link to a file outside every `--owned` path is covered by `--unobserved`
    // where it stands too (its directory resolved, its name kept). A target
    // that is owned is judged by its own path alone.
    let link_covered = || {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return false };
        meta.file_type().is_symlink()
            && !under(canon_bytes, owned)
            && slip_spelling::real_path(parent)
                .is_ok_and(|dir| under(dir.join(name).as_os_str().as_bytes(), unobserved))
    };
    if !is_db_unit && (under(canon_bytes, unobserved) || link_covered()) {
        out.unobserved_files.insert(canon);
    } else if is_header_file(path) {
        out.unread_owned_headers.insert(canon);
    } else {
        out.gaps.insert(canon);
    }
    Ok(())
}

fn check_owned_closure(
    ownership: &Ownership,
    unobserved: &[Vec<u8>],
    store_root: &Path,
    plan: &slip_model::Plan,
    tracks: &[UnitTrack],
) -> Result<ClosureCheck> {
    let mut read_files: BTreeSet<Vec<u8>> = BTreeSet::new();
    for track in tracks {
        for raw in &track.inputs {
            read_files.insert(raw.clone());
            if let Ok(canon) = slip_spelling::real_path(Path::new(std::ffi::OsStr::from_bytes(raw)))
            {
                read_files.insert(canon.as_os_str().as_bytes().to_vec());
            }
        }
    }
    let mut db_mains: BTreeSet<Vec<u8>> = BTreeSet::new();
    for observer in &plan.observers {
        let raw = &observer.main.path;
        db_mains.insert(raw.clone());
        if let Ok(canon) = slip_spelling::real_path(Path::new(std::ffi::OsStr::from_bytes(raw))) {
            db_mains.insert(canon.as_os_str().as_bytes().to_vec());
        }
    }
    let mut db_entries_cache: BTreeMap<
        u64,
        Option<Vec<std::result::Result<slip_cdb::database::Entry, slip_cdb::database::Defect>>>,
    > = BTreeMap::new();
    for excl in &plan.excluded {
        if excl.reason == slip_model::Reason::MissingFile || excl.file.is_empty() {
            continue;
        }
        let raw_path = Path::new(std::ffi::OsStr::from_bytes(&excl.file));
        let candidate = if raw_path.is_absolute() {
            raw_path.to_path_buf()
        } else {
            let entries = db_entries_cache.entry(excl.configuration).or_insert_with(|| {
                let cfg = plan.configurations.get(usize::try_from(excl.configuration).ok()?)?;
                let db_path = Path::new(std::ffi::OsStr::from_bytes(&cfg.database.path));
                let bytes = fs::read(db_path).ok()?;
                slip_cdb::database::read_json(&bytes).ok()
            });
            let dir = entries
                .as_deref()
                .and_then(|list| list.get(usize::try_from(excl.entry).ok()?))
                .and_then(|res| res.as_ref().ok())
                .map(|entry| Path::new(&entry.directory));
            dir.map_or_else(|| raw_path.to_path_buf(), |d| d.join(raw_path))
        };
        db_mains.insert(candidate.as_os_str().as_bytes().to_vec());
        if let Ok(canon) = slip_spelling::real_path(&candidate) {
            db_mains.insert(canon.as_os_str().as_bytes().to_vec());
        }
    }
    let store_canon = slip_spelling::real_path(store_root).ok();
    let store_bytes = store_canon.as_ref().map(|p| p.as_os_str().as_bytes());
    let mut sets = ClosureSets::default();
    for root in &ownership.owned {
        let root_path = Path::new(std::ffi::OsStr::from_bytes(root));
        collect_owned_closure(
            root_path,
            &ownership.owned,
            unobserved,
            store_bytes,
            &read_files,
            &db_mains,
            &mut sets,
        )?;
    }
    let is_owned = |file: &&PathBuf| ownership.is_owned(file.as_os_str().as_bytes());
    Ok(ClosureCheck {
        owned_files: sets.walked.iter().filter(is_owned).count(),
        gaps: sets.gaps.into_iter().collect(),
        unobserved_files: sets.unobserved_files.into_iter().collect(),
        unread_owned_headers: sets.unread_owned_headers.into_iter().collect(),
    })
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

/// The sources of the pins a round's ordinary pin step adopts, one entry per key
/// and source (the `adopted` lines' `source` column): a blocking refused site
/// (`at_site`), the judge's stringized split, the judge's directive pair, or,
/// when none of them names the key, [`PinSource::Unattributed`].
fn pin_sources(
    new_pins: &[Digest],
    at_site: impl Fn(&Digest) -> bool,
    stringized: &BTreeSet<Digest>,
    pairs: &BTreeSet<Digest>,
) -> Vec<(Digest, PinSource)> {
    let mut out = Vec::new();
    for k in new_pins {
        let named = out.len();
        if at_site(k) {
            out.push((*k, PinSource::Site));
        }
        if stringized.contains(k) {
            out.push((*k, PinSource::Stringized));
        }
        if pairs.contains(k) {
            out.push((*k, PinSource::JudgePair));
        }
        if out.len() == named {
            out.push((*k, PinSource::Unattributed));
        }
    }
    out
}

/// Where an adopted pin came from (the `source` column of an `adopted` line).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PinSource {
    /// A blocking refused site of the edit set pins it (`PinsByClass::origins`).
    Site,
    /// The judge's stringized split names it as an edit's subject.
    Stringized,
    /// The judge's directive pair names it as a subject.
    JudgePair,
    /// The publication gate pins it as the subject of an edit under a rejected
    /// reader's error point.
    VerifyGate,
    /// A refusal's named subject or a shared write seen by a held reader.
    Rollback(&'static str),
    /// None of the above: a pin nothing in the round names (never expected; the
    /// line keeps it visible).
    Unattributed,
}

/// The `adopted` lines of `pins-explain.<round>` (`spec/harness.md` §6.6): one per
/// pin the round adopts and source, by key then source, and for a pin of refused sites
/// one per class of those sites (a `spell_rejected` site's class naming its codes):
/// `adopted TAB <key> TAB <class> TAB source=<source> TAB subject=<key> TAB
/// name=<display> TAB at=<file>@<lo>-<hi> TAB sites=<n>`. For `source=site` the
/// subject, name and site are the first such site's in the edit set's order and
/// `sites` counts the class's sites that pin the key; a pin of any other source is its
/// own subject (`stringized` and `judge_pair` an edit's subjects, `verify_gate` the
/// subjects of the edits under a rejected reader's error points), with no name or
/// site and `sites=0`; a pin of none is `unattributed` with `source=none`.
fn adopted_lines(
    edit_set: &EditSet,
    p: &slip_refactor::relocate::harness::PinsByClass,
    adopted: &[(Digest, PinSource)],
) -> String {
    use std::fmt::Write as _;
    let mut rows: Vec<(Digest, PinSource)> = adopted.to_vec();
    rows.sort_unstable();
    rows.dedup();
    let mut out = String::new();
    for (key, source) in rows {
        let (class, source_name) = match source {
            PinSource::Site => ("", "site"),
            PinSource::Stringized => ("stringized_argument_mismatch", "stringized"),
            PinSource::JudgePair => ("directive_visibility_unknown", "judge_pair"),
            PinSource::Rollback(cause) => (cause, "rollback"),
            PinSource::VerifyGate => (publication::FROZEN_CAUSE, "verify_gate"),
            PinSource::Unattributed => ("unattributed", "none"),
        };
        if source != PinSource::Site {
            let _ = writeln!(
                out,
                "adopted\t{key}\t{class}\tsource={source_name}\tsubject={key}\tname=\tat=\tsites=0"
            );
            continue;
        }
        for (class, o) in p.origins.get(&key).into_iter().flatten() {
            let file = o
                .file
                .and_then(|fi| usize::try_from(fi).ok())
                .and_then(|i| edit_set.files.get(i))
                .map_or(String::new(), |f| String::from_utf8_lossy(&f.path).into_owned());
            let at =
                if o.file.is_some() { format!("{file}@{}-{}", o.lo, o.hi) } else { String::new() };
            let _ = writeln!(
                out,
                "adopted\t{key}\t{class}\tsource=site\tsubject={}\tname={}\tat={at}\tsites={}",
                o.subject.map_or(String::new(), |s| s.to_string()),
                o.display.as_deref().unwrap_or(""),
                o.sites,
            );
        }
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
        StayReason::S1gUnwritable => "S1g",
        StayReason::PhysicalFriend => "PhysicalFriend",
        StayReason::S8Frozen => "S8",
    }
}

/// The step of a map that looks for placements: it is named as its directory.
fn begin_placements(of: &str, dir: &Path, readers: &[Observer]) {
    let pass = dir.file_name().map(std::ffi::OsStr::to_string_lossy).unwrap_or_default();
    let pass = pass.strip_prefix("placement-").unwrap_or(&pass);
    progress::begin(&format!("{of}, placements: {pass}"), readers.len(), "units");
}

/// A fold is a step, and says what it decided.
fn said_fold<E: std::fmt::Display>(
    readers: usize,
    fold: impl FnOnce() -> std::result::Result<FoldOutput, E>,
) -> std::result::Result<FoldOutput, E> {
    progress::next("fold");
    progress::begin("fold #", readers, "readers");
    let folded = fold();
    progress::note(|| match &folded {
        Ok(of) => format!(
            "{} movers, {} stayers, {} plan gaps, {} fixed-point steps",
            of.mover_units.len(),
            of.stayer_units.len(),
            of.plan_gaps.len(),
            of.fixed_point_steps,
        ),
        Err(why) => format!("no fold: {why}"),
    });
    folded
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
    (collect_judge, census, physical, judged): (bool, bool, bool, bool),
    (pre, base_image, closed_world): (bool, Option<Digest>, bool),
    run_args: &crate::args::RunArgs,
    err: &mut dyn Write,
) -> Result<pool::Summary> {
    let tokens = commands::token_pool(run_args.jobs);
    let mut options = commands::pool_options(run_args, tokens.jobs(), err);
    options.image_identity = survey_key::coordinator_image_identity();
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
    if physical {
        worker.args.push("--migrate-physical".into());
    }
    if collect_judge {
        worker.args.push("--migrate-judge-sites".into());
    }
    if physical && collect_judge && judged {
        worker.args.push("--migrate-judged".into());
    }
    if census {
        worker.args.push("--migrate-census".into());
    }

    if closed_world {
        worker.args.push("--closed-world-declared".into());
    }
    if pre {
        worker.args.push("--migrate-pre".into());
    }
    let extra = JobExtra { transform: None, post: None, files: Some(files_id), base_image };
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
    survey: &KeyedShards<'_>,
) -> Result<Declared> {
    build_declared_with_repairs(
        rule,
        ownership,
        fold_out,
        survey,
        &BTreeSet::new(),
        &BTreeSet::new(),
    )
}

fn build_declared_with_repairs(
    rule: &MigrateRule,
    ownership: &Ownership,
    fold_out: &FoldOutput,
    survey: &KeyedShards<'_>,
    repairs: &BTreeSet<Digest>,
    created: &BTreeSet<Digest>,
) -> Result<Declared> {
    let stayers = fold_out
        .stay_set
        .kept
        .iter()
        .copied()
        .chain(repairs.iter().copied())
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
    let owners = &fold_out.member_owners;
    let kept = crate::declare::cover_records::kept(survey, &stayers, owners, &rules)?;
    let decl =
        Declared::new(vec![verify_rule], Vec::new(), created.iter().copied().collect(), Vec::new())
            .and_then(|d| d.with_kept(kept))
            .map(|d| d.with_files(Some(ownership.clone())))
            .and_then(|d| d.with_existing(existing, existing_local))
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
    }
}

/// What a reader's plan holds, read from the store and from beside it.
struct ReaderPlan {
    shard: Shard,
    sites: Vec<SiteProposal>,
    /// The units that it keeps past a bringer.
    kept: Vec<Digest>,
    offers: Option<judge_sites::Offers>,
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
        if let Some(residue) = residue.as_deref_mut() {
            residue
                .expected
                .entry((site.path.clone(), target.1, target.2))
                .or_default()
                .extend(site.concerns());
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

/// Check the final write subjects before any of the public outputs.
/// Every changed file has one VFS entry, even without a requested VFS.
fn publish_files(
    set: &EditSet,
    final_fold: Option<&FoldOutput>,
    frames: &[passes::Frame],
    entries: &[(Vec<u8>, PathBuf)],
    vfs: Option<&Path>,
    declared: Option<(&PathBuf, Declared)>,
    patch: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if !entries.is_empty() {
        let fold = final_fold.ok_or_else(|| {
            Failure::Input(
                "migrate run: internal error: published edits without a final fold".into(),
            )
        })?;
        check_mover_writes(&fold.mover_units, fold.physical.as_ref(), set, frames)?;
    }
    patch()?;
    if let Some(path) = vfs {
        write_file_atomic(path, format_vfs_overlay(entries)?.as_bytes())?;
    }
    if let Some((path, decl)) = declared {
        write_file_atomic(path, &decl.to_bytes())?;
    }
    Ok(())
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
        ("lookup_retries", json_u64(rs.lookup_retries)),
        ("pins_total", json_u64(rs.pins_total)),
        ("frozen_added", json_u64(rs.frozen_added)),
        ("frozen_total", json_u64(rs.frozen_total)),
        ("fallback_added", json_u64(rs.fallback_added)),
        ("fallback_total", json_u64(rs.fallback_total)),
        ("s8_units", json_u64(rs.s8_units)),
        ("movers", json_u64(rs.movers)),
        ("stayers", json_u64(rs.stayers)),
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
    if let Some(attempted) = &rs.attempted {
        fields.push(("attempted", attempted.json()));
    }
    if rs.physical_friend_links > 0 {
        fields.push(("physical_friend_links", json_u64(rs.physical_friend_links)));
    }
    if let Some(judge) = &rs.judge {
        fields.extend(judge_fields(judge));
    }
    if let Some(report) = &rs.ladder_report {
        fields.push(("site_ladders", report.clone()));
    }
    if let Some(gate) = &rs.publication {
        fields.push(("publication", publication_json(gate)));
    }
    if let Some(readers) = &rs.not_accepted {
        fields.push(("not_accepted", readers.json()));
    }
    json_obj(fields)
}

fn refutations(rounds: &[RoundSummary]) -> impl Iterator<Item = (u64, &issues::Issue, bool)> {
    rounds.iter().flat_map(|r| {
        r.publication.iter().flat_map(move |g| {
            g.issues
                .iter()
                .map(move |i| (r.round, i, i.entity.is_some_and(|k| g.issue_pins.contains_key(&k))))
        })
    })
}

fn refutations_json(rounds: &[RoundSummary]) -> Value {
    Value::Array(
        refutations(rounds).map(|(round, issue, pinned)| issue.json(round, pinned)).collect(),
    )
}

/// WP-609: the readers whose image is published and that verify did not
/// accept, one line each, with what verify reported.
fn write_not_verified(gate: &GateRecord, out: &mut dyn Write) {
    if gate.published.is_empty() {
        return;
    }
    let _ = writeln!(out, "published, not verified: {} file(s)", gate.published.len());
    for (observer, main) in &gate.published_not_verified() {
        let _ = write!(out, "  {}:", String::from_utf8_lossy(main));
        let why = gate.why.get(observer).cloned().unwrap_or_default();
        for reason in why.reasons {
            let _ = write!(out, " {reason}");
        }
        for (name, n) in why.findings.kinds {
            let _ = write!(out, " {name}={n}");
        }
        let causes: Vec<_> =
            why.findings.causes.iter().map(|(cause, n)| format!("{cause}: {n}")).collect();
        if !causes.is_empty() {
            let _ = write!(out, " ({})", causes.join(", "));
        }
        let _ = writeln!(out);
    }
}

fn publication_json(gate: &GateRecord) -> Value {
    let readers = |rows: &BTreeMap<Digest, Vec<u8>>| {
        let rows = rows.iter().map(|(observer, main)| {
            json_obj(vec![
                ("observer", Value::Str(observer.to_string())),
                ("main", Value::Str(String::from_utf8_lossy(main).into_owned())),
            ])
        });
        Value::Array(rows.collect())
    };
    let explained = |rows: &BTreeMap<Digest, Vec<u8>>| {
        let rows = rows.iter().map(|(observer, main)| {
            let why = gate.why.get(observer).cloned().unwrap_or_default();
            let counts = |rows: Vec<(&str, u64)>| {
                json_obj(rows.into_iter().map(|(name, n)| (name, json_u64(n))).collect())
            };
            let causes = why.findings.causes.iter().map(|(cause, n)| (cause.as_str(), *n));
            let reasons = why.reasons.iter().map(|reason| Value::Str((*reason).to_owned()));
            json_obj(vec![
                ("observer", Value::Str(observer.to_string())),
                ("main", Value::Str(String::from_utf8_lossy(main).into_owned())),
                ("reasons", Value::Array(reasons.collect())),
                ("findings", counts(why.findings.kinds.iter().map(|(k, n)| (*k, *n)).collect())),
                ("causes", counts(causes.collect())),
            ])
        });
        Value::Array(rows.collect())
    };
    let mut fields = vec![
        ("checked", Value::Bool(gate.checked)),
        ("missing", readers(&gate.missing)),
        ("verify_round", json_u64(gate.verify_round)),
        ("rejected", explained(&gate.rejected)),
        ("no_pre_image", readers(&gate.no_pre_image)),
        ("nomination_only", json_u64(gate.nomination_only)),
        ("unverified", json_u64(gate.unverified.len() as u64)),
        ("published_not_verified", explained(&gate.published_not_verified())),
        ("pins_added", json_u64(gate.pins_added)),
        (
            "pins_withdrawn",
            Value::Array(
                gate.pins_withdrawn.iter().map(|key| Value::Str(key.to_string())).collect(),
            ),
        ),
        ("frozen_added", json_u64(gate.frozen_added)),
        ("holders_added", json_u64(gate.holders_added)),
    ];
    if !gate.unplaced.is_empty() {
        fields.push(("unplaced", Value::Array(gate.unplaced.clone())));
    }
    json_obj(fields)
}

fn judge_fields(judge: &judge::Counts) -> [(&'static str, Value); 14] {
    let observers = |ids: &BTreeSet<Digest>| {
        Value::Array(ids.iter().map(|id| Value::Str(id.to_string())).collect())
    };
    let passes = judge.passes.iter().map(|pass| {
        json_obj(vec![
            ("verify_round", json_u64(pass.verify_round)),
            ("verify_cpu_ns", json_u64(pass.verify_cpu_ns)),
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

fn paths_json(paths: &[PathBuf]) -> Value {
    Value::Array(paths.iter().map(|p| Value::Str(p.display().to_string())).collect())
}

fn phase_val(m: &PhaseMetrics) -> Value {
    json_obj(vec![
        ("wall_ns", json_u64(m.wall_ns)),
        ("peak_rss_max", json_u64(m.peaks.max)),
        ("peak_rss_sum", json_u64(m.peaks.sum)),
    ])
}

#[allow(clippy::too_many_arguments)]
fn render_summary_json(
    plan_id: &Digest,
    closed_world: bool,
    placement: &placement::Report,
    tool: &slip_cdb::plan::Tool,
    rule: &MigrateRule,
    max_rounds: u64,
    site_ladders: bool,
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
    follows: &BTreeMap<Digest, Option<Digest>>,
    unpublished: Option<&Unpublished<'_>>,
    residue: &[ResidueSite],
    closure: &ClosureCheck,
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

    let budget = PinBudget::of(rounds);
    let macro_line = MacroLine::of(rounds);
    let mut fields = pending::summary(rounds.last().and_then(|r| r.publication.as_ref()));
    fields.extend([
        ("plan", Value::Str(plan_id.to_string())),
        ("closed_world", Value::Bool(closed_world)),
        ("assumptions", pending::assumptions(placement.json())),
        ("tool_slip", Value::Str(tool.slip.clone())),
        ("tool_kiln", Value::Str(tool.kiln.clone())),
        ("from", Value::Str(MigrateRule::format_path(&rule.from))),
        ("to", Value::Str(MigrateRule::format_path(&rule.to))),
        ("max_rounds", json_u64(max_rounds)),
        ("rounds_run", json_u64(rounds.len() as u64)),
        ("refutations", refutations_json(rounds)),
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
        ("policy", final_fold.map_or(Value::Null, |f| policy_report_json(f, unpublished))),
        ("sides", sides_json(final_fold, unpublished)),
        (
            "stayer_census",
            census::summary(final_fold, unpublished, pinned_by, follows, rounds, site_ladders),
        ),
        // WP-407: the lost potential argument-dependent reaches of the last round (the
        // `adl_reach_lost` lines of its `stay-explain`).
        (
            "adl_reach_lost",
            final_fold.map_or(Value::Null, |f| json_u64(f.adl_reach_lost.len() as u64)),
        ),
        ("overlay", opt_str(overlay_id.map(|d| d.to_string()).as_deref())),
        ("changed_files", Value::Array(changed_json)),
        ("unobserved_files", paths_json(&closure.unobserved_files)),
        ("unobserved_count", json_u64(closure.unobserved_files.len() as u64)),
        ("unread_owned_headers", paths_json(&closure.unread_owned_headers)),
        ("unread_owned_headers_count", json_u64(closure.unread_owned_headers.len() as u64)),
        ("line_directives", json_u64(line_counts.directives)),
        ("line_shifting_edits", json_u64(line_counts.shifted_edits)),
        ("paired_routes", json_u64(tracks.iter().map(|t| t.paired_routes).sum())),
        ("udir_witness", map_to_json(&udir_witness_totals(tracks))),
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
    ]);
    if let Some(readers) = rounds.last().and_then(|r| r.not_accepted.as_ref()) {
        fields.push(("not_accepted", readers.json()));
    }
    if !residue.is_empty() {
        fields.push(("residue", Value::Array(residue.iter().map(residue_json).collect())));
    }
    if let Some((last, previous)) = rounds.split_last()
        && let Some(mut total) = last.judge.clone()
    {
        let final_passes = std::mem::take(&mut total.passes);
        for round in previous.iter().filter_map(|round| round.judge.as_ref()) {
            total.passes.extend(round.passes.iter().cloned());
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
        if site_ladders {
            fields.push(("site_ladders", Value::Bool(true)));
            fields.push(("judge_rounds", json_u64(total.passes.len() as u64)));
        }
        fields.extend(judge_fields(&total));
    }
    json_obj(fields)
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
fn policy_report_json(fold: &FoldOutput, unpublished: Option<&Unpublished<'_>>) -> Value {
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
                .filter(|u| {
                    if unpublished.is_some_and(|s| s.owned.contains(*u)) {
                        !stay
                    } else if stay {
                        !why.contains_key(*u)
                    } else {
                        !movers.contains(*u)
                    }
                })
                .map(|u| {
                    let w = why.get(u);
                    let (rule, arm) = if let Some(s) = unpublished.filter(|s| s.owned.contains(u)) {
                        ("stop", s.stop)
                    } else {
                        (
                            w.and_then(|w| w.rule).map_or("-", stay_rule_name),
                            w.map_or("outside", |w| w.arm.as_str()),
                        )
                    };
                    json_obj(vec![
                        ("unit", Value::Str(u.to_string())),
                        ("name", Value::Str(w.map_or_else(String::new, |w| w.name.clone()))),
                        ("rule", Value::Str(rule.to_owned())),
                        ("arm", Value::Str(arm.to_owned())),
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
fn stayer_census(
    fold: &FoldOutput,
    pinned_by: &BTreeMap<Digest, BTreeSet<String>>,
) -> StayerCensus {
    let why: BTreeMap<Digest, &slip_reduce::fold::StayWhy> =
        fold.stay_why.iter().map(|w| (w.key, w)).collect();
    let mut by_rule: BTreeMap<String, u64> = BTreeMap::new();
    let mut pinned: BTreeMap<String, u64> = BTreeMap::new();
    for u in &fold.stayer_units {
        let label = census::label(why.get(u).copied(), fold.physical.is_some());
        let pin = label == "S6:pin";
        *by_rule.entry(label).or_default() += 1;
        if pin {
            let class = pinned_by.get(u).filter(|c| !c.is_empty()).map_or_else(
                || "unattributed".to_owned(),
                |c| c.iter().map(String::as_str).collect::<Vec<_>>().join(","),
            );
            *pinned.entry(class).or_default() += 1;
        }
    }
    let (movers, stayers) = (fold.mover_units.len() as u64, fold.stayer_units.len() as u64);
    let written =
        fold.physical.as_ref().map(|table| table.census(&fold.mover_units, &fold.stayer_units));
    StayerCensus { written, movers, stayers, by_rule, pinned }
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

/// The published movers and stayers by unit id (WP-397): what the harness looks a
/// witness's units up in. The movers are `FoldOutput::mover_units`; the stayers are every
/// unit the stay set holds (`FoldOutput::stay_why`, the keys of `stay-explain.<round>`),
/// read-only dependencies (S1) included, as the policy report counts a `stay` achieved.
fn sides_json(fold: Option<&FoldOutput>, unpublished: Option<&Unpublished<'_>>) -> Value {
    let ids =
        |keys: &[Digest]| Value::Array(keys.iter().map(|k| Value::Str(k.to_string())).collect());
    let mut stayers: BTreeSet<_> =
        fold.into_iter().flat_map(|f| &f.stay_why).map(|w| w.key).collect();
    let movers = if let Some(stopped) = unpublished {
        stayers.extend(&stopped.owned);
        &[][..]
    } else {
        fold.map_or(&[][..], |f| f.mover_units.as_slice())
    };
    json_obj(vec![
        ("movers", ids(movers)),
        ("stayers", ids(&stayers.into_iter().collect::<Vec<_>>())),
    ])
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
    let mut fields = vec![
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
    ];
    if let Some(start) = t.rounds.last().and_then(|r| r.withdrawal_start) {
        fields.push(("withdrawal_start_verify_round", json_u64(start)));
    }
    json_obj(fields)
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

/// WP-255: the round-0 surveys' directive witness answers summed over observers:
/// `exact`, `unknown`, and `gap.<reason>` per reason of Kiln's gaps.
fn udir_witness_totals(tracks: &[UnitTrack]) -> BTreeMap<String, u64> {
    let mut out: BTreeMap<String, u64> = BTreeMap::new();
    for (name, value) in tracks.iter().flat_map(|t| &t.udir_witness) {
        *out.entry(name.clone()).or_default() += value;
    }
    out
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
    // test-scratch: one case owner: the CLI test supplies a private output tree.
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

    /// WP-992: one unit that the plan was made without is enough.
    #[test]
    fn wp992_no_image_of_a_plan_with_a_gap_may_be_written() {
        let gap = |kind| PlanGap {
            kind,
            what: Digest([1; 32]),
            name: None,
            file: None,
            words: String::new(),
            place: None,
        };
        for kind in
            [PlanGapKind::Observer, PlanGapKind::Unparsed, PlanGapKind::Stayer, PlanGapKind::Mover]
        {
            assert!(!may_write(false, &[gap(kind)]), "{kind:?}");
        }
        assert!(may_write(false, &[]));
        assert!(!may_write(true, &[]));
    }

    #[test]
    fn wp511_replay_counts_only_imports_in_the_published_declaration() {
        let root = content_digest(b"legacy");
        let import = |name: &[u8]| {
            slip_digest::forwarder_keys(
                root,
                root,
                &slip_model::keys::Name::Identifier(name.to_vec()),
                content_digest(name),
            )
        };
        let carried = import(b"Carried");
        let dropped = import(b"Dropped");
        let banked = BTreeSet::from([carried, dropped]);
        let created = banked.iter().flatten().copied().collect();
        let mut aliases = banked.clone();
        retain_published_aliases(&mut aliases, None, &created);
        assert_eq!(aliases, banked);

        // The final replay has removed the second insertion. Even when
        // one of its keys survives, a partial pair cannot count an import.
        for residual in [None, Some(dropped[0]), Some(dropped[1])] {
            let mut kept: Vec<_> = carried.into_iter().chain(residual).collect();
            kept.sort_unstable();
            let published = Declared::new(vec![], vec![], kept, vec![]).unwrap();
            let mut aliases = banked.clone();
            retain_published_aliases(&mut aliases, Some(&published), &created);
            assert_eq!(aliases, BTreeSet::from([carried]));
        }
    }

    #[test]
    fn wp511_unpublished_round_drops_an_alias_still_in_the_last_bank() {
        // A failed final gate clears the edit set but can leave the
        // declaration of the last bank, including both import keys.
        let root = content_digest(b"legacy");
        let keys = slip_digest::forwarder_keys(
            root,
            root,
            &slip_model::keys::Name::Identifier(b"Name".to_vec()),
            content_digest(b"Name"),
        );
        let created = BTreeSet::from(keys);
        assert_eq!(created.len(), 2);
        let bank =
            Declared::new(vec![], vec![], created.iter().copied().collect(), vec![]).unwrap();
        let mut retained = BTreeSet::from([keys]);
        retain_published_aliases(&mut retained, Some(&bank), &created);
        assert_eq!(retained, BTreeSet::from([keys]));
        assert_eq!(published_alias_count(None, &retained), 0);
        assert_eq!(published_alias_count(Some(content_digest(b"overlay")), &retained), 1);

        let alias = json_obj(vec![
            ("text", Value::Str("namespace legacy { using ::acme::Name; }".into())),
            ("created", Value::Array(keys.iter().map(|key| Value::Str(key.to_string())).collect())),
        ]);
        for published in [true, false] {
            let mut last = json_obj(vec![("aliases", Value::Array(vec![alias.clone()]))]);
            reconcile_published_aliases(&mut last, published, Some(&bank), &created, &[], 2);
            let listed = last.get("aliases").unwrap().as_array().unwrap();
            if published {
                assert_eq!(listed, std::slice::from_ref(&alias));
                assert!(last.get("dropped_aliases").is_none());
            } else {
                assert!(listed.is_empty());
                let [dropped] = last.get("dropped_aliases").unwrap().as_array().unwrap() else {
                    panic!("{last:?}")
                };
                assert_eq!(dropped.get("created"), alias.get("created"));
                assert_eq!(dropped.get("text"), alias.get("text"));
                assert_eq!(dropped.get("pass"), Some(&json_u64(2)));
                assert!(dropped.get("replay").is_none());
                assert!(dropped.get("action").is_none());
            }
        }
    }

    #[test]
    fn wp464_corpus_assertion_detects_a_different_overlay() {
        use slip_model::overlay::{Content, OverlayFile};
        let root = crate::case_scratch::Scratch::in_test_root_or_temp("m4-corpus")
            .unwrap()
            .canonicalized()
            .unwrap();
        let store = Store::open(&root.join("store"), Access::Shared).unwrap();
        let file = root.join("a.cc");
        fs::write(&file, b"abc").unwrap();
        let id = content_digest(b"abc");
        let mut set = EditSet::original_image(id, id);
        set.flat = None;
        set.files.push(slip_model::FileRef {
            path: file.as_os_str().as_bytes().to_vec(),
            size: 3,
            content: id,
        });
        set.edits.push(slip_model::editset::Edit {
            file: 0,
            lo: 1,
            hi: 2,
            pieces: vec![slip_model::edits::Piece::Literal(b"x".to_vec())],
            subjects: Vec::new(),
            tiers: slip_model::edits::tiers::T0,
            macro_site: None,
            notes: Vec::new(),
            observers: 1,
            votes: 1,
            first: vec![id],
        });
        let bytes = Content { size: 3, content: id };
        let mut overlay = slip_model::Overlay {
            edits: id,
            files: vec![OverlayFile {
                path: file.as_os_str().as_bytes().to_vec(),
                pre: bytes,
                post: bytes,
                spans: Vec::new(),
            }],
            spellings: Vec::new(),
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        overlay.files[0].post.content = store.publish_blob(b"axc").unwrap();
        verify_corpus_flatten_i4(&store, &set, &overlay).unwrap();
        overlay.files[0].post.content = store.publish_blob(b"abc").unwrap();
        let Err(Failure::Input(reason)) = verify_corpus_flatten_i4(&store, &set, &overlay) else {
            panic!("different image passed I4");
        };
        assert!(
            reason.contains("assert-flatten-i4: I4 violated")
                && reason.contains("first diff at byte 1"),
            "{reason}"
        );
    }

    #[test]
    fn wp496_corrupt_mover_stops_publication_before_the_patch() {
        let set = publication::tests::golden_set();
        let entries = [(b"/a.cpp".to_vec(), PathBuf::from("/post"))];
        let first = set.edits[0].subjects[0];
        let mut fold = issues::tests::fold_with_movers(&[first]);
        fold.mover_units.push(content_digest(b"unwritten"));
        let mut written = false;
        let result = publish_files(&set, Some(&fold), &[], &entries, None, None, || {
            written = true;
            Ok(())
        });
        assert!(!written);
        assert!(
            matches!(result, Err(Failure::Input(e)) if e.contains("2 reported movers, 1 covered by final writes"))
        );
        fold.mover_units.pop();
        publish_files(&set, Some(&fold), &[], &entries, None, None, || {
            written = true;
            Ok(())
        })
        .unwrap();
        assert!(written);
    }

    /// WP-827: a class that only friend lines declare is covered by the write of a class
    /// with such a line, and by nothing else.
    #[test]
    fn wp827_a_friend_line_covers_only_a_class_without_an_opening() {
        use slip_reduce::fold::{DeclarationRoot, Physical};
        let set = publication::tests::golden_set();
        let (writer, named) = (set.edits[0].subjects[0], content_digest(b"named"));
        let covered =
            |table: &Physical| check_mover_writes(&[writer, named], Some(table), &set, &[]).is_ok();
        let mut table = Physical::default();
        assert!(!covered(&table));
        table.friend_writers.insert(named, BTreeSet::from([writer]));
        assert!(covered(&table));
        // A tie: the class is in the opening of the other one, whose write lists it.
        let mut tied = table.clone();
        tied.tie(named, writer);
        assert!(!covered(&tied));
        // An opening of its own, which must be written.
        let mut opened = table.clone();
        let units = BTreeSet::from([named]);
        let root = DeclarationRoot { open: 0, end: 9, sites: BTreeSet::new(), units };
        opened.roots.insert(b"/w.h".to_vec(), vec![root]);
        assert!(!covered(&opened));
        // The class with the line is not written.
        table.friend_writers.insert(named, BTreeSet::from([content_digest(b"other")]));
        assert!(!covered(&table));
    }

    #[test]
    fn wp496_changed_files_require_a_final_fold() {
        let set = publication::tests::golden_set();
        let entries = [(b"/a.cpp".to_vec(), PathBuf::from("/post"))];
        let result =
            publish_files(&set, None, &[], &entries, None, None, || panic!("unchecked patch"));
        assert!(
            matches!(result, Err(Failure::Input(e)) if e.contains("published edits without a final fold"))
        );
        publish_files(&set, None, &[], &[], None, None, || Ok(())).unwrap();
    }

    pub(super) fn track() -> UnitTrack {
        UnitTrack {
            observer: content_digest(b"observer"),
            main_path: b"a.cpp".to_vec(),
            pending_sites: None,
            round0_status: Status::Ok,
            inputs: BTreeSet::new(),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            udir_witness: BTreeMap::new(),
            rounds: vec![UnitRound { round: 1, ..UnitRound::default() }],
        }
    }

    /// WP-266 review: each ordinary pin names every source that names it, in the
    /// order site, stringized split, judge pair; a pin none names is unattributed.
    /// The judge-pair source has no end-to-end fixture today: the plan certifies
    /// guarded pairs, so no fixture's verify reports an ambiguity at one.
    #[test]
    fn wp266_each_adopted_pin_names_its_sources() {
        let [site, string, pair, both, none] =
            ["site", "string", "pair", "both", "none"].map(|n| content_digest(n.as_bytes()));
        let sites = BTreeSet::from([site, both]);
        let stringized = BTreeSet::from([string, both]);
        let pairs = BTreeSet::from([pair, both]);
        let got = pin_sources(
            &[site, string, pair, both, none],
            |k| sites.contains(k),
            &stringized,
            &pairs,
        );
        assert_eq!(
            got,
            [
                (site, PinSource::Site),
                (string, PinSource::Stringized),
                (pair, PinSource::JudgePair),
                (both, PinSource::Site),
                (both, PinSource::Stringized),
                (both, PinSource::JudgePair),
                (none, PinSource::Unattributed),
            ]
        );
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
            flat: None,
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
        let none = UnitTrack::decode_plan_shard(missing.observer, 1, None, true);
        assert!(none.unwrap().is_none());
        missing.map_missing();
        let report = unit_summary_json(&missing, false, None);
        assert_eq!(report.get("final_map_failed"), Some(&Value::Bool(true)));
        let reasons = Value::Array(vec![Value::Str("map_missing".to_owned())]);
        assert_eq!(report.get("refusal_reasons"), Some(&reasons));
        assert_eq!(report.get("final_refusal_reasons"), Some(&reasons));
        let Some(Value::Array(rounds)) = report.get("round_evidence") else {
            panic!("expected round evidence")
        };
        assert_eq!(rounds[0].get("map_failure"), Some(&Value::Str("missing map shard".to_owned())));

        let malformed = track();
        // A file without an id, and one of another kind that has one.
        let other = Declared::new(vec![], vec![], vec![], vec![]).unwrap();
        let at = format!("migrate run: shard {} round 1: ", malformed.observer);
        for (bytes, judged, words) in [
            (Vec::new(), true, "migrate run: map shard id: "),
            (Vec::new(), false, at.as_str()),
            (other.to_bytes(), true, at.as_str()),
        ] {
            let Err(Failure::Input(message)) =
                UnitTrack::decode_plan_shard(malformed.observer, 1, Some(bytes), judged)
            else {
                panic!("{words}: not refused");
            };
            assert!(message.starts_with(words), "{message}");
        }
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
