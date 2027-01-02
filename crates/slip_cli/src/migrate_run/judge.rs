//! Bounded D-1 passes over the same map shards and folded basis.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::sync::Arc;

use slip_apply::LineCounts;
use slip_exec::pool::{self, JobExtra};
use slip_exec::process::ProcSampler;
use slip_exec::progress;
use slip_exec::store::{Object, Store};
use slip_model::declared::Declared;
use slip_model::editset::{EditSet, SetState};
use slip_model::json::Value;
use slip_model::migrate::{ClassWaiver, WaiverStep};
use slip_model::overlay::Overlay;
use slip_model::transform::Transform;
use slip_model::{Digest, Observer, Phase, Plan, Shard, Status};
use slip_reduce::fold::PlanGap;
use slip_reduce::ordered::in_order;
use slip_verify::run::migration::{CandidateSite, JudgeInput, MigrationReport};

use super::census::Follows;
use super::publication;
use super::second::{Images, Over, Overruled, Second};
use super::unaccepted::Unaccepted;
use super::waive::Accepted;
use super::{HeadObligations, RetainedSpellings, UnitTrack, commands, json_obj, json_u64};
use crate::args::{
    DEFAULT_FINDINGS, DEFAULT_LOCATE, DigestUse, ImageArgs, MigrateRunArgs, VerifyArgs,
};
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::verify_diagnostics::Evidence;

/// Keeps internal judge map and verify shards outside ordinary rounds.
pub(super) const FIRST_JUDGE_ROUND: u64 = 1 << 63;

pub(super) struct Driver {
    next_round: u64,
    /// Rounds the publication gate took from `next_round`: not judge passes,
    /// so not spent from `--judge-rounds`.
    gate_rounds: u64,
    /// Readers whose pre-image map job published no shard, once it ran.
    pre_unpublished: Option<BTreeSet<Digest>>,
    /// The images of which a comparison found every reader fit.
    accepted: BTreeSet<Digest>,
    /// The readers verify does not accept of the other images, for the report.
    unaccepted: BTreeMap<Digest, Unaccepted>,
    /// Whether the run publishes only an image of which what every reader's
    /// compiler emits was compared (WP-713).
    needs_second: bool,
    /// Nothing that is emitted is compared: verify alone decides (WP-794).
    records_only: bool,
    pub(super) second: Option<Second>,
    pub(super) images: Images,
    /// The `waive` lines of the steps file (WP-952).
    pub(super) waivers: Vec<WaiverStep>,
    /// Its line `waive-class name-text` (WP-963).
    pub(super) name_text: Option<ClassWaiver>,
    /// What they accepted, by image.
    waived: BTreeMap<Digest, Accepted>,
    /// Why the last search ended with nothing left to keep back (WP-919).
    pub(super) ended: Vec<String>,
    /// What the front end said of the refuted names, with `--spelling-query ask`.
    pub(super) spelling_query: super::spelling_query::Said,
    /// What the readers of units that stay answered (WP-1048).
    pub(super) rereads: super::reread::Held,
    /// Who was judged again in the run.
    pub(super) again: Again,
}

/// The readers that were judged again, as the source had other digests than the map's
/// (`spec/landed/migrate/WP-1119.md`).
#[derive(Clone, Debug, Default)]
pub(super) struct Again {
    readers: BTreeSet<Digest>,
    attempts: u64,
    without: BTreeSet<Digest>,
}

/// The field of them.
pub(super) const JUDGED_AGAIN: &str = "judged_again";

impl Again {
    fn add(&mut self, ran: &[pool::RanAgain]) {
        for reader in ran {
            self.readers.insert(reader.observer);
            self.attempts += reader.times;
            if reader.still {
                self.without.insert(reader.observer);
            }
        }
    }

    /// None if there is none.
    pub fn field(&self) -> Option<(String, Value)> {
        let count = |n: usize| json_u64(n as u64);
        let of = json_obj(vec![
            ("readers", count(self.readers.len())),
            ("attempts", json_u64(self.attempts)),
            ("without_a_verdict_after", count(self.without.len())),
        ]);
        (!self.readers.is_empty()).then(|| (JUDGED_AGAIN.to_owned(), of))
    }
}

/// The readers that verify does not accept, which the second judge is not
/// asked about, apart from those that verify cannot decide (WP-794). A stale
/// row of a split mover counts: such an image has the mover in both places,
/// and no map of names fits it.
fn refused_by_verify(
    report: &slip_verify::run::Report,
    (fold, tracks): (&super::FoldOutput, &[UnitTrack]),
    verdict: &publication::Verdict,
) -> BTreeSet<Digest> {
    let splits = super::issues::split_movers(report, fold, tracks);
    let refused = verdict.rejected.keys().chain(&verdict.unaccepted);
    let refused = refused.filter(|id| !verdict.undecided.contains_key(id));
    refused.chain(splits.keys()).copied().collect()
}

impl Default for Driver {
    fn default() -> Self {
        Self {
            next_round: FIRST_JUDGE_ROUND,
            gate_rounds: 0,
            pre_unpublished: None,
            accepted: BTreeSet::new(),
            unaccepted: BTreeMap::new(),
            needs_second: false,
            records_only: false,
            second: None,
            images: Images::default(),
            waivers: Vec::new(),
            name_text: None,
            waived: BTreeMap::new(),
            ended: Vec::new(),
            spelling_query: super::spelling_query::Said::default(),
            rereads: super::reread::Held::default(),
            again: Again::default(),
        }
    }
}

impl Driver {
    pub fn new(records_only: bool) -> Self {
        Self { needs_second: !records_only, records_only, ..Self::default() }
    }

    /// Asks the second judge, if the run has one, about the readers of an
    /// image that verify accepts, and refuses in `verdict` those it refuses.
    pub(super) fn compare(
        &mut self,
        basis: &Basis<'_>,
        image: (Digest, &Overlay, &BTreeSet<Digest>),
        evidence: &Evidence,
        round: u64,
        (report, checked): (&slip_verify::run::Report, &MigrationReport),
        verdict: &mut publication::Verdict,
    ) -> Result<()> {
        if self.records_only {
            self.images.by_records(image.0, basis.selected, verdict);
            self.images.note_undecided_rows(image.0, report);
        }
        let Some(second) = &self.second else { return Ok(()) };
        let refused = refused_by_verify(report, (basis.fold, basis.tracks), verdict);
        let none = BTreeMap::new();
        let inputs = evidence.inputs.as_ref().unwrap_or(&none);
        // WP-1128: where the digest judges, a name that finds another entity is for it to
        // settle, also in a reader that verify accepts.
        let finds: BTreeSet<Digest> = if super::second::digest_judges(basis.args.outcome_digest) {
            let found = report.migration_refuted_bindings().into_values();
            let accepted =
                |id: &Digest| !refused.contains(id) && !verdict.undecided.contains_key(id);
            found.flat_map(BTreeMap::into_keys).filter(accepted).collect()
        } else {
            BTreeSet::new()
        };
        let refused = (checked, [&refused, &finds], verdict);
        second.compare(&mut self.images, basis, image, inputs, round, refused)?;
        self.images.note_undecided_rows(image.0, report);
        Ok(())
    }

    /// Whether the compiler of `reader` emits the same for `image` as for
    /// the source. It is for a rule that accepts more only on that ground.
    pub fn emits_the_same(&self, image: Digest, reader: Digest) -> bool {
        self.images.same(image, reader)
    }

    /// Whether the image may be published where every reader counts. With
    /// ladders that is the answer of `gate::Judged::publishes`. Any other
    /// comparison has its own gate and gives `Verdict::unaccepted` alone.
    /// `readers` are those verify does not accept, for the report.
    pub(super) fn record(&mut self, image: Digest, accepted: bool, readers: &Unaccepted) {
        if accepted {
            self.accepted.insert(image);
        } else {
            self.unaccepted.insert(image, readers.bounded());
        }
    }

    /// Notes that `image` may be published because of what `accepted` waives.
    pub(super) fn waive(&mut self, image: Digest, accepted: Accepted) {
        // The digests alone can be what accepts the image.
        if accepted.is_empty() {
            return;
        }
        self.accepted.insert(image);
        self.unaccepted.remove(&image);
        self.note_waived(image, accepted);
    }

    /// Notes whom `accepted` accepts of `image`, which somebody else can hold back.
    pub(super) fn note_waived(&mut self, image: Digest, accepted: Accepted) {
        if accepted.is_empty() {
            return;
        }
        self.images.note_texts(image, accepted.by_texts());
        self.waived.insert(image, accepted);
    }

    /// Notes that `image` may be published because the digests in `over` accept the
    /// readers `of` it that verify's records refuse (WP-979).
    pub(super) fn accept_over(
        &mut self,
        image: Digest,
        of: Overruled,
        over: &mut BTreeMap<Digest, Over>,
    ) {
        self.accepted.insert(image);
        self.unaccepted.remove(&image);
        self.images.overrule(image, of, over);
    }

    /// What the steps file waived for `image`, with what is accepted without a line for the
    /// texts that it changes. Another reader can still hold the image back.
    pub fn waived(&self, image: Option<Digest>) -> Option<&Accepted> {
        self.waived.get(&image?)
    }

    /// The readers that hold `image` back, if verify compared it.
    pub fn holding(&self, image: Option<Digest>) -> Option<Unaccepted> {
        self.unaccepted.get(&image?).cloned()
    }

    /// The judge and the gates let an image through with readers verify
    /// does not accept. Such a reader may call another overload where a
    /// declaration stays and what found it moves. Site ladders write
    /// openings the plan refused, and a pin which repairs a split changes
    /// the plan too, so those runs publish only an image of which verify
    /// accepts every reader. A set refused in `state` keeps its own stop.
    /// This is the one place that asks whether what is emitted was compared,
    /// whichever way the image took (WP-713). A reader that verify cannot
    /// decide is asked about once more, as `accepted` is for the image and may
    /// come from a comparison of one reader (WP-794).
    pub fn withholds(&self, state: SetState, image: Option<Digest>) -> bool {
        state == SetState::Accepted
            && !image.is_some_and(|id| {
                let waived = self.waived.get(&id).map(Accepted::readers).unwrap_or_default();
                let decided = |(reader, covered)| {
                    covered && self.emits_the_same(id, reader) || waived.contains(&reader)
                };
                self.accepted.contains(&id)
                    && (!self.needs_second || self.images.compared(id))
                    && self.images.outside_passes(id)
                    && self.images.undecided(id).all(decided)
            })
    }

    /// The next internal verify round of the publication gate. It shares
    /// the judge's round numbers but not its budget.
    pub fn take_gate_round(&mut self) -> Result<u64> {
        let round = self.take_round()?;
        self.gate_rounds += 1;
        Ok(round)
    }

    /// How many whole images the run has judged, in all of its plans and `--passes`.
    pub(super) fn judge_passes(&self) -> u64 {
        self.next_round - FIRST_JUDGE_ROUND - self.gate_rounds
    }

    /// Ladder runs normally compare successive images of the same plan.
    pub(super) fn take_ladder_round(&mut self, store: &Store) -> Result<u64> {
        let round = self.take_round()?;
        if self.judge_passes() == 1 {
            let _ = store.enable_verify_pre();
        }
        Ok(round)
    }

    fn take_round(&mut self) -> Result<u64> {
        let round = self.next_round;
        self.next_round = round
            .checked_add(1)
            .ok_or_else(|| Failure::Input("migration judge round exceeds u64".into()))?;
        Ok(round)
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Counts {
    pub passes: Vec<Pass>,
    pub joined: u64,
    pub plan: u64,
    pub post: u64,
    pub refuted: u64,
    pub unobserved: u64,
    pub blinded: u64,
    pub unattributed: BTreeSet<Digest>,
}

#[derive(Clone, Debug)]
pub(super) struct Pass {
    pub verify_round: u64,
    pub verify_cpu_ns: u64,
    pub overlay: Digest,
    pub preview: bool,
    pub classes: BTreeMap<String, u64>,
    pub plan: u64,
    pub post: u64,
    pub refuted: u64,
    pub unobserved: u64,
    pub blinded: u64,
    pub unattributed: BTreeSet<Digest>,
}

pub(super) struct Winner {
    pub set_id: Digest,
    pub set: EditSet,
    pub final_image: Option<(Digest, Arc<Overlay>, LineCounts)>,
}

/// Folds the next plan, where these units stay, before this plan is given up, and gives the other movers of this one that stay there. The error
/// is the text of a fold that refuses them.
pub(super) type Refold<'a> =
    dyn Fn(&super::sweep::Pins) -> std::result::Result<Follows, String> + 'a;

pub(super) struct Basis<'a> {
    pub store: &'a Store,
    pub plan: &'a Plan,
    pub plan_id: Digest,
    pub selected: &'a [Observer],
    pub selection: &'a [usize],
    /// WP-992: what the run could not plan, so that nothing is published.
    pub plan_gaps: &'a [PlanGap],
    /// The readers of them, which claim no edit.
    pub refused_surveys: &'a BTreeSet<Digest>,
    /// WP-1007: a line of the steps file could not be checked for them.
    pub steps_unchecked: bool,
    pub request: (Digest, &'a Transform),
    pub round: u64,
    pub args: &'a MigrateRunArgs,
    /// The text of `--policy`, as the run read it.
    pub given: &'a str,
    pub pass: Option<&'a super::passes::Base<'a>>,
    pub ordinary: &'a EditSet,
    pub tracks: &'a [UnitTrack],
    /// The fold whose movers `ordinary` moves.
    pub fold: &'a super::FoldOutput,
    pub retained: &'a RetainedSpellings,
    pub heads: &'a HeadObligations,
    pub command_files: &'a super::command_files::CommandFiles,
    /// None where no unit can be asked to stay.
    pub refold: Option<&'a Refold<'a>>,
}

impl Basis<'_> {
    /// Rule U accepts a reader that no edit reaches only in the judged control.
    pub(super) fn reach(&self, accept: bool) -> crate::verify_cmd::Migration<'_> {
        crate::verify_cmd::Migration {
            command_files: self.command_files,
            accept,
            verdicts: true,
            moved: Some((&self.args.from, &self.args.to)),
            outcome_digest: self.args.outcome_digest != DigestUse::Off,
            spelling_query: self.args.spelling_query,
            rounds_dir: self.args.rounds_dir.as_deref(),
        }
    }

    /// Compare one exact image. Both migration drivers use this boundary.
    pub(super) fn compare(
        &self,
        (driver, round): (&mut Driver, u64),
        image: (Digest, &Image, &BTreeSet<Digest>),
        declaration: (&Declared, Digest),
        readers: (&[CandidateSite], impl Fn(Digest) -> Option<super::pending::Survey>),
        mut evidence: Option<&mut Evidence>,
        err: &mut dyn Write,
    ) -> Result<(slip_verify::run::Report, MigrationReport, publication::Verdict, u64)> {
        let (sites, survey) = readers;
        let (overlay_id, image, movers) = image;
        let (declared, declared_id) = declaration;
        if let Some(evidence) = evidence.as_deref_mut().filter(|_| driver.second.is_some()) {
            evidence.inputs.get_or_insert_default();
        }
        let args = VerifyArgs {
            plan: OsString::from(self.plan_id.to_string()),
            round,
            declared: None,
            image: ImageArgs::default(),
            overlay: Some(overlay_id),
            // The CLI display caps must not discard evidence for a later site.
            findings: if evidence.is_some() { u64::MAX } else { DEFAULT_FINDINGS },
            locate: if evidence.is_some() { u64::MAX } else { DEFAULT_LOCATE },
            report: None,
            strict_names: false,
            strict_strings: false,
            harness_selection: None,
            run: self.args.run.clone(),
        };
        progress::next("judgment");
        progress::begin("judgment #", self.selected.len(), "readers");
        progress::note(|| {
            let files = image.overlay_of().map_or(0, |(_, overlay)| overlay.files.len());
            format!("{files} files in the image, {} movers, {} sites", movers.len(), sites.len())
        });
        let (verification, report) = crate::verify_cmd::verify_pass(
            &args,
            self.store,
            (self.plan, self.plan_id),
            (declared, declared_id),
            image,
            self.selected,
            self.pass.map_or(FIRST_JUDGE_ROUND, |_| super::pre_lane(self.round)),
            Some(self.reach(self.args.judged_control)),
            evidence.as_deref_mut(),
            self.pass.filter(|p| p.pass < self.args.passes).map(|p| p.rule),
            err,
        )?;
        driver.again.add(&verification.again);
        if self.args.spelling_query.asks() {
            driver.spelling_query.add_round(self.store, &self.plan_id, round, self.selected);
        }
        let Some((_, overlay)) = image.overlay_of() else {
            return Err(Failure::Input("migration judge is missing its overlay".into()));
        };
        let (checked, mut verdict) = super::pending::judge(
            self.store,
            survey,
            &report,
            overlay,
            JudgeInput {
                plan: self.plan_id,
                declared: declared_id,
                round,
                overlay: overlay_id,
                sites,
            },
            BTreeSet::new(),
            ((self.fold, self.tracks), self.args.judged_control),
        )?;
        if let Some(evidence) = evidence {
            let reports = (&report, &checked);
            driver.compare(
                self,
                (overlay_id, overlay, movers),
                evidence,
                round,
                reports,
                &mut verdict,
            )?;
        }
        Ok((report, checked, verdict, verification.run.jobs.iter().map(|job| job.cpu_ns).sum()))
    }

    pub(super) fn publish(&self, set: &EditSet, set_id: Digest) -> Result<()> {
        let stored = self
            .store
            .publish_object(Object::EditSet, &set.to_bytes())
            .map_err(|e| commands::store_failure(self.store.root(), &e))?;
        debug_assert_eq!(stored, set_id);
        Ok(())
    }

    /// The readers verify cannot compare: their unruled pre-image map job
    /// published no shard (it failed, crashed or timed out), or its shard is
    /// not a usable pre-image of the round's basis ([`usable_pre_image`]).
    /// Empty when every selected reader has one.
    pub(super) fn pre_image_gaps(
        &self,
        driver: &mut Driver,
        err: &mut dyn Write,
    ) -> Result<BTreeSet<Digest>> {
        // The survey has the forward namespace rule. Verify compares the
        // post-image under its inverse rule against an ordinary unruled map.
        if self.pass.is_none() && driver.pre_unpublished.is_none() {
            let run = &self.args.run;
            let tokens = commands::token_pool(run.jobs);
            let mut options = commands::pool_options(run, tokens.jobs(), err);
            options.image_identity = crate::survey_key::cached_coordinator_image_identity();
            let mut worker = commands::worker_command(run)?;
            // Every judgment of a run is made with ladders ([`Self::compare`]).
            worker.args.push("--judged-map".into());
            progress::begin("plain map", self.selected.len(), "units");
            let summary = pool::run_with(
                self.store,
                &self.plan_id,
                self.selected,
                Phase::Map,
                FIRST_JUDGE_ROUND,
                &JobExtra::default(),
                &worker,
                &options,
                &tokens,
                &ProcSampler,
            )
            .map_err(|error| match error {
                pool::PoolError::Cancelled => Failure::Interrupted,
                pool::PoolError::Store(e) => commands::store_failure(self.store.root(), &e),
                other => Failure::Input(format!("migration judge pre-image: {other}")),
            })?;
            let published = crate::verify_cmd::last_shards(&summary.run);
            driver.pre_unpublished = Some(
                self.selected
                    .iter()
                    .filter(|o| !published.get(&o.id).is_some_and(Option::is_some))
                    .map(|o| o.id)
                    .collect(),
            );
        }
        let unpublished = driver.pre_unpublished.clone().unwrap_or_default();
        let mut gaps = unpublished.clone();
        let planned: Vec<_> =
            self.selected.iter().filter(|o| !unpublished.contains(&o.id)).collect();
        progress::next("plain map, read");
        progress::begin("plain map, read #", planned.len(), "readers");
        let counted = progress::counter();
        let (store, plan_id, round) = (self.store, self.plan_id, self.round);
        let pre = self.pass.map_or(FIRST_JUDGE_ROUND, |_| super::pre_lane(round));
        let usable = |at: usize| -> Result<bool> {
            let read = |round: u64| -> Result<Option<Shard>> {
                store
                    .read_shard(&plan_id, Phase::Map, round, &planned[at].id)
                    .map_err(|e| commands::store_failure(store.root(), &e))?
                    .map(|bytes| Shard::from_bytes(&bytes))
                    .transpose()
                    .map_err(|e| Failure::Input(format!("migration judge pre-image: {e}")))
            };
            Ok(usable_pre_image(read(pre)?.as_ref(), read(round)?.as_ref()))
        };
        commands::with_readers(&self.args.run, planned.len(), |threads| {
            in_order(threads, planned.len(), usable, |at, usable| {
                counted.add();
                if !std::mem::replace(usable, Ok(true))? {
                    gaps.insert(planned[at].id);
                }
                Ok(())
            })
        })?;
        Ok(gaps)
    }
}

/// Whether `pre`, a reader's unruled map shard, is a pre-image verify can
/// compare its post-image with: it exists, mapped `Ok`, and read the same
/// inputs as the reader's map shard `basis` of the round.
fn usable_pre_image(pre: Option<&Shard>, basis: Option<&Shard>) -> bool {
    match (pre, basis) {
        (Some(pre), Some(basis)) => {
            pre.outcome.status == Status::Ok
                && pre.inputs.is_some()
                && pre.inputs == basis.inputs
                && pre.base_image == basis.base_image
        }
        _ => false,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn wp483_gate_rounds_do_not_advance_the_verify_cache() {
        let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("judge-cache").unwrap();
        let store = Store::open(scratch.as_ref(), slip_exec::store::Access::Exclusive).unwrap();
        let mut driver = Driver::default();
        driver.take_gate_round().unwrap();
        assert!(store.verify_pre().is_none());
        driver.take_ladder_round(&store).unwrap();
        assert!(store.verify_pre().is_some());
        driver.take_gate_round().unwrap();
        assert!(store.verify_pre().is_some());
    }

    #[test]
    fn wp571_only_an_image_with_every_reader_accepted_publishes() {
        let [refused, accepted] = [1, 2].map(|n| Digest([n; 32]));
        let mut driver = Driver::new(false);
        let verdict = publication::Verdict::default();
        let withholds = |driver: &Driver, id| driver.withholds(SetState::Accepted, id);
        assert!(withholds(&driver, None));
        driver.record(refused, false, &verdict.held_back_by);
        driver.record(accepted, true, &verdict.held_back_by);
        // Verify's answer alone is not enough (WP-713 §1).
        assert!(withholds(&driver, Some(refused)) && withholds(&driver, Some(accepted)));
        driver.images.add(accepted, 0, [], BTreeMap::new());
        assert!(withholds(&driver, Some(refused)) && !withholds(&driver, Some(accepted)));
        // A refused set publishes nothing already, for a reason of its own.
        assert!(!driver.withholds(SetState::Refused, None));
    }

    /// WP-713 §1: both callers of [`Driver::compare`] leave out a reader with
    /// a stale row of a split mover, also if nothing else refuses it.
    #[test]
    fn wp713_a_split_reader_is_not_asked_about() {
        use super::super::issues::tests::fold_with_movers;
        let [reader, left, other, late] = [1, 4, 8, 9].map(|n| Digest([n; 32]));
        let (report, ..) = super::super::judge_sites::tests::stale_reader(reader, left);
        let mut verdict = publication::Verdict::default();
        for (mover, refused) in [(left, vec![reader]), (other, vec![])] {
            let fold = fold_with_movers(&[mover]);
            let found = refused_by_verify(&report, (&fold, &[]), &verdict);
            assert_eq!(found, refused.into_iter().collect());
        }
        verdict.unaccepted.insert(late);
        verdict.rejected.insert(other, publication::Rejection::default());
        let fold = fold_with_movers(&[left]);
        let found = refused_by_verify(&report, (&fold, &[]), &verdict);
        assert_eq!(found, BTreeSet::from([reader, other, late]));
        // WP-799: also one that only rows speak against. Without the split it
        // is asked about, although verify rejects it.
        verdict.rejected.insert(reader, publication::Rejection::default());
        verdict.undecided.insert(reader, slip_verify::run::migration::Undecided::default());
        for (mover, refused) in [(left, vec![reader, other, late]), (other, vec![other, late])] {
            let fold = fold_with_movers(&[mover]);
            let found = refused_by_verify(&report, (&fold, &[]), &verdict);
            assert_eq!(found, refused.into_iter().collect());
        }
    }

    /// WP-713 §1: an image is compared once every reader was asked about,
    /// and only a real comparison says that a reader emits the same.
    #[test]
    fn wp713_an_image_is_compared_reader_by_reader() {
        use crate::migrate_run::second::tests::said;
        let [image, other] = [1, 2].map(|n| Digest([n; 32]));
        let [same, missing, refused, unread, late] = [3, 4, 5, 6, 7].map(|n| Digest([n; 32]));
        let mut driver = Driver::new(false);
        let withheld = |driver: &Driver| driver.withholds(SetState::Accepted, Some(image));
        let first = [(same, said("equal")), (missing, said("no compiler")), (refused, said("no"))];
        driver.record(image, true, &publication::Verdict::default().held_back_by);
        driver.images.add(image, 5, [same, missing, refused, unread], first.into());
        assert!(withheld(&driver));
        driver.images.add(image, 5, [late], [(late, said("equal"))].into());
        assert!(!withheld(&driver));
        let readers = [same, missing, refused, unread, late];
        let emits = readers.map(|reader| driver.emits_the_same(image, reader));
        assert_eq!(emits, [true, false, false, false, true]);
        assert!(!driver.emits_the_same(other, same));
    }

    /// WP-794: whichever comparison accepted the image, each reader that
    /// verify cannot decide needs its own answer, and the last one counts.
    #[test]
    fn wp794_an_image_needs_the_answer_for_each_undecided_reader() {
        use crate::migrate_run::second::tests::{decide, not_read, said, same};
        let [image, reader] = [1, 2].map(|n| Digest([n; 32]));
        let mut driver = Driver::new(false);
        driver.record(image, true, &publication::Verdict::default().held_back_by);
        for (answer, withheld) in [
            (same(1), false),
            (not_read(), true),
            // WP-907: equal code that holds no moved name is an answer.
            (same(0), false),
            (said("no compiler"), true),
            (said("no"), true),
        ] {
            decide(&mut driver.images, image, reader, answer);
            assert!(driver.images.compared(image));
            assert_eq!(driver.withholds(SetState::Accepted, Some(image)), withheld);
        }
    }

    /// WP-006's golden map shard (status `diagnosed`), set to `status`.
    pub(in super::super) fn map_shard(status: Status) -> Shard {
        let json =
            slip_model::json::parse(include_bytes!("../../../slip_model/tests/golden/shard.json"))
                .unwrap();
        let mut shard = Shard::from_json(&json).unwrap();
        shard.outcome.status = status;
        shard
    }

    #[test]
    fn wp250_only_an_ok_map_of_the_same_inputs_is_a_pre_image() {
        let ok = map_shard(Status::Ok);
        assert!(usable_pre_image(Some(&ok), Some(&ok)));
        // The pre-image map job published nothing: failed, crashed, timed out.
        assert!(!usable_pre_image(None, Some(&ok)));
        assert!(!usable_pre_image(Some(&ok), None));
        // A unit that never parses.
        let diagnosed = map_shard(Status::Diagnosed);
        assert!(!usable_pre_image(Some(&diagnosed), Some(&diagnosed)));
        let mut other = ok.clone();
        other.inputs.as_mut().unwrap().pop();
        assert!(!usable_pre_image(Some(&ok), Some(&other)));
        let mut unknown = ok.clone();
        unknown.inputs = None;
        assert!(!usable_pre_image(Some(&unknown), Some(&unknown)));
    }

    /// A basis without readers, over the golden plan. No command can run.
    pub(in super::super) fn with_basis<R>(tag: &str, test: impl FnOnce(&Basis<'_>) -> R) -> R {
        use crate::args::{Invocation, parse};
        use slip_exec::store::Access;
        use slip_model::json;

        let fixture = |bytes: &[u8]| json::parse(bytes).unwrap();
        let plan =
            Plan::from_json(&fixture(include_bytes!("../../../slip_model/tests/golden/plan.json")))
                .unwrap();
        let transform = Transform::from_json(&fixture(include_bytes!(
            "../../../slip_model/tests/golden/transform-script.json"
        )))
        .unwrap();
        let ordinary = EditSet::from_json(&fixture(include_bytes!(
            "../../../slip_model/tests/golden/editset.json"
        )))
        .unwrap();
        assert_eq!(ordinary.state, SetState::Accepted);
        let command_line = [
            "migrate",
            "run",
            "--db",
            "compile_commands.json",
            "--owned",
            "/s",
            "--from",
            "legacy",
            "--to",
            "acme",
            "--site-ladders",
            "--judge-rounds",
            "2",
        ]
        .map(OsString::from);
        let Invocation::MigrateRun(args) = parse(&command_line).unwrap() else {
            panic!("migrate run")
        };
        let scratch = crate::case_scratch::Scratch::in_test_root_or_temp(tag).unwrap();
        let store = Store::open(scratch.as_ref(), Access::Exclusive).unwrap();
        test(&Basis {
            pass: None,
            store: &store,
            plan: &plan,
            plan_id: ordinary.plan,
            selected: &[],
            selection: &[],
            plan_gaps: &[],
            refused_surveys: &BTreeSet::new(),
            steps_unchecked: false,
            request: (ordinary.transform, &transform),
            round: ordinary.round,
            args: &args,
            given: "",
            ordinary: &ordinary,
            tracks: &[],
            fold: &super::super::issues::tests::fold_with_movers(&[]),
            retained: &RetainedSpellings::new(),
            heads: &HeadObligations::new(),
            refold: None,
            command_files: &super::super::command_files::CommandFiles::default(),
        })
    }
}
