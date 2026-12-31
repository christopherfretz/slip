//! Bounded D-1 passes over the same map shards and folded basis.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::sync::Arc;

use slip_apply::{Blobs as _, LineCounts};
use slip_exec::pool::{self, JobExtra};
use slip_exec::process::ProcSampler;
use slip_exec::progress;
use slip_exec::store::{Object, Store};
use slip_model::declared::Declared;
use slip_model::edits::{Place, Reason};
use slip_model::editset::{Cause, Edit, EditSet, SetState};
use slip_model::migrate::{ClassWaiver, WaiverStep};
use slip_model::overlay::Overlay;
use slip_model::transform::Transform;
use slip_model::{Digest, Observer, Phase, Plan, Shard, Status};
use slip_reduce::fold::PlanGap;
use slip_reduce::ordered::in_order;
use slip_refactor::relocate::harness::{
    DirectiveContests, STRINGIZED_SPLIT_NOTE, pins_by_class_deferring, spell_class,
    spell_rejected_codes,
};
use slip_verify::run::migration::{
    CandidateSite, JudgeInput, MigrationReason, MigrationReport, MigrationVerdict, SiteAnswer,
};

use super::census::Follows;
use super::judge_pairs;
use super::judge_sites::{self, Choice, Offers, Site};
use super::publication;
use super::second::{Images, Over, Overruled, Second};
use super::unaccepted::Unaccepted;
use super::waive::Accepted;
use super::{
    HeadObligations, RetainedSpellings, UnitTrack, commands, head_obligations, kept_spellings,
};
use crate::args::{
    DEFAULT_FINDINGS, DEFAULT_LOCATE, DigestUse, ImageArgs, MigrateRunArgs, VerifyArgs,
};
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::transform::reduce::{JudgeClaims, reduce_round_with_claims};
use crate::transform::store::{DiskFiles, StoreBlobs};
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
    pending_pairs: judge_pairs::Pairs,
    /// Whether the run publishes only an image of which verify accepts every
    /// reader: with ladders always, else once some image split a mover.
    every_reader: bool,
    /// The images that a comparison found fit for `every_reader`.
    accepted: BTreeSet<Digest>,
    /// The readers verify does not accept of the other images, for the report.
    unaccepted: BTreeMap<Digest, Unaccepted>,
    /// Whether the run publishes only an image of which what every reader's
    /// compiler emits was compared (WP-713): with ladders always.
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
            pending_pairs: BTreeMap::new(),
            every_reader: false,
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
        }
    }
}

impl Driver {
    pub fn new(site_ladders: bool, records_only: bool) -> Self {
        let needs_second = site_ladders && !records_only;
        Self { every_reader: site_ladders, needs_second, records_only, ..Self::default() }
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
        let refused = (checked, &refused, verdict);
        second.compare(&mut self.images, basis, image, inputs, round, refused)?;
        self.images.note_undecided_rows(image.0, report);
        Ok(())
    }

    /// Whether the compiler of `reader` emits the same for `image` as for
    /// the source. It is for a rule that accepts more only on that ground.
    pub fn emits_the_same(&self, image: Digest, reader: Digest) -> bool {
        self.images.same(image, reader)
    }

    /// From an image that split a mover on, the run needs every reader.
    pub(super) fn observe(&mut self, verdict: &publication::Verdict) {
        self.every_reader |= verdict.issues.iter().any(|i| i.class() == super::issues::SPLIT);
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
            && self.every_reader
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

    pub fn pair_origins(&self) -> impl Iterator<Item = &judge_pairs::Origin> {
        self.pending_pairs.keys()
    }

    fn rechecked(&self, report: &MigrationReport, tracks: &[UnitTrack]) -> bool {
        self.pending_pairs.keys().all(|(path, _)| {
            let readers = tracks.iter().filter(|track| track.inputs.contains(path));
            report.reparsed_file(path, readers.map(|track| track.observer))
        })
    }

    fn limit_pair_fallback(
        &self,
        repairs: &mut judge_pairs::Repairs,
        committed: &BTreeSet<judge_pairs::Origin>,
        pass_number: u64,
        budget: u64,
        report: &MigrationReport,
        tracks: &[UnitTrack],
    ) -> bool {
        let rechecked = self.rechecked(report, tracks);
        repairs.limit_fallback(pass_number < budget && rechecked, committed, &self.pending_pairs);
        rechecked
    }

    /// The next internal verify round of the publication gate. It shares
    /// the judge's round numbers but not its budget.
    pub fn take_gate_round(&mut self) -> Result<u64> {
        let round = self.take_round()?;
        self.gate_rounds += 1;
        Ok(round)
    }

    fn judge_passes(&self) -> u64 {
        self.next_round - FIRST_JUDGE_ROUND - self.gate_rounds
    }

    /// Ordinary runs often finish on their first pass, regardless of the
    /// configured limit. Count actual judge passes across planning rounds.
    fn take_judge_round(&mut self, store: &Store) -> Result<u64> {
        let round = self.take_round()?;
        if self.judge_passes() == 2 {
            let _ = store.enable_verify_pre();
        }
        Ok(round)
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

    pub fn accept_pairs(&mut self) -> impl Iterator<Item = judge_pairs::Origin> {
        std::mem::take(&mut self.pending_pairs).into_keys()
    }

    /// No image was authorized this round. Carry the trial's subjects into
    /// the ordinary pin loop, and withdraw its unproved directive fallbacks.
    pub fn pin_unchecked_pairs(&mut self, counts: &mut Counts) {
        let mut repairs = judge_pairs::Repairs::default();
        for subjects in std::mem::take(&mut self.pending_pairs).into_values() {
            repairs.pin(subjects);
        }
        counts.pair_pins.extend(repairs.pins);
        counts.pair_pin_none |= repairs.pin_none;
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Counts {
    pub passes: Vec<Pass>,
    pub offered_refusals: u64,
    pub joined: u64,
    pub plan: u64,
    pub post: u64,
    pub refuted: u64,
    pub unobserved: u64,
    pub blinded: u64,
    pub pre_pin: BTreeMap<String, u64>,
    pub deferred: BTreeSet<Site>,
    pub pair_fallback: BTreeSet<(Vec<u8>, u64)>,
    pub pair_pins: BTreeSet<Digest>,
    pub pair_pin_none: bool,
    pub stringized_pins: BTreeSet<Digest>,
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

impl Pass {
    pub(super) fn record_site(
        &mut self,
        site: &CandidateSite,
        answer: SiteAnswer,
        choice: &Choice<'_>,
        observers: &[MigrationVerdict],
    ) -> bool {
        let certified = choice.plan_certified();
        let plan_proof = !matches!(answer, SiteAnswer::Refuted | SiteAnswer::Blinded)
            && certified
            && site.ordinary.is_some()
            && !observers.iter().any(|o| {
                o.sites.contains(&site.location)
                    && !choice.joined.readings.contains_key(&o.observer)
            });
        if plan_proof || answer == SiteAnswer::Confirmed {
            if certified {
                self.plan += 1;
            } else {
                self.post += 1;
            }
            return true;
        }
        match answer {
            SiteAnswer::Refuted => self.refuted += 1,
            SiteAnswer::Unobserved => self.unobserved += 1,
            SiteAnswer::Blinded => self.blinded += 1,
            SiteAnswer::Confirmed => unreachable!("handled above"),
        }
        false
    }

    fn changed(&self) -> bool {
        self.refuted != 0 || self.unobserved != 0
    }

    pub(super) fn accepted(&self, rechecked: bool) -> bool {
        !self.changed() && self.blinded == 0 && rechecked
    }
}

pub(super) struct Winner {
    pub carried: Option<publication::Verdict>,
    pub set_id: Digest,
    pub set: EditSet,
    pub final_image: Option<(Digest, Arc<Overlay>, LineCounts)>,
    pub sites: BTreeSet<Site>,
    /// An accepted judged image that has a reader rejected outright, with
    /// the gate's reading of it (WP-250): it is repaired, not published.
    pub rejected: Option<(Arc<Overlay>, publication::Verdict)>,
}

/// Folds the next plan, where these units stay, before this plan is given up, and gives the other movers of this one that stay there. The error
/// is the text of a fold that refuses them.
pub(super) type Refold<'a> =
    dyn Fn(&super::sweep::Pins, &Driver) -> std::result::Result<Follows, String> + 'a;

pub(super) struct Basis<'a> {
    pub store: &'a Store,
    pub plan: &'a Plan,
    pub plan_id: Digest,
    pub selected: &'a [Observer],
    pub selection: &'a [usize],
    /// Readers the publication gate froze, read as failed maps.
    pub withheld: &'a BTreeSet<Digest>,
    /// WP-992: what the run could not plan, so that nothing is published.
    pub plan_gaps: &'a [PlanGap],
    /// The readers of them, which claim no edit.
    pub refused_surveys: &'a BTreeSet<Digest>,
    /// WP-1007: a line of the steps file could not be checked for them.
    pub steps_unchecked: bool,
    pub rollback: &'a super::rollback::Rollback,
    pub request: (Digest, &'a Transform),
    pub round: u64,
    pub args: &'a MigrateRunArgs,
    /// The text of `--policy`, as the run read it.
    pub given: &'a str,
    pub pass: Option<&'a super::passes::Base<'a>>,
    pub ordinary: &'a EditSet,
    pub directive_fallback: &'a BTreeSet<(Vec<u8>, u64)>,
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
    #[allow(clippy::too_many_lines, reason = "the pass binds one basis, image and verify report")]
    pub fn run(
        &self,
        offers: &Offers,
        observed: &BTreeSet<Digest>,
        remaining_dropped: &BTreeSet<slip_reduce::ResidueRange>,
        make_declared: impl FnOnce() -> Result<Declared>,
        driver: &mut Driver,
        err: &mut dyn Write,
    ) -> Result<(Option<Winner>, Counts)> {
        let (mut choices, offered_refusals) = offers.choices(observed, self.ordinary);
        let mut counts =
            Counts { offered_refusals, joined: choices.len() as u64, ..Counts::default() };
        if choices.is_empty()
            && (self.ordinary.state != SetState::Accepted
                || (driver.pending_pairs.is_empty() && stringized_splits(self.ordinary).is_empty()))
        {
            return Ok((None, counts));
        }
        let spent = driver.judge_passes();
        let budget = self.args.judge_rounds.saturating_sub(spent);
        if budget == 0 {
            return Ok((None, counts));
        }
        let deferred = places(self.ordinary, choices.keys());
        let hard = pins_by_class_deferring(self.ordinary, &DirectiveContests::default(), &deferred);
        counts.pre_pin = hard
            .classes
            .into_iter()
            .filter(|(class, _)| class != "spell_rejected")
            .map(|(class, (sites, _, _))| (class, sites))
            .chain(hard.spell)
            .collect();
        let candidate_ranges: BTreeSet<_> = choices
            .keys()
            .map(|site| (site.file.path.as_slice(), u64::from(site.lo), u64::from(site.hi)))
            .collect();
        let dropped = remaining_dropped
            .iter()
            .filter(|(path, lo, hi)| !candidate_ranges.contains(&(path.as_slice(), *lo, *hi)))
            .count() as u64;
        if dropped != 0 {
            counts.pre_pin.insert("rq_unemitted".to_owned(), dropped);
        }
        if !counts.pre_pin.is_empty() {
            // Build the post-pin basis before parsing any candidate. Leaving
            // an old name in a moved entity's reader would blind that reader.
            counts.deferred.extend(choices.into_keys());
            return Ok((None, counts));
        }
        let classes = refusal_classes(self.ordinary);
        let movers = self.fold.mover_units.iter().copied().collect();
        let mut make_declared = Some(make_declared);
        let mut declared = None;
        let blobs = StoreBlobs(self.store);
        let mut confirmed = BTreeMap::new();
        for pass_number in 1..=budget {
            let (ordinary_id, ordinary) = self.reduce(offers, &choices, false)?;
            let preview = ordinary.state != SetState::Accepted;
            let (set_id, set) = if preview {
                self.reduce(offers, &choices, true)?
            } else {
                (ordinary_id, ordinary)
            };
            if set.state != SetState::Accepted {
                break;
            }
            #[cfg(test)]
            let (set_id, set) = {
                let (mut id, mut set) = (set_id, set);
                super::passes::driver::lose_from(&mut id, &mut set);
                (id, set)
            };
            let kept = kept_spellings(&set, self.retained.clone())?;
            let heads = head_obligations(&set, self.heads)?;
            let mut all_kept = kept.clone();
            judge_sites::kept_spellings(&set, &choices, &mut all_kept);
            let Ok((mut overlay, line_counts)) = slip_apply::build_counted(
                &set,
                set_id,
                &DiskFiles,
                &all_kept,
                &heads,
                &mut |_, bytes| blobs.put(bytes).map(|_| ()),
            ) else {
                // Candidate geometry cannot be applied under ordinary guards.
                break;
            };
            let sites = judge_sites::bind(&set, &mut overlay, &choices, &kept);
            overlay
                .validate()
                .map_err(|e| Failure::Input(format!("migration judge overlay: {e}")))?;
            let overlay_id = self
                .store
                .publish_object(Object::Overlay, &overlay.to_bytes())
                .map_err(|e| commands::store_failure(self.store.root(), &e))?;
            let overlay = Arc::new(overlay);
            let image = Image::overlay(overlay_id, Arc::clone(&overlay));
            if declared.is_none() && !self.pre_image_gaps(driver, err)?.is_empty() {
                break;
            }
            if let Some(make) = make_declared.take() {
                let decl = make()?;
                let id = self
                    .store
                    .publish_declared(&decl.to_bytes())
                    .map_err(|e| commands::store_failure(self.store.root(), &e))?;
                declared = Some((id, decl));
            }
            let (declared_id, declared) = declared.as_ref().expect("first pass publishes DECL");
            let round = driver.take_judge_round(self.store)?;
            let (report, checked, verdict, verify_cpu_ns) = self.compare(
                (&mut *driver, round),
                (overlay_id, &image, &movers),
                (declared, *declared_id),
                (&sites, super::pending::survey(self.tracks)),
                None,
                err,
            )?;
            driver.record(overlay_id, verdict.unaccepted.is_empty(), &verdict.held_back_by);
            let mut pass = Pass {
                verify_round: round,
                verify_cpu_ns,
                overlay: overlay_id,
                preview,
                classes: classes_of(self.ordinary, choices.keys(), &classes),
                plan: 0,
                post: 0,
                refuted: 0,
                unobserved: 0,
                blinded: 0,
                unattributed: checked.unattributed.clone(),
            };
            // A partial comparison cannot drive a fallback, a pin or even a
            // preview. Return the attempted image to the publication gate.
            if !verdict.missing.is_empty() {
                counts.passes.push(pass);
                return Ok((
                    Some(Winner {
                        carried: None,
                        set_id,
                        set,
                        final_image: None,
                        sites: choices.into_keys().collect(),
                        rejected: Some((overlay, verdict)),
                    }),
                    counts,
                ));
            }
            let mut repairs = judge_pairs::repairs(&set, &overlay, &checked.ambiguity_candidates);
            let rechecked = driver.limit_pair_fallback(
                &mut repairs,
                self.directive_fallback,
                pass_number,
                budget,
                &checked,
                self.tracks,
            );
            confirmed.clear();
            let mut results = sites.iter().zip(&checked.sites);
            let mut exhausted = false;
            let mut blinded = BTreeSet::new();
            choices.retain(|physical, choice| {
                let (site, &answer) = results.next().expect("one answer per joined site");
                if pass.record_site(site, answer, choice, &checked.observers) {
                    confirmed.insert(physical.clone(), choice.clone());
                    return true;
                }
                if answer == SiteAnswer::Blinded {
                    blinded.insert(physical.clone());
                }
                let has_candidate = choice.review(answer);
                exhausted |= !has_candidate;
                has_candidate
            });
            let changed = pass.changed();
            let accepted = pass.accepted(rechecked);
            counts.refuted += pass.refuted;
            counts.unobserved += pass.unobserved;
            counts.blinded += pass.blinded;
            counts.unattributed.clone_from(&pass.unattributed);
            counts.passes.push(pass);
            if !repairs.fallback.is_empty() || !repairs.pins.is_empty() || repairs.pin_none {
                counts.pair_fallback.extend(repairs.fallback.keys().cloned());
                driver.pending_pairs.extend(repairs.fallback);
                counts.pair_pins = repairs.pins;
                counts.pair_pin_none = repairs.pin_none;
                return Ok((None, counts));
            }
            if !preview
                && !check_stringized(
                    &set,
                    self.tracks,
                    |path| report.migration_file_readers(path),
                    &checked,
                    &mut counts,
                )?
            {
                return Ok((None, counts));
            }
            if accepted && !preview {
                // WP-250: a reader rejected outright is never published. The
                // caller repairs it as the gate would, and judges again.
                if verdict.accepts() && !self.rollback.holds(&verdict, false) {
                    // An unverified choice cannot finish a rollback. Use
                    // the ordinary reduction and its publication gate.
                    break;
                }
                let carried =
                    (!verdict.carried.is_empty() && verdict.accepts()).then(|| verdict.clone());
                let rejected = (!verdict.accepts()).then(|| (overlay.clone(), verdict));
                let final_image = rejected.is_none().then_some((overlay_id, overlay, line_counts));
                if final_image.is_some() {
                    self.publish(&set, set_id)?;
                    let pass = counts.passes.last().expect("just recorded");
                    counts.plan = pass.plan;
                    counts.post = pass.post;
                }
                let sites = choices.into_keys().collect();
                return Ok((
                    Some(Winner { carried, set_id, set, final_image, sites, rejected }),
                    counts,
                ));
            }
            if exhausted {
                // Re-fold with the ordinary pins of exhausted and blinded
                // sites. Only a site with another eligible pass can wait.
                defer_surviving_sites(
                    &mut counts.deferred,
                    choices.keys(),
                    &blinded,
                    pass_number,
                    budget,
                );
                break;
            }
            if !changed || choices.is_empty() {
                break;
            }
        }
        if !confirmed.is_empty() {
            // Keep the preview out of the result. Its confirmations can
            // affect only the pins of a still-refused indivisible set.
            let (set_id, set) = self.reduce(offers, &confirmed, false)?;
            if set.state == SetState::Refused {
                self.publish(&set, set_id)?;
                let pass = counts.passes.last().expect("confirmation from a pass");
                counts.plan = pass.plan;
                counts.post = pass.post;
                return Ok((
                    Some(Winner {
                        set_id,
                        set,
                        carried: None,
                        final_image: None,
                        sites: confirmed.into_keys().collect(),
                        rejected: None,
                    }),
                    counts,
                ));
            }
        }
        Ok((None, counts))
    }

    /// Rule U accepts a reader that no edit reaches only in the judged control.
    pub(super) fn reach(&self, accept: bool) -> crate::verify_cmd::Migration<'_> {
        crate::verify_cmd::Migration {
            command_files: self.command_files,
            accept,
            verdicts: true,
            moved: Some((&self.args.from, &self.args.to)),
            outcome_digest: self.args.outcome_digest != DigestUse::Off,
            spelling_query: self.args.spelling_query,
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
            strict_patterns: true,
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
            (self.fold, self.tracks),
        )?;
        driver.observe(&verdict);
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

    fn reduce(
        &self,
        offers: &Offers,
        choices: &BTreeMap<Site, Choice<'_>>,
        preview: bool,
    ) -> Result<(Digest, EditSet)> {
        let alternatives = offers.alternatives(choices);
        let (id, set, _) =
            commands::with_reduce_threads(&self.args.run, self.selection.len(), |threads| {
                reduce_round_with_claims(
                    self.store,
                    self.plan_id,
                    self.plan,
                    self.round,
                    self.selection,
                    self.request,
                    threads,
                    None,
                    Some(&JudgeClaims { alternatives: &alternatives, preview, ladders: None }),
                    Some(self.withheld),
                )
            })
            .map_err(crate::transform::failure)?;
        Ok((id, set))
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
            let worker = commands::worker_command(run)?;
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

/// Evidence that also lists the files each reader opened.
pub(super) fn evidence_with_inputs() -> Evidence {
    Evidence { inputs: Some(BTreeMap::new()), ..Evidence::new() }
}

/// Join the planner's receipt to the replacement that actually survived reduce.
pub(super) fn stringized_splits(set: &EditSet) -> Vec<&Edit> {
    let sites: BTreeSet<_> = set
        .reports
        .iter()
        .filter_map(|row| {
            (row.report.message == STRINGIZED_SPLIT_NOTE).then_some(row.report.place).flatten()
        })
        .collect();
    if sites.is_empty() {
        return Vec::new();
    }
    set.edits
        .iter()
        .filter(|edit| sites.contains(&Place { file: edit.file, lo: edit.lo, hi: edit.hi }))
        .collect()
}

impl Counts {
    fn pin_stringized(&mut self, edit: &Edit) -> Result<()> {
        if edit.subjects.is_empty() {
            return Err(Failure::Input("migration judge: stringized split has no subjects".into()));
        }
        self.stringized_pins.extend(edit.subjects.iter().copied());
        Ok(())
    }

    /// An exact pass can isolate the failed readers. If we never got that
    /// far, every guarded edit in a publishable image needs its ordinary
    /// pins. Refused reductions already require another fold.
    pub fn pin_unchecked_stringized(&mut self, set: &EditSet) -> Result<bool> {
        if self.stringized_pins.is_empty() && set.state == SetState::Accepted {
            for edit in stringized_splits(set) {
                self.pin_stringized(edit)?;
            }
        }
        Ok(!self.stringized_pins.is_empty())
    }
}

fn check_stringized<'a, I: Iterator<Item = Digest>>(
    set: &'a EditSet,
    tracks: &[UnitTrack],
    post_readers: impl Fn(&'a [u8]) -> I,
    migration: &MigrationReport,
    counts: &mut Counts,
) -> Result<bool> {
    let mismatches: BTreeSet<_> = migration
        .observers
        .iter()
        .filter(|row| {
            migration.unattributed.contains(&row.observer)
                && row.reasons.contains(&MigrationReason::Mismatch)
        })
        .map(|row| row.observer)
        .collect();
    let mut checked = true;
    for edit in stringized_splits(set) {
        let path = &set.files[edit.file as usize].path;
        let readers = tracks.iter().filter(|t| t.inputs.contains(path)).map(|t| t.observer);
        if !migration.reparsed_file(path, readers.clone())
            || (!mismatches.is_empty()
                && readers.chain(post_readers(path)).any(|reader| mismatches.contains(&reader)))
        {
            counts.pin_stringized(edit)?;
            checked = false;
        }
    }
    Ok(checked)
}

/// Project exact candidate sites into the current reduction's file table.
pub(super) fn places<'a>(
    set: &EditSet,
    sites: impl IntoIterator<Item = &'a Site>,
) -> BTreeSet<Place> {
    sites.into_iter().filter_map(|site| judge_sites::place(set, site)).collect()
}

fn refusal_classes(set: &EditSet) -> BTreeMap<Place, String> {
    let codes = spell_rejected_codes(set);
    set.refusals
        .iter()
        .filter(|r| r.macro_site.is_none())
        .filter_map(|r| {
            let place = Place { file: r.file?, lo: r.lo, hi: r.hi };
            let class = match (r.cause, r.reason) {
                (Cause::SiteRefused, Reason::SpellRejected) => spell_class(codes.get(&place)),
                (Cause::SiteRefused, reason) => reason.name().to_owned(),
                (cause, _) => cause.name().to_owned(),
            };
            Some((place, class))
        })
        .collect()
}

fn classes_of<'a>(
    set: &EditSet,
    sites: impl IntoIterator<Item = &'a Site>,
    classes: &BTreeMap<Place, String>,
) -> BTreeMap<String, u64> {
    let mut totals = BTreeMap::new();
    for at in places(set, sites) {
        if let Some(class) = classes.get(&at) {
            *totals.entry(class.clone()).or_default() += 1;
        }
    }
    totals
}

fn defer_surviving_sites<'a>(
    deferred: &mut BTreeSet<Site>,
    choices: impl Iterator<Item = &'a Site>,
    blinded: &BTreeSet<Site>,
    pass_number: u64,
    budget: u64,
) {
    if pass_number < budget {
        deferred.extend(choices.filter(|site| !blinded.contains(*site)).cloned());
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
    fn wp483_publication_gates_do_not_advance_the_ordinary_cache() {
        let scratch = crate::case_scratch::Scratch::in_test_root_or_temp("judge-cache").unwrap();
        let store = Store::open(scratch.as_ref(), slip_exec::store::Access::Exclusive).unwrap();
        let mut driver = Driver::default();
        driver.take_gate_round().unwrap();
        assert!(store.verify_pre().is_none());
        driver.take_judge_round(&store).unwrap();
        driver.take_gate_round().unwrap();
        assert!(store.verify_pre().is_none());
        driver.take_judge_round(&store).unwrap();
        assert!(store.verify_pre().is_some());
        driver.take_gate_round().unwrap();
        assert!(store.verify_pre().is_some());
    }

    #[test]
    fn wp571_only_an_image_with_every_reader_accepted_publishes() {
        use super::super::issues::{Issue, SPLIT, Source};
        let [refused, accepted] = [1, 2].map(|n| Digest([n; 32]));
        let mut driver = Driver::default();
        let mut verdict = publication::Verdict::default();
        driver.observe(&verdict);
        driver.record(refused, false, &verdict.held_back_by);
        let withholds = |driver: &Driver, id| driver.withholds(SetState::Accepted, id);
        assert!(!withholds(&driver, Some(refused)) && !withholds(&driver, None));
        verdict.issues.push(Issue::new(SPLIT, Source::Missing, vec![]));
        driver.observe(&verdict);
        driver.record(accepted, true, &verdict.held_back_by);
        assert!(!withholds(&driver, Some(accepted)));
        assert!(withholds(&driver, Some(refused)) && withholds(&driver, None));
        // A refused set publishes nothing already, for a reason of its own.
        assert!(!driver.withholds(SetState::Refused, None));
        // With ladders no split is needed.
        let mut ladders = Driver::new(true, false);
        assert!(withholds(&ladders, None));
        ladders.record(refused, false, &verdict.held_back_by);
        ladders.record(accepted, true, &verdict.held_back_by);
        // Verify's answer alone is not enough with ladders (WP-713 §1).
        assert!(withholds(&ladders, Some(refused)) && withholds(&ladders, Some(accepted)));
        ladders.images.add(accepted, 0, [], BTreeMap::new());
        assert!(withholds(&ladders, Some(refused)) && !withholds(&ladders, Some(accepted)));
        assert!(!withholds(&Driver::new(false, false), None));
    }

    /// WP-713 §1: both callers of [`Driver::compare`] leave out a reader with
    /// a stale row of a split mover, also if nothing else refuses it.
    #[test]
    fn wp713_a_split_reader_is_not_asked_about() {
        use super::super::issues::tests::fold_with_movers;
        let [reader, left, other, late] = [1, 4, 8, 9].map(|n| Digest([n; 32]));
        let (report, ..) = judge_sites::tests::stale_reader(reader, left);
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
        let mut driver = Driver::new(true, false);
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
        let mut driver = Driver::new(true, false);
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

    fn guarded_set() -> EditSet {
        let mut set = EditSet::from_json(
            &slip_model::json::parse(include_bytes!(
                "../../../slip_model/tests/golden/editset.json"
            ))
            .unwrap(),
        )
        .unwrap();
        let edit = &set.edits[0];
        assert!(!edit.subjects.is_empty());
        let note = &mut set.reports[0].report;
        note.place = Some(Place { file: edit.file, lo: edit.lo, hi: edit.hi });
        note.message = STRINGIZED_SPLIT_NOTE.to_vec();
        set
    }

    #[test]
    fn wp218_skipped_guard_pins_only_surviving_edits_and_requires_subjects() {
        let mut set = guarded_set();
        let mut counts = Counts::default();
        set.state = SetState::Refused;
        assert!(!counts.pin_unchecked_stringized(&set).unwrap());
        set.state = SetState::Accepted;
        assert!(counts.pin_unchecked_stringized(&set).unwrap());
        assert_eq!(counts.stringized_pins, set.edits[0].subjects.iter().copied().collect());
        set.edits[0].subjects.clear();
        assert!(Counts::default().pin_unchecked_stringized(&set).is_err());
        set.edits.remove(0);
        assert!(!Counts::default().pin_unchecked_stringized(&set).unwrap());
    }

    #[test]
    fn wp218_stringized_checks_mismatches_in_new_post_image_readers() {
        use slip_verify::run::{RunVerdict, migration::MigrationTier};

        let set = guarded_set();
        let path = &set.files[set.edits[0].file as usize].path;
        let pre = Digest([1; 32]);
        let post = Digest([2; 32]);
        let tracks = [UnitTrack {
            observer: pre,
            main_path: path.clone(),
            pending_sites: None,
            round0_status: Status::Ok,
            inputs: BTreeSet::from([path.clone()]),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            udir_witness: BTreeMap::new(),
            rounds: vec![],
        }];
        let report = MigrationReport {
            verdict: RunVerdict::NotVerified,
            run_wide_failure: false,
            observers: vec![MigrationVerdict {
                observer: post,
                tier: MigrationTier::Unverified,
                reasons: BTreeSet::from([MigrationReason::Mismatch]),
                sites: BTreeSet::new(),
            }],
            sites: vec![],
            base_readers: BTreeMap::new(),
            unattributed: BTreeSet::from([post]),
            ambiguity_candidates: BTreeSet::new(),
            parsed_readers: BTreeSet::from([pre, post]),
            failed_spellings: BTreeSet::new(),
            unparsed_files: BTreeSet::new(),
        };
        let mut counts = Counts::default();
        let unrelated = |_: &[u8]| std::iter::once(pre);
        assert!(check_stringized(&set, &tracks, unrelated, &report, &mut counts).unwrap());
        assert!(counts.stringized_pins.is_empty());
        let reads_edit = |file: &[u8]| (file == path).then_some(post).into_iter();
        assert!(!check_stringized(&set, &tracks, reads_edit, &report, &mut counts).unwrap());
        assert_eq!(counts.stringized_pins, set.edits[0].subjects.iter().copied().collect());
    }

    #[test]
    fn wp438_failed_refold_reader_prevents_publication_and_releases_pair_pins() {
        use slip_verify::run::RunVerdict;

        let edited = b"/refolded.h".to_vec();
        let unrelated = b"/unrelated.cpp".to_vec();
        let reader = Digest([1; 32]);
        let other = Digest([2; 32]);
        let subject = Digest([3; 32]);
        let track = |observer, path: Vec<u8>| UnitTrack {
            observer,
            main_path: path.clone(),
            pending_sites: None,
            round0_status: Status::Ok,
            inputs: BTreeSet::from([path]),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            udir_witness: BTreeMap::new(),
            rounds: vec![],
        };
        let tracks = [track(reader, edited.clone()), track(other, unrelated)];
        let mut driver = Driver::default();
        driver.pending_pairs.insert((edited.clone(), 5), BTreeSet::from([subject]));
        let mut report = MigrationReport {
            verdict: RunVerdict::NotVerified,
            run_wide_failure: true,
            observers: vec![],
            sites: vec![],
            base_readers: BTreeMap::new(),
            unattributed: BTreeSet::from([other]),
            ambiguity_candidates: BTreeSet::new(),
            parsed_readers: BTreeSet::from([reader]),
            failed_spellings: BTreeSet::new(),
            unparsed_files: BTreeSet::new(),
        };
        let pass = Pass {
            verify_round: FIRST_JUDGE_ROUND + 1,
            verify_cpu_ns: 0,
            overlay: subject,
            preview: false,
            classes: BTreeMap::new(),
            plan: 0,
            post: 0,
            refuted: 0,
            unobserved: 0,
            blinded: 0,
            unattributed: BTreeSet::new(),
        };
        assert!(pass.accepted(driver.rechecked(&report, &tracks)));

        report.parsed_readers = BTreeSet::from([other]);
        report.unparsed_files.insert(edited);
        report.unattributed = BTreeSet::from([reader]);
        assert!(!pass.accepted(driver.rechecked(&report, &tracks)));
        let mut counts = Counts::default();
        driver.pin_unchecked_pairs(&mut counts);
        assert_eq!(counts.pair_pins, BTreeSet::from([subject]));
        assert!(driver.pending_pairs.is_empty());
    }

    #[test]
    fn wp438_failed_recheck_pins_new_pair_despite_remaining_budget() {
        use slip_verify::run::RunVerdict;

        let prior = (b"/previous.cpp".to_vec(), 5);
        let next = (b"/next.cpp".to_vec(), 7);
        let prior_subject = Digest([1; 32]);
        let next_subject = Digest([2; 32]);
        let reader = Digest([3; 32]);
        let tracks = [UnitTrack {
            observer: reader,
            main_path: prior.0.clone(),
            pending_sites: None,
            round0_status: Status::Ok,
            inputs: BTreeSet::from([prior.0.clone()]),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            udir_witness: BTreeMap::new(),
            rounds: vec![],
        }];
        let report = MigrationReport {
            verdict: RunVerdict::NotVerified,
            run_wide_failure: true,
            observers: vec![],
            sites: vec![],
            base_readers: BTreeMap::new(),
            unattributed: BTreeSet::from([reader]),
            ambiguity_candidates: BTreeSet::new(),
            parsed_readers: BTreeSet::new(),
            failed_spellings: BTreeSet::new(),
            unparsed_files: BTreeSet::from([prior.0.clone()]),
        };
        let mut driver = Driver::default();
        driver.pending_pairs.insert(prior, BTreeSet::from([prior_subject]));
        let mut repairs = judge_pairs::Repairs {
            fallback: BTreeMap::from([(next, BTreeSet::from([next_subject]))]),
            ..judge_pairs::Repairs::default()
        };
        let rechecked =
            driver.limit_pair_fallback(&mut repairs, &BTreeSet::new(), 1, 2, &report, &tracks);
        assert!(repairs.fallback.is_empty());
        assert_eq!(repairs.pins, BTreeSet::from([next_subject]));
        assert!(!rechecked);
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
            withheld: &BTreeSet::new(),
            plan_gaps: &[],
            refused_surveys: &BTreeSet::new(),
            steps_unchecked: false,
            rollback: &super::super::rollback::Rollback::default(),
            request: (ordinary.transform, &transform),
            round: ordinary.round,
            args: &args,
            given: "",
            ordinary: &ordinary,
            directive_fallback: &BTreeSet::new(),
            tracks: &[],
            fold: &super::super::issues::tests::fold_with_movers(&[]),
            retained: &RetainedSpellings::new(),
            heads: &HeadObligations::new(),
            refold: None,
            command_files: &super::super::command_files::CommandFiles::default(),
        })
    }

    #[test]
    fn wp438_pending_pair_checks_the_ordinary_image_without_spelling_offers() {
        with_basis("wp438-no-offers", |basis| {
            let path = b"/s/a.cc".to_vec();
            let mut driver = Driver::default();
            let run = |driver: &mut Driver| {
                let (winner, counts) = basis
                    .run(
                        &Offers::default(),
                        &BTreeSet::new(),
                        &BTreeSet::from([(path.clone(), 10, 12)]),
                        || panic!("preflight must stop before building the declared image"),
                        driver,
                        &mut Vec::new(),
                    )
                    .unwrap();
                assert!(winner.is_none());
                counts.pre_pin
            };
            assert!(run(&mut driver).is_empty());
            let subject = BTreeSet::from([basis.ordinary.basis]);
            driver.pending_pairs.insert((path.clone(), 5), subject);
            assert_eq!(run(&mut driver).get("rq_unemitted"), Some(&1));
        });
    }

    #[test]
    fn wp438_only_defers_a_sibling_while_another_pass_remains() {
        let site = |lo| Site {
            file: Arc::new(slip_model::FileRef {
                path: b"/case.cpp".to_vec(),
                size: 20,
                content: Digest([1; 32]),
            }),
            lo,
            hi: lo + 1,
        };
        let choices = [site(1), site(2)];
        let blinded = BTreeSet::from([choices[1].clone()]);
        let mut deferred = BTreeSet::new();
        defer_surviving_sites(&mut deferred, choices.iter(), &blinded, 2, 2);
        assert!(deferred.is_empty());
        defer_surviving_sites(&mut deferred, choices.iter(), &blinded, 1, 2);
        assert_eq!(deferred, BTreeSet::from([choices[0].clone()]));
    }

    #[test]
    fn wp438_limit_pair_fallback_respects_budget_and_requires_all_readers() {
        use slip_verify::run::RunVerdict;

        let path = b"/shared.h".to_vec();
        let origin = (path.clone(), 7);
        let subject = Digest([4; 32]);
        let r1 = Digest([1; 32]);
        let r2 = Digest([2; 32]);
        let track = |observer| UnitTrack {
            observer,
            main_path: path.clone(),
            pending_sites: None,
            round0_status: Status::Ok,
            inputs: BTreeSet::from([path.clone()]),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            udir_witness: BTreeMap::new(),
            rounds: vec![],
        };
        let tracks = [track(r1), track(r2)];
        let report_both = MigrationReport {
            verdict: RunVerdict::NotVerified,
            run_wide_failure: false,
            observers: vec![],
            sites: vec![],
            base_readers: BTreeMap::new(),
            unattributed: BTreeSet::new(),
            ambiguity_candidates: BTreeSet::new(),
            parsed_readers: BTreeSet::from([r1, r2]),
            failed_spellings: BTreeSet::new(),
            unparsed_files: BTreeSet::new(),
        };

        // Budget allows another pass: fallback stays queued and pins remain empty.
        let mut driver = Driver::default();
        let mut fits = judge_pairs::Repairs {
            fallback: BTreeMap::from([(origin.clone(), BTreeSet::from([subject]))]),
            ..judge_pairs::Repairs::default()
        };
        assert!(driver.limit_pair_fallback(
            &mut fits,
            &BTreeSet::new(),
            1,
            2,
            &report_both,
            &tracks
        ));
        assert_eq!(fits.fallback.len(), 1);
        assert!(fits.pins.is_empty());

        // Budget exhausted (`used == limit`): fallback converts to subject pins.
        let mut full = judge_pairs::Repairs {
            fallback: BTreeMap::from([(origin.clone(), BTreeSet::from([subject]))]),
            ..judge_pairs::Repairs::default()
        };
        assert!(driver.limit_pair_fallback(
            &mut full,
            &BTreeSet::new(),
            1,
            1,
            &report_both,
            &tracks
        ));
        assert!(full.fallback.is_empty());
        assert_eq!(full.pins, BTreeSet::from([subject]));

        // A pending pair requires every reader of the file to have reparsed.
        driver.pending_pairs.insert(origin, BTreeSet::from([subject]));
        let mut partial_report = report_both.clone();
        partial_report.parsed_readers = BTreeSet::from([r1]);
        assert!(!driver.rechecked(&partial_report, &tracks));
        assert!(driver.rechecked(&report_both, &tracks));
    }
}
