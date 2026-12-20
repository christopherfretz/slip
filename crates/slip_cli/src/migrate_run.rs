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
use slip_model::edits::{PinSite, Place, Stance};
use slip_model::editset::{Cause, EditSet, SetState};
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::keys::RuleTable;
use slip_model::migrate::{
    BasisPartLoader, BringerHolders, DirectiveFallback, MigrateRule, Policy, local_unit_key,
};
use slip_model::overlay::{HeadMember, Overlay, ResidueSite};
use slip_model::transform::{Ownership, Script, Transform, TransformKind};
use slip_model::{Digest, Observer, Phase, Shard, Status};
use slip_reduce::fold::{
    BasisCheckOutcome, Derived, FailedMapSurveys, FoldOptions, FoldOutput, FrozenExplain,
    FrozenMapFailure, Wraps, fold, verify_basis_with_surveys,
};
use slip_reduce::{ResidueOptions, ResidueRange};
use slip_refactor::relocate::harness::{
    PinSplit, PinsByClass, RefusalPins, collect_refusal_pins_deferring, count_edit_set_refusals,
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
use crate::status;
use crate::survey_key::{self, Key, KeyedShards};
use crate::transform::apply::write_patch;
use crate::transform::reduce::reduce_round_with_residue;
use crate::transform::store::{DiskFiles, StoreBlobs, StoreShards};

mod blame;
mod judge;
mod judge_pairs;
pub(crate) mod judge_sites;
pub(crate) mod placement;
mod publication;
mod requal_chains;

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
    /// WP-277: under forced proposals, the unforced plan's stayers and S8
    /// units at the same pins (the invariant's other side); `None` without
    /// the switch or when that fold failed.
    unforced: Option<PlanCounts>,
    /// WP-277 (3): the unforced fold's error, when it failed (`unforced` is
    /// then `None` and the invariant is not checked that round).
    unforced_error: Option<String>,
    /// Owned units under `--from` the round's basis moves, resp. keeps
    /// (`m4.fold.movers`, `m4.fold.stayers`; WP-295, D-C).
    movers: u64,
    stayers: u64,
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
    /// WP-250: the publication gate's reading of a stop's image.
    publication: Option<GateRecord>,
    fold_error: Option<String>,
    /// The fold error's own text (WP-378): `fold_error` is its stable kind, this
    /// names the cause (the unit key, the file) so a corpus log and the round record
    /// show why the round stopped.
    fold_error_detail: Option<String>,
    blocked_by_fold: u64,
    /// WP-277: the forced sites the round's edit set holds (`slip_model::force`).
    forced: Option<Forced>,
    wall_ns: u64,
    peaks: WorkerPeaks,
}

/// WP-277: a forced site, `(path, lo, hi, class)`, its pre-image range.
type ForcedKey = (Vec<u8>, u64, u64, String);

/// WP-277: verify's reading of a round's forced sites: each site's verdict
/// slot (`publication::forced_verdicts`) and, for each site with no verdict,
/// its readers' unverified reasons (`publication::forced_unverified_reasons`).
type ForcedReading = (BTreeMap<ForcedKey, usize>, BTreeMap<ForcedKey, BTreeMap<&'static str, u64>>);

/// WP-277: the sites an edit set holds by force, each with the class of the
/// refusal it was forced past (a `forced <class>` report of the set). Its
/// size is one entry per forced site (not per command); a round's site list
/// is kept only for the first and the last round (`forget_sites`).
#[derive(Clone, Debug, Default)]
struct Forced {
    by_class: BTreeMap<String, u64>,
    /// By `(path, lo, hi, class)`, the pre-image range: the site's record.
    sites: BTreeMap<ForcedKey, ForcedSite>,
    /// The number of sites, and of those no edit or keep of the set holds
    /// (forced as written: the spelling computed is the written one, or a
    /// later rule dropped the edit).
    total: u64,
    unwritten: u64,
    /// `(file, lo, hi)` of `sites`, the set's file index.
    places: BTreeSet<(u64, u64, u64)>,
    /// J4: by class, `[confirmed, refuted, no verdict]` by the verify reading
    /// of the round's image; `None` when no verify read it.
    verdicts: Option<BTreeMap<String, [u64; 3]>>,
    /// J2: the readers the round's gate refuted as a unit, with their main
    /// file and the forced edits they took down.
    refuted_units: Vec<(Digest, Vec<u8>, u64)>,
    /// The fold's checks let through (`FoldOutput::forced`), by class, and the
    /// entries themselves (kept as `sites` is).
    fold: BTreeMap<String, u64>,
    fold_sites: Vec<slip_reduce::fold::ForcedFold>,
    /// The gate's repairs of the round's refutations.
    repairs: ForcedRepairs,
    /// The `shadow_declined` names (RQ-24) whose using-declaration's site the
    /// set holds by force, and all the names it reports declined.
    shadow_on_forced_using: u64,
    shadow_declined_names: u64,
    /// The sites by outcome, `[confirmed, refuted, collateral_cleared,
    /// collateral_reverted]`: the gate's outcome where it rejected a reader of
    /// the site's file, else verify's confirmation; and the fold checks by the
    /// gate's outcome, `[refuted, collateral_cleared]`.
    site_outcomes: [u64; 4],
    fold_outcomes: [u64; 2],
    /// The undo ladder: the sites the round's gate stepped down to step 1
    /// (kept as written) and step 2 (their own refusal), and those at step 3
    /// (already at their own refusal, holding a rejected reader's error 0).
    ladder: [u64; 3],
    /// The set's blocking refusals by `<rung>:<class>` ([`refusals_by_rung`]).
    refusals_by_rung: BTreeMap<String, u64>,
    /// (5): the sites this round's stop for want of a pin stepped back
    /// ([`step_back`]), each with its refusal's class.
    stepped_back: Vec<(publication::SiteKey, String)>,
    /// (2): by site with no verdict, its readers' unverified reasons (each
    /// with the number of readers that have it, and `readers`).
    unverified_reasons: BTreeMap<ForcedKey, BTreeMap<&'static str, u64>>,
    /// (2): over the round's sites with no verdict, each reason with the
    /// number of those sites one of whose readers has it (`readers`: the
    /// sites with a checked reader at all).
    no_verdict_reasons: BTreeMap<String, u64>,
    /// WP-277 E1: the round's E1 record; `None` without E1.
    e1: Option<E1Round>,
}

/// WP-277 E1: one round's record of the E1 probe (`SLIP_E1`).
#[derive(Clone, Debug, Default)]
struct E1Round {
    /// The run's judge round this round's gate verdict was (from 1); `None`
    /// when no image was judged this round.
    judge_round: Option<u64>,
    /// The owned units by side (`m4.fold.movers`, `m4.fold.stayers`).
    movers: u64,
    stayers: u64,
    /// The written declarations `[moved, stayed, split]`
    /// (`m4.fold.written_decls_*`).
    decls: [u64; 3],
    /// The sites the census set keeps at rung 0 (their original bytes: a
    /// forced site with no edit at its place), each with its class: the
    /// leaning sites.
    rung0_sites: BTreeMap<publication::SiteKey, String>,
    /// The pins unit refusals took (the unit repair), by class.
    unit_pins: BTreeMap<String, u64>,
    /// The judge's verdict this round: its rejected readers' findings by
    /// kind (`no_finding` for a reader with none: its post-image did not
    /// parse, or it failed a spelling obligation).
    findings: BTreeMap<String, u64>,
    /// The sites the gate stepped to rung 0 this round.
    to_rung0: u64,
    /// The files the judge's rejected readers read: a site at its original
    /// bytes there that no refutation names is not counted accepted.
    rejected_files: BTreeSet<Vec<u8>>,
    /// The run's last round only: the stop the last judged image replaced
    /// (`pin_none`, `stuck`, or `judge_cap` for a judged winner rejected at
    /// the cap) and the round that judged it.
    published_last_judged: Option<(String, u64)>,
}

/// WP-277 E1: a judge verdict's rejected readers' findings by kind, and the
/// files those readers read.
type E1Verdict = (BTreeMap<String, u64>, BTreeSet<Vec<u8>>);

/// WP-277 E1: an image the gate judged of an accepted set: the set's id, the
/// set, its image (overlay id, overlay, line counts) and the judging round.
type E1Judged = (Digest, EditSet, (Digest, std::sync::Arc<Overlay>, slip_apply::LineCounts), u64);

fn e1_verdict_of(verdict: &publication::Verdict, tracks: &[UnitTrack]) -> E1Verdict {
    let inputs = inputs_of(tracks);
    let files = verdict
        .rejected
        .keys()
        .filter_map(|observer| inputs.get(observer))
        .flat_map(|files| files.iter().cloned())
        .collect();
    (e1_findings(verdict), files)
}

/// WP-277 E1: one judge verdict's rejected readers' findings by kind.
fn e1_findings(verdict: &publication::Verdict) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    for rejection in verdict.rejected.values() {
        if rejection.findings.is_empty() {
            *out.entry("no_finding".to_owned()).or_insert(0) += 1;
        }
        for kind in rejection.findings.values() {
            *out.entry((*kind).to_owned()).or_insert(0) += 1;
        }
    }
    out
}

/// WP-277 E1: the sites of `set` kept at rung 0 (a forced site with no edit
/// at its place), each with its class: its planner decline's
/// (`slip_model::force::DECLINE`) where it has one, else its forced class.
fn rung0_sites(set: &EditSet) -> BTreeMap<publication::SiteKey, String> {
    let mut written: BTreeSet<(u64, u64, u64)> =
        set.edits.iter().map(|e| (e.file, e.lo, e.hi)).collect();
    for e in &set.insertions.edits {
        written.extend([(e.file, e.token.lo, e.token.hi), (e.file, e.at, e.at)]);
    }
    let mut sites: BTreeMap<(u64, u64, u64), &str> = BTreeMap::new();
    let mut declines: BTreeMap<(u64, u64, u64), &str> = BTreeMap::new();
    for r in &set.reports {
        let Some(p) = r.report.place else { continue };
        let place = (p.file, p.lo, p.hi);
        if let Some(class) = slip_model::force::decline_of(&r.report.message) {
            declines.entry(place).or_insert(class);
        } else if let Some(class) = slip_model::force::class_of(&r.report.message)
            && !written.contains(&place)
        {
            sites.entry(place).or_insert(class);
        }
    }
    let path = |file: u64| usize::try_from(file).ok().and_then(|f| set.files.get(f));
    sites
        .into_iter()
        .filter_map(|((file, lo, hi), class)| {
            // A declined name is counted by its decline's class (with its code).
            let class = declines.get(&(file, lo, hi)).copied().unwrap_or(class);
            Some(((path(file)?.path.clone(), lo, hi), class.to_owned()))
        })
        .collect()
}

/// WP-277 E1: what became of a round's sites at their original bytes, by
/// class: `[sites, accepted, refuted_pinned, refuted_unpinned,
/// rejected_unattributed, unjudged]`. Accepted: the round's image was
/// judged and no rejected reader read the site's file. Refuted and pinned:
/// a rejected reader refuted it and the gate pinned its subjects (the next
/// round plans with them). Refuted, unpinned: refuted with nothing left to
/// pin, or past the judge-round cap. Rejected, unattributed: a rejected
/// reader read its file but blamed no site there by its error or finding.
/// Unjudged: no judge read the round's image.
type E1Split = [u64; 6];

/// The names of an [`E1Split`]'s slots.
const E1_SPLIT: [&str; 6] = [
    "sites",
    "accepted",
    "refuted_pinned",
    "refuted_unpinned",
    "rejected_unattributed",
    "unjudged",
];

fn e1_split(forced: &Forced) -> BTreeMap<String, E1Split> {
    let mut out: BTreeMap<String, E1Split> = BTreeMap::new();
    let Some(e1) = &forced.e1 else { return out };
    let refuted = &forced.repairs.rung0;
    for (key, class) in &e1.rung0_sites {
        let slot = out.entry(class.clone()).or_default();
        slot[0] += 1;
        slot[match refuted.get(key) {
            Some((r, true)) if !r.pinned.is_empty() => 2,
            Some(_) => 3,
            None if e1.judge_round.is_none() => 5,
            None if e1.rejected_files.contains(&key.0) => 4,
            None => 1,
        }] += 1;
    }
    // A refuted site the census did not hold at rung 0 still counts.
    for (key, (r, applied)) in refuted {
        if !e1.rung0_sites.contains_key(key) {
            let slot = out.entry(r.class.clone()).or_default();
            slot[0] += 1;
            slot[if *applied && !r.pinned.is_empty() { 2 } else { 3 }] += 1;
        }
    }
    out
}

fn e1_split_json(split: &BTreeMap<String, E1Split>) -> Value {
    Value::Object(
        split
            .iter()
            .map(|(class, slots)| {
                let fields = E1_SPLIT.iter().zip(slots).map(|(n, v)| (*n, json_u64(*v))).collect();
                (class.clone(), json_obj(fields))
            })
            .collect(),
    )
}

/// WP-277 E1: the most refutations of sites at rung 0 a round lists.
const E1_EVIDENCE_LISTED: usize = 200;

/// WP-277 E1 (d): a round's refutations of sites at rung 0, with their
/// evidence: the site, its class, what blamed it (the reader, the error
/// position or finding) and the reader's verify message, its subjects,
/// those it pinned, and whether the gate's repair was taken (not past the
/// judge-round cap).
fn e1_evidence_json(forced: &Forced) -> Value {
    let rows = forced
        .repairs
        .rung0
        .iter()
        .take(E1_EVIDENCE_LISTED)
        .map(|((path, lo, hi), (r, applied))| {
            let hex = |keys: &[Digest]| {
                Value::Array(keys.iter().map(|k| Value::Str(k.to_string())).collect())
            };
            let (_, by) = outcome_json(&blame::SiteOutcome::Refuted(r.by.clone()));
            json_obj(vec![
                ("class", Value::Str(r.class.clone())),
                ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
                ("lo", json_u64(*lo)),
                ("hi", json_u64(*hi)),
                ("by", by),
                ("message", Value::Str(r.message.clone())),
                ("subjects", hex(&r.subjects)),
                ("pinned", hex(&r.pinned)),
                ("applied", Value::Bool(*applied)),
            ])
        })
        .collect();
    Value::Array(rows)
}

/// WP-277 E1: `part` of `whole`, in percent to two places; null for none.
fn pct_json(part: u64, whole: u64) -> Value {
    if whole == 0 {
        return Value::Null;
    }
    // Hundredths of a percent, rounded half up.
    let hundredths = (u128::from(part) * 10_000 + u128::from(whole) / 2) / u128::from(whole);
    Value::Str(format!("{}.{:02}", hundredths / 100, hundredths % 100))
}

/// WP-277 E1: a round's moved shares, per entity (owned unit) and per
/// written declaration.
fn e1_moved_json(e1: &E1Round) -> Value {
    let [moved, stayed, split] = e1.decls;
    json_obj(vec![
        ("entities", pct_json(e1.movers, e1.movers + e1.stayers)),
        ("entities_moved", json_u64(e1.movers)),
        ("entities_stayed", json_u64(e1.stayers)),
        ("written_decls", pct_json(moved, moved + stayed + split)),
        ("written_decls_moved", json_u64(moved)),
        ("written_decls_stayed", json_u64(stayed)),
        ("written_decls_split", json_u64(split)),
    ])
}

/// WP-277 E1: the refutation pins a site at rung 0 took, by its class
/// (`rung0:<class>` causes).
fn rung0_pins(pins_by_cause: &BTreeMap<String, u64>) -> BTreeMap<String, u64> {
    let prefix = format!("{}:", publication::E1_RUNG0);
    pins_by_cause
        .iter()
        .filter_map(|(cause, n)| Some((cause.strip_prefix(&prefix)?.to_owned(), *n)))
        .collect()
}

/// WP-277 E1: a round's record.
fn e1_round_json(forced: &Forced) -> Value {
    let Some(e1) = &forced.e1 else { return Value::Null };
    json_obj(vec![
        ("judge_round", e1.judge_round.map_or(Value::Null, json_u64)),
        ("moved_pct", e1_moved_json(e1)),
        ("original_bytes", e1_split_json(&e1_split(forced))),
        ("original_bytes_total", json_u64(e1.rung0_sites.len() as u64)),
        ("rung0_pins", map_to_json(&rung0_pins(&forced.repairs.pins_by_cause))),
        ("rung0_refutations", e1_evidence_json(forced)),
        ("rung0_refutations_total", json_u64(forced.repairs.rung0.len() as u64)),
        ("unit_refusal_pins", map_to_json(&e1.unit_pins)),
        ("refusals_to_rung0", json_u64(forced.stepped_back.len() as u64)),
        ("refuted_to_rung0", json_u64(e1.to_rung0)),
        ("verify_findings", map_to_json(&e1.findings)),
    ])
}

/// WP-277 E1: the run's record: the judge rounds used, the last round's
/// moved shares, and by class the sites that ended at their original bytes
/// accepted (the last round's), refuted and pinned (over every round), or
/// refuted with no pin or unjudged (the last round's); the pins by class.
fn e1_summary_json(rounds: &[RoundSummary]) -> Value {
    let records: Vec<&Forced> =
        rounds.iter().filter_map(|rs| rs.forced.as_ref()).filter(|f| f.e1.is_some()).collect();
    let Some((last_forced, last)) = records.last().and_then(|f| Some((*f, f.e1.as_ref()?))) else {
        return Value::Null;
    };
    let mut pins = BTreeMap::new();
    let mut unit_pins = BTreeMap::new();
    let mut findings = BTreeMap::new();
    let mut back: BTreeMap<String, u64> = BTreeMap::new();
    let mut ended: BTreeMap<String, [u64; 5]> = BTreeMap::new();
    let (mut judged, mut to_rung0) = (0, 0);
    for forced in &records {
        let e1 = forced.e1.as_ref().unwrap_or(last);
        judged = judged.max(e1.judge_round.unwrap_or(0));
        to_rung0 += e1.to_rung0;
        for (class, n) in rung0_pins(&forced.repairs.pins_by_cause) {
            *pins.entry(class).or_insert(0) += n;
        }
        for (map, from) in [(&mut unit_pins, &e1.unit_pins), (&mut findings, &e1.findings)] {
            for (class, n) in from {
                *map.entry(class.clone()).or_insert(0) += n;
            }
        }
        for (_, class) in &forced.stepped_back {
            *back.entry(class.clone()).or_insert(0) += 1;
        }
        for (class, slots) in e1_split(forced) {
            ended.entry(class).or_default()[1] += slots[2];
        }
    }
    for (class, slots) in e1_split(last_forced) {
        let row = ended.entry(class).or_default();
        row[0] = slots[1];
        row[2] = slots[3];
        row[3] = slots[4];
        row[4] = slots[5];
    }
    let ended = Value::Object(
        ended
            .into_iter()
            .map(|(class, [accepted, pinned, unpinned, unattributed, unjudged])| {
                let row = json_obj(vec![
                    ("accepted", json_u64(accepted)),
                    ("refuted_pinned", json_u64(pinned)),
                    ("refuted_unpinned", json_u64(unpinned)),
                    ("rejected_unattributed", json_u64(unattributed)),
                    ("unjudged", json_u64(unjudged)),
                ]);
                (class, row)
            })
            .collect(),
    );
    json_obj(vec![
        ("judge_rounds_used", json_u64(judged)),
        (
            "published_last_judged",
            last.published_last_judged.as_ref().map_or(Value::Null, |(stop, round)| {
                json_obj(vec![("stop", Value::Str(stop.clone())), ("round", json_u64(*round))])
            }),
        ),
        ("judge_round_cap", json_u64(slip_model::force::e1_judge_rounds())),
        ("moved_pct", e1_moved_json(last)),
        ("original_bytes", ended),
        ("original_bytes_last_round", json_u64(last.rung0_sites.len() as u64)),
        ("rung0_pins", map_to_json(&pins)),
        ("unit_refusal_pins", map_to_json(&unit_pins)),
        ("refusals_to_rung0", map_to_json(&back)),
        ("refuted_to_rung0", json_u64(to_rung0)),
        ("verify_findings", map_to_json(&findings)),
    ])
}

/// WP-277 E1: the soft S6 off. Under E1 reduce leaves a site refusal only
/// for a unit's placement (the block planner's refusals, marked
/// `slip_model::force::UNIT_NOTE`, and the unit reasons of
/// `slip_model::force::unit_refusal`): a reference site's refusal is kept at
/// rung 0 there and pins nothing. The pins left are the unit repair (and
/// the judge's own); this counts them by class.
fn e1_unit_pins(refusal_pins: &RefusalPins, by_class: &PinsByClass) -> BTreeMap<String, u64> {
    let mut unit_pins = BTreeMap::new();
    for key in &refusal_pins.pin_keys {
        for class in by_class.keys.get(key).map(|(classes, _)| classes).into_iter().flatten() {
            *unit_pins.entry(class.clone()).or_insert(0) += 1;
        }
    }
    unit_pins
}

/// WP-277 (d): `set`'s blocking refusals (not `no_edit`) by
/// `<rung>:<class>`, the class a site refusal's reason, else its cause.
/// The rung: `at_step_2` for a site the run's ladder holds at its own
/// refusal (its unforced refusal), `at_step_1` for one kept as written,
/// `not_forced` for any other site (a class forcing never takes, or a site
/// forcing left to the planner), `set_level` for a refusal of no site.
fn refusals_by_rung(set: &EditSet) -> BTreeMap<String, u64> {
    use slip_model::force::Rung;
    let rung = |file: Option<u64>, lo: u64, hi: u64| {
        let path = file.and_then(|f| usize::try_from(f).ok()).and_then(|f| set.files.get(f));
        match path.map(|f| slip_model::force::rung(&f.path, lo, hi)) {
            None => "set_level",
            Some(Rung::Refuse) => "at_step_2",
            Some(Rung::Keep) => "at_step_1",
            Some(Rung::Forced) => "not_forced",
            Some(Rung::Back) => "stepped_back",
        }
    };
    let class = |cause: Cause, reason: slip_model::edits::Reason| {
        if cause == Cause::SiteRefused { reason.name() } else { cause.name() }
    };
    let mut out = BTreeMap::new();
    let rows = set.refusals.iter().map(|r| (r.cause, r.reason, rung(r.file, r.lo, r.hi))).chain(
        set.insertions.refusals.iter().map(|r| (r.cause, r.reason, rung(Some(r.file), r.at, r.at))),
    );
    for (cause, reason, rung) in rows.filter(|r| r.0 != Cause::NoEdit) {
        *out.entry(format!("{rung}:{}", class(cause, reason))).or_insert(0) += 1;
    }
    out
}

/// WP-277: what the round's publication gate did with refutations: its pins
/// by cause (`publication::Repairs::causes`) and the readers it froze whole
/// because no site took their refutation, with their main file.
#[derive(Clone, Debug, Default)]
struct ForcedRepairs {
    pins_by_cause: BTreeMap<String, u64>,
    unattributed: Vec<(Digest, Vec<u8>)>,
    /// The readers the gate froze (step 3), with their main file and why.
    frozen: Vec<(Digest, Vec<u8>, String)>,
    /// The undo ladder's new rungs (`publication::Repairs::steps`) and the
    /// sites at step 3 (`publication::Repairs::step3`).
    steps: BTreeMap<publication::SiteKey, slip_model::force::Rung>,
    step3: BTreeSet<publication::SiteKey>,
    /// The rejected readers blamed from their error 0, and those whose error 0
    /// has no place (`first_error_unplaced`).
    readers_first_error: u64,
    readers_unplaced: u64,
    /// (1c): the rejected readers blamed from a spelling obligation they
    /// failed.
    readers_spelling: u64,
    /// The outcome of each forced site of a rejected reader's files, by
    /// `(path, lo, hi)`, and of each fold check, by its index in the fold's
    /// list (`publication::Repairs::sites`, `fold_sites`).
    sites: BTreeMap<(Vec<u8>, u64, u64), blame::SiteOutcome>,
    fold_sites: BTreeMap<usize, blame::SiteOutcome>,
    /// The readers frozen while a forced site of their files was still
    /// above its own refusal (`publication::Repairs::frozen_forced_left`).
    frozen_forced_left: u64,
    /// E1: the sites at rung 0 a rejected reader refuted, each with its
    /// evidence and whether the gate's repair was taken
    /// (`publication::Repairs::rung0`).
    rung0: BTreeMap<publication::SiteKey, (publication::Rung0Refutation, bool)>,
}

/// A forced site's outcome for the summary.
enum SiteStatus<'a> {
    Confirmed,
    Gate(&'a blame::SiteOutcome),
}

#[derive(Clone, Copy, Debug, Default)]
struct ForcedSite {
    /// The subjects of the edits that hold the site: the units its refusal
    /// would have pinned directly (the stayers it roots are these and what
    /// their pins carry).
    subjects: u64,
    written: bool,
    /// 0 confirmed, 1 refuted, 2 no verdict (`publication::forced_verdicts`).
    verdict: Option<usize>,
}

impl Forced {
    /// The round's record with verify's per-site `verdicts` and the gate's
    /// refuted `units`.
    fn with(mut self, reading: Option<ForcedReading>, units: Vec<(Digest, Vec<u8>, u64)>) -> Self {
        if let Some((verdicts, reasons)) = reading {
            for counts in reasons.values() {
                for (reason, n) in counts {
                    if *n > 0 {
                        *self.no_verdict_reasons.entry((*reason).to_owned()).or_insert(0) += 1;
                    }
                }
            }
            self.unverified_reasons = reasons;
            let mut by_class: BTreeMap<String, [u64; 3]> = BTreeMap::new();
            for (site, slot) in verdicts {
                by_class.entry(site.3.clone()).or_default()[slot] += 1;
                if let Some(record) = self.sites.get_mut(&site) {
                    record.verdict = Some(slot);
                }
            }
            self.verdicts = Some(by_class);
        }
        self.refuted_units = units;
        self
    }

    /// The round's record with the fold's checks let through.
    fn with_fold(mut self, fold: &[slip_reduce::fold::ForcedFold]) -> Self {
        for entry in fold {
            *self.fold.entry(entry.class.clone()).or_insert(0) += 1;
        }
        self.fold_sites = fold.to_vec();
        self
    }

    /// The round's record with its set's refusals ([`refusals_by_rung`]).
    fn with_refusals(mut self, set: &EditSet) -> Self {
        self.refusals_by_rung = refusals_by_rung(set);
        self
    }

    /// WP-277 E1: the round's E1 record, its rung-0 sites counted on `set`
    /// (the census set) and its gate's steps to rung 0.
    fn with_e1(mut self, e1: Option<E1Round>, set: &EditSet) -> Self {
        self.e1 = e1.map(|mut e1| {
            e1.rung0_sites = rung0_sites(set);
            e1.to_rung0 = self
                .repairs
                .steps
                .values()
                .filter(|r| **r == slip_model::force::Rung::Back)
                .count() as u64;
            e1
        });
        self
    }

    /// The round's record with its gate's repairs.
    /// (5): the sites this round's stop stepped back.
    fn with_stepped_back(mut self, sites: Vec<(publication::SiteKey, String)>) -> Self {
        self.stepped_back = sites;
        self
    }

    fn with_repairs(mut self, repairs: ForcedRepairs) -> Self {
        self.repairs = repairs;
        let mut sites = [0; 4];
        for ((path, lo, hi, _), record) in &self.sites {
            match self.site_outcome(path, *lo, *hi, record) {
                Some(SiteStatus::Confirmed) => sites[0] += 1,
                Some(SiteStatus::Gate(blame::SiteOutcome::Refuted(_))) => sites[1] += 1,
                Some(SiteStatus::Gate(blame::SiteOutcome::Collateral)) => sites[2] += 1,
                Some(SiteStatus::Gate(blame::SiteOutcome::Reverted { .. })) => sites[3] += 1,
                None => {}
            }
        }
        self.site_outcomes = sites;
        // E1's steps to rung 0 ([`Rung::Back`]) are counted in its record.
        for rung in self.repairs.steps.values().filter(|r| **r < slip_model::force::Rung::Back) {
            self.ladder[usize::from(rung.step()) - 1] += 1;
        }
        self.ladder[2] = self.repairs.step3.len() as u64;
        for outcome in self.repairs.fold_sites.values() {
            let slot = usize::from(*outcome == blame::SiteOutcome::Collateral);
            self.fold_outcomes[slot] += 1;
        }
        self
    }

    /// A site's outcome: the gate's, else verify's confirmation.
    fn site_outcome<'a>(
        &'a self,
        path: &[u8],
        lo: u64,
        hi: u64,
        record: &ForcedSite,
    ) -> Option<SiteStatus<'a>> {
        let gate = self.repairs.sites.get(&(path.to_vec(), lo, hi));
        gate.map(SiteStatus::Gate).or((record.verdict == Some(0)).then_some(SiteStatus::Confirmed))
    }

    /// Drops the per-site list of a round neither first nor last, keeping its
    /// counts: the coordinator holds no site list per round.
    fn forget_sites(&mut self) {
        self.sites = BTreeMap::new();
        self.places = BTreeSet::new();
        self.fold_sites = Vec::new();
    }
}

fn forced_census(set: &EditSet) -> Forced {
    let mut out = Forced::default();
    let mut found = Vec::new();
    for r in &set.reports {
        let (Some(class), Some(place)) =
            (slip_model::force::class_of(&r.report.message), r.report.place)
        else {
            continue;
        };
        found.push((class, place));
    }
    // The `shadow_using` reports (claims' RQ-24 names declined through a
    // using-declaration), at that declaration's site.
    let shadows: BTreeSet<(u64, u64, u64, &[u8])> = set
        .reports
        .iter()
        .filter_map(|r| {
            let p = r.report.place?;
            let name = r.report.message.strip_prefix(slip_model::force::SHADOW_USING)?;
            Some((p.file, p.lo, p.hi, name))
        })
        .collect();
    out.shadow_declined_names = shadows.len() as u64;
    if found.is_empty() {
        return out;
    }
    let forced_places: BTreeSet<(u64, u64, u64)> =
        found.iter().map(|(_, p)| (p.file, p.lo, p.hi)).collect();
    out.shadow_on_forced_using =
        shadows.iter().filter(|(f, lo, hi, _)| forced_places.contains(&(*f, *lo, *hi))).count()
            as u64;
    // One pass over the set for the forced places only.
    let places: BTreeSet<(u64, u64, u64)> =
        found.iter().map(|(_, p)| (p.file, p.lo, p.hi)).collect();
    let mut holders: BTreeMap<(u64, u64, u64), BTreeSet<Digest>> = BTreeMap::new();
    let mut hold = |place: (u64, u64, u64), subjects: &[Digest]| {
        if places.contains(&place) {
            holders.entry(place).or_default().extend(subjects.iter().copied());
        }
    };
    for e in &set.edits {
        hold((e.file, e.lo, e.hi), &e.subjects);
    }
    for e in &set.insertions.edits {
        // A forced pair's note is at its directive's `;`, the insertion's token.
        hold((e.file, e.token.lo, e.token.hi), &e.subjects);
        hold((e.file, e.at, e.at), &e.subjects);
    }
    for k in &set.kept {
        hold((k.file, k.lo, k.hi), &[]);
    }
    for k in &set.insertions.kept {
        hold((k.file, k.at, k.at), &[]);
    }
    for (class, place) in found {
        let Place { file, lo, hi } = place;
        let Some(path) = set.files.get(usize::try_from(file).unwrap_or(usize::MAX)) else {
            continue;
        };
        let holding = holders.get(&(file, lo, hi));
        let record = ForcedSite {
            subjects: holding.map_or(0, |keys| keys.len() as u64),
            written: holding.is_some(),
            verdict: None,
        };
        let site = (path.path.clone(), lo, hi, class.to_owned());
        if out.sites.insert(site, record).is_none() {
            *out.by_class.entry(class.to_owned()).or_insert(0) += 1;
            out.places.insert((file, lo, hi));
            out.total += 1;
            out.unwritten += u64::from(!record.written);
        }
    }
    out
}

/// J4: by class, the forced sites verify confirmed, refuted, or gave no
/// verdict; null when no verify read the round's image.
fn forced_verdicts_json(forced: &Forced) -> Value {
    forced.verdicts.as_ref().map_or(Value::Null, |by_class| {
        Value::Object(
            by_class
                .iter()
                .map(|(class, [confirmed, refuted, none])| {
                    let row = json_obj(vec![
                        ("confirmed", json_u64(*confirmed)),
                        ("refuted", json_u64(*refuted)),
                        ("no_verdict", json_u64(*none)),
                    ]);
                    (class.clone(), row)
                })
                .collect(),
        )
    })
}

/// The name of a forced site's verdict slot.
const VERDICTS: [&str; 3] = ["confirmed", "refuted", "no_verdict"];

fn forced_json(forced: &Forced) -> Value {
    let sites = forced
        .sites
        .iter()
        .map(|((path, lo, hi, class), record)| {
            let verdict =
                record.verdict.map_or(Value::Null, |slot| Value::Str(VERDICTS[slot].into()));
            let (outcome, blamed_by) = match forced.site_outcome(path, *lo, *hi, record) {
                Some(SiteStatus::Confirmed) => (Value::Str("confirmed".into()), Value::Null),
                Some(SiteStatus::Gate(gate)) => outcome_json(gate),
                // No gate outcome and no confirmation: verify gave the site
                // no verdict, or did not read the round's image.
                None => (Value::Str(no_outcome(record).into()), Value::Null),
            };
            json_obj(vec![
                ("class", Value::Str(class.clone())),
                ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
                ("lo", json_u64(*lo)),
                ("hi", json_u64(*hi)),
                ("verdict", verdict),
                ("subjects", json_u64(record.subjects)),
                ("written", Value::Bool(record.written)),
                ("outcome", outcome),
                ("blamed_by", blamed_by),
                (
                    "unverified_reasons",
                    forced.unverified_reasons.get(&(path.clone(), *lo, *hi, class.clone())).map_or(
                        Value::Null,
                        |counts| {
                            Value::Object(
                                counts
                                    .iter()
                                    .map(|(reason, n)| ((*reason).to_owned(), json_u64(*n)))
                                    .collect(),
                            )
                        },
                    ),
                ),
            ])
        })
        .collect();
    let refuted_units = forced
        .refuted_units
        .iter()
        .map(|(observer, main, edits)| {
            json_obj(vec![
                ("observer", Value::Str(observer.to_string())),
                ("main", Value::Str(String::from_utf8_lossy(main).into_owned())),
                ("forced_edits", json_u64(*edits)),
            ])
        })
        .collect();
    json_obj(vec![
        ("by_class", map_to_json(&forced.by_class)),
        ("total", json_u64(forced.total)),
        ("unwritten", json_u64(forced.unwritten)),
        ("verdicts", forced_verdicts_json(forced)),
        ("refuted_units", Value::Array(refuted_units)),
        ("sites_listed", Value::Bool(forced.sites.len() as u64 == forced.total)),
        ("sites", Value::Array(sites)),
        ("fold", map_to_json(&forced.fold)),
        (
            "fold_sites",
            Value::Array(
                forced
                    .fold_sites
                    .iter()
                    .enumerate()
                    .map(|(i, entry)| forced_fold_json(entry, forced.repairs.fold_sites.get(&i)))
                    .collect(),
            ),
        ),
        ("site_outcomes", site_outcomes_json(forced)),
        ("refutation_pins", map_to_json(&forced.repairs.pins_by_cause)),
        ("unattributed", unattributed_json(&forced.repairs.unattributed)),
        ("ladder", ladder_json(forced.ladder)),
        ("frozen_readers", frozen_readers_json(&forced.repairs.frozen)),
        ("readers_blamed_from_first_error", json_u64(forced.repairs.readers_first_error)),
        ("readers_blamed_from_spelling", json_u64(forced.repairs.readers_spelling)),
        ("readers_first_error_unplaced", json_u64(forced.repairs.readers_unplaced)),
        ("frozen_with_forced_left", json_u64(forced.repairs.frozen_forced_left)),
        ("refusals_by_rung", map_to_json(&forced.refusals_by_rung)),
        ("stepped_back", stepped_back_json(&forced.stepped_back)),
        ("e1", e1_round_json(forced)),
        ("no_verdict_reasons", map_to_json(&forced.no_verdict_reasons)),
        ("shadow_declined_names", json_u64(forced.shadow_declined_names)),
        ("shadow_declined_on_forced_using", json_u64(forced.shadow_on_forced_using)),
    ])
}

/// (5): over the run, the sites stops for want of a pin stepped back, by
/// their refusal's class.
fn stepped_back_by_class(rounds: &[RoundSummary]) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    for forced in rounds.iter().filter_map(|rs| rs.forced.as_ref()) {
        for (_, class) in &forced.stepped_back {
            *out.entry(class.clone()).or_insert(0) += 1;
        }
    }
    out
}

/// (5): the sites a stop for want of a pin stepped back.
fn stepped_back_json(sites: &[(publication::SiteKey, String)]) -> Value {
    let rows = sites.iter().map(|((path, lo, hi), class)| {
        json_obj(vec![
            ("class", Value::Str(class.clone())),
            ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
            ("lo", json_u64(*lo)),
            ("hi", json_u64(*hi)),
        ])
    });
    Value::Array(rows.collect())
}

/// The readers frozen whole for a refutation no site took.
fn unattributed_json(readers: &[(Digest, Vec<u8>)]) -> Value {
    let rows = readers.iter().map(|(observer, main)| {
        json_obj(vec![
            ("observer", Value::Str(observer.to_string())),
            ("main", Value::Str(String::from_utf8_lossy(main).into_owned())),
        ])
    });
    Value::Array(rows.collect())
}

/// The outcome of a forced site the gate and verify's confirmation say
/// nothing of: `no_verdict` (no checked reader read its file),
/// `refuted_unrepaired` (a reader of its file was rejected at a gate that
/// noted no site of it), or `unchecked` (no verify read the image).
fn no_outcome(record: &ForcedSite) -> &'static str {
    match record.verdict {
        Some(1) => "refuted_unrepaired",
        Some(_) => "no_verdict",
        None => "unchecked",
    }
}

/// The undo ladder's counts: the sites stepped to step 1 and step 2, and
/// those at step 3.
fn ladder_json([keep, refuse, step3]: [u64; 3]) -> Value {
    json_obj(vec![
        ("step1", json_u64(keep)),
        ("step2", json_u64(refuse)),
        ("step3", json_u64(step3)),
    ])
}

/// The readers the gate froze (step 3), with why.
fn frozen_readers_json(readers: &[(Digest, Vec<u8>, String)]) -> Value {
    let rows = readers.iter().map(|(observer, main, reason)| {
        json_obj(vec![
            ("observer", Value::Str(observer.to_string())),
            ("main", Value::Str(String::from_utf8_lossy(main).into_owned())),
            ("reason", Value::Str(reason.clone())),
        ])
    });
    Value::Array(rows.collect())
}

/// A gate's outcome for a site, and what blamed it when it was refuted.
fn outcome_json(outcome: &blame::SiteOutcome) -> (Value, Value) {
    let text = |s: &str| Value::Str(s.to_owned());
    match outcome {
        blame::SiteOutcome::Collateral => (text("collateral_cleared"), Value::Null),
        blame::SiteOutcome::Reverted { observer } => {
            let fields = vec![
                ("by", text(publication::UNPLACED)),
                ("observer", Value::Str(observer.to_string())),
            ];
            (text("collateral_reverted"), json_obj(fields))
        }
        blame::SiteOutcome::Refuted(by) => {
            let fields = match by {
                blame::Blame::Error { observer, path, offset } => vec![
                    ("by", text("error_position")),
                    ("observer", Value::Str(observer.to_string())),
                    ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
                    ("offset", json_u64(*offset)),
                ],
                blame::Blame::Spelling { observer, path, offset } => vec![
                    ("by", text("spelling_obligation")),
                    ("observer", Value::Str(observer.to_string())),
                    ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
                    ("offset", json_u64(*offset)),
                ],
                blame::Blame::Finding { observer, kind, key } => vec![
                    ("by", text("finding")),
                    ("observer", Value::Str(observer.to_string())),
                    ("kind", text(kind)),
                    ("key", Value::Str(key.to_string())),
                ],
                blame::Blame::File { observer } => {
                    vec![("by", text("file")), ("observer", Value::Str(observer.to_string()))]
                }
            };
            (text("refuted"), json_obj(fields))
        }
    }
}

/// The round's sites and fold checks by outcome.
fn site_outcomes_json(forced: &Forced) -> Value {
    let [confirmed, refuted, collateral, reverted] = forced.site_outcomes;
    let [fold_refuted, fold_collateral] = forced.fold_outcomes;
    json_obj(vec![
        ("confirmed", json_u64(confirmed)),
        ("refuted", json_u64(refuted)),
        ("collateral_cleared", json_u64(collateral)),
        ("collateral_reverted", json_u64(reverted)),
        ("fold_refuted", json_u64(fold_refuted)),
        ("fold_collateral_cleared", json_u64(fold_collateral)),
    ])
}

/// One fold check let through by forced proposals (`FoldOutput::forced`),
/// with the gate's outcome for it.
fn forced_fold_json(
    entry: &slip_reduce::fold::ForcedFold,
    outcome: Option<&blame::SiteOutcome>,
) -> Value {
    let (path, offset) = entry.at.as_ref().map_or((Value::Null, Value::Null), |(file, at)| {
        (Value::Str(String::from_utf8_lossy(file).into_owned()), json_u64(*at))
    });
    let key = entry.key.map_or(Value::Null, |k| Value::Str(k.to_string()));
    let repair = entry.repair.iter().map(|k| Value::Str(k.to_string())).collect();
    json_obj(vec![
        ("class", Value::Str(entry.class.clone())),
        ("path", path),
        ("offset", offset),
        ("key", key),
        ("repair", Value::Array(repair)),
        ("outcome", outcome.map_or(Value::Null, |o| outcome_json(o).0)),
        ("blamed_by", outcome.map_or(Value::Null, |o| outcome_json(o).1)),
    ])
}

/// WP-250: one publication gate. `checked` is false when the pre-image could
/// not be bound and the image was published unverified.
#[derive(Clone, Debug, Default)]
struct GateRecord {
    checked: bool,
    verify_round: u64,
    /// Rejected readers, by observer, with their main files.
    rejected: BTreeMap<Digest, Vec<u8>>,
    /// Readers with no usable pre-image, by observer, with their main files:
    /// frozen, not checked.
    no_pre_image: BTreeMap<Digest, Vec<u8>>,
    /// Readers whose only direct findings are dropped nominations Kiln's
    /// directive witnesses clear (WP-255): published unverified.
    nomination_only: u64,
    unverified: u64,
    pins_added: u64,
    frozen_added: u64,
    /// WP-264: units made bringer holders for the next round.
    holders_added: u64,
    /// WP-277: verify's judging parses and their second parses.
    parses: (u64, u64),
    /// WP-277: the post-images by how complete their parse was.
    completeness: [u64; 4],
    /// WP-277: the files its cut post-image parses did not reach.
    cut: CutCounts,
    /// WP-277: under forced proposals, the overlay verify read (`slip verify
    /// --overlay` regenerates a reader's diagnostics from it), and each
    /// rejected reader's audit record.
    overlay: Option<Digest>,
    audits: BTreeMap<Digest, ReaderAudit>,
}

/// WP-277: what verify said of a rejected reader, kept in the summary (its
/// diagnostics' sidecar is a temporary file): its shard's path in the store,
/// its message (its parse's first error, or its first finding), its errors
/// with a place in the image, its error 0, its findings' units, and how the
/// gate attributed it.
#[derive(Clone, Debug, Default)]
struct ReaderAudit {
    shard: String,
    message: String,
    points: Vec<ErrorPoint>,
    /// Error 0's place (its caret, else its spelling), when it has one.
    first_error: Option<ErrorPoint>,
    /// Error 0 as Kiln records it, placed or not.
    first_record: Option<slip_model::FirstErrorRecord>,
    findings: Vec<(&'static str, Digest)>,
    repair: Option<publication::ReaderRepair>,
}

/// An error point of a reader's parse: its index among the parse's errors,
/// the file's path, the offset (post-image in an overlay file), whether it is
/// where the token is spelled rather than the caret, or a macro expansion
/// site it came through (neither the caret nor the spelling), and its
/// 1-based line and column (bytes) when the file could be read.
#[derive(Clone, Debug)]
struct ErrorPoint {
    index: Option<u32>,
    path: Vec<u8>,
    offset: u64,
    spelling: bool,
    expansion: bool,
    place: Option<(u64, u64)>,
}

/// WP-277: the audit records of `verdict`'s rejected readers, read from the
/// image `overlay` whose post-images are blobs of `store`.
fn reader_audits(
    verdict: &publication::Verdict,
    store: &Store,
    plan: Digest,
    overlay: &Overlay,
) -> BTreeMap<Digest, ReaderAudit> {
    use slip_verify::run::migration::CaretPlace;
    let mut blobs: BTreeMap<Vec<u8>, Option<Vec<u8>>> = BTreeMap::new();
    let mut point = |index, at: &CaretPlace, (spelling, expansion)| {
        let (path, offset, text) = match at {
            CaretPlace::Image(file, offset) => {
                let f = overlay.files.get(*file)?;
                let text = blobs
                    .entry(f.path.clone())
                    .or_insert_with(|| store.read_blob(&f.post.content).ok().flatten());
                (f.path.clone(), *offset, text.clone())
            }
            CaretPlace::Unchanged(path, offset) => {
                let text = blobs
                    .entry(path.clone())
                    .or_insert_with(|| fs::read(std::ffi::OsStr::from_bytes(path)).ok());
                (path.clone(), *offset, text.clone())
            }
        };
        let place = text.as_deref().and_then(|bytes| {
            let before = bytes.get(..usize::try_from(offset).ok()?)?;
            let line = before.split(|b| *b == b'\n').count() as u64;
            let start = before.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
            Some((line, (before.len() - start) as u64 + 1))
        });
        Some(ErrorPoint { index, path, offset, spelling, expansion, place })
    };
    let mut out = BTreeMap::new();
    for (observer, rejection) in &verdict.rejected {
        let mut points = Vec::new();
        for caret in &rejection.points {
            if let Some(at) = &caret.caret {
                points.extend(point(caret.index, at, (false, false)));
            }
            if let Some(at) = caret.spelling.as_ref().filter(|s| Some(*s) != caret.caret.as_ref()) {
                points.extend(point(caret.index, at, (true, false)));
            }
            for at in &caret.expansions {
                if Some(at) != caret.caret.as_ref() && Some(at) != caret.spelling.as_ref() {
                    points.extend(point(caret.index, at, (false, true)));
                }
            }
        }
        let first_error = rejection.first_error().and_then(|first| {
            let (at, spelling) = match (&first.caret, &first.spelling) {
                (Some(at), _) => (at, false),
                (None, Some(at)) => (at, true),
                (None, None) => return None,
            };
            point(first.index, at, (spelling, false))
        });
        let shard = format!("shards/{plan}/verify.{}/{observer}.shard", verdict.verify_round);
        let audit = ReaderAudit {
            shard,
            message: rejection.message.clone(),
            points,
            first_error,
            first_record: rejection.first_record.clone(),
            findings: rejection.findings.iter().map(|(key, kind)| (*kind, *key)).collect(),
            repair: None,
        };
        out.insert(*observer, audit);
    }
    out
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
        // The publication gate verifies every published image (WP-250).
        cover_records: true,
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
            udir_witness: BTreeMap::new(),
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
            for c in &shard.counters {
                if let Some(name) = c.name.strip_prefix("m4.survey.udir_witness.") {
                    *track.udir_witness.entry(name.to_owned()).or_default() += c.value;
                }
            }
        }
        tracks.push(track);
    }

    // Fail closed on owned non-header files read by no unit of the run (from
    // Kiln's per-unit input records), unless explicitly declared `--unobserved`
    // (configurations outside the claim; compile-database units cannot be
    // declared unobserved). `--readonly` does not escape this check: an unread
    // defining file under an owned tree would still go out of sync with moved
    // headers. Unread owned headers are counted and listed in `summary.json`
    // without refusing yet.
    let closure = check_owned_closure(&ownership, &unobserved, store.root(), &plan, &tracks)?;
    if !closure.gaps.is_empty() {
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
        return Ok(status::USAGE);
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
            let mut survey = |round, sites: &Path, readers: &[Observer]| {
                let (shards, peaks) =
                    run_survey_map(&store, &key, readers, round, Some(sites), &a.run, err)?;
                survey_peaks.max = survey_peaks.max.max(peaks.max);
                survey_peaks.sum = survey_peaks.sum.max(peaks.sum);
                Ok::<_, Failure>(shards)
            };
            fact_placement =
                placement_report.prepare(0, &sites, &selected, |round, dir, readers| {
                    survey(round, dir, readers).map(drop)
                })?;
            if fact_placement.uses_assumptions() {
                // Preliminary passes use the reserved discovery lane.
                survey_round = 1 << 61;
                let expected = survey(survey_round, &sites, &selected)?;
                placement_report.validate_plan(&sites, &selected, &fact_placement)?;
                write_store_file_streamed(&store, "placement-hazards.0", |out| {
                    placement_report.write_plan_hazards(&sites, &selected, out)
                })?;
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

    // ----- Phase 2: multi-round fold -> plan -> reduce -> pin loop -----------
    let plan_start = Instant::now();
    let mut plan_peaks = WorkerPeaks::default();
    let mut pins = RunPins::default();
    // WP-404: per pin, the classes of the sites that pinned it in the round it joined
    // (`PinsByClass::key_classes`), for the stayer census.
    let mut pinned_by: BTreeMap<Digest, BTreeSet<String>> = BTreeMap::new();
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
    let mut final_judged = None;
    let mut judge_driver = judge::Driver::default();
    // WP-277: the undo ladder of the forced sites, by site. It only steps
    // down; each round plans with it (`slip_model::force::set_ladder`, and
    // the map workers' `--migrate-force-ladder`).
    let mut ladder = publication::SiteLadder::new();
    // WP-277 (5): the stepped-back sites, each with its refusal's subject.
    let mut back_subjects: BTreeMap<publication::SiteKey, Digest> = BTreeMap::new();
    // WP-277 E1: the judge rounds (gate verdicts) the run has taken.
    let mut e1_judge_rounds = 0u64;
    // WP-277 E1: the last image the gate judged of an accepted set, published
    // as judged when the run then stops on `pin_none` or `stuck` with a set
    // that is not accepted, or when a judged winner is rejected at the cap.
    let mut e1_last_judged: Option<E1Judged> = None;
    let mut e1_winner_capped = false;
    // WP-277: the readers the gate froze while a forced site of their files
    // was still above its own refusal (`Repairs::frozen_forced_left`).
    let mut forced_left: BTreeSet<Digest> = BTreeSet::new();

    let blob_store = StoreFactBlobs(&store);
    let file_source = DiskFileSource;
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
    while round < a.max_rounds + growth_rounds + gate_rounds {
        round += 1;
        let round_start = Instant::now();
        for track in &mut tracks {
            track.rounds.push(UnitRound { round, ..UnitRound::default() });
        }
        if slip_model::force::propose() {
            slip_model::force::set_ladder(force_ladder(&ladder));
        }
        let fold_options = |frozen: &BTreeMap<Digest, FrozenMapFailure>| {
            let mut fold_opts =
                FoldOptions::new(rule.clone(), ownership.clone(), Wraps::Wired, Derived::Unwired);
            fold_opts.unlisted_readonly = a.unlisted_readonly;
            fold_opts.policy = policy.clone();
            fold_opts.pins = pins.adopted.iter().copied().collect();
            fold_opts.frozen.clone_from(frozen);
            fold_opts.directive_fallback = DirectiveFallback {
                sites: fallback
                    .iter()
                    .chain(judge_driver.pair_origins())
                    .cloned()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            };
            fold_opts.bringer_holders =
                BringerHolders { units: bringer_holders.iter().copied().collect() };
            fold_opts
        };
        let mut fold_opts = fold_options(&frozen);
        // WP-277 E1: the stay set by physical closure: no S4 rule (kind 35
        // rows are untied under forcing already); a lookup hold left with
        // no live route is a fold check the judges decide.
        if slip_model::force::e1() {
            fold_opts.rules.retain(|rule| rule.name() != slip_reduce::fold::S4Adl::NAME);
        }

        let fold_out = match fold(survey_shards, &blob_store, &file_source, &mut fold_opts) {
            Ok(fo) => fo,
            Err(e @ slip_reduce::fold::FoldError::UnlistedDeclaringFiles { .. }) => {
                let _ = writeln!(err, "slip: migrate run: {e}");
                return Ok(status::USAGE);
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
                    lookup_retries: 0,
                    pins_total: pins.adopted.len() as u64,
                    frozen_added: 0,
                    frozen_total: frozen.len() as u64,
                    fallback_added: 0,
                    fallback_total: fallback.len() as u64,
                    s8_units: 0,
                    unforced: None,
                    unforced_error: None,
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
                    judge: (a.judge_rounds > 0).then(judge::Counts::default),
                    publication: None,
                    fold_error: Some(reason.clone()),
                    fold_error_detail: Some(e.to_string()),
                    blocked_by_fold: tracks.len() as u64,
                    forced: None,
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

        // WP-277 (c): the forced plan never keeps more than the unforced
        // plan at the same pins. The unforced plan is the fold with forcing
        // off, the same pins, fallback set and holders, and the readers frozen
        // less those the gate froze while a forced site of theirs was left
        // (not the unforced planner's own freeze). A round above it stops the
        // run, named, before it plans.
        let mut unforced_error = None;
        let unforced = if slip_model::force::propose() {
            let own = frozen
                .iter()
                .filter(|(id, _)| !forced_left.contains(*id))
                .map(|(id, f)| (*id, f.clone()))
                .collect();
            let mut opts = fold_options(&own);
            opts.forcing = false;
            match fold(survey_shards, &blob_store, &file_source, &mut opts) {
                Ok(out) => Some(PlanCounts::of(&out)),
                Err(e) => {
                    let _ = writeln!(err, "slip: migrate run: round {round}: unforced fold: {e}");
                    unforced_error = Some(e.to_string());
                    None
                }
            }
        } else {
            None
        };
        let plan_counts = PlanCounts::of(&fold_out);
        if let Some(reason) = unforced.and_then(|u| forced_invariant(plan_counts, u)) {
            let u = unforced.unwrap_or_default();
            let _ = writeln!(
                err,
                "slip: migrate run: round {round}: {reason}: stayers {} s8_units {} (unforced {} {})",
                plan_counts.stayers, plan_counts.s8_units, u.stayers, u.s8_units
            );
            let rs = RoundSummary {
                round,
                stop_reason: reason.to_owned(),
                stay_set_size: fold_out.stay_set.entries.len() as u64,
                pins_total: pins.adopted.len() as u64,
                frozen_total: frozen.len() as u64,
                fallback_total: fallback.len() as u64,
                s8_units: plan_counts.s8_units,
                movers: fold_out
                    .counters
                    .iter()
                    .find(|c| c.name == "m4.fold.movers")
                    .map_or(0, |c| c.value),
                stayers: plan_counts.stayers,
                unforced,
                unforced_error: unforced_error.clone(),
                forced: Some(Forced::default()),
                wall_ns: elapsed_ns(round_start),
                ..RoundSummary::default()
            };
            for t in &mut tracks {
                t.refuse(reason.to_owned());
            }
            write_round_record(a.rounds_dir.as_deref(), &rs)?;
            rounds.push(rs);
            reason.clone_into(&mut final_stop_reason);
            final_edit_set = None;
            final_fold = Some(fold_out);
            break;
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
        let ladder_file = if slip_model::force::propose() {
            let path = sites_dir.join("force-ladder");
            let text = slip_model::force::ladder_text(&force_ladder(&ladder));
            write_file_atomic(&path, text.as_bytes())?;
            Some(path)
        } else {
            None
        };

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
                (judge, census),
                ladder_file.as_deref(),
                &a.run,
                err,
            )
        };
        let planned = (|| {
            let allowed =
                placement_report.prepare(round, &sites_dir, &selected, |probe, dir, readers| {
                    map(probe, dir, (false, false), readers).map(drop)
                })?;
            if placement_report.enabled() {
                fact_placement.write_for_map(&sites_dir)?;
            }
            let summary = map(round, &sites_dir, (a.judge_rounds > 0, census), &selected)?;
            placement_report.validate_plan(&sites_dir, &selected, &allowed)?;
            if placement_report.enabled() {
                write_store_file_streamed(&store, &format!("placement-hazards.{round}"), |out| {
                    placement_report.write_plan_hazards(&sites_dir, &selected, out)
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
        let mut residue_proposals =
            (a.residue_budget != 0 || a.judge_rounds > 0).then(ResidueProposals::default);
        let mut judge_offers = (a.judge_rounds > 0).then(judge_sites::Offers::default);
        let mut chains = census.then(requal_chains::Census::default);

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
                let (sites, kept_past) =
                    crate::worker::decode_site_proposals(&raw).map_err(Failure::Input)?;
                if let (Some(offers), Some(id)) = (&mut judge_offers, shard_id) {
                    let path = sites_dir.join(format!("{}.judge", obs.id));
                    match fs::read(&path) {
                        Ok(raw) => offers.add(&shard, id, &raw).map_err(Failure::Input)?,
                        // This reader remains in the input set but offers no rung.
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => return Err(Failure::Input(format!("{}: {e}", path.display()))),
                    }
                }
                if let Some(chains) = &mut chains {
                    let path = sites_dir.join(format!("{}.chains", obs.id));
                    match fs::read(&path) {
                        Ok(raw) => chains.add(&raw).map_err(Failure::Input)?,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => return Err(Failure::Input(format!("{}: {e}", path.display()))),
                    }
                }
                tally.add(&sites);
                // A bringer holder keeps no name past a bringer; the filter
                // only makes the set's growth plain.
                let keeps: BTreeSet<Digest> =
                    kept_past.into_iter().filter(|u| !bringer_holders.contains(u)).collect();
                if !keeps.is_empty() {
                    brought.insert(obs.id, keeps);
                }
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
        }
        let _ = fs::remove_dir_all(&sites_dir);

        let failed: BTreeSet<_> = tracks
            .iter()
            .filter(|track| track.final_map_failure().is_some())
            .map(|track| track.observer)
            .collect();
        let newly_failed = failed.iter().any(|id| !frozen.contains_key(id));
        let round_shards = StoreShards::new(&store, plan_id, &plan, round, &sel_indices);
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

        // Reduce round shards into an EditSet via product reduce_round. A
        // reader the publication gate froze is read as a failed map: it
        // claims nothing (WP-250).
        let withheld: BTreeSet<Digest> = frozen
            .iter()
            .filter(|(_, f)| publication::withholds(&f.cause))
            .map(|(id, _)| *id)
            .collect();
        let threads = a.run.jobs.unwrap_or(1).max(1);
        let (mut edit_set_id, mut edit_set, _) = reduce_round_with_residue(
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
        .map_err(crate::transform::failure)?;

        let mut judge_counts = judge::Counts::default();
        let mut judged_gate: Option<(GateRecord, publication::Repairs)> = None;
        // WP-277: the round's forced sites as verify read them (J4), and the
        // readers its gate refuted as a unit (J2).
        let mut forced_verdicts = None;
        let mut forced_units = Vec::new();
        let mut forced_repairs = ForcedRepairs::default();
        // WP-277: the set whose image the round's verdicts and repairs read
        // (the judge's winner when the gate repairs its image), for the
        // census of its forced sites: no forced site ends with no outcome.
        let mut census_set: Option<EditSet> = None;
        // E1: whether an image was judged this round, and its findings.
        let mut e1_verdict: Option<E1Verdict> = None;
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
                store: &store,
                plan: &plan,
                plan_id,
                selected: &selected,
                selection: &sel_indices,
                withheld: &withheld,
                request: (transform_id, &transform),
                round,
                args: a,
                ordinary: &edit_set,
                directive_fallback: &fallback,
                tracks: &tracks,
                retained: &retained,
                heads: &heads,
            };
            let (mut winner, metrics) = basis.run(
                &offers,
                &observed,
                &proposals.dropped,
                || build_declared(&rule, &ownership, &fold_out, &store, &strict_surveys),
                &mut judge_driver,
                err,
            )?;
            judge_counts = metrics;
            let rejected = winner.as_mut().and_then(|w| w.rejected.take());
            if let (Some(winner), Some((image, verdict))) = (&winner, rejected) {
                let overlay = std::sync::Arc::clone(&image.1);
                if slip_model::force::e1() && winner.set.state == SetState::Accepted {
                    e1_last_judged = Some((winner.set_id, winner.set.clone(), image, round));
                }
                // WP-250: the judged image has a reader rejected outright. It
                // is repaired as a stop's image would be, and its sites wait
                // for the next judge pass rather than being pinned.
                let last_round = round == a.max_rounds + growth_rounds + gate_rounds;
                let inputs = inputs_of(&tracks);
                let repairs = publication::repairs(
                    &winner.set,
                    &overlay,
                    &verdict,
                    (&pins.adopted, &fold_out.stay_set),
                    &frozen,
                    (&mains_of(&tracks), &brought),
                    (round, last_round),
                    publication::Forcing {
                        on: slip_model::force::propose(),
                        fold: &fold_out.forced,
                        ladder: &ladder,
                        inputs: &inputs,
                        back: &back_subjects,
                        e1: slip_model::force::e1(),
                    },
                );
                if slip_model::force::propose() {
                    forced_verdicts =
                        Some(publication::forced_reading(&winner.set, &overlay, &verdict));
                    census_set = Some(winner.set.clone());
                }
                e1_verdict = Some(e1_verdict_of(&verdict, &tracks));
                let record = gate_record(&verdict, &mut tracks, (&store, plan_id, &overlay));
                if !repairs.is_empty() {
                    judge_counts.deferred.extend(winner.sites.iter().cloned());
                }
                judged_gate = Some((record, repairs));
            } else if let Some(winner) = winner {
                if slip_model::force::propose()
                    && let (Some(verdict), Some((_, overlay, _))) =
                        (&winner.verdict, &winner.final_image)
                {
                    forced_verdicts =
                        Some(publication::forced_reading(&winner.set, overlay, verdict));
                    e1_verdict = Some(e1_verdict_of(verdict, &tracks));
                }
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
        // WP-277 E1: the unit refusal pins, by class.
        let e1_unit_pins = if slip_model::force::e1() {
            e1_unit_pins(&refusal_pins, &by_class)
        } else {
            BTreeMap::new()
        };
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
        let step = next_step(
            &refusal_pins,
            &pins.adopted,
            newly_failed,
            counts.requalify_refusals.contains_key("rq_unemitted"),
            round == a.max_rounds + growth_rounds + gate_rounds,
            a.max_pins,
        );
        // WP-277: under forced proposals `SLIP_FORCE_REPIN_ROUNDS` bounds the
        // re-plans after the first round; a capped run publishes its image.
        let step = match step {
            Step::Continue(_) if force_cap_reached(round) => Step::Stop("forced_cap"),
            step => step,
        };
        let mut stop_reason = match step {
            Step::Stop("pin_none")
                if a.residue_budget != 0
                    && deferred.is_empty()
                    && let Some(proposals) = &residue_proposals =>
            {
                let readers = residue_readers(&edit_set, &tracks);
                let (id, candidate, _) = reduce_round_with_residue(
                    &store,
                    plan_id,
                    &plan,
                    round,
                    &sel_indices,
                    (transform_id, &transform),
                    threads,
                    Some(&ResidueOptions {
                        budget: a.residue_budget,
                        readers: &readers,
                        expected: &proposals.expected,
                        dropped: &proposals.dropped,
                    }),
                    Some(&withheld),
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
        // WP-277 (5): under forced proposals a stop for want of a pin steps
        // its pin-none sites back: they keep their bytes and the run plans
        // again, so the rest of the set publishes and is judged. The run
        // stops `pin_none` only when no such site is left to step back.
        let mut stepped_back = Vec::new();
        // E1: a round that re-plans for a unit refusal's pins steps its
        // other refusals back with it.
        let e1_continue = slip_model::force::e1() && stop_reason == "continue";
        if (stop_reason == "pin_none" || e1_continue) && slip_model::force::propose() {
            stepped_back = step_back(&mut ladder, &edit_set, &refusal_pins.pin_none_sites);
            for (key, _, subject) in &stepped_back {
                if let Some(subject) = subject {
                    back_subjects.insert(key.clone(), *subject);
                }
            }
            if !stepped_back.is_empty() && !e1_continue {
                gate_rounds += 1;
                "continue".clone_into(&mut stop_reason);
            }
        }
        // WP-250: a stop that would publish verifies its image first. A
        // rejected reader is not converged: pin the edits that broke it, or
        // freeze it, and plan again. A judged image was verified already.
        let blocked = (pair_blocked || stringized_blocked) && stop_reason != "continue";
        let mut gate = None;
        // A rejected image to repair: the judge's (which never stops the
        // run), or the stop's (which stops it when nothing can be repaired).
        let mut pending = judged_gate.map(|(record, repairs)| (record, repairs, false));
        if pending.is_none()
            && stop_reason != "continue"
            && !blocked
            && edit_set.state == SetState::Accepted
            && final_judged.is_none()
        {
            let basis = judge::Basis {
                store: &store,
                plan: &plan,
                plan_id,
                selected: &selected,
                selection: &sel_indices,
                withheld: &withheld,
                request: (transform_id, &transform),
                round,
                args: a,
                ordinary: &edit_set,
                directive_fallback: &fallback,
                tracks: &tracks,
                retained: &retained,
                heads: &heads,
            };
            let checked = basis.publication(
                edit_set_id,
                &edit_set,
                || build_declared(&rule, &ownership, &fold_out, &store, &strict_surveys),
                &mut judge_driver,
                err,
            )?;
            let verdict = &checked.verdict;
            let decision = publication::decide(
                &verdict.no_pre_image,
                &withheld,
                verdict.checked.then_some(verdict),
            );
            if slip_model::force::propose() {
                forced_verdicts =
                    Some(publication::forced_reading(&edit_set, &checked.image.1, verdict));
            }
            if verdict.checked {
                e1_verdict = Some(e1_verdict_of(verdict, &tracks));
            }
            if decision == publication::Decision::Publish {
                gate = Some(gate_record(verdict, &mut tracks, (&store, plan_id, &checked.image.1)));
                final_judged = Some(checked.image);
            } else {
                // A rejected reader, or one with no pre-image to read it by:
                // nothing publishes unchecked.
                if slip_model::force::e1() && verdict.checked {
                    e1_last_judged =
                        Some((edit_set_id, edit_set.clone(), checked.image.clone(), round));
                }
                let last_round = round == a.max_rounds + growth_rounds + gate_rounds;
                let inputs = inputs_of(&tracks);
                let repairs = publication::repairs(
                    &edit_set,
                    &checked.image.1,
                    verdict,
                    (&pins.adopted, &fold_out.stay_set),
                    &frozen,
                    (&mains_of(&tracks), &brought),
                    (round, last_round),
                    publication::Forcing {
                        on: slip_model::force::propose(),
                        fold: &fold_out.forced,
                        ladder: &ladder,
                        inputs: &inputs,
                        back: &back_subjects,
                        e1: slip_model::force::e1(),
                    },
                );
                let record = gate_record(verdict, &mut tracks, (&store, plan_id, &checked.image.1));
                pending = Some((record, repairs, true));
            }
        }
        // WP-277: under forced proposals the gate's repairs are bounded
        // (`SLIP_FORCE_REPIN_ROUNDS`), and a rejected image the gate cannot
        // or may not repair is published as judged, for the corpus judges.
        let e1 = slip_model::force::e1();
        if e1 && e1_verdict.is_some() {
            e1_judge_rounds += 1;
        }
        // E1: at most `e1_judge_rounds` (3) judge rounds; the last one's
        // image publishes as judged.
        let repin_spent = force_cap_reached(round)
            || (e1 && e1_judge_rounds >= slip_model::force::e1_judge_rounds());
        if let Some((mut record, repairs, stops)) = pending {
            // WP-277: the gate's outcome for each forced site of a rejected
            // reader's files, whether or not its repairs are taken.
            for (site, outcome) in &repairs.sites {
                blame::note(&mut forced_repairs.sites, site.clone(), outcome.clone());
            }
            for (i, outcome) in &repairs.fold_sites {
                blame::note(&mut forced_repairs.fold_sites, *i, outcome.clone());
            }
            let applied = !(repairs.is_empty() || repin_spent);
            for (site, refutation) in &repairs.rung0 {
                forced_repairs.rung0.insert(site.clone(), (refutation.clone(), applied));
            }
            if repairs.is_empty() || repin_spent {
                if stops && slip_model::force::propose() {
                    "forced_unverified".clone_into(&mut stop_reason);
                } else if stops {
                    "verify_rejected".clone_into(&mut stop_reason);
                } else if e1
                    && repin_spent
                    && e1_last_judged.as_ref().is_some_and(|kept| kept.3 == round)
                {
                    // E1: a judged winner rejected at the cap publishes as
                    // judged, as the gate's image would.
                    e1_winner_capped = true;
                    "forced_unverified".clone_into(&mut stop_reason);
                }
            } else {
                let mains = mains_of(&tracks);
                forced_units.extend(repairs.forced_units.iter().map(|(observer, edits)| {
                    (*observer, mains.get(observer).cloned().unwrap_or_default(), *edits)
                }));
                forced_repairs.unattributed.extend(
                    repairs.unattributed.iter().map(|observer| {
                        (*observer, mains.get(observer).cloned().unwrap_or_default())
                    }),
                );
                // WP-277: the undo ladder steps down, and the readers' records.
                for (site, rung) in &repairs.steps {
                    let slot = ladder.entry(site.clone()).or_insert(*rung);
                    *slot = (*slot).max(*rung);
                }
                forced_repairs.steps.extend(repairs.steps.iter().map(|(k, r)| (k.clone(), *r)));
                forced_repairs.step3.extend(repairs.step3.iter().cloned());
                for (observer, reader) in &repairs.readers {
                    let main = mains.get(observer).cloned().unwrap_or_default();
                    if let Some(reason) = reader.frozen {
                        forced_repairs.frozen.push((*observer, main, reason.to_owned()));
                    }
                    forced_repairs.readers_first_error +=
                        u64::from(reader.blamed_from == "first_error");
                    forced_repairs.readers_spelling +=
                        u64::from(reader.blamed_from == publication::SPELLING);
                    forced_repairs.readers_unplaced += u64::from(reader.unattributed.is_some());
                    if let Some(audit) = record.audits.get_mut(observer) {
                        audit.repair = Some(reader.clone());
                    }
                }
                for key in &repairs.pins {
                    let cause = repairs.causes.get(key).map_or(publication::FROZEN_CAUSE, |c| c);
                    *forced_repairs.pins_by_cause.entry(cause.to_owned()).or_insert(0) += 1;
                }
                record.pins_added = repairs.pins.len() as u64;
                record.frozen_added = repairs.frozen.len() as u64;
                record.holders_added = repairs.holders.len() as u64;
                pins_added += record.pins_added;
                frozen_added += record.frozen_added;
                for key in &repairs.pins {
                    if !pins.adopted.contains(key) {
                        adopted_now.push((*key, PinSource::VerifyGate));
                    }
                    // WP-277: a pin a forced refutation attributed to a site
                    // records its cause.
                    let cause = repairs.causes.get(key).map_or(publication::FROZEN_CAUSE, |c| c);
                    pinned_by.entry(*key).or_insert_with(|| BTreeSet::from([cause.to_owned()]));
                }
                forced_repairs.frozen_forced_left = repairs.frozen_forced_left.len() as u64;
                forced_left.extend(repairs.frozen_forced_left.iter().copied());
                pins.adopted.extend(repairs.pins);
                frozen.extend(repairs.frozen);
                bringer_holders.extend(repairs.holders);
                gate_rounds += 1;
                "continue".clone_into(&mut stop_reason);
            }
            gate = Some(record);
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
            unforced,
            unforced_error,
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
            judge: (a.judge_rounds > 0).then_some(judge_counts),
            publication: gate,
            fold_error: None,
            fold_error_detail: None,
            blocked_by_fold: 0,
            forced: slip_model::force::propose().then(|| {
                forced_census(census_set.as_ref().unwrap_or(&edit_set))
                    .with(forced_verdicts, forced_units)
                    .with_fold(&fold_out.forced)
                    .with_refusals(&edit_set)
                    .with_repairs(forced_repairs)
                    .with_stepped_back(stepped_back.into_iter().map(|(k, c, _)| (k, c)).collect())
                    .with_e1(
                        slip_model::force::e1().then(|| E1Round {
                            judge_round: e1_verdict.is_some().then_some(e1_judge_rounds),
                            movers: fold_count("m4.fold.movers"),
                            stayers: fold_count("m4.fold.stayers"),
                            decls: [
                                fold_count("m4.fold.written_decls_moved"),
                                fold_count("m4.fold.written_decls_stayed"),
                                fold_count("m4.fold.written_decls_split"),
                            ],
                            unit_pins: e1_unit_pins,
                            findings: e1_verdict.as_ref().map(|v| v.0.clone()).unwrap_or_default(),
                            rejected_files: e1_verdict.map(|v| v.1).unwrap_or_default(),
                            ..E1Round::default()
                        }),
                        census_set.as_ref().unwrap_or(&edit_set),
                    )
            }),
            wall_ns: elapsed_ns(round_start),
            peaks: round_peaks,
        };
        write_round_record(a.rounds_dir.as_deref(), &rs)?;
        rounds.push(rs);
        // WP-277: only the first and the last round keep their forced sites.
        if let [_, .., before, _] = rounds.as_mut_slice()
            && let Some(forced) = &mut before.forced
        {
            forced.forget_sites();
        }

        // Re-fold guard pins before applying the image. On a pin or round
        // limit, report the stop with an empty image.
        final_edit_set = if blocked || stop_reason == "verify_rejected" {
            let cause = if stop_reason == "verify_rejected" {
                publication::FROZEN_CAUSE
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

    // WP-277 E1: a run that stops on `pin_none` or `stuck` with a set that is
    // not accepted publishes the last image the gate judged, as judged.
    let e1_replaces = if e1_winner_capped {
        Some("judge_cap".to_owned())
    } else {
        Some(final_stop_reason.clone())
            .filter(|stop| matches!(stop.as_str(), "pin_none" | "stuck"))
            .filter(|_| {
                final_edit_set.as_ref().is_some_and(|(_, set)| set.state != SetState::Accepted)
            })
    };
    if slip_model::force::e1()
        && let Some(stop) = e1_replaces
        && let Some((set_id, set, image, judged_round)) = e1_last_judged.take()
    {
        store
            .publish_object(Object::EditSet, &set.to_bytes())
            .map_err(|e| commands::store_failure(store.root(), &e))?;
        final_edit_set = Some((set_id, set));
        final_judged = Some(image);
        "forced_unverified".clone_into(&mut final_stop_reason);
        if let Some(e1) = rounds.last_mut().and_then(|rs| rs.forced.as_mut()?.e1.as_mut()) {
            e1.published_last_judged = Some((stop, judged_round));
        }
    }

    let plan_metrics = PhaseMetrics { wall_ns: elapsed_ns(plan_start), peaks: plan_peaks };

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
                    build_declared(&rule, &ownership, fold, &store, &strict_surveys)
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
            &closure,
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
    Ok(if final_stop_reason == "fold_error" || final_stop_reason == FORCED_ABOVE_UNFORCED {
        status::FINDINGS
    } else {
        status::OK
    })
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

/// WP-277: a plan's stayers (`m4.fold.stayers`) and S8-only units
/// (`FrozenExplain::s8_units`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PlanCounts {
    stayers: u64,
    s8_units: u64,
}

impl PlanCounts {
    fn of(fold: &FoldOutput) -> Self {
        let stayers = fold.counters.iter().find(|c| c.name == "m4.fold.stayers");
        PlanCounts {
            stayers: stayers.map_or(0, |c| c.value),
            s8_units: fold.frozen_explain.s8_units,
        }
    }
}

/// WP-277 (c): the stop reason of a forced run whose plan keeps more than
/// the unforced plan at the same pins.
const FORCED_ABOVE_UNFORCED: &str = "forced_above_unforced";

/// WP-277 (c): the invariant a forced run checks each round: its stayers and
/// its S8 units are never above the unforced plan's at the same pins. The
/// stop reason when either is.
fn forced_invariant(forced: PlanCounts, unforced: PlanCounts) -> Option<&'static str> {
    (forced.stayers > unforced.stayers || forced.s8_units > unforced.s8_units)
        .then_some(FORCED_ABOVE_UNFORCED)
}

/// WP-277: whether round `round` (from 1) is the last a forced run may plan:
/// `SLIP_FORCE_REPIN_ROUNDS` re-plans after the first are spent.
fn force_cap_reached(round: u64) -> bool {
    slip_model::force::repin_rounds().is_some_and(|cap| round > cap)
}

/// Each observer's main file.
/// WP-277: the files each reader read (its inputs), for the gate.
fn inputs_of(tracks: &[UnitTrack]) -> BTreeMap<Digest, &BTreeSet<Vec<u8>>> {
    tracks.iter().map(|t| (t.observer, &t.inputs)).collect()
}

/// WP-277: what the cut post-image parses of one verify run hid (a parse cut
/// short by a fatal error or by the error limit, `slip_model::Completeness`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CutCounts {
    /// Judged sites left blinded with a reader whose parse was cut (always 0
    /// for a publication gate, which judges no site).
    blinded_by_cut: u64,
    /// Files a cut reader's pre-image read (its map shards' inputs) that its
    /// cut post-image parse did not read, over the cut readers.
    unread_files: u64,
    /// The cut readers with at least one such file.
    units_with_unread_files: u64,
}

impl CutCounts {
    fn add(&mut self, other: Self) {
        self.blinded_by_cut += other.blinded_by_cut;
        self.unread_files += other.unread_files;
        self.units_with_unread_files += other.units_with_unread_files;
    }
}

/// WP-277: for each cut reader of `cut` (its post-image parse's inputs, by
/// reader), the files its pre-image read (`UnitTrack::inputs`) that the cut
/// parse did not reach. A reader with no track counts nothing.
fn cut_unread(tracks: &[UnitTrack], cut: &BTreeMap<Digest, BTreeSet<Vec<u8>>>) -> CutCounts {
    let mut out = CutCounts::default();
    for track in tracks {
        let Some(read) = cut.get(&track.observer) else { continue };
        let unread = track.inputs.difference(read).count() as u64;
        out.unread_files += unread;
        out.units_with_unread_files += u64::from(unread != 0);
    }
    out
}

/// WP-277 (5): steps each of `sites` (pin-none refusal sites of `set`) back
/// on `ladder` ([`slip_model::force::Rung::Back`]) unless it is there
/// already: a range by its file's path and pre-image range, an insertion by
/// its point. Returns the sites it stepped, each with its refusal's class
/// (a site refusal's reason, else its cause) and subject.
fn step_back(
    ladder: &mut publication::SiteLadder,
    set: &EditSet,
    sites: &[PinSite],
) -> Vec<(publication::SiteKey, String, Option<Digest>)> {
    use slip_model::force::Rung;
    let class = |cause: Cause, reason: slip_model::edits::Reason| {
        if cause == Cause::SiteRefused { reason.name() } else { cause.name() }.to_owned()
    };
    let path = |file: u64| usize::try_from(file).ok().and_then(|f| set.files.get(f));
    let mut out = Vec::new();
    for site in sites {
        let found = match site {
            PinSite::Range(at) => set
                .refusals
                .iter()
                .find(|r| r.file == Some(at.file) && (r.lo, r.hi) == (at.lo, at.hi))
                .map(|r| (at.file, at.lo, at.hi, class(r.cause, r.reason), r.subject)),
            PinSite::Insert(at) => set
                .insertions
                .refusals
                .iter()
                .find(|r| (r.file, r.at, r.side, r.rank) == (at.file, at.at, at.side, at.rank))
                .map(|r| (at.file, at.at, at.at, class(r.cause, r.reason), r.subject)),
        };
        let Some((file, lo, hi, class, subject)) = found else { continue };
        let Some(f) = path(file) else { continue };
        let key = (f.path.clone(), lo, hi);
        let rung = ladder.entry(key.clone()).or_insert(Rung::Forced);
        if *rung < Rung::Back {
            *rung = Rung::Back;
            out.push((key, class, subject));
        }
    }
    out
}

/// WP-277: the run's undo ladder in `slip_model::force`'s form.
fn force_ladder(ladder: &publication::SiteLadder) -> slip_model::force::Ladder {
    let mut out = slip_model::force::Ladder::new();
    for ((path, lo, hi), rung) in ladder {
        out.entry(path.clone()).or_default().insert((*lo, *hi), *rung);
    }
    out
}

fn mains_of(tracks: &[UnitTrack]) -> BTreeMap<Digest, Vec<u8>> {
    tracks.iter().map(|t| (t.observer, t.main_path.clone())).collect()
}

/// The round's gate record of `verdict` (WP-250). Its rejected readers are
/// refused under [`publication::FROZEN_CAUSE`].
/// The gate's record of `verdict`; under forced proposals with its readers'
/// audit records, read from `image` (the store, the plan and the overlay).
fn gate_record(
    verdict: &publication::Verdict,
    tracks: &mut [UnitTrack],
    image: (&Store, Digest, &Overlay),
) -> GateRecord {
    let forcing = slip_model::force::propose();
    let mut record = GateRecord {
        checked: verdict.checked,
        verify_round: verdict.verify_round,
        unverified: verdict.unverified,
        nomination_only: verdict.nomination_only.len() as u64,
        parses: verdict.parses,
        completeness: verdict.completeness,
        cut: cut_unread(tracks, &verdict.cut_inputs),
        overlay: verdict.overlay.filter(|_| forcing),
        audits: if forcing {
            reader_audits(verdict, image.0, image.1, image.2)
        } else {
            BTreeMap::new()
        },
        ..GateRecord::default()
    };
    for observer in verdict.rejected.keys() {
        if let Some(track) = tracks.iter_mut().find(|t| t.observer == *observer) {
            record.rejected.insert(*observer, track.main_path.clone());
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

#[derive(Default)]
struct RunPins {
    adopted: BTreeSet<Digest>,
    retried_openings: BTreeSet<Digest>,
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
    gaps: BTreeSet<PathBuf>,
    unobserved_files: BTreeSet<PathBuf>,
    unread_owned_headers: BTreeSet<PathBuf>,
}

fn collect_owned_closure(
    path: &Path,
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
    if !is_db_unit && unobserved.iter().any(|prefix| path_covered_by(canon_bytes, prefix)) {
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
            unobserved,
            store_bytes,
            &read_files,
            &db_mains,
            &mut sets,
        )?;
    }
    Ok(ClosureCheck {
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
fn pins_explain_text(edit_set: &EditSet, p: &PinsByClass) -> String {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
fn adopted_lines(edit_set: &EditSet, p: &PinsByClass, adopted: &[(Digest, PinSource)]) -> String {
    use std::fmt::Write as _;
    let mut rows: Vec<(Digest, PinSource)> = adopted.to_vec();
    rows.sort_by_key(|(k, s)| (*k, *s as u8));
    rows.dedup();
    let mut out = String::new();
    for (key, source) in rows {
        let (class, source_name) = match source {
            PinSource::Site => ("", "site"),
            PinSource::Stringized => ("stringized_argument_mismatch", "stringized"),
            PinSource::JudgePair => ("directive_visibility_unknown", "judge_pair"),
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
    (collect_judge, census): (bool, bool),
    ladder: Option<&Path>,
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
    if census {
        worker.args.push("--migrate-census".into());
    }
    if let Some(ladder) = ladder {
        worker.args.push("--migrate-force-ladder".into());
        worker.args.push(ladder.as_os_str().to_owned());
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
    if rs.physical_friend_links > 0 {
        fields.push(("physical_friend_links", json_u64(rs.physical_friend_links)));
    }
    if let Some(judge) = &rs.judge {
        fields.extend(judge_fields(judge));
    }
    if let Some(gate) = &rs.publication {
        fields.push(("publication", publication_json(gate)));
    }
    if let Some(forced) = &rs.forced {
        fields.push(("forced", forced_json(forced)));
    }
    if let Some(unforced) = rs.unforced {
        fields.push(("unforced_plan", plan_counts_json(unforced)));
    }
    if let Some(e) = &rs.unforced_error {
        fields.push(("unforced_fold_error", Value::Str(e.clone())));
    }
    json_obj(fields)
}

/// WP-277 (c): the unforced plan's counts, as the summary prints them.
fn plan_counts_json(counts: PlanCounts) -> Value {
    json_obj(vec![("stayers", json_u64(counts.stayers)), ("s8_units", json_u64(counts.s8_units))])
}

fn publication_json(gate: &GateRecord) -> Value {
    let readers = |rows: &BTreeMap<Digest, Vec<u8>>| {
        let rows = rows.iter().map(|(observer, main)| {
            let mut fields = vec![
                ("observer", Value::Str(observer.to_string())),
                ("main", Value::Str(String::from_utf8_lossy(main).into_owned())),
            ];
            if let Some(audit) = gate.audits.get(observer) {
                fields.extend(audit_fields(audit));
            }
            json_obj(fields)
        });
        Value::Array(rows.collect())
    };
    let mut fields = vec![
        ("checked", Value::Bool(gate.checked)),
        ("verify_round", json_u64(gate.verify_round)),
        ("rejected", readers(&gate.rejected)),
        ("no_pre_image", readers(&gate.no_pre_image)),
        ("nomination_only", json_u64(gate.nomination_only)),
        ("unverified", json_u64(gate.unverified)),
        ("pins_added", json_u64(gate.pins_added)),
        ("frozen_added", json_u64(gate.frozen_added)),
        ("holders_added", json_u64(gate.holders_added)),
    ];
    if slip_model::force::propose() {
        fields.push(("verify_parses", json_u64(gate.parses.0)));
        fields.push(("verify_reparsed", json_u64(gate.parses.1)));
        fields.push(("post_image_parses", completeness_json(gate.completeness)));
        fields.extend(cut_unread_fields(gate.cut));
        let overlay = gate.overlay.map_or(Value::Null, |id| Value::Str(id.to_string()));
        fields.push(("overlay", overlay));
    }
    json_obj(fields)
}

/// WP-277: a rejected reader's audit record (`ReaderAudit`) as fields of its
/// publication row: `first_error` is error 0: its place in the image when it
/// has one (`at`), Kiln's record of it as fields whether placed or not
/// (`diag_id`, `caret` with its file, line and column, `physical` and
/// `spelling` with a file and an offset; null when not known), and the
/// reader's message as text only; `blamed_from` what attributed it.
fn audit_fields(audit: &ReaderAudit) -> Vec<(&'static str, Value)> {
    let point_json = |point: &ErrorPoint| {
        let (line, column) =
            point.place.map_or((Value::Null, Value::Null), |(l, c)| (json_u64(l), json_u64(c)));
        json_obj(vec![
            ("index", point.index.map_or(Value::Null, |i| json_u64(u64::from(i)))),
            ("path", Value::Str(String::from_utf8_lossy(&point.path).into_owned())),
            ("offset", json_u64(point.offset)),
            ("line", line),
            ("column", column),
            ("spelling", Value::Bool(point.spelling)),
            ("expansion", Value::Bool(point.expansion)),
        ])
    };
    let findings = audit.findings.iter().map(|(kind, key)| {
        json_obj(vec![
            ("kind", Value::Str((*kind).to_owned())),
            ("key", Value::Str(key.to_string())),
        ])
    });
    let record = audit.first_record.as_ref();
    let offset_json = |at: Option<&slip_model::SourceOffset>| {
        at.map_or(Value::Null, |at| {
            json_obj(vec![
                ("file", Value::Str(at.file.clone())),
                ("offset", json_u64(u64::from(at.offset))),
            ])
        })
    };
    let caret = record.and_then(|r| r.caret.as_ref()).map_or(Value::Null, |at| {
        json_obj(vec![
            ("file", Value::Str(at.file.clone())),
            ("line", json_u64(u64::from(at.line))),
            ("col", json_u64(u64::from(at.col))),
        ])
    });
    let diag_id = record.and_then(|r| r.diag_id.clone()).map_or(Value::Null, Value::Str);
    let first_error = json_obj(vec![
        ("placed", Value::Bool(audit.first_error.is_some())),
        ("at", audit.first_error.as_ref().map_or(Value::Null, point_json)),
        ("diag_id", diag_id),
        ("caret", caret),
        ("physical", offset_json(record.and_then(|r| r.physical.as_ref()))),
        ("spelling", offset_json(record.and_then(|r| r.spelling.as_ref()))),
        ("message", Value::Str(audit.message.clone())),
    ]);
    let repair = audit.repair.as_ref();
    let text = |s: Option<&str>| s.map_or(Value::Null, |s| Value::Str(s.to_owned()));
    vec![
        ("shard", Value::Str(audit.shard.clone())),
        ("message", Value::Str(audit.message.clone())),
        ("error_points", Value::Array(audit.points.iter().map(point_json).collect())),
        ("findings", Value::Array(findings.collect())),
        ("first_error", first_error),
        ("blamed_from", text(repair.map(|r| r.blamed_from))),
        ("unattributed", text(repair.and_then(|r| r.unattributed))),
        ("frozen", text(repair.and_then(|r| r.frozen))),
    ]
}

fn judge_fields(judge: &judge::Counts) -> [(&'static str, Value); 14] {
    let observers = |ids: &BTreeSet<Digest>| {
        Value::Array(ids.iter().map(|id| Value::Str(id.to_string())).collect())
    };
    let passes = judge.passes.iter().map(|pass| {
        let mut fields = vec![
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
        ];
        if slip_model::force::propose() {
            fields.push(("judge_parses", json_u64(pass.parses.0)));
            fields.push(("judge_reparsed", json_u64(pass.parses.1)));
            fields.push(("post_image_parses", completeness_json(pass.completeness)));
            fields.push(("m4.rq.judge.blinded_by_cut", json_u64(pass.cut.blinded_by_cut)));
            fields.extend(cut_unread_fields(pass.cut));
        }
        json_obj(fields)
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

#[allow(clippy::too_many_arguments)]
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
    ];
    if !residue.is_empty() {
        fields.push(("residue", Value::Array(residue.iter().map(residue_json).collect())));
    }
    if slip_model::force::propose() {
        fields.push(("forced", forced_summary_json(rounds, placement, final_fold, pinned_by)));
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
        fields.extend(judge_fields(&total));
    }
    json_obj(fields)
}

/// WP-277: the summary's `forced` object. `rounds`: each round's forced
/// sites by class; `final`: the last round's; `placement`: the cuts and cut
/// groups the database's closing rules refused, which the plan was allowed to
/// write; `no_candidate`: the last round's refused sites by class (sites the
/// planner had nothing to write for) beside the stayers its pins keep.
#[allow(clippy::too_many_lines, reason = "one field of the summary after another")]
fn forced_summary_json(
    rounds: &[RoundSummary],
    placement: &placement::Report,
    final_fold: Option<&FoldOutput>,
    pinned_by: &BTreeMap<Digest, BTreeSet<String>>,
) -> Value {
    let per_round = rounds
        .iter()
        .map(|rs| {
            json_obj(vec![
                ("round", json_u64(rs.round)),
                ("stop_reason", Value::Str(rs.stop_reason.clone())),
                ("forced", rs.forced.as_ref().map_or(Value::Null, |f| map_to_json(&f.by_class))),
                ("forced_total", json_u64(rs.forced.as_ref().map_or(0, |f| f.total))),
                ("fold", rs.forced.as_ref().map_or(Value::Null, |f| map_to_json(&f.fold))),
                (
                    "refutation_pins",
                    rs.forced
                        .as_ref()
                        .map_or(Value::Null, |f| map_to_json(&f.repairs.pins_by_cause)),
                ),
                (
                    "unattributed",
                    json_u64(rs.forced.as_ref().map_or(0, |f| f.repairs.unattributed.len() as u64)),
                ),
                (
                    "shadow_declined_names",
                    json_u64(rs.forced.as_ref().map_or(0, |f| f.shadow_declined_names)),
                ),
                (
                    "shadow_declined_on_forced_using",
                    json_u64(rs.forced.as_ref().map_or(0, |f| f.shadow_on_forced_using)),
                ),
                ("verdicts", rs.forced.as_ref().map_or(Value::Null, forced_verdicts_json)),
                ("site_outcomes", rs.forced.as_ref().map_or(Value::Null, site_outcomes_json)),
                ("ladder", rs.forced.as_ref().map_or(Value::Null, |f| ladder_json(f.ladder))),
                (
                    "frozen_readers",
                    rs.forced
                        .as_ref()
                        .map_or(Value::Null, |f| frozen_readers_json(&f.repairs.frozen)),
                ),
                (
                    "frozen_with_forced_left",
                    json_u64(rs.forced.as_ref().map_or(0, |f| f.repairs.frozen_forced_left)),
                ),
                (
                    "refusals_by_rung",
                    rs.forced.as_ref().map_or(Value::Null, |f| map_to_json(&f.refusals_by_rung)),
                ),
                ("unforced_plan", rs.unforced.map_or(Value::Null, plan_counts_json)),
                ("e1", rs.forced.as_ref().map_or(Value::Null, e1_round_json)),
                ("s8_units", json_u64(rs.s8_units)),
                (
                    "readers_blamed_from_first_error",
                    json_u64(rs.forced.as_ref().map_or(0, |f| f.repairs.readers_first_error)),
                ),
                (
                    "readers_blamed_from_spelling",
                    json_u64(rs.forced.as_ref().map_or(0, |f| f.repairs.readers_spelling)),
                ),
                (
                    "readers_first_error_unplaced",
                    json_u64(rs.forced.as_ref().map_or(0, |f| f.repairs.readers_unplaced)),
                ),
                (
                    "no_verdict_reasons",
                    rs.forced.as_ref().map_or(Value::Null, |f| map_to_json(&f.no_verdict_reasons)),
                ),
                ("unforced_fold_error", opt_str(rs.unforced_error.as_deref())),
                (
                    "refuted_units",
                    json_u64(rs.forced.as_ref().map_or(0, |f| f.refuted_units.len() as u64)),
                ),
                ("no_candidate_sites", map_to_json(&rs.sites_by_reason)),
                ("pins_added", json_u64(rs.pins_added)),
                ("stayers", json_u64(rs.stayers)),
                ("movers", json_u64(rs.movers)),
                ("publication_pins", json_u64(rs.publication.as_ref().map_or(0, |g| g.pins_added))),
                ("post_image_parses", completeness_json(round_completeness(rs))),
                ("judge_blinded", json_u64(rs.judge.as_ref().map_or(0, |j| j.blinded))),
                ("judge_blinded_by_cut", json_u64(round_cut(rs).blinded_by_cut)),
                (
                    "judge_blinded_other",
                    json_u64(
                        rs.judge.as_ref().map_or(0, |j| j.blinded.saturating_sub(j.blinded_by_cut)),
                    ),
                ),
                (
                    "judge_unattributed",
                    json_u64(rs.judge.as_ref().map_or(0, |j| j.unattributed.len() as u64)),
                ),
                ("cut_unread_files", json_u64(round_cut(rs).unread_files)),
                ("cut_units_with_unread_files", json_u64(round_cut(rs).units_with_unread_files)),
            ])
        })
        .collect();
    let last = rounds.last();
    // The shadow counts of the first round, the one that proposes every forced
    // site before a refutation pins any.
    let first_forced = rounds.first().and_then(|rs| rs.forced.as_ref());
    // The refutations' pins by cause, and the readers frozen whole for one no
    // site took, over every round.
    let mut pins_by_cause: BTreeMap<String, u64> = BTreeMap::new();
    let mut unattributed: Vec<(Digest, Vec<u8>)> = Vec::new();
    // The sites and fold checks by outcome, over every round.
    let mut outcomes = Forced::default();
    let mut frozen_readers = Vec::new();
    // The undo ladder over the run: each site's last rung, and the sites at
    // step 3 in any round.
    let mut rungs: BTreeMap<&publication::SiteKey, slip_model::force::Rung> = BTreeMap::new();
    let mut step3: BTreeSet<&publication::SiteKey> = BTreeSet::new();
    let (mut readers_first_error, mut readers_unplaced, mut readers_spelling) = (0, 0, 0);
    for forced in rounds.iter().filter_map(|rs| rs.forced.as_ref()) {
        for (site, rung) in &forced.repairs.steps {
            let slot = rungs.entry(site).or_insert(*rung);
            *slot = (*slot).max(*rung);
        }
        step3.extend(&forced.repairs.step3);
        frozen_readers.extend(forced.repairs.frozen.iter().cloned());
        readers_first_error += forced.repairs.readers_first_error;
        readers_unplaced += forced.repairs.readers_unplaced;
        readers_spelling += forced.repairs.readers_spelling;
        for (cause, n) in &forced.repairs.pins_by_cause {
            *pins_by_cause.entry(cause.clone()).or_insert(0) += n;
        }
        for (sum, n) in outcomes.site_outcomes.iter_mut().zip(forced.site_outcomes) {
            *sum += n;
        }
        for (sum, n) in outcomes.fold_outcomes.iter_mut().zip(forced.fold_outcomes) {
            *sum += n;
        }
        unattributed.extend(forced.repairs.unattributed.iter().cloned());
    }
    unattributed.sort();
    unattributed.dedup();
    // The judge's blinded and unattributed readers, and what cut parses hid,
    // summed over the rounds.
    let mut cut = CutCounts::default();
    let (mut judge_blinded, mut judge_unattributed) = (0, 0);
    for rs in rounds {
        cut.add(round_cut(rs));
        if let Some(judge) = &rs.judge {
            judge_blinded += judge.blinded;
            judge_unattributed += judge.unattributed.len() as u64;
        }
    }
    let mut ladder = [0, 0, step3.len() as u64];
    for rung in rungs.values().filter(|r| **r < slip_model::force::Rung::Back) {
        ladder[usize::from(rung.step()) - 1] += 1;
    }
    let mut floor: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for (class, n) in last.map(|rs| &rs.sites_by_reason).into_iter().flatten() {
        floor.entry(class.clone()).or_default().0 += n;
    }
    if let Some(fold) = final_fold {
        for unit in &fold.stayer_units {
            for class in pinned_by.get(unit).into_iter().flatten() {
                floor.entry(class.clone()).or_default().1 += 1;
            }
        }
    }
    let floor = floor
        .into_iter()
        .map(|(class, (sites, stayers))| {
            (class, json_obj(vec![("sites", json_u64(sites)), ("stayers", json_u64(stayers))]))
        })
        .collect::<Vec<_>>();
    json_obj(vec![
        ("repin_rounds", slip_model::force::repin_rounds().map_or(Value::Null, json_u64)),
        ("e1", e1_summary_json(rounds)),
        ("rounds", Value::Array(per_round)),
        (
            "final",
            last.and_then(|rs| rs.forced.as_ref())
                .map_or(Value::Null, |f| map_to_json(&f.by_class)),
        ),
        (
            "fold",
            last.and_then(|rs| rs.forced.as_ref()).map_or(Value::Null, |f| map_to_json(&f.fold)),
        ),
        ("placement_refused", map_to_json(&placement.forced_classes())),
        ("no_candidate", Value::Object(floor)),
        ("refutation_pins", map_to_json(&pins_by_cause)),
        ("unattributed", unattributed_json(&unattributed)),
        ("site_outcomes", site_outcomes_json(&outcomes)),
        ("ladder", ladder_json(ladder)),
        ("stepped_back", map_to_json(&stepped_back_by_class(rounds))),
        ("frozen_readers", frozen_readers_json(&frozen_readers)),
        ("readers_blamed_from_first_error", json_u64(readers_first_error)),
        ("readers_blamed_from_spelling", json_u64(readers_spelling)),
        ("readers_first_error_unplaced", json_u64(readers_unplaced)),
        ("post_image_parses", completeness_json(total_completeness(rounds))),
        ("judge_blinded", json_u64(judge_blinded)),
        ("judge_blinded_by_cut", json_u64(cut.blinded_by_cut)),
        ("judge_blinded_other", json_u64(judge_blinded.saturating_sub(cut.blinded_by_cut))),
        ("judge_unattributed", json_u64(judge_unattributed)),
        ("cut_unread_files", json_u64(cut.unread_files)),
        ("cut_units_with_unread_files", json_u64(cut.units_with_unread_files)),
        ("rounds_to_quiescence", rounds_to_quiescence(rounds).map_or(Value::Null, json_u64)),
        ("shadow_declined_names", json_u64(first_forced.map_or(0, |f| f.shadow_declined_names))),
        (
            "shadow_declined_on_forced_using",
            json_u64(first_forced.map_or(0, |f| f.shadow_on_forced_using)),
        ),
    ])
}

/// WP-277: the round's [`CutCounts`]: its judge passes' and its publication
/// gate's.
fn round_cut(rs: &RoundSummary) -> CutCounts {
    let mut out = CutCounts::default();
    for pass in rs.judge.iter().flat_map(|j| &j.passes) {
        out.add(pass.cut);
    }
    if let Some(gate) = &rs.publication {
        out.add(gate.cut);
    }
    out
}

/// WP-277: a verify run's files not read because of a cut, as summary fields.
fn cut_unread_fields(cut: CutCounts) -> [(&'static str, Value); 2] {
    [
        ("cut_unread_files", json_u64(cut.unread_files)),
        ("cut_units_with_unread_files", json_u64(cut.units_with_unread_files)),
    ]
}

/// WP-277: the rounds a run took to stop on its own: the round count when the
/// last round stopped with nothing left to re-plan (`refusal_free`,
/// `rq_unemitted`, `pin_none`, `stuck`, `residue`, `verify_rejected`);
/// `None` when a limit or a failure stopped it (`max_rounds`, `max_pins`,
/// `forced_cap`, `map_incomplete`, `fold_error`) or it ran no round.
fn rounds_to_quiescence(rounds: &[RoundSummary]) -> Option<u64> {
    let last = rounds.last()?;
    matches!(
        last.stop_reason.as_str(),
        "refusal_free" | "rq_unemitted" | "pin_none" | "stuck" | "residue" | "verify_rejected"
    )
    .then_some(rounds.len() as u64)
}

/// WP-277: post-images by how complete their parse was, as Kiln reported it
/// (`slip_model::Completeness`).
fn completeness_json(counts: [u64; 4]) -> Value {
    let [fatal, limit, errors, clean] = counts;
    json_obj(vec![
        ("cut_by_fatal", json_u64(fatal)),
        ("cut_by_error_limit", json_u64(limit)),
        ("complete_with_errors", json_u64(errors)),
        ("clean", json_u64(clean)),
    ])
}

/// WP-277: the round's post-images by how complete their parse was: its
/// judge passes' and its publication gate's verify parses.
fn round_completeness(rs: &RoundSummary) -> [u64; 4] {
    let passes = rs.judge.iter().flat_map(|j| &j.passes).map(|p| p.completeness);
    let gate = rs.publication.iter().map(|g| g.completeness);
    let mut out = [0; 4];
    for counts in passes.chain(gate) {
        for (sum, n) in out.iter_mut().zip(counts) {
            *sum += n;
        }
    }
    out
}

/// WP-277: [`round_completeness`] over every round.
fn total_completeness(rounds: &[RoundSummary]) -> [u64; 4] {
    let mut out = [0; 4];
    for counts in rounds.iter().map(round_completeness) {
        for (sum, n) in out.iter_mut().zip(counts) {
            *sum += n;
        }
    }
    out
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
            udir_witness: BTreeMap::new(),
            rounds: vec![UnitRound { round: 1, ..UnitRound::default() }],
        }
    }

    /// WP-266 review: each ordinary pin names every source that names it, in the
    /// order site, stringized split, judge pair; a pin none names is unattributed.
    /// WP-277: a cut reader's unread files are the files its pre-image read
    /// that its cut post-image parse did not; a reader not cut counts none.
    #[test]
    fn wp277_counts_the_files_a_cut_parse_did_not_read() {
        let paths = |ps: &[&str]| ps.iter().map(|p| p.as_bytes().to_vec()).collect::<BTreeSet<_>>();
        let mut cut_unit = track();
        cut_unit.inputs = paths(&["a.cpp", "early.h", "late.h", "late2.h"]);
        let mut whole = track();
        whole.observer = content_digest(b"whole");
        whole.inputs = paths(&["b.cpp", "early.h"]);
        let mut read_all = track();
        read_all.observer = content_digest(b"read_all");
        read_all.inputs = paths(&["c.cpp"]);
        let cut = BTreeMap::from([
            (cut_unit.observer, paths(&["a.cpp", "early.h"])),
            (read_all.observer, paths(&["c.cpp", "new.h"])),
        ]);
        let got = cut_unread(&[cut_unit, whole, read_all], &cut);
        let want = CutCounts { blinded_by_cut: 0, unread_files: 2, units_with_unread_files: 1 };
        assert_eq!(got, want);
        assert_eq!(cut_unread(&[track()], &BTreeMap::new()), CutCounts::default());
    }

    /// WP-277: a run quiesces when its last round stopped with nothing left
    /// to re-plan; a limit or a failure is no quiescence.
    #[test]
    fn wp277_rounds_to_quiescence_only_for_a_run_that_stopped_on_its_own() {
        let run = |stops: &[&str]| {
            let rounds = stops
                .iter()
                .map(|s| RoundSummary { stop_reason: (*s).to_owned(), ..RoundSummary::default() })
                .collect::<Vec<_>>();
            rounds_to_quiescence(&rounds)
        };
        assert_eq!(run(&["continue", "continue", "refusal_free"]), Some(3));
        assert_eq!(run(&["pin_none"]), Some(1));
        for stop in [
            "max_rounds",
            "forced_cap",
            "max_pins",
            "map_incomplete",
            "fold_error",
            FORCED_ABOVE_UNFORCED,
        ] {
            assert_eq!(run(&["continue", stop]), None, "{stop}");
        }
        assert_eq!(run(&[]), None);
    }

    /// WP-277 (c): a forced plan at or below the unforced plan's stayers
    /// and S8 units holds the invariant; one above it on either count stops
    /// the run, named `forced_above_unforced`.
    #[test]
    fn wp277_a_forced_plan_above_the_unforced_plan_stops_the_run() {
        let counts = |stayers, s8_units| PlanCounts { stayers, s8_units };
        assert_eq!(forced_invariant(counts(3, 1), counts(3, 1)), None);
        assert_eq!(forced_invariant(counts(0, 0), counts(5, 2)), None);
        assert_eq!(forced_invariant(counts(4, 1), counts(3, 1)), Some(FORCED_ABOVE_UNFORCED));
        assert_eq!(forced_invariant(counts(2, 2), counts(3, 1)), Some(FORCED_ABOVE_UNFORCED));
        assert_eq!(FORCED_ABOVE_UNFORCED, "forced_above_unforced");
        let json = round_to_json(&RoundSummary {
            unforced: Some(counts(7, 2)),
            ..RoundSummary::default()
        });
        let plan = json.get("unforced_plan").unwrap();
        assert_eq!(plan.get("stayers").and_then(Value::as_u64), Some(7));
        assert_eq!(plan.get("s8_units").and_then(Value::as_u64), Some(2));
    }

    /// WP-277 (2)(3)(4): the round file carries, under `forced`, each no
    /// verdict site's readers' reasons (`unverified_reasons`, null on a site
    /// with none), the round's count of sites per reason
    /// (`no_verdict_reasons`), the readers blamed from a spelling
    /// obligation, the freezes that left a forced site, and the refusals by
    /// rung; and, at the top, the unforced fold's error, absent without one.
    #[test]
    fn wp277_the_round_file_carries_the_forced_reading() {
        let site = |lo: u64| (b"/src/a.h".to_vec(), lo, lo + 4, "divergent".to_owned());
        let record = ForcedSite { subjects: 1, written: true, verdict: None };
        let forced = Forced {
            sites: BTreeMap::from([(site(10), record), (site(40), record)]),
            total: 2,
            refusals_by_rung: BTreeMap::from([("at_step_2:divergent".to_owned(), 3)]),
            repairs: ForcedRepairs {
                readers_spelling: 2,
                frozen_forced_left: 1,
                ..ForcedRepairs::default()
            },
            ..Forced::default()
        };
        let reasons =
            BTreeMap::from([(site(10), BTreeMap::from([("readers", 2), ("spelling", 1)]))]);
        let verdicts = BTreeMap::from([(site(10), 2), (site(40), 0)]);
        let forced = forced.with(Some((verdicts, reasons)), Vec::new());
        let json = round_to_json(&RoundSummary {
            forced: Some(forced),
            unforced_error: Some("fold failed".to_owned()),
            ..RoundSummary::default()
        });
        assert_eq!(json.get("unforced_fold_error").and_then(Value::as_str), Some("fold failed"));
        let forced = json.get("forced").unwrap();
        let count = |name: &str| forced.get(name).and_then(Value::as_u64);
        assert_eq!(count("readers_blamed_from_spelling"), Some(2));
        assert_eq!(count("frozen_with_forced_left"), Some(1));
        let by_rung = forced.get("refusals_by_rung").unwrap();
        assert_eq!(by_rung.get("at_step_2:divergent").and_then(Value::as_u64), Some(3));
        let no_verdict = forced.get("no_verdict_reasons").unwrap();
        assert_eq!(no_verdict.get("readers").and_then(Value::as_u64), Some(1));
        assert_eq!(no_verdict.get("spelling").and_then(Value::as_u64), Some(1));
        let sites = forced.get("sites").and_then(Value::as_array).unwrap();
        let first = sites[0].get("unverified_reasons").unwrap();
        assert_eq!(first.get("readers").and_then(Value::as_u64), Some(2));
        assert_eq!(first.get("spelling").and_then(Value::as_u64), Some(1));
        assert_eq!(sites[1].get("unverified_reasons"), Some(&Value::Null));

        let json = round_to_json(&RoundSummary::default());
        assert!(json.get("unforced_fold_error").is_none());
    }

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
            pin_none_sites: Vec::new(),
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

    /// WP-277: an unplaced error 0 (no place in the image) still carries
    /// Kiln's id and its caret as fields of the reader's `first_error`, with
    /// its physical place and spelling; the message stays text. Not known:
    /// every field null.
    #[test]
    fn wp277_an_unplaced_first_error_carries_its_id_and_caret_as_fields() {
        let record = slip_model::FirstErrorRecord {
            diag_id: Some("pp_file_not_found".to_owned()),
            caret: Some(slip_model::CaretPosition { file: "/s/b.h".to_owned(), line: 3, col: 10 }),
            physical: Some(slip_model::SourceOffset { file: "/s/b.h".to_owned(), offset: 41 }),
            spelling: None,
        };
        let audit = ReaderAudit {
            message: "the message, as text".to_owned(),
            first_record: Some(record),
            ..ReaderAudit::default()
        };
        let fields = json_obj(audit_fields(&audit));
        let first = fields.get("first_error").unwrap();
        assert_eq!(first.get("placed"), Some(&Value::Bool(false)), "{first:?}");
        assert_eq!(first.get("at"), Some(&Value::Null));
        assert_eq!(first.get("diag_id"), Some(&Value::Str("pp_file_not_found".to_owned())));
        let caret = json_obj(vec![
            ("file", Value::Str("/s/b.h".to_owned())),
            ("line", json_u64(3)),
            ("col", json_u64(10)),
        ]);
        assert_eq!(first.get("caret"), Some(&caret), "{first:?}");
        let physical =
            json_obj(vec![("file", Value::Str("/s/b.h".to_owned())), ("offset", json_u64(41))]);
        assert_eq!(first.get("physical"), Some(&physical), "{first:?}");
        assert_eq!(first.get("spelling"), Some(&Value::Null));
        assert_eq!(first.get("message"), Some(&Value::Str("the message, as text".to_owned())));

        let unknown = json_obj(audit_fields(&ReaderAudit::default()));
        let first = unknown.get("first_error").unwrap();
        for key in ["diag_id", "caret", "physical", "spelling"] {
            assert_eq!(first.get(key), Some(&Value::Null), "{key}: {first:?}");
        }
    }
}
