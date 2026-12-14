//! Compare the committed floor and candidate lift using their own exact images.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

use slip_model::{Digest, Status};
use slip_verify::run::migration::{
    JudgeInput, MigrationReason, MigrationReport, MigrationTier, final_sites,
};

use super::{
    JudgedImage, PhaseMetrics, Planner, StagePlan, WorkerPeaks, build_declared, commands,
    elapsed_ns,
    forwarders::{Advertisement, Forwarders},
    judge,
};
use crate::args::{DEFAULT_LOCATE, ImageArgs, VerifyArgs};
use crate::commands::{Failure, Result};
use crate::image::Image;

pub(super) struct Check {
    pub floor: MigrationReport,
    pub lift: MigrationReport,
    pub lost: BTreeSet<Digest>,
    pub metrics: PhaseMetrics,
    pub advertisement: Advertisement,
    pub missing_receipts: bool,
}

impl Check {
    pub fn keeps_floor(&self) -> bool {
        !self.lift.run_wide_failure
            && !self.missing_receipts
            && self.lost.is_empty()
            && self.lift.observers.iter().all(|row| {
                !row.reasons.contains(&MigrationReason::NotParsed)
                    && !row.reasons.contains(&MigrationReason::Coverage)
            })
    }
}

pub(super) fn compare(
    planner: &Planner<'_>,
    floor: &StagePlan,
    lift: &StagePlan,
    image: &JudgedImage,
    driver: &mut judge::Driver,
    err: &mut dyn Write,
) -> Result<Check> {
    let mut metrics = PhaseMetrics::default();
    let floor_image = floor.final_judged.as_ref().expect("floor image is committed");
    let (floor_report, _) = verify(planner, floor, floor_image, driver, &mut metrics, err)?;
    let (report, forwarders) = verify(planner, lift, image, driver, &mut metrics, err)?;
    let mut bound = forwarders.image();
    if !forwarders.is_empty() {
        for file in &image.1.files {
            if !forwarders.in_file(&file.path) {
                continue;
            }
            let bytes = planner
                .store
                .read_blob(&file.post.content)
                .map_err(|e| commands::store_failure(planner.store.root(), &e))?
                .ok_or_else(|| {
                    Failure::Input(format!("missing lift content {}", file.post.content))
                })?;
            bound.bind_file(file, &bytes);
        }
    }
    let missing_receipts = !bound.refusals(&image.1, &report, &lift.tracks).refused.is_empty();
    let advertisement = bound.advertisement(&report);
    let lost = accepted(&floor_report, floor, floor_image)
        .difference(&accepted(&report, lift, image))
        .copied()
        .collect();
    Ok(Check { floor: floor_report, lift: report, lost, metrics, advertisement, missing_receipts })
}

fn accepted(report: &MigrationReport, stage: &StagePlan, image: &JudgedImage) -> BTreeSet<Digest> {
    let tracks: BTreeMap<_, _> = stage.tracks.iter().map(|t| (t.observer, t)).collect();
    let changed: BTreeSet<_> = image
        .1
        .files
        .iter()
        .filter(|f| f.post.content != f.pre.content)
        .map(|f| f.path.as_slice())
        .collect();
    report
        .observers
        .iter()
        .filter_map(|row| {
            let track = tracks.get(&row.observer)?;
            let edited = track.inputs.iter().any(|path| changed.contains(path.as_slice()));
            (row.tier != MigrationTier::Unverified
                && track.round0_status == Status::Ok
                && track.final_map_failure().is_none()
                && !stage.frozen.contains_key(&row.observer)
                && (edited || track.refusal_reasons.is_empty()))
            .then_some(row.observer)
        })
        .collect()
}

fn verify(
    planner: &Planner<'_>,
    stage: &StagePlan,
    (overlay_id, overlay, _): &JudgedImage,
    driver: &mut judge::Driver,
    metrics: &mut PhaseMetrics,
    err: &mut dyn Write,
) -> Result<(MigrationReport, Forwarders)> {
    let fold = stage.final_fold.as_ref().expect("accepted stage has a fold");
    let forwarders = Forwarders::from_fold(fold, planner.rule)?;
    let declared = build_declared(
        planner.rule,
        planner.ownership,
        fold,
        planner.store,
        planner.survey_shards,
        &forwarders,
    )?;
    let declared_id = planner
        .store
        .publish_declared(&declared.to_bytes())
        .map_err(|e| commands::store_failure(planner.store.root(), &e))?;
    let image = Image::overlay(*overlay_id, Arc::clone(overlay));
    let sites = final_sites(overlay)
        .ok_or_else(|| Failure::Input("invalid final migration spelling scope".into()))?;
    for strict_patterns in [false, true] {
        let round = driver.take_verify_round()?;
        let args = VerifyArgs {
            plan: OsString::from(planner.plan_id.to_string()),
            round,
            declared: None,
            image: ImageArgs::default(),
            overlay: Some(*overlay_id),
            findings: 100_000,
            locate: DEFAULT_LOCATE,
            report: None,
            strict_names: false,
            strict_strings: false,
            strict_patterns,
            harness_selection: None,
            run: planner.args.run.clone(),
        };
        let start = Instant::now();
        let (summary, report) = crate::verify_cmd::verify_pass(
            &args,
            planner.store,
            (planner.plan, planner.plan_id),
            (&declared, declared_id),
            &image,
            planner.selected,
            judge::FIRST_JUDGE_ROUND,
            true,
            err,
        )?;
        metrics.add(&PhaseMetrics {
            wall_ns: elapsed_ns(start),
            peaks: WorkerPeaks::from_run(&summary.run),
        });
        let scoped = report
            .migration_verdicts(JudgeInput {
                plan: planner.plan_id,
                declared: declared_id,
                round,
                overlay: *overlay_id,
                sites: &sites,
            })
            .ok_or_else(|| Failure::Input("missing final migration comparison".into()))?;
        if strict_patterns
            || !scoped
                .observers
                .iter()
                .any(|row| row.reasons.contains(&MigrationReason::OpenWorldEvidenceMissing))
        {
            return Ok((scoped, forwarders));
        }
    }
    unreachable!("the independent open-world comparison always returns")
}
