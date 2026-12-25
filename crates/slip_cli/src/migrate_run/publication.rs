//! The publication gate (WP-250). A stop publishes its image only after
//! verify has read it. A reader whose post-image does not parse, or with a
//! definite finding (`Report::migration_definite_rejections`, WP-609), is
//! not converged: the edits under its error points are pinned by their
//! subjects, or the reader is frozen, and the run plans again. A reader
//! with no usable pre-image cannot be read: it is frozen before the others
//! are checked, never published unchecked. Ownership and ordinary spelling
//! failures refute their exact subjects. Indeterminate and residue findings
//! are evidence, not gated on ordinary images: such a reader is published,
//! and the summary names it as not verified with the causes. A strict
//! rollback also withdraws unverified readers and rechecks the remaining
//! writes.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::sync::Arc;

use slip_apply::{Blobs as _, LineCounts};
use slip_exec::store::Object;
use slip_model::Digest;
use slip_model::declared::Declared;
use slip_model::editset::EditSet;
use slip_model::migrate::StaySetPart;
use slip_model::overlay::Overlay;
use slip_reduce::fold::FrozenMapFailure;
use slip_verify::run::Report;
use slip_verify::run::acceptance::{Acceptance, NotCompared, Tier};
use slip_verify::run::migration::{
    JudgeInput, MigrationReport, MigrationTier, ReaderFindings, Unplaced,
};
use slip_verify::run::skipped_includes::Fold;
use slip_verify::run::template_lookups;

use super::judge::{Basis, Driver, FIRST_JUDGE_ROUND};
use super::{commands, head_obligations, kept_spellings};
use crate::args::{DEFAULT_FINDINGS, DEFAULT_LOCATE, ImageArgs, VerifyArgs};
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::transform::store::{DiskFiles, StoreBlobs};

/// The cause recorded for a reader the gate freezes.
pub(super) const FROZEN_CAUSE: &str = "verify_rejected";

/// The first rejection or slot failure came on a withdrawal recheck.
pub(super) const WITHDRAWAL_CASCADE: &str = "withdrawal_cascade";

/// The cause recorded for a reader frozen because verify has no pre-image to
/// compare it with.
pub(super) const NO_PRE_IMAGE_CAUSE: &str = "pre_image_unavailable";

/// Whether a reader frozen with `cause` was frozen by the gate, so the round
/// reads it as a failed map: it claims nothing. A reader frozen for a failed
/// round map is mapped again, and a recovered map contributes claims.
pub(super) fn withholds(cause: &str) -> bool {
    matches!(cause, FROZEN_CAUSE | WITHDRAWAL_CASCADE | NO_PRE_IMAGE_CAUSE)
}

/// What the gate does with an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Decision {
    /// A reader with no usable pre-image is not withheld yet: verify does not
    /// read the image, the reader is frozen first and the run plans again.
    FreezeFirst,
    /// Every reader with a pre-image can be checked: verify reads the image.
    Verify,
    /// Verify read the image and rejected no reader.
    Publish,
    /// Verify read the image and rejected a reader.
    Repair,
}

/// The gate's decision on an image whose readers `no_pre_image` have no
/// usable pre-image, while the round withholds the claims of `withheld`;
/// `verdict` is verify's reading once it ran. One decision, made before
/// verify and again after it: nothing publishes while a reader without a
/// pre-image still contributes claims.
pub(super) fn decide(
    no_pre_image: &BTreeSet<Digest>,
    withheld: &BTreeSet<Digest>,
    verdict: Option<&Verdict>,
) -> Decision {
    if !no_pre_image.is_subset(withheld) {
        return Decision::FreezeFirst;
    }
    match verdict {
        None => Decision::Verify,
        Some(verdict) if verdict.accepts() => Decision::Publish,
        Some(_) => Decision::Repair,
    }
}

/// The image a stop would publish, and verify's reading of it.
pub(super) struct Publication {
    pub image: (Digest, Arc<Overlay>, LineCounts),
    pub verdict: Verdict,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Verdict {
    pub carried: Vec<super::Value>,
    /// Whether verify read the image. It does not while a reader without a
    /// usable pre-image is still to be frozen.
    pub checked: bool,
    /// No verdict for these readers. Neither publish nor infer a repair.
    pub missing: BTreeSet<Digest>,
    pub issues: Vec<super::issues::Issue>,
    /// What the verify walks said of the skipped `#include`s of read-only
    /// files (WP-242).
    pub skipped_includes: Fold,
    /// The accepted templates whose unqualified lookups changed (WP-730).
    pub template_lookups: template_lookups::Fold,
    pub verify_round: u64,
    /// Readers with no usable pre-image. Not checked: frozen, never
    /// published, and left out of every other field.
    pub no_pre_image: BTreeSet<Digest>,
    /// Readers with a definite rejection: a post-image that did not parse,
    /// or a definite finding (WP-609) other than a cleared nomination.
    pub rejected: BTreeMap<Digest, Rejection>,
    /// Readers whose only definite findings are dropped nominations Kiln's
    /// directive witnesses clear (WP-255). Counted as unverified.
    pub nomination_only: BTreeSet<Digest>,
    /// Retain the exact readers for a strict rollback. An ordinary image
    /// reports their count without withdrawing them.
    pub unverified: BTreeSet<Digest>,
    /// The readers that verify accepts neither strictly nor by outcome
    /// (`spec/verify.md` §7.4), the rejected ones among them and the
    /// `provisional` ones not: ask [`Verdict::accepts_all`]. A reader of
    /// tier `unchanged` is never one, and no other tier is exempt: verify
    /// may be unable to decide a reader whose files no edit reached.
    /// Whoever asks for the acceptance of every reader reads this set.
    pub unaccepted: BTreeSet<Digest>,
    /// The readers verify accepts once every reader is compared, which was
    /// not so for this image. They bar it from being published and are not
    /// charged with anything: the reader that was not compared is.
    pub provisional: Provisional,
    /// Both of these sets, for the report of a run they hold back.
    pub held_back_by: super::unaccepted::Unaccepted,
    /// Why each rejected or unverified reader is not verified.
    pub why: BTreeMap<Digest, Why>,
}

/// What verify says of a reader it did not accept (WP-609).
#[derive(Clone, Debug, Default)]
pub(super) struct Why {
    pub reasons: BTreeSet<&'static str>,
    pub findings: ReaderFindings,
}

/// The readers of tier `provisional` (`spec/verify.md` §7.4) with their main
/// files, and what they wait for. Each reader that was not compared is itself
/// not accepted, so the run stops for that one.
#[derive(Clone, Debug, Default)]
pub(super) struct Provisional {
    pub readers: BTreeMap<Digest, Vec<u8>>,
    /// How many readers of the image are of tier `not_accepted`. These are
    /// more than the definite rejections of [`Verdict::rejected`].
    not_accepted: usize,
    not_compared: Vec<NotCompared>,
}

impl Provisional {
    fn of(acceptance: &Acceptance, report: &Report) -> Self {
        let not_accepted = acceptance.observers.iter().filter(|o| o.tier == Tier::NotAccepted);
        let mut out = Self {
            readers: BTreeMap::new(),
            not_accepted: not_accepted.count(),
            not_compared: report.not_compared().collect(),
        };
        for o in acceptance.observers.iter().filter(|o| o.tier == Tier::Provisional) {
            out.readers.insert(o.observer, o.main.clone());
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.readers.is_empty()
    }

    pub fn json(&self) -> super::Value {
        use super::{Value, json_obj, json_u64};
        let text = |s: &str| Value::Str(s.to_owned());
        let not_compared = self.not_compared.iter().map(|r| {
            json_obj(vec![
                ("observer", Value::Str(r.observer.to_string())),
                ("main", text(&String::from_utf8_lossy(&r.main))),
                ("state", text(r.state.name())),
            ])
        });
        json_obj(vec![
            ("count", json_u64(self.readers.len() as u64)),
            ("tier_not_accepted", json_u64(self.not_accepted as u64)),
            ("readers", super::main_rows(&self.readers)),
            ("not_compared", Value::Array(not_compared.collect())),
        ])
    }

    /// The line printed for a run whose last image has such readers.
    pub fn line(&self) -> String {
        let text = String::from_utf8_lossy;
        let first = self.readers.values().min().map(|main| text(main));
        let not_compared = self.not_compared.iter();
        let not_compared: Vec<_> =
            not_compared.map(|r| format!("{} ({})", text(&r.main), r.state.name())).collect();
        format!(
            "provisional: {} reader(s), the first {}, accepted only once every command is \
             compared; {} reader(s) not accepted; not compared: {}",
            self.readers.len(),
            first.unwrap_or_default(),
            self.not_accepted,
            not_compared.join(", ")
        )
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Rejection {
    /// Primary error points, as `(overlay file index, post offset)`.
    pub points: Vec<(usize, u64)>,
    /// The overlay files the reader read.
    pub files: BTreeSet<usize>,
    /// The units its listed definite findings name.
    pub units: BTreeSet<Digest>,
    /// Its listed side effects that nothing places (WP-631).
    pub unplaced: BTreeSet<Unplaced>,
}

impl Rejection {
    /// The `unplaced` rows of the reader `track` in a round's `publication`
    /// object, one for each.
    pub fn unplaced_json(&self, track: &super::UnitTrack) -> Vec<super::Value> {
        use super::Value;
        let main = String::from_utf8_lossy(&track.main_path).into_owned();
        let text = |s: &str| Value::Str(s.to_owned());
        let row = |u: &Unplaced| {
            super::json_obj(vec![
                ("observer", Value::Str(track.observer.to_string())),
                ("main", Value::Str(main.clone())),
                ("finding", text("side_effect_unplaced")),
                ("name", text(&u.name)),
                ("cause", text(&u.cause)),
            ])
        };
        self.unplaced.iter().map(row).collect()
    }
}

/// By reader: the units holding a name P0 kept this round only because its
/// dead routes died at a bringer (WP-264).
pub(super) type BroughtKeeps = BTreeMap<Digest, BTreeSet<Digest>>;

impl Verdict {
    /// Nothing is certainly wrong. `unaccepted` is not asked: the ordinary
    /// gate reports readers that verify cannot decide, and publishes. A
    /// provisional reader bars every gate.
    pub fn accepts(&self) -> bool {
        self.checked
            && self.missing.is_empty()
            && self.rejected.is_empty()
            && self.issues.is_empty()
            && self.provisional.is_empty()
    }

    /// Verify accepts every reader, strictly or by outcome.
    pub fn accepts_all(&self) -> bool {
        self.unaccepted.is_empty() && self.provisional.is_empty()
    }

    pub fn attribute(&mut self, fold: &super::FoldOutput, image: &Overlay, set: &EditSet) {
        for issue in &mut self.issues {
            issue.attribute(fold, image, set);
        }
    }
}

impl Basis<'_> {
    /// Build `set`'s image and verify it against the pre-image. A reader with
    /// no usable pre-image whose claims the round does not withhold yet stops
    /// the check ([`decide`]): it is frozen first, and the next gate reads
    /// the others.
    pub fn publication(
        &self,
        set_id: Digest,
        set: &EditSet,
        original: bool,
        make_declared: impl FnOnce() -> Result<Declared>,
        driver: &mut Driver,
        err: &mut dyn Write,
    ) -> Result<Publication> {
        let blobs = StoreBlobs(self.store);
        let (overlay, counts) = if set.state == slip_model::editset::SetState::Accepted {
            let kept = kept_spellings(set, self.retained.clone())?;
            let heads = head_obligations(set, self.heads)?;
            slip_apply::build_counted(set, set_id, &DiskFiles, &kept, &heads, &mut |_, bytes| {
                blobs.put(bytes).map(|_| ())
            })
            .map_err(|e| Failure::Input(format!("migrate run: build overlay: {e:?}")))?
        } else if original {
            // NoEdit after rollback. Never apply or change the refused EDTS.
            (super::rollback::original(set_id, self.selected, &blobs)?, LineCounts::default())
        } else {
            return Err(Failure::Input("refused set without a bounded rollback".into()));
        };
        let store_failure = |e| commands::store_failure(self.store.root(), &e);
        let overlay_id = self
            .store
            .publish_object(Object::Overlay, &overlay.to_bytes())
            .map_err(store_failure)?;
        let overlay = Arc::new(overlay);
        let image = (overlay_id, Arc::clone(&overlay), counts);
        let no_pre_image = self.pre_image_gaps(driver, err)?;
        if decide(&no_pre_image, self.withheld, None) == Decision::FreezeFirst {
            return Ok(Publication {
                image,
                verdict: Verdict { no_pre_image, ..Verdict::default() },
            });
        }
        let declared = make_declared()?;
        let declared_id =
            self.store.publish_declared(&declared.to_bytes()).map_err(store_failure)?;
        let round = driver.take_gate_round()?;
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
            // The ordinary mode publishes beside readers that verify cannot
            // decide. A template that rests on its instantiations needs each
            // of them decided, so nothing rests on them here.
            strict_patterns: true,
            harness_selection: None,
            run: self.args.run.clone(),
        };
        let (_, report) = crate::verify_cmd::verify_pass(
            &args,
            self.store,
            (self.plan, self.plan_id),
            (&declared, declared_id),
            &Image::overlay(overlay_id, Arc::clone(&overlay)),
            (self.selected, self.world.clone()),
            FIRST_JUDGE_ROUND,
            // The rule of the unedited reader is off here. A judged run does not
            // come here: its own control decides.
            Some(self.reach(false)),
            None,
            None,
            err,
        )?;
        let (_, verdict) = super::pending::judge(
            self.store,
            super::pending::survey(self.tracks),
            &report,
            &image.1,
            JudgeInput {
                plan: self.plan_id,
                declared: declared_id,
                round,
                overlay: overlay_id,
                sites: &[],
            },
            no_pre_image,
            (self.fold, self.tracks),
        )?;
        driver.observe(&verdict);
        driver.record(overlay_id, verdict.accepts_all(), &verdict.held_back_by);
        Ok(Publication { image, verdict })
    }
}

/// The gate's reading of a verify `report` of an image, whose migration
/// tiers are `checked`, made in verify round `round`. The readers in
/// `no_pre_image` (all frozen) are left out. The judge reads its accepted
/// images with it too. `plan` tells which stale rows name a mover.
pub(super) fn verdict_of(
    report: &Report,
    checked: &MigrationReport,
    image: &Overlay,
    round: u64,
    no_pre_image: BTreeSet<Digest>,
    (fold, tracks): (&super::FoldOutput, &[super::UnitTrack]),
) -> Verdict {
    let mut issues = super::issues::splits(report, fold, tracks);
    let mut definite = report.migration_definite_rejections();
    definite.rejected.retain(|observer| !no_pre_image.contains(observer));
    definite.nomination_only.retain(|observer| !no_pre_image.contains(observer));
    let mut points = report.migration_error_points();
    // Only readers already rejected by the publication gate are repaired.
    // A parsed mismatch has no parse-error points, but can have a failed
    // spelling tied to the exact bytes of the edit that broke it.
    points.extend(report.migration_refuted_spellings());
    let mut files = report.migration_post_files();
    let mut units = report.migration_finding_keys();
    let mut unplaced = report.migration_unplaced();
    let rejected: BTreeMap<_, _> = definite
        .rejected
        .iter()
        .map(|&observer| {
            let points = points.remove(&observer).unwrap_or_default();
            let files = files.remove(&observer).unwrap_or_default();
            let units = units.remove(&observer).unwrap_or_default();
            let unplaced = unplaced.remove(&observer).unwrap_or_default();
            (observer, Rejection { points, files, units, unplaced })
        })
        .collect();
    let (missing, complete) = report.migration_coverage();
    let acceptance = report.acceptance();
    let provisional = Provisional::of(&acceptance, report);
    let unaccepted = acceptance.observers.iter().filter(|o| o.tier == Tier::NotAccepted);
    let unaccepted = unaccepted.map(|o| o.observer).collect();
    let unverified: BTreeSet<Digest> = checked
        .observers
        .iter()
        .filter(|row| row.tier == MigrationTier::Unverified)
        .filter(|row| !rejected.contains_key(&row.observer))
        .filter(|row| !no_pre_image.contains(&row.observer))
        .filter(|row| !provisional.readers.contains_key(&row.observer))
        .map(|row| row.observer)
        .collect();
    let mut found = report.migration_reader_findings();
    let why = checked
        .observers
        .iter()
        .filter(|row| rejected.contains_key(&row.observer) || unverified.contains(&row.observer))
        .map(|row| {
            let reasons = row.reasons.iter().map(|reason| reason.name()).collect();
            let findings = found.remove(&row.observer).unwrap_or_default();
            (row.observer, Why { reasons, findings })
        })
        .collect();
    issues.extend(super::issues::collect(report, checked, image, !rejected.is_empty()));
    Verdict {
        checked: complete,
        missing,
        carried: Vec::new(),
        issues,
        skipped_includes: report.skipped_includes().clone(),
        template_lookups: report.template_lookups().clone(),
        verify_round: round,
        no_pre_image,
        rejected,
        nomination_only: definite.nomination_only,
        unverified,
        unaccepted,
        provisional,
        held_back_by: super::unaccepted::Unaccepted::of(acceptance),
        why,
    }
}

pub(super) type Trials = BTreeMap<Digest, BTreeSet<Digest>>;

/// What one gate does about its rejected readers.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Repairs {
    /// Readers withdrawn after a definite rejection or by a strict hold.
    /// A pre-image gap alone never authorizes an identity image.
    pub withdrawn: BTreeSet<Digest>,
    /// Subjects of the edits under the readers' error points.
    pub pins: BTreeSet<Digest>,
    /// Temporary pins attempted on behalf of each still-active reader.
    pub trials: Trials,
    /// Failed trials with no other reader still relying on the pin.
    pub released: BTreeSet<Digest>,
    pub frozen: BTreeMap<Digest, FrozenMapFailure>,
    /// WP-264: units that become bringer holders, whose names the next round
    /// walks with every bringer held (basis root extension 34).
    pub holders: BTreeSet<Digest>,
}

/// A strict hold failed on an image the ordinary gate would publish.
/// Only a newly withheld reader earns another gate round. Return None to
/// run an existing shared-write retry instead of stopping with no repair.
pub(super) fn strict_repair(
    verdict: &Verdict,
    withheld: &BTreeSet<Digest>,
    tracks: &mut [super::UnitTrack],
    round: u64,
    retry: Option<&super::rollback::Retry>,
) -> Option<Repairs> {
    let mut repairs = Repairs::default();
    for track in tracks {
        let id = track.observer;
        if withheld.contains(&id) || !verdict.unverified.contains(&id) {
            continue;
        }
        let cause =
            if verdict.nomination_only.contains(&id) { "nomination_only" } else { "unverified" };
        track.refuse(cause.to_owned());
        repairs.withdrawn.insert(id);
        repairs.frozen.insert(
            id,
            FrozenMapFailure { main_file: track.main_path.clone(), round, cause: cause.to_owned() },
        );
    }
    if repairs.is_empty() && retry.is_some_and(|r| r.shared) {
        return None;
    }
    Some(repairs)
}

impl Repairs {
    pub fn is_empty(&self) -> bool {
        self.pins.is_empty() && self.frozen.is_empty() && self.holders.is_empty()
    }
}

/// Each rejected reader's error points name the edits that broke it, and
/// their subjects not pinned or staying already are pinned. A reader with no
/// such subject whose findings name a unit holding a name P0 kept past a
/// bringer ([`BroughtKeeps`], WP-264) makes that unit a bringer holder: the
/// next round walks its names as WP-398 did, so the name is spelled, or
/// refused with its bringers pinned. Else it is frozen, so its own files
/// keep their text. A reader that
/// is frozen and still rejected was broken through a file it shares: the
/// subjects of every edit in the files it read are pinned. In the last round
/// a reader not yet frozen is frozen: one more fold is certain to drop its
/// edits, a pin is not. A reader with no usable pre-image is frozen first,
/// also when it was frozen for a failed round map.
/// Empty when no repair is left: the caller withholds.
pub(super) fn repairs(
    set: &EditSet,
    overlay: &Overlay,
    verdict: &Verdict,
    settled: (&BTreeSet<Digest>, &StaySetPart, &Trials),
    frozen: &BTreeMap<Digest, FrozenMapFailure>,
    (mains, brought): (&BTreeMap<Digest, Vec<u8>>, &BroughtKeeps),
    (round, last_round): (u64, bool),
) -> Repairs {
    let (adopted, stay_set, trials) = settled;
    let mut permanent = BTreeSet::new();
    let open = |edits: &mut dyn Iterator<Item = &[Digest]>| -> BTreeSet<Digest> {
        edits
            .flatten()
            .copied()
            .filter(|key| !adopted.contains(key) && stay_set.get(key).is_none())
            .collect()
    };
    let mut out = Repairs::default();
    if !verdict.missing.is_empty() || verdict.issues.iter().any(|i| i.entity.is_none()) {
        return out;
    }
    out.pins.extend(
        verdict
            .issues
            .iter()
            .filter_map(|i| i.entity)
            .filter(|k| !adopted.contains(k) && !stay_set.contains(k)),
    );
    // A reader frozen for a failed round map is frozen again: its recovered
    // map would still contribute claims.
    let withheld = |o: &Digest| frozen.get(o).is_some_and(|f| withholds(&f.cause));
    for observer in verdict.no_pre_image.iter().filter(|o| !withheld(o)) {
        if let Some(main) = mains.get(observer) {
            let cause = NO_PRE_IMAGE_CAUSE.to_owned();
            out.frozen
                .insert(*observer, FrozenMapFailure { main_file: main.clone(), round, cause });
        }
    }
    for (observer, rejection) in &verdict.rejected {
        let main = mains.get(observer).filter(|_| !frozen.contains_key(observer));
        let mut under = open(&mut edits_at(set, overlay, &rejection.points));
        // A definite finding can also name a moved entity itself. Never
        // infer an entity from a display name or a line and column.
        if under.is_empty() && !rejection.units.is_empty() {
            let named = open(&mut edits_in(set, overlay, &rejection.files));
            under.extend(named.intersection(&rejection.units));
        }
        // WP-264: verify's finding names a unit holding a name kept past a
        // bringer. That keep was optimistic: the unit reverts to WP-398.
        let revert: BTreeSet<Digest> = if under.is_empty() {
            let kept = brought.get(observer).into_iter().flatten();
            kept.filter(|u| rejection.units.contains(*u)).copied().collect()
        } else {
            BTreeSet::new()
        };
        if let Some(main) = main.filter(|_| {
            (under.is_empty() && revert.is_empty()) || last_round || trials.contains_key(observer)
        }) {
            out.withdrawn.insert(*observer);
            let failure =
                FrozenMapFailure { main_file: main.clone(), round, cause: FROZEN_CAUSE.to_owned() };
            out.frozen.insert(*observer, failure);
        } else if !under.is_empty() {
            out.pins.extend(&under);
            if main.is_some() {
                out.trials.insert(*observer, under);
            } else {
                permanent.extend(under);
            }
        } else if !revert.is_empty() {
            out.holders.extend(revert);
        } else {
            permanent.extend(open(&mut edits_in(set, overlay, &rejection.files)));
        }
    }
    out.pins.extend(&permanent);
    for keys in out.trials.values_mut() {
        keys.retain(|key| !permanent.contains(key));
    }
    out.trials.retain(|_, keys| !keys.is_empty());
    // Only a fresh reading can disprove a trial. Do not release a key
    // shared with a repaired reader or a frozen reader's permanent pin.
    for (reader, keys) in trials {
        if out.withdrawn.contains(reader) {
            out.released.extend(keys);
        } else {
            permanent.extend(keys);
        }
    }
    out.released.retain(|key| !permanent.contains(key));
    out
}

/// The edits whose applied spans hold one of `points`.
pub(super) fn edits_at<'a>(
    set: &'a EditSet,
    overlay: &Overlay,
    points: &[(usize, u64)],
) -> impl Iterator<Item = &'a [Digest]> {
    let mut hit = BTreeSet::new();
    for &(file, offset) in points {
        let Some(file) = overlay.files.get(file) else { continue };
        let Some(span) =
            file.spans.iter().find(|span| span.post_lo <= offset && offset < span.post_hi)
        else {
            continue;
        };
        let Some(index) = set.files.iter().position(|f| f.path == file.path) else { continue };
        if span.pre_lo == span.pre_hi {
            for edit in &set.insertions.edits {
                if edit.file == index as u64 && edit.at == span.pre_lo {
                    hit.insert(edit.subjects.as_slice());
                }
            }
            continue;
        }
        for edit in &set.edits {
            let inside = edit.lo <= span.pre_lo && span.pre_hi <= edit.hi;
            let overlaps = edit.lo < span.pre_hi && span.pre_lo < edit.hi;
            if edit.file == index as u64 && (inside || overlaps) {
                hit.insert(edit.subjects.as_slice());
            }
        }
    }
    hit.into_iter()
}

/// The edits in the overlay files `files`.
fn edits_in<'a>(
    set: &'a EditSet,
    overlay: &Overlay,
    files: &BTreeSet<usize>,
) -> impl Iterator<Item = &'a [Digest]> {
    let indices: BTreeSet<u64> = files
        .iter()
        .filter_map(|&file| overlay.files.get(file))
        .filter_map(|file| set.files.iter().position(|f| f.path == file.path))
        .map(|index| index as u64)
        .collect();
    super::rollback::Rollback::writes(set)
        .filter_map(move |(file, subjects)| indices.contains(&file).then_some(subjects))
}

#[cfg(test)]
pub(super) mod tests {
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};

    use super::*;

    pub(in super::super) fn golden_set() -> EditSet {
        let json = slip_model::json::parse(include_bytes!(
            "../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap();
        let set = EditSet::from_json(&json).unwrap();
        assert!(!set.edits[0].subjects.is_empty());
        set
    }

    /// An image of `set`'s first edit: one file, one span over the edit.
    pub(in super::super) fn image(set: &EditSet) -> Overlay {
        let edit = &set.edits[0];
        let content = Content { size: edit.hi + 8, content: Digest([3; 32]) };
        Overlay {
            edits: Digest([4; 32]),
            files: vec![OverlayFile {
                path: set.files[edit.file as usize].path.clone(),
                pre: content,
                post: content,
                spans: vec![OverlaySpan {
                    pre_lo: edit.lo,
                    pre_hi: edit.hi,
                    post_lo: edit.lo,
                    post_hi: edit.lo + 4,
                }],
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        }
    }

    const READER: Digest = Digest([7; 32]);

    fn rejected(points: Vec<(usize, u64)>) -> Verdict {
        let rejection = Rejection { points, files: BTreeSet::from([0]), ..Rejection::default() };
        Verdict { rejected: BTreeMap::from([(READER, rejection)]), ..Verdict::default() }
    }

    fn mains() -> BTreeMap<Digest, Vec<u8>> {
        BTreeMap::from([(READER, b"/src/main.cpp".to_vec())])
    }

    fn subjects(set: &EditSet) -> BTreeSet<Digest> {
        set.edits
            .iter()
            .filter(|e| e.file == set.edits[0].file)
            .flat_map(|e| e.subjects.clone())
            .collect()
    }

    #[test]
    fn wp250_an_error_inside_an_edit_pins_its_subjects() {
        let set = golden_set();
        let at = rejected(vec![(0, set.edits[0].lo + 1)]);
        let stay = StaySetPart::default();
        let out = repairs(
            &set,
            &image(&set),
            &at,
            (&BTreeSet::new(), &stay, &Trials::new()),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (2, false),
        );
        assert_eq!(out.pins, set.edits[0].subjects.iter().copied().collect());
        assert!(out.frozen.is_empty());
    }

    #[test]
    fn wp474_failed_trial_releases_only_a_pin_no_other_reader_needs() {
        let set = golden_set();
        let at = rejected(vec![(0, set.edits[0].lo + 1)]);
        let active = subjects(&set);
        let mut trials = Trials::from([(READER, active.clone())]);
        // A second point could name another live subject. A second
        // rejection must still end the first trial and freeze this reader.
        let next = repairs(
            &set,
            &image(&set),
            &at,
            (&BTreeSet::new(), &StaySetPart::default(), &trials),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (2, false),
        );
        assert!(next.pins.is_empty());
        assert_eq!(next.withdrawn, BTreeSet::from([READER]));
        let retry = |trials: &Trials| {
            repairs(
                &set,
                &image(&set),
                &at,
                (&active, &StaySetPart::default(), trials),
                &BTreeMap::new(),
                (&mains(), &BroughtKeeps::new()),
                (2, false),
            )
        };
        let failed = retry(&trials);
        assert_eq!(failed.withdrawn, BTreeSet::from([READER]));
        assert_eq!(failed.released, active);
        trials.insert(Digest([73; 32]), active.clone());
        let shared = retry(&trials);
        assert_eq!(shared.withdrawn, failed.withdrawn);
        assert!(shared.released.is_empty());
    }

    #[test]
    fn wp474_only_the_named_subject_in_a_read_file_can_be_pinned() {
        let mut set = golden_set();
        let key = set.edits[0].subjects[0];
        let other = Digest([71; 32]);
        set.edits[0].subjects.push(other);
        let mut at = rejected(vec![]);
        let run = |at: &Verdict| {
            repairs(
                &set,
                &image(&set),
                at,
                (&BTreeSet::new(), &StaySetPart::default(), &Trials::new()),
                &BTreeMap::new(),
                (&mains(), &BroughtKeeps::new()),
                (2, false),
            )
        };
        let subjectless = run(&at);
        assert_eq!(subjectless.withdrawn, BTreeSet::from([READER]));
        at.rejected.get_mut(&READER).unwrap().units.insert(key);
        let named = run(&at);
        assert_eq!(named.pins, BTreeSet::from([key]));
        assert!(named.frozen.is_empty());
        at.rejected.get_mut(&READER).unwrap().files.clear();
        let elsewhere = run(&at);
        assert!(elsewhere.pins.is_empty());
        assert_eq!(elsewhere.withdrawn, BTreeSet::from([READER]));
    }

    #[test]
    fn wp474_inserted_bytes_pin_the_insertion_only() {
        use slip_model::edits::{Piece, Side, TokenRange, tiers};
        let mut set = golden_set();
        let mut overlay = image(&set);
        let span = &mut overlay.files[0].spans[0];
        span.pre_hi = span.pre_lo;
        let at = span.pre_lo;
        let key = Digest([88; 32]);
        set.insertions.edits.push(slip_model::editset::InsertEdit {
            file: set.edits[0].file,
            at,
            rank: 0,
            side: Side::Before,
            token: TokenRange { lo: at, hi: at + 1 },
            pieces: vec![Piece::Literal(vec![b'x'])],
            subjects: vec![key],
            observers: 1,
            votes: 1,
            first: vec![READER],
            tiers: tiers::T0,
            macro_site: None,
            notes: vec![],
        });
        assert_eq!(
            edits_at(&set, &overlay, &[(0, at)]).flatten().copied().collect::<Vec<_>>(),
            [key]
        );
        assert!(edits_in(&set, &overlay, &BTreeSet::from([0])).flatten().any(|k| *k == key));
    }

    #[test]
    fn wp471_a_missing_reader_blocks_both_pin_and_freeze_for_a_known_error() {
        let set = golden_set();
        let mut verdict = rejected(vec![(0, set.edits[0].lo + 1)]);
        verdict.missing.insert(Digest([8; 32]));
        // The other reader's error would normally pin the edit's subjects
        // or, on the final round, freeze that reader instead.
        for last in [false, true] {
            let out = repairs(
                &set,
                &image(&set),
                &verdict,
                (&BTreeSet::new(), &StaySetPart::default(), &Trials::new()),
                &BTreeMap::new(),
                (&mains(), &BroughtKeeps::new()),
                (2, last),
            );
            assert!(out.is_empty(), "{out:?}");
        }
    }

    #[test]
    fn wp250_the_last_round_freezes_where_it_would_pin() {
        let set = golden_set();
        let at = rejected(vec![(0, set.edits[0].lo + 1)]);
        let stay = StaySetPart::default();
        let out = repairs(
            &set,
            &image(&set),
            &at,
            (&BTreeSet::new(), &stay, &Trials::new()),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (4, true),
        );
        assert!(out.pins.is_empty());
        let frozen = &out.frozen[&READER];
        assert_eq!((frozen.round, frozen.cause.as_str()), (4, FROZEN_CAUSE));
        assert_eq!(frozen.main_file, b"/src/main.cpp");
        assert_eq!(out.withdrawn, BTreeSet::from([READER]));
    }

    #[test]
    fn wp250_an_error_outside_the_edits_freezes_the_reader() {
        let set = golden_set();
        // Past the span: the reader broke where no edit wrote.
        let at = rejected(vec![(0, set.edits[0].lo + 6)]);
        let stay = StaySetPart::default();
        let out = repairs(
            &set,
            &image(&set),
            &at,
            (&BTreeSet::new(), &stay, &Trials::new()),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (1, false),
        );
        assert!(out.pins.is_empty());
        assert_eq!(out.frozen.keys().copied().collect::<Vec<_>>(), [READER]);
    }

    /// WP-264: a reader whose post-image parsed, rejected for a unit that
    /// holds a name P0 kept past a bringer, makes that unit a bringer holder
    /// (the next round walks it as WP-398 did) and is not frozen or pinned.
    /// A finding on another unit, a reader that kept nothing past a bringer
    /// (as in a unit already a holder), or the last round freezes it as before.
    #[test]
    fn wp264_a_finding_on_a_brought_keeps_holder_reverts_it() {
        let set = golden_set();
        let (holder, other) = (Digest([10; 32]), Digest([12; 32]));
        let mut at = rejected(vec![]);
        at.rejected.get_mut(&READER).unwrap().units = BTreeSet::from([holder]);
        let kept = BTreeMap::from([(READER, BTreeSet::from([holder]))]);
        let stay = StaySetPart::default();
        let run = |at: &Verdict, brought: &BroughtKeeps, last_round| {
            repairs(
                &set,
                &image(&set),
                at,
                (&BTreeSet::new(), &stay, &Trials::new()),
                &BTreeMap::new(),
                (&mains(), brought),
                (2, last_round),
            )
        };
        let out = run(&at, &kept, false);
        assert_eq!(out.holders, BTreeSet::from([holder]));
        assert!(out.pins.is_empty() && out.frozen.is_empty());
        let elsewhere = Verdict {
            rejected: BTreeMap::from([(
                READER,
                Rejection { units: BTreeSet::from([other]), ..at.rejected[&READER].clone() },
            )]),
            ..Verdict::default()
        };
        for out in [
            run(&at, &BroughtKeeps::new(), false),
            run(&at, &kept, true),
            run(&elsewhere, &kept, false),
        ] {
            assert!(out.pins.is_empty() && out.holders.is_empty());
            assert_eq!(out.frozen.keys().copied().collect::<Vec<_>>(), [READER]);
        }
    }

    #[test]
    fn wp250_a_reader_without_a_pre_image_is_frozen_unless_the_round_withholds_it() {
        let set = golden_set();
        // `READER` is not frozen; `failed` was frozen for a failed round map
        // (its recovered map still claims); `rejected` was frozen by the gate.
        let (failed, rejected) = (Digest([8; 32]), Digest([9; 32]));
        let no_pre = Verdict {
            no_pre_image: BTreeSet::from([READER, failed, rejected]),
            ..Verdict::default()
        };
        let stay = StaySetPart::default();
        let frozen_by = |cause: &str| FrozenMapFailure {
            main_file: b"/src/other.cpp".to_vec(),
            round: 0,
            cause: cause.to_owned(),
        };
        let frozen =
            BTreeMap::from([(failed, frozen_by("timeout")), (rejected, frozen_by(FROZEN_CAUSE))]);
        let mains = BTreeMap::from([
            (READER, b"/src/main.cpp".to_vec()),
            (failed, b"/src/failed.cpp".to_vec()),
            (rejected, b"/src/rejected.cpp".to_vec()),
        ]);
        let out = repairs(
            &set,
            &image(&set),
            &no_pre,
            (&BTreeSet::new(), &stay, &Trials::new()),
            &frozen,
            (&mains, &BroughtKeeps::new()),
            (3, false),
        );
        assert!(out.pins.is_empty());
        assert_eq!(out.frozen.keys().copied().collect::<Vec<_>>(), [READER, failed]);
        for refrozen in out.frozen.values() {
            assert_eq!((refrozen.round, refrozen.cause.as_str()), (3, NO_PRE_IMAGE_CAUSE));
            assert!(withholds(&refrozen.cause));
        }
        // With no main file to freeze it by, nothing is left: the caller
        // withholds the whole set.
        let out = repairs(
            &set,
            &image(&set),
            &no_pre,
            (&BTreeSet::new(), &stay, &Trials::new()),
            &frozen,
            (&BTreeMap::new(), &BroughtKeeps::new()),
            (3, false),
        );
        assert!(out.is_empty());
    }

    /// One decision before verify and after it: an image publishes only when
    /// verify read it, rejected no reader, and every reader without a
    /// pre-image is withheld by the round.
    #[test]
    fn wp250_an_image_publishes_only_when_every_reader_was_checked() {
        let gap = BTreeSet::from([READER]);
        let none = BTreeSet::new();
        let clean = Verdict { checked: true, ..Verdict::default() };
        let bad = Verdict { checked: true, ..rejected(vec![]) };
        // No gap: verify, then publish or repair.
        assert_eq!(decide(&none, &none, None), Decision::Verify);
        assert_eq!(decide(&none, &none, Some(&clean)), Decision::Publish);
        assert_eq!(decide(&none, &none, Some(&bad)), Decision::Repair);
        // A gap the round still reads (not frozen, or frozen for a failed
        // round map whose recovered map claims): never verified, never
        // published, whatever a verdict says.
        assert_eq!(decide(&gap, &none, None), Decision::FreezeFirst);
        assert_eq!(decide(&gap, &none, Some(&clean)), Decision::FreezeFirst);
        // Withheld: the others are verified, and publish when none is rejected.
        assert_eq!(decide(&gap, &gap, None), Decision::Verify);
        assert_eq!(decide(&gap, &gap, Some(&clean)), Decision::Publish);
        assert_eq!(decide(&gap, &gap, Some(&bad)), Decision::Repair);
    }

    #[test]
    fn wp250_a_frozen_reader_still_rejected_pins_the_files_it_read() {
        let set = golden_set();
        let at = rejected(vec![]);
        let stay = StaySetPart::default();
        let frozen = BTreeMap::from([(
            READER,
            FrozenMapFailure {
                main_file: b"/src/main.cpp".to_vec(),
                round: 1,
                cause: FROZEN_CAUSE.to_owned(),
            },
        )]);
        let image = image(&set);
        for last_round in [false, true] {
            let out = repairs(
                &set,
                &image,
                &at,
                (&BTreeSet::new(), &stay, &Trials::new()),
                &frozen,
                (&mains(), &BroughtKeeps::new()),
                (2, last_round),
            );
            assert!(out.frozen.is_empty());
            assert_eq!(out.pins, subjects(&set));
        }
        // Nothing left to pin: no repair, so the caller withholds.
        let out = repairs(
            &set,
            &image,
            &at,
            (&subjects(&set), &stay, &Trials::new()),
            &frozen,
            (&mains(), &BroughtKeeps::new()),
            (3, false),
        );
        assert!(out.is_empty());
    }
}
