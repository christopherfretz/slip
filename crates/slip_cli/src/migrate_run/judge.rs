//! Bounded D-1 passes over the same map shards and folded basis.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::sync::Arc;

use slip_apply::{Blobs as _, LineCounts};
use slip_exec::pool::{self, JobExtra};
use slip_exec::process::ProcSampler;
use slip_exec::store::{Object, Store};
use slip_model::declared::Declared;
use slip_model::edits::{Place, Reason};
use slip_model::editset::{Cause, EditSet, SetState};
use slip_model::forwarders::{BridgeLimit, BridgePair};
use slip_model::overlay::Overlay;
use slip_model::transform::Transform;
use slip_model::{Digest, Observer, Phase, Plan, Shard, Status};
use slip_refactor::relocate::harness::{
    DirectiveContests, pins_by_class_deferring, spell_class, spell_rejected_codes,
};
use slip_verify::run::migration::{
    CandidateSite, JudgeInput, MigrationReason, MigrationReport, MigrationVerdict, SiteAnswer,
};

use super::judge_pairs;
use super::judge_sites::{self, Choice, Offers, Site};
use super::{
    HeadObligations, RetainedSpellings, UnitTrack, commands, head_obligations, kept_spellings,
};
use crate::args::{DEFAULT_FINDINGS, DEFAULT_LOCATE, ImageArgs, MigrateRunArgs, VerifyArgs};
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::transform::reduce::{JudgeClaims, reduce_round_with_claims};
use crate::transform::store::{DiskFiles, StoreBlobs};

/// Keeps internal judge map and verify shards outside ordinary rounds.
pub(super) const FIRST_JUDGE_ROUND: u64 = 1 << 63;

pub(super) struct Driver {
    next_round: u64,
    ladder_spent: u64,
    forwarder_spent: u64,
    proved: BTreeSet<super::forwarders::ProofKey>,
    rungs: BTreeMap<Site, judge_sites::RungProgress>,
    lift: bool,
    pre_ready: Option<bool>,
    pending_pairs: judge_pairs::Pairs,
}

impl Default for Driver {
    fn default() -> Self {
        Self {
            next_round: FIRST_JUDGE_ROUND,
            ladder_spent: 0,
            forwarder_spent: 0,
            proved: BTreeSet::new(),
            rungs: BTreeMap::new(),
            lift: false,
            pre_ready: None,
            pending_pairs: BTreeMap::new(),
        }
    }
}

impl Driver {
    pub(super) fn take_verify_round(&mut self) -> Result<u64> {
        let round = self.next_round;
        self.next_round = round
            .checked_add(1)
            .ok_or_else(|| Failure::Input("migration judge round exceeds u64".into()))?;
        Ok(round)
    }

    pub(super) fn next_stage(self) -> Self {
        Self {
            next_round: self.next_round,
            pre_ready: self.pre_ready,
            lift: true,
            ..Self::default()
        }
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
    pub ladder_passes: u64,
    pub forwarder_passes: u64,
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
    pub unattributed: BTreeSet<Digest>,
    pub diagnosed_readers: BTreeSet<Digest>,
    pub diagnosed_files: BTreeSet<Vec<u8>>,
    pub forwarder_refusals: BTreeMap<BridgePair, BridgeLimit>,
    pub forwarder_uses: super::forwarders::Uses,
    pub forwarder_targets: super::forwarders::Targets,
}

#[derive(Clone, Debug)]
pub(super) struct Pass {
    pub verify_round: u64,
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
    pub set_id: Digest,
    pub set: EditSet,
    pub final_image: Option<(Digest, Arc<Overlay>, LineCounts)>,
    pub sites: BTreeSet<Site>,
}

pub(super) struct Basis<'a> {
    pub store: &'a Store,
    pub plan: &'a Plan,
    pub plan_id: Digest,
    pub selected: &'a [Observer],
    pub selection: &'a [usize],
    pub request: (Digest, &'a Transform),
    pub round: u64,
    pub args: &'a MigrateRunArgs,
    pub ordinary: &'a EditSet,
    pub directive_fallback: &'a BTreeSet<(Vec<u8>, u64)>,
    pub tracks: &'a [UnitTrack],
    pub retained: &'a RetainedSpellings,
    pub heads: &'a HeadObligations,
    pub forwarders: &'a super::forwarders::Forwarders,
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
        choices.retain(|site, choice| {
            driver.rungs.get(site).is_none_or(|previous| choice.resume(previous))
        });
        let mut counts =
            Counts { offered_refusals, joined: choices.len() as u64, ..Counts::default() };
        if !driver.lift
            && choices.is_empty()
            && self.forwarders.is_empty()
            && (driver.pending_pairs.is_empty() || self.ordinary.state != SetState::Accepted)
        {
            return Ok((None, counts));
        }
        let remaining = self.args.judge_rounds.saturating_sub(driver.ladder_spent);
        let mut budget = remaining;
        if budget == 0 {
            if !driver.lift || self.ordinary.state != SetState::Accepted {
                return Ok((None, counts));
            }
            // An exact certification is required even with D-1 disabled or
            // exhausted. That pass cannot authorize any D-1 alternatives.
            choices.clear();
            budget = 1;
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
            let kept = kept_spellings(&set, self.retained.clone())?;
            let heads = head_obligations(&set, self.heads)?;
            let mut all_kept = kept.clone();
            judge_sites::kept_spellings(&set, &choices, &mut all_kept);
            let mut forwarder_image = self.forwarders.image();
            let Ok((mut overlay, line_counts)) = slip_apply::build_counted(
                &set,
                set_id,
                &DiskFiles,
                &all_kept,
                &heads,
                &mut |file, bytes| {
                    forwarder_image.bind_file(file, bytes);
                    blobs.put(bytes).map(|_| ())
                },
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
            if declared.is_none() && !self.ready_pre_image(driver, err)? {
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
            let round = driver.take_verify_round()?;
            let args = VerifyArgs {
                plan: OsString::from(self.plan_id.to_string()),
                round,
                declared: None,
                image: ImageArgs::default(),
                overlay: Some(overlay_id),
                findings: DEFAULT_FINDINGS,
                locate: DEFAULT_LOCATE,
                report: None,
                strict_names: false,
                strict_strings: false,
                strict_patterns: true,
                harness_selection: None,
                run: self.args.run.clone(),
            };
            let (_, report) = crate::verify_cmd::verify_pass(
                &args,
                self.store,
                (self.plan, self.plan_id),
                (declared, *declared_id),
                &image,
                self.selected,
                FIRST_JUDGE_ROUND,
                true,
                err,
            )?;
            let checked = report
                .migration_verdicts(JudgeInput {
                    plan: self.plan_id,
                    declared: *declared_id,
                    round,
                    overlay: overlay_id,
                    sites: &sites,
                })
                .ok_or_else(|| {
                    Failure::Input("migration judge is missing its exact-image report".into())
                })?;
            let diagnosed = forwarder_image.diagnosed(&overlay, &checked);
            let assessment = forwarder_image.refusals(&overlay, &checked, self.tracks);
            driver.proved.extend(assessment.proved);
            counts.forwarder_refusals.clone_from(&diagnosed);
            counts.diagnosed_readers.clear();
            counts.diagnosed_files.clear();
            let mut readers_blinded_by_forwarders = BTreeSet::new();
            if driver.lift {
                for (&reader, errors) in &checked.parse_diagnostics {
                    if forwarder_image.all_errors_in_refuted_statements(
                        &overlay,
                        errors.total,
                        checked.forwarder_diagnostics.get(&reader).map_or(&[], Vec::as_slice),
                        &diagnosed,
                    ) {
                        readers_blinded_by_forwarders.insert(reader);
                        continue;
                    }
                    counts.diagnosed_readers.insert(reader);
                    counts.diagnosed_files.extend(errors.unchanged_files.iter().cloned());
                    counts.diagnosed_files.extend(errors.overlay_points.iter().filter_map(
                        |&(file, offset)| {
                            let file = overlay.files.get(file)?;
                            let in_edit = file
                                .spans
                                .iter()
                                .any(|s| s.post_lo <= offset && offset < s.post_hi);
                            (!in_edit).then(|| file.path.clone())
                        },
                    ));
                }
                // A known unparsed reader with no complete physical attribution
                // must still prevent this exact lift image from being published.
                counts.diagnosed_readers.extend(checked.observers.iter().filter_map(|row| {
                    (row.reasons.contains(&MigrationReason::NotParsed)
                        && !readers_blinded_by_forwarders.contains(&row.observer))
                    .then_some(row.observer)
                }));
            }
            counts.forwarder_uses.clone_from(&checked.forwarder_uses);
            counts.forwarder_targets = forwarder_image.targets(&checked);
            let mut repairs = judge_pairs::repairs(&set, &overlay, &checked.ambiguity_candidates);
            let rechecked = driver.limit_pair_fallback(
                &mut repairs,
                self.directive_fallback,
                pass_number,
                budget.saturating_add(u64::from(driver.lift && !diagnosed.is_empty())),
                &checked,
                self.tracks,
            );
            let mut pass = Pass {
                verify_round: round,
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
            confirmed.clear();
            let mut results = sites.iter().zip(&checked.sites);
            let mut exhausted = false;
            let mut blinded = BTreeSet::new();
            let mut blamed = BTreeSet::new();
            choices.retain(|physical, choice| {
                let (site, &answer) = results.next().expect("one answer per joined site");
                let blinding_readers = || {
                    checked.observers.iter().filter(|row| {
                        row.reasons.contains(&MigrationReason::SiteBlinded)
                            && row.sites.contains(&site.location)
                    })
                };
                let blinded_by_forwarder = answer == SiteAnswer::Blinded
                    && blinding_readers().next().is_some()
                    && blinding_readers()
                        .all(|row| readers_blinded_by_forwarders.contains(&row.observer));
                if driver.lift
                    && (self.forwarders.mentions_refuted_pair(physical, &diagnosed)
                        || blinded_by_forwarder)
                {
                    blamed.insert(physical.clone());
                    return true;
                }
                if pass.record_site(site, answer, choice, &checked.observers) {
                    confirmed.insert(physical.clone(), choice.clone());
                    return true;
                }
                if answer == SiteAnswer::Blinded {
                    blinded.insert(physical.clone());
                } else if driver.lift {
                    driver.rungs.insert(physical.clone(), choice.after_refutation());
                }
                let has_candidate = choice.review(answer);
                exhausted |= !has_candidate;
                has_candidate
            });
            let changed = pass.changed();
            let repairs_pending =
                !repairs.fallback.is_empty() || !repairs.pins.is_empty() || repairs.pin_none;
            let accepted = pass.accepted(rechecked);
            // The final gate checks all emitted statements, including ones
            // never attempted in a previous pass. An ordinary parse repair
            // gets a chance before its missing receipts are charged to them.
            if accepted
                && !preview
                && !repairs_pending
                && counts.forwarder_refusals.is_empty()
                && counts.diagnosed_readers.is_empty()
                && !self.forwarders.is_empty()
            {
                counts.forwarder_refusals = assessment.refused;
            }
            let refuted = !counts.forwarder_refusals.is_empty();
            if refuted {
                if driver.forwarder_spent >= self.args.forwarder_rounds {
                    counts
                        .forwarder_refusals
                        .extend(self.forwarders.unproved_pairs(&driver.proved));
                }
                driver.forwarder_spent = driver.forwarder_spent.saturating_add(1);
                counts.forwarder_passes = driver.forwarder_spent;
            } else if remaining != 0 && (!driver.lift || !sites.is_empty() || repairs_pending) {
                driver.ladder_spent += 1;
            }
            counts.refuted += pass.refuted;
            counts.unobserved += pass.unobserved;
            counts.blinded += pass.blinded;
            counts.unattributed.clone_from(&pass.unattributed);
            counts.ladder_passes = driver.ladder_spent;
            if refuted {
                // These claims are useful for deciding which ordinary pins
                // to take. The exact candidate is still withheld.
                counts.plan = pass.plan;
                counts.post = pass.post;
                counts.deferred.extend(confirmed.keys().cloned());
                counts.deferred.extend(blamed);
                defer_surviving_sites(&mut counts.deferred, choices.keys(), &blinded, 0, remaining);
            }
            counts.passes.push(pass);
            if !repairs.fallback.is_empty() || !repairs.pins.is_empty() || repairs.pin_none {
                counts.pair_fallback.extend(repairs.fallback.keys().cloned());
                driver.pending_pairs.extend(repairs.fallback);
                counts.pair_pins = repairs.pins;
                counts.pair_pin_none = repairs.pin_none;
                return Ok((None, counts));
            }
            if refuted {
                return Ok((None, counts));
            }
            if accepted && !preview && counts.diagnosed_readers.is_empty() {
                self.publish(&set, set_id)?;
                let pass = counts.passes.last().expect("just recorded");
                counts.plan = pass.plan;
                counts.post = pass.post;
                return Ok((
                    Some(Winner {
                        set_id,
                        set,
                        final_image: Some((overlay_id, overlay, line_counts)),
                        sites: choices.into_keys().collect(),
                    }),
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
                        final_image: None,
                        sites: confirmed.into_keys().collect(),
                    }),
                    counts,
                ));
            }
        }
        Ok((None, counts))
    }

    fn reduce(
        &self,
        offers: &Offers,
        choices: &BTreeMap<Site, Choice<'_>>,
        preview: bool,
    ) -> Result<(Digest, EditSet)> {
        let alternatives = offers.alternatives(choices);
        let (id, set, _) = reduce_round_with_claims(
            self.store,
            self.plan_id,
            self.plan,
            self.round,
            self.selection,
            self.request,
            self.args.run.jobs.unwrap_or(1).max(1),
            None,
            Some(&JudgeClaims { alternatives: &alternatives, preview }),
        )
        .map_err(crate::transform::failure)?;
        Ok((id, set))
    }

    fn publish(&self, set: &EditSet, set_id: Digest) -> Result<()> {
        let stored = self
            .store
            .publish_object(Object::EditSet, &set.to_bytes())
            .map_err(|e| commands::store_failure(self.store.root(), &e))?;
        debug_assert_eq!(stored, set_id);
        Ok(())
    }

    fn ready_pre_image(&self, driver: &mut Driver, err: &mut dyn Write) -> Result<bool> {
        // The survey has the forward namespace rule. Verify compares the
        // post-image under its inverse rule against an ordinary unruled map.
        if driver.pre_ready.is_none() {
            let run = &self.args.run;
            let tokens = commands::token_pool(run.jobs);
            let options = commands::pool_options(run, tokens.jobs(), err);
            let worker = commands::worker_command(run)?;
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
            driver.pre_ready = Some(
                self.selected.iter().all(|o| published.get(&o.id).is_some_and(Option::is_some)),
            );
        }
        if driver.pre_ready == Some(false) {
            return Ok(false);
        }
        for observer in self.selected {
            let read = |round| -> Result<Option<Shard>> {
                self.store
                    .read_shard(&self.plan_id, Phase::Map, round, &observer.id)
                    .map_err(|e| commands::store_failure(self.store.root(), &e))?
                    .map(|bytes| Shard::from_bytes(&bytes))
                    .transpose()
                    .map_err(|e| Failure::Input(format!("migration judge pre-image: {e}")))
            };
            let (Some(pre), Some(basis)) = (read(FIRST_JUDGE_ROUND)?, read(self.round)?) else {
                return Ok(false);
            };
            if pre.outcome.status != Status::Ok
                || pre.inputs.is_none()
                || pre.inputs != basis.inputs
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrate_run::forwarders::Forwarders;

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
            round0_status: Status::Ok,
            inputs: BTreeSet::from([path]),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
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
            unattributed: BTreeSet::from([other]),
            ambiguity_candidates: BTreeSet::new(),
            parsed_readers: BTreeSet::from([reader]),
            unparsed_files: BTreeSet::new(),
            post_file_readers: BTreeMap::new(),
            forwarder_diagnostic_points: BTreeSet::new(),
            forwarder_diagnostics: BTreeMap::new(),
            parse_diagnostics: BTreeMap::new(),
            forwarder_comparison_keys: BTreeSet::new(),
            forwarder_incomplete_comparisons: BTreeSet::new(),
            forwarder_refusals: BTreeMap::new(),
            forwarder_refutations: BTreeMap::new(),
            forwarder_observations: BTreeMap::new(),
            forwarder_uses: BTreeMap::new(),
            forwarder_chains: BTreeMap::new(),
            forwarder_sites: BTreeMap::new(),
        };
        let pass = Pass {
            verify_round: FIRST_JUDGE_ROUND + 1,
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
            round0_status: Status::Ok,
            inputs: BTreeSet::from([prior.0.clone()]),
            refusal_reasons: BTreeSet::new(),
            proposed_edits_last_round: false,
            survey_indeterminate: BTreeMap::new(),
            paired_routes: 0,
            rounds: vec![],
        }];
        let report = MigrationReport {
            verdict: RunVerdict::NotVerified,
            run_wide_failure: true,
            observers: vec![],
            sites: vec![],
            unattributed: BTreeSet::from([reader]),
            ambiguity_candidates: BTreeSet::new(),
            parsed_readers: BTreeSet::new(),
            unparsed_files: BTreeSet::from([prior.0.clone()]),
            post_file_readers: BTreeMap::new(),
            forwarder_diagnostic_points: BTreeSet::new(),
            forwarder_diagnostics: BTreeMap::new(),
            parse_diagnostics: BTreeMap::new(),
            forwarder_comparison_keys: BTreeSet::new(),
            forwarder_incomplete_comparisons: BTreeSet::new(),
            forwarder_refusals: BTreeMap::new(),
            forwarder_refutations: BTreeMap::new(),
            forwarder_observations: BTreeMap::new(),
            forwarder_uses: BTreeMap::new(),
            forwarder_chains: BTreeMap::new(),
            forwarder_sites: BTreeMap::new(),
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

    #[test]
    fn wp438_pending_pair_checks_the_ordinary_image_without_spelling_offers() {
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
        let scratch =
            crate::case_scratch::Scratch::in_test_root_or_temp("wp438-no-offers").unwrap();
        let store = Store::open(scratch.as_ref(), Access::Exclusive).unwrap();
        let basis = Basis {
            store: &store,
            plan: &plan,
            plan_id: ordinary.plan,
            selected: &[],
            selection: &[],
            request: (ordinary.transform, &transform),
            round: ordinary.round,
            args: &args,
            ordinary: &ordinary,
            directive_fallback: &BTreeSet::new(),
            tracks: &[],
            retained: &RetainedSpellings::new(),
            heads: &HeadObligations::new(),
            forwarders: &Forwarders::default(),
        };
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
        driver.pending_pairs.insert((path.clone(), 5), BTreeSet::from([ordinary.basis]));
        assert_eq!(run(&mut driver).get("rq_unemitted"), Some(&1));
    }

    #[test]
    fn wp438_only_defers_a_sibling_while_another_pass_remains() {
        let site = |lo| Site {
            file: slip_model::FileRef {
                path: b"/case.cpp".to_vec(),
                size: 20,
                content: Digest([1; 32]),
            },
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
}
