//! The publication gate (WP-250). A stop publishes its image only after
//! verify has read it. A reader whose post-image does not parse, or with a
//! changed, removed or added unit, is not converged: the edits under its
//! error points are pinned by their subjects, or the reader is frozen, and
//! the run plans again. A reader with no usable pre-image cannot be read:
//! it is frozen before the others are checked, never published unchecked.
//! Derived, indeterminate, ownership and residue findings are evidence,
//! reported and not gated.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::sync::Arc;

use slip_apply::{Blobs as _, LineCounts};
use slip_exec::store::Object;
use slip_model::Digest;
use slip_model::declared::Declared;
use slip_model::editset::{Edit, EditSet};
use slip_model::force::Rung;
use slip_model::migrate::StaySetPart;
use slip_model::overlay::Overlay;
use slip_reduce::fold::{ForcedFold, FrozenMapFailure};
use slip_verify::run::Report;
use slip_verify::run::migration::{
    CaretPlace, ErrorCaret, JudgeInput, MigrationReport, MigrationTier,
};

use super::blame::{self, Blame, SiteOutcome};
use super::judge::{Basis, Driver, FIRST_JUDGE_ROUND};
use super::{commands, head_obligations, kept_spellings};
use crate::args::{DEFAULT_FINDINGS, DEFAULT_LOCATE, ImageArgs, VerifyArgs};
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::transform::store::{DiskFiles, StoreBlobs};

/// The cause recorded for a reader the gate freezes.
pub(super) const FROZEN_CAUSE: &str = "verify_rejected";

/// The cause recorded for a reader frozen because verify has no pre-image to
/// compare it with.
pub(super) const NO_PRE_IMAGE_CAUSE: &str = "pre_image_unavailable";

/// Whether a reader frozen with `cause` was frozen by the gate, so the round
/// reads it as a failed map: it claims nothing. A reader frozen for a failed
/// round map is mapped again, and a recovered map contributes claims.
pub(super) fn withholds(cause: &str) -> bool {
    cause == FROZEN_CAUSE || cause == NO_PRE_IMAGE_CAUSE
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
        Some(verdict) if verdict.rejected.is_empty() => Decision::Publish,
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
    /// Whether verify read the image. It does not while a reader without a
    /// usable pre-image is still to be frozen.
    pub checked: bool,
    pub verify_round: u64,
    /// The overlay verify read (WP-277: the publication record names it, so
    /// `slip verify --overlay` can regenerate a reader's diagnostics).
    pub overlay: Option<Digest>,
    /// Readers with no usable pre-image. Not checked: frozen, never
    /// published, and left out of every other field.
    pub no_pre_image: BTreeSet<Digest>,
    /// Readers with a definite rejection: a post-image that did not parse,
    /// or a changed, removed or added unit other than a cleared nomination.
    pub rejected: BTreeMap<Digest, Rejection>,
    /// Readers whose only direct findings are dropped nominations Kiln's
    /// directive witnesses clear (WP-255): published unverified, counted.
    pub nomination_only: BTreeSet<Digest>,
    /// Readers left unverified for a reason the gate does not act on.
    pub unverified: u64,
    /// WP-277 (J4): the overlay files each checked reader read, and the
    /// readers verify verified (or found unchanged), for the verdicts of
    /// the forced sites ([`forced_verdicts`]). Both empty unless forced
    /// proposals are on.
    pub reads: BTreeMap<Digest, BTreeSet<usize>>,
    pub verified: BTreeSet<Digest>,
    /// WP-277 (2): the reasons verify gave each checked reader it left
    /// unverified and the gate did not reject (`MigrationVerdict::reasons`,
    /// by name), for the forced sites with no verdict
    /// ([`forced_unverified_reasons`]). Empty unless forced proposals are on.
    pub reasons: BTreeMap<Digest, BTreeSet<&'static str>>,
    /// WP-277: verify's post-image parses (one per reader read) and their
    /// second parses (`verify.reparsed`).
    pub parses: (u64, u64),
    /// WP-277: the post-images by how complete their parse was
    /// (`Report::migration_parse_completeness`).
    pub completeness: [u64; 4],
    /// WP-277: the readers whose post-image parse was cut short, with the
    /// files it read before the cut (`Report::migration_cut_inputs`).
    pub cut_inputs: BTreeMap<Digest, BTreeSet<Vec<u8>>>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Rejection {
    /// The errors of its parse with a place in the image, in emission order
    /// ([`ErrorCaret`]).
    pub points: Vec<ErrorCaret>,
    /// The overlay files the reader read.
    pub files: BTreeSet<usize>,
    /// The units its listed direct findings name (changed, removed, added).
    pub units: BTreeSet<Digest>,
    /// WP-277: every unit its findings name, with the finding's kind, and
    /// verify's message for it (its parse's first error when its post-image
    /// did not parse): what blames a forced site, and its audit record.
    pub findings: BTreeMap<Digest, &'static str>,
    pub message: String,
    /// WP-277: its parse's error 0 as Kiln records it (its id, caret,
    /// physical place and spelling as fields), placed in the image or not;
    /// `None` when not known. Kept under forced proposals only.
    pub first_record: Option<slip_model::FirstErrorRecord>,
    /// WP-277 (1c): the places of the spelling obligations it failed, in the
    /// obligations' order ([`Report::migration_spelling_failures`]): each a
    /// refutation of the edit there, as an error point is.
    pub spellings: Vec<CaretPlace>,
}

impl Rejection {
    /// Its error 0 (Kiln's first error in emission order), when that has a
    /// place in the image.
    pub fn first_error(&self) -> Option<&ErrorCaret> {
        self.points.iter().find(|caret| caret.index == Some(0))
    }

    /// WP-277 (1c): whether its refutation is placed by the spelling
    /// obligations it failed: it has no error 0 (its post-image parsed) and
    /// failed one.
    pub fn by_spelling(&self) -> bool {
        self.first_error().is_none() && !self.spellings.is_empty()
    }

    /// The points the gate reads, as `(overlay file index, post offset)`:
    /// under forced proposals error 0's caret in an overlay file only (a
    /// later error is most often its consequence), else every written caret;
    /// and the places of the spelling obligations it failed (under forced
    /// proposals only when it has no error 0).
    pub fn gate_points(&self, forcing: bool) -> Vec<(usize, u64)> {
        let image = |place: &Option<CaretPlace>| match place {
            Some(CaretPlace::Image(file, offset)) => Some((*file, *offset)),
            _ => None,
        };
        let spellings = self.spellings.iter().filter_map(|place| image(&Some(place.clone())));
        if forcing {
            if self.by_spelling() {
                return spellings.collect();
            }
            return self.first_error().and_then(|first| image(&first.caret)).into_iter().collect();
        }
        self.points
            .iter()
            .filter(|caret| caret.spelling == caret.caret)
            .filter_map(|caret| image(&caret.caret))
            .chain(spellings)
            .collect()
    }
}

/// By reader: the units holding a name P0 kept this round only because its
/// dead routes died at a bringer (WP-264).
pub(super) type BroughtKeeps = BTreeMap<Digest, BTreeSet<Digest>>;

impl Basis<'_> {
    /// Build `set`'s image and verify it against the pre-image. A reader with
    /// no usable pre-image whose claims the round does not withhold yet stops
    /// the check ([`decide`]): it is frozen first, and the next gate reads
    /// the others.
    pub fn publication(
        &self,
        set_id: Digest,
        set: &EditSet,
        make_declared: impl FnOnce() -> Result<Declared>,
        driver: &mut Driver,
        err: &mut dyn Write,
    ) -> Result<Publication> {
        let blobs = StoreBlobs(self.store);
        let kept = kept_spellings(set, self.retained.clone())?;
        let heads = head_obligations(set, self.heads)?;
        let (overlay, counts) =
            slip_apply::build_counted(set, set_id, &DiskFiles, &kept, &heads, &mut |_, bytes| {
                blobs.put(bytes).map(|_| ())
            })
            .map_err(|e| Failure::Input(format!("migrate run: build overlay: {e:?}")))?;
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
                verdict: Verdict { no_pre_image, overlay: Some(overlay_id), ..Verdict::default() },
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
            self.selected,
            FIRST_JUDGE_ROUND,
            true,
            err,
        )?;
        let checked = report
            .migration_verdicts(JudgeInput {
                plan: self.plan_id,
                declared: declared_id,
                round,
                overlay: overlay_id,
                sites: &[],
            })
            .ok_or_else(|| Failure::Input("publication gate is missing its image report".into()))?;
        let mut verdict = verdict_of(&report, &checked, round, no_pre_image);
        verdict.overlay = Some(overlay_id);
        Ok(Publication { image, verdict })
    }
}

/// The gate's reading of a verify `report` of an image, whose migration
/// tiers are `checked`, made in verify round `round`. The readers in
/// `no_pre_image` (all frozen) are left out. The judge reads its accepted
/// images with it too.
pub(super) fn verdict_of(
    report: &Report,
    checked: &MigrationReport,
    round: u64,
    no_pre_image: BTreeSet<Digest>,
) -> Verdict {
    let mut definite = report.migration_definite_rejections();
    // WP-277 (1c): a failed spelling obligation rejects the readers that
    // failed it, at the obligation's place: the final verify fails the run
    // on it, so the gate takes it back as a refutation of the edit there.
    let mut spellings = report.migration_spelling_failures();
    definite.rejected.extend(spellings.keys().copied());
    definite.nomination_only.retain(|observer| !spellings.contains_key(observer));
    definite.rejected.retain(|observer| !no_pre_image.contains(observer));
    definite.nomination_only.retain(|observer| !no_pre_image.contains(observer));
    let mut points = report.migration_error_points();
    let mut files = report.migration_post_files();
    // WP-277: kept only under forced proposals (one set of file indices per
    // reader, for the verdicts of the forced sites).
    let forcing = slip_model::force::propose();
    let reads: BTreeMap<Digest, BTreeSet<usize>> = files
        .iter()
        .filter(|(observer, _)| forcing && !no_pre_image.contains(*observer))
        .map(|(observer, read)| (*observer, read.clone()))
        .collect();
    let mut units = report.migration_finding_keys();
    let mut findings = if forcing { report.migration_finding_kinds() } else { BTreeMap::new() };
    let mut messages = if forcing { report.migration_messages() } else { BTreeMap::new() };
    let mut records = if forcing { report.migration_first_errors() } else { BTreeMap::new() };
    let rejected: BTreeMap<_, _> = definite
        .rejected
        .iter()
        .map(|&observer| {
            let failed = spellings.remove(&observer).unwrap_or_default();
            let mut message = messages.remove(&observer).unwrap_or_default();
            if forcing
                && message.is_empty()
                && let Some((_, key)) = failed.first()
            {
                message = format!("spelling {key} denotes_other");
            }
            let rejection = Rejection {
                points: points.remove(&observer).unwrap_or_default(),
                files: files.remove(&observer).unwrap_or_default(),
                units: units.remove(&observer).unwrap_or_default(),
                findings: findings.remove(&observer).unwrap_or_default(),
                message,
                first_record: records.remove(&observer),
                spellings: failed.into_iter().map(|(place, _)| place).collect(),
            };
            (observer, rejection)
        })
        .collect();
    let unverified = checked
        .observers
        .iter()
        .filter(|row| row.tier == MigrationTier::Unverified)
        .filter(|row| !rejected.contains_key(&row.observer))
        .filter(|row| !no_pre_image.contains(&row.observer))
        .count() as u64;
    let verified = checked
        .observers
        .iter()
        .filter(|_| forcing)
        .filter(|row| row.tier != MigrationTier::Unverified)
        .filter(|row| !rejected.contains_key(&row.observer))
        .filter(|row| !no_pre_image.contains(&row.observer))
        .map(|row| row.observer)
        .collect();
    let reasons = checked
        .observers
        .iter()
        .filter(|_| forcing)
        .filter(|row| row.tier == MigrationTier::Unverified)
        .filter(|row| !rejected.contains_key(&row.observer))
        .filter(|row| !no_pre_image.contains(&row.observer))
        .map(|row| (row.observer, row.reasons.iter().map(|r| r.name()).collect()))
        .collect();
    Verdict {
        checked: true,
        verify_round: round,
        overlay: None,
        no_pre_image,
        rejected,
        nomination_only: definite.nomination_only,
        unverified,
        reads,
        verified,
        reasons,
        parses: report.parses(),
        completeness: report.migration_parse_completeness(),
        cut_inputs: report.migration_cut_inputs(),
    }
}

/// WP-277 (J4): the forced sites of `set`, each 0 (confirmed), 1 (refuted)
/// or 2 (no verdict) by verify's reading `verdict` of its image `overlay`.
/// A site is refuted when a reader of its file was rejected, confirmed when
/// none was and one was verified, and has no verdict when no checked reader
/// read its file (a site whose bytes did not change has none: verify reads
/// only the overlay's files).
pub(super) fn forced_verdicts(
    set: &EditSet,
    overlay: &Overlay,
    verdict: &Verdict,
) -> BTreeMap<super::ForcedKey, usize> {
    // By overlay file: whether a reader of it was rejected, and whether one
    // was verified. One pass over the readers.
    let mut by_file: BTreeMap<usize, (bool, bool)> = BTreeMap::new();
    for (observer, read) in &verdict.reads {
        let rejected = verdict.rejected.contains_key(observer);
        let verified = verdict.verified.contains(observer);
        for &file in read {
            let seen = by_file.entry(file).or_default();
            seen.0 |= rejected;
            seen.1 |= verified;
        }
    }
    let index: BTreeMap<&[u8], usize> =
        overlay.files.iter().enumerate().map(|(i, f)| (f.path.as_slice(), i)).collect();
    let mut out = BTreeMap::new();
    for site in super::forced_census(set).sites.into_keys() {
        let seen = index.get(site.0.as_slice()).and_then(|i| by_file.get(i));
        let (rejected, verified) = seen.copied().unwrap_or_default();
        let slot = if rejected {
            1
        } else if verified {
            0
        } else {
            2
        };
        out.insert(site, slot);
    }
    out
}

/// WP-277 (2): for each forced site with no verdict in `verdicts`
/// ([`forced_verdicts`] slot 2), the readers of its file in `verdict`
/// (checked, not rejected, not verified) by the reasons verify left them
/// unverified: each reason with the number of those readers that have it,
/// and `readers` the number of them. A site whose file no checked reader
/// read has `readers` 0 and no reason.
pub(super) fn forced_unverified_reasons(
    overlay: &Overlay,
    verdict: &Verdict,
    verdicts: &BTreeMap<super::ForcedKey, usize>,
) -> BTreeMap<super::ForcedKey, BTreeMap<&'static str, u64>> {
    let index: BTreeMap<&[u8], usize> =
        overlay.files.iter().enumerate().map(|(i, f)| (f.path.as_slice(), i)).collect();
    let mut out = BTreeMap::new();
    for (site, _) in verdicts.iter().filter(|(_, slot)| **slot == 2) {
        let mut counts: BTreeMap<&'static str, u64> = BTreeMap::from([("readers", 0)]);
        if let Some(file) = index.get(site.0.as_slice()) {
            for (observer, read) in &verdict.reads {
                let Some(reasons) = verdict.reasons.get(observer) else { continue };
                if !read.contains(file) {
                    continue;
                }
                *counts.entry("readers").or_default() += 1;
                for reason in reasons {
                    *counts.entry(reason).or_default() += 1;
                }
            }
        }
        out.insert(site.clone(), counts);
    }
    out
}

/// WP-277: the forced sites' verdicts ([`forced_verdicts`]) with the
/// unverified reasons of the readers of those with none
/// ([`forced_unverified_reasons`]).
pub(super) fn forced_reading(
    set: &EditSet,
    overlay: &Overlay,
    verdict: &Verdict,
) -> super::ForcedReading {
    let verdicts = forced_verdicts(set, overlay, verdict);
    let reasons = forced_unverified_reasons(overlay, verdict, &verdicts);
    (verdicts, reasons)
}

/// What one gate does about its rejected readers.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Repairs {
    /// Subjects of the edits under the readers' error points.
    pub pins: BTreeSet<Digest>,
    pub frozen: BTreeMap<Digest, FrozenMapFailure>,
    /// WP-264: units that become bringer holders, whose names the next round
    /// walks with every bringer held (basis root extension 34).
    pub holders: BTreeSet<Digest>,
    /// WP-277 (J2): the readers whose error 0 no forced site holds, each with
    /// the forced sites of the files it read, which step down to their own
    /// refusal.
    pub forced_units: BTreeMap<Digest, u64>,
    /// WP-277: under forced proposals, the cause of each pin a refutation
    /// attributed to a fold check let through (`forced:<class>`), or
    /// `verify_point` for an edit under error 0.
    pub causes: BTreeMap<Digest, String>,
    /// WP-277: under forced proposals, the readers frozen whole because no
    /// forced site was left to take their refutation (step 3).
    pub unattributed: BTreeSet<Digest>,
    /// WP-277: under forced proposals, the outcome of each forced site of a
    /// rejected reader's files, by `(path, lo, hi)`, and of each fold check
    /// let through in one, by its index in the fold's list.
    pub sites: BTreeMap<SiteKey, SiteOutcome>,
    pub fold_sites: BTreeMap<usize, SiteOutcome>,
    /// WP-277: the undo ladder's new rungs, by site: a refuted forced site
    /// steps down ([`step_down`]).
    pub steps: BTreeMap<SiteKey, Rung>,
    /// WP-277: the sites already at their own refusal whose range holds a
    /// rejected reader's error 0 (step 3: the gate's ordinary repair).
    pub step3: BTreeSet<SiteKey>,
    /// WP-277: under forced proposals, how each rejected reader was
    /// attributed ([`ReaderRepair`]).
    pub readers: BTreeMap<Digest, ReaderRepair>,
    /// WP-277: the readers frozen while a forced site of their files was
    /// still above its own refusal before this gate: not the unforced
    /// planner's own freeze. The unforced plan the run compares itself with
    /// leaves them out. Empty unless the gate's rule is broken.
    pub frozen_forced_left: BTreeSet<Digest>,
    /// WP-277 E1: the sites at rung 0 (their original bytes) a rejected
    /// reader refuted, each with the evidence and the subjects it pinned.
    pub rung0: BTreeMap<SiteKey, Rung0Refutation>,
}

/// WP-277 E1 (d): a site at rung 0 a rejected reader refuted: its class,
/// the evidence (what blamed it, and the reader's verify message), its
/// subjects, and those the refutation pinned (none when all were pinned
/// or staying already).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Rung0Refutation {
    pub class: String,
    pub by: Blame,
    pub message: String,
    pub subjects: Vec<Digest>,
    pub pinned: Vec<Digest>,
}

/// WP-277 E1: the most bytes of a reader's verify message a refutation's
/// evidence keeps.
const EVIDENCE_MESSAGE: usize = 240;

/// WP-277: why a rejected reader is unattributed: its post-image did not
/// parse and its error 0 has no place in the image.
pub(super) const UNPLACED: &str = "first_error_unplaced";

/// WP-277 (1c): a rejected reader's `blamed_from` when a spelling
/// obligation it failed placed its refutation.
pub(super) const SPELLING: &str = "spelling";

/// WP-277 (5): a rejected reader's `blamed_from`, and its pins' cause, when
/// its error 0 fell in a stepped-back site.
pub(super) const STEPPED_BACK: &str = "stepped_back";

/// WP-277 (5): the subjects of the stepped-back sites (`given.back`) one of
/// `rejection`'s error-0 places falls in.
fn back_subjects(given: Forcing<'_>, rejection: &Rejection, overlay: &Overlay) -> BTreeSet<Digest> {
    let mut out = BTreeSet::new();
    for (path, range, _) in
        blame::first_places(rejection).into_iter().filter_map(|p| blame::place_range(overlay, p))
    {
        for (key, subject) in given.back {
            if key.0 == path && blame::meets((key.1, key.2), range) {
                out.insert(*subject);
            }
        }
    }
    out
}

/// A forced site: its file's path and its pre-image range.
pub(super) type SiteKey = (Vec<u8>, u64, u64);

/// The undo ladder: by site, its rung past [`Rung::Forced`].
pub(super) type SiteLadder = BTreeMap<SiteKey, Rung>;

/// WP-277: what blamed a rejected reader's refutation, and why it was
/// frozen if it was.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ReaderRepair {
    /// `first_error` (a forced site holds error 0), `spelling` (a forced
    /// site or an edit holds a spelling obligation it failed), `finding` (a
    /// finding names a forced site's subject), `file` (error 0 is placed, no
    /// forced site holds it: the forced sites of its files step down), or
    /// `none`.
    pub blamed_from: &'static str,
    /// `first_error_unplaced` when the reader's post-image did not parse and
    /// its error 0 has no place in the image.
    pub unattributed: Option<&'static str>,
    /// Why the gate froze it (step 3), if it did.
    pub frozen: Option<&'static str>,
}

impl Repairs {
    pub fn is_empty(&self) -> bool {
        self.pins.is_empty()
            && self.frozen.is_empty()
            && self.holders.is_empty()
            && self.steps.is_empty()
    }
}

/// What forced proposals give the gate: whether they are on
/// (`slip_model::force::propose`), the fold checks let through
/// (`FoldOutput::forced`), the undo ladder's rungs, and the files each
/// reader read (its inputs).
#[derive(Clone, Copy)]
pub(super) struct Forcing<'a> {
    pub on: bool,
    pub fold: &'a [ForcedFold],
    pub ladder: &'a SiteLadder,
    pub inputs: &'a BTreeMap<Digest, &'a BTreeSet<Vec<u8>>>,
    /// (5): the sites a stop for want of a pin stepped back, each with its
    /// refusal's subject (the unit whose move needed the site's edit).
    pub back: &'a BTreeMap<SiteKey, Digest>,
    /// WP-277 E1 (`slip_model::force::e1`): a refuted written site steps to
    /// rung 0 ([`Rung::Back`]) and pins nothing; a refuted site at rung 0
    /// (its bytes kept) pins its subjects ([`E1_RUNG0`]). No site is ever
    /// planned at its own refusal ([`Rung::Refuse`]).
    pub e1: bool,
}

/// WP-277 E1: the cause prefix of a pin a refutation of a site at rung 0
/// took (`rung0:<class>`).
pub(super) const E1_RUNG0: &str = "rung0";

static NO_FILES: BTreeSet<Vec<u8>> = BTreeSet::new();

#[cfg(test)]
impl Forcing<'static> {
    /// No check let through, an empty ladder, no inputs.
    pub fn none() -> Self {
        static NO_LADDER: SiteLadder = BTreeMap::new();
        static NO_INPUTS: BTreeMap<Digest, &BTreeSet<Vec<u8>>> = BTreeMap::new();
        static NO_BACK: BTreeMap<SiteKey, Digest> = BTreeMap::new();
        Forcing {
            on: false,
            fold: &[],
            ladder: &NO_LADDER,
            inputs: &NO_INPUTS,
            back: &NO_BACK,
            e1: false,
        }
    }
}

/// The rung a refuted forced site at `current` steps down to: a site
/// written by force (`candidate`) keeps its reference as written (step 1);
/// a site kept as written, a pair, or a step-1 site is planned as without
/// forcing, with its own refusal and pins (step 2).
pub(super) fn step_down(current: Rung, candidate: bool) -> Rung {
    if current == Rung::Forced && candidate { Rung::Keep } else { Rung::Refuse }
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
///
/// WP-277: under forced proposals a refutation a forced site takes never
/// freezes the reader and pins nothing: the site steps down the undo ladder
/// ([`step_down`]), per site, for every reader of it, once per gate from its
/// rung before the gate. First (a) what verify's output blames
/// ([`blame::reader`]: error 0's spelling, expansion sites or caret in a
/// forced site's range (an edit written by force or a site kept as written),
/// in an ordinary planned edit, or at a fold check's reference; a finding on
/// a subject or on a check's units) takes it: a forced site steps down, a
/// check let through pins its repair (`ForcedFold::repair`: the end of a
/// split hold its stayer left behind), an ordinary edit pins its subjects. A
/// forced site blamed while at its own refusal before the gate is at step 3
/// and pins the subjects of its edits. The reader's other forced sites are
/// cleared as collateral. (b) A reader nothing above step 2 takes has every
/// forced site of the files it read that is still above its own refusal
/// step down to it together (step 2), and the checks let through there pin
/// their repairs: by file (J2) when its error 0 is placed, as
/// `collateral_reverted` when it is not. Only a reader with nothing forced
/// left in what it read gets the ordinary repair, by its error 0's caret,
/// and is frozen when that pins nothing: the unforced planner's own freeze.
/// Every forced site of a rejected reader's files gets its outcome in
/// `Repairs::sites` (`fold_sites` for the checks).
#[allow(clippy::too_many_arguments, reason = "the gate's inputs, one per source")]
#[allow(clippy::too_many_lines, reason = "one pass over the rejected readers")]
pub(super) fn repairs(
    set: &EditSet,
    overlay: &Overlay,
    verdict: &Verdict,
    settled: (&BTreeSet<Digest>, &StaySetPart),
    frozen: &BTreeMap<Digest, FrozenMapFailure>,
    (mains, brought): (&BTreeMap<Digest, Vec<u8>>, &BroughtKeeps),
    (round, last_round): (u64, bool),
    given: Forcing<'_>,
) -> Repairs {
    let (adopted, stay_set) = settled;
    let open = |edits: &mut dyn Iterator<Item = &Edit>| -> BTreeSet<Digest> {
        edits
            .flat_map(|edit| edit.subjects.iter().copied())
            .filter(|key| !adopted.contains(key) && stay_set.get(key).is_none())
            .collect()
    };
    let mut out = Repairs::default();
    let forcing = given.on;
    let classes = forced_classes(set);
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
        let mut record = ReaderRepair { blamed_from: "none", ..ReaderRepair::default() };
        // Under forcing: whether a forced site of its files was still above
        // its own refusal before this gate (a freeze then is not the
        // unforced planner's own, [`Repairs::frozen_forced_left`]).
        let mut forced_left = false;
        if forcing {
            let inputs = given.inputs.get(observer).copied().unwrap_or(&NO_FILES);
            let blame =
                blame::reader(set, overlay, (*observer, inputs), rejection, &classes, given.fold);
            let placed = !blame::first_places(rejection).is_empty();
            // A post-image that did not parse (no finding), whose error 0
            // has no place in the image.
            if !placed && rejection.findings.is_empty() && rejection.units.is_empty() {
                record.unattributed = Some(UNPLACED);
            }
            forced_left = if given.e1 {
                // E1: a written site not at rung 0 is what is left.
                blame.places.iter().any(|(p, site)| {
                    site.candidate
                        && given.ladder.get(&site_key(set, p)).is_none_or(|r| *r < Rung::Back)
                })
            } else {
                blame.places.keys().any(|p| before(given, &site_key(set, p)).is_some())
            };
            // (a): what error 0 (or a finding) falls on takes the
            // refutation: a forced site steps down from its rung before this
            // gate (once, whichever readers blame it: a site another reader
            // of this gate stepped is taken here too), a check let through
            // pins its repair, an ordinary edit pins its subjects. A blamed
            // site already at its own refusal before this gate is at step 3:
            // the edits there pin their subjects (the gate's ordinary repair).
            let blamed = blame.blamed();
            if blamed {
                let point = |b: &Blame| matches!(b, Blame::Error { .. } | Blame::Spelling { .. });
                let mut by = blame.places.values().filter_map(|p| p.by.as_ref());
                let by_point = by.any(point)
                    || blame.checks.values().flatten().any(point)
                    || blame.ordinary.iter().any(|(_, b, _)| point(b));
                record.blamed_from = match (by_point, rejection.by_spelling()) {
                    (true, true) => SPELLING,
                    (true, false) => "first_error",
                    (false, _) => "finding",
                };
                let (under, taken) =
                    blamed_pins(set, &blame, given, settled, &rejection.message, &mut out);
                if taken || !under.is_empty() {
                    out.pins.extend(under);
                    out.readers.insert(*observer, record);
                    continue;
                }
            }
            // (b): nothing took it: every forced site of its files still
            // above its own refusal before this gate steps down to it
            // together (J2 by file when error 0 is placed, as
            // `collateral_reverted` when it is not; a site another reader of
            // this gate reverted counts here too), and the checks let
            // through there pin their repairs. No reader is frozen while a
            // forced site of its files is left.
            let outcome = if placed {
                SiteOutcome::Refuted(Blame::File { observer: *observer })
            } else {
                SiteOutcome::Reverted { observer: *observer }
            };
            let (under, reverted) = revert_pins(set, &blame, given, settled, &outcome, &mut out);
            if reverted > 0 || !under.is_empty() {
                if !blamed {
                    record.blamed_from = if placed { "file" } else { "none" };
                }
                if placed {
                    out.forced_units.insert(*observer, reverted);
                }
                out.pins.extend(under);
                out.readers.insert(*observer, record);
                continue;
            }
            // Step 3, nothing forced left in what it read: error 0 in a site
            // already at its own refusal; the ordinary repair follows.
            for (path, range, _) in blame::first_places(rejection)
                .into_iter()
                .filter_map(|p| blame::place_range(overlay, p))
            {
                for (key, rung) in given.ladder {
                    if *rung == Rung::Refuse && key.0 == path && blame::meets((key.1, key.2), range)
                    {
                        out.step3.insert(key.clone());
                    }
                }
            }
        }
        let main = mains.get(observer).filter(|_| !frozen.contains_key(observer));
        let points = rejection.gate_points(forcing);
        let mut under = open(&mut edits_at(set, overlay, &points));
        // WP-277 (5): error 0 in a stepped-back site with no edit under it:
        // the bytes the site kept broke the reader, so the site's subject
        // (the unit whose move needed its edit) is pinned, not the reader.
        if forcing && under.is_empty() {
            for key in back_subjects(given, rejection, overlay) {
                if !adopted.contains(&key) && stay_set.get(&key).is_none() {
                    out.causes.entry(key).or_insert_with(|| STEPPED_BACK.to_owned());
                    under.insert(key);
                }
            }
        }
        // WP-264: verify's finding names a unit holding a name kept past a
        // bringer. That keep was optimistic: the unit reverts to WP-398.
        let revert: BTreeSet<Digest> = if under.is_empty() {
            let kept = brought.get(observer).into_iter().flatten();
            kept.filter(|u| rejection.units.contains(*u)).copied().collect()
        } else {
            BTreeSet::new()
        };
        // WP-277: under forced proposals the edit under error 0 is pinned in
        // the last round too; only a refutation nothing takes freezes.
        let unattributed = under.is_empty() && revert.is_empty();
        if let Some(main) = main.filter(|_| unattributed || (last_round && !forcing)) {
            let failure =
                FrozenMapFailure { main_file: main.clone(), round, cause: FROZEN_CAUSE.to_owned() };
            out.frozen.insert(*observer, failure);
            if forced_left {
                out.frozen_forced_left.insert(*observer);
            }
            if forcing && unattributed {
                out.unattributed.insert(*observer);
                record.frozen = Some(record.unattributed.unwrap_or(if points.is_empty() {
                    "findings_outside_forced_sites"
                } else {
                    "first_error_outside_forced_sites"
                }));
            }
        } else if !under.is_empty() {
            if forcing {
                record.blamed_from = if rejection.by_spelling() {
                    SPELLING
                } else if under.iter().any(|k| out.causes.get(k).is_some_and(|c| c == STEPPED_BACK))
                {
                    STEPPED_BACK
                } else {
                    "first_error"
                };
                for &key in &under {
                    out.causes.entry(key).or_insert_with(|| "verify_point".to_owned());
                }
            }
            out.pins.extend(under);
        } else if !revert.is_empty() {
            out.holders.extend(revert);
        } else {
            let all = open(&mut edits_in(set, overlay, &rejection.files));
            if forcing {
                for &key in &all {
                    out.causes.entry(key).or_insert_with(|| "frozen_reader".to_owned());
                }
            }
            out.pins.extend(all);
        }
        if forcing {
            out.readers.insert(*observer, record);
        }
    }
    out
}

/// WP-277 (a): the forced sites `blame` blames step down the ladder
/// (`out.steps`), the fold checks it blames pin their open repairs, and the
/// ordinary edits it blames pin their open subjects, each with its cause.
/// A blamed site already at its own refusal before this gate is at step 3
/// (`out.step3`) and pins the open subjects of its edits. Every site and
/// check of `blame` gets its outcome in `out`: refuted when blamed, else
/// collateral. The pins, and whether a site stepped down.
fn blamed_pins(
    set: &EditSet,
    blame: &blame::ReaderBlame,
    given: Forcing<'_>,
    (adopted, stay_set): (&BTreeSet<Digest>, &StaySetPart),
    message: &str,
    out: &mut Repairs,
) -> (BTreeSet<Digest>, bool) {
    let open = |key: &&Digest| !adopted.contains(*key) && stay_set.get(key).is_none();
    let mut under = BTreeSet::new();
    let mut pin = |keys: &[Digest], cause: &dyn Fn() -> String, out: &mut Repairs| {
        for key in keys.iter().filter(open) {
            under.insert(*key);
            out.causes.entry(*key).or_insert_with(cause);
        }
    };
    let mut stepped = false;
    let outcome =
        |b: &Option<Blame>| b.clone().map_or(SiteOutcome::Collateral, SiteOutcome::Refuted);
    let verify_point = || "verify_point".to_owned();
    for (place, site) in &blame.places {
        let key = site_key(set, place);
        blame::note(&mut out.sites, key.clone(), outcome(&site.by));
        if site.by.is_some() && given.e1 {
            // E1: a written site steps to rung 0 and pins nothing; a site
            // at rung 0 already pins its subjects.
            if site.candidate && e1_back(given, out, key.clone()) {
                stepped = true;
            } else {
                let pinned: Vec<Digest> = site.subjects.iter().filter(open).copied().collect();
                pin(&pinned, &|| format!("{E1_RUNG0}:{}", site.class), out);
                if let Some(by) = &site.by {
                    let mut message = message.to_owned();
                    if message.len() > EVIDENCE_MESSAGE {
                        let mut end = EVIDENCE_MESSAGE;
                        while !message.is_char_boundary(end) {
                            end -= 1;
                        }
                        message.truncate(end);
                    }
                    let refutation = Rung0Refutation {
                        class: site.class.clone(),
                        by: by.clone(),
                        message,
                        subjects: site.subjects.clone(),
                        pinned,
                    };
                    out.rung0.entry(key).or_insert(refutation);
                }
            }
        } else if site.by.is_some() {
            if step(given, out, key.clone(), site.candidate) {
                stepped = true;
            } else {
                out.step3.insert(key);
                pin(&site.subjects, &verify_point, out);
            }
        }
    }
    for (&i, by) in &blame.checks {
        blame::note(&mut out.fold_sites, i, outcome(by));
        if by.is_some() {
            let check = &given.fold[i];
            pin(&check.repair, &|| format!("forced:{}", check.class), out);
        }
    }
    for (subjects, by, place) in &blame.ordinary {
        // E1: a refuted written edit steps to rung 0 and pins nothing.
        if given.e1 {
            let key = site_key(set, place);
            blame::note(&mut out.sites, key.clone(), SiteOutcome::Refuted(by.clone()));
            if e1_back(given, out, key) {
                stepped = true;
                continue;
            }
        }
        pin(subjects, &verify_point, out);
    }
    (under, stepped)
}

/// WP-277: every forced site of `blame` (those of the files its reader
/// read) not at its own refusal before this gate steps down to it, and every fold check
/// let through in one of those files pins its open repairs, each with
/// `outcome`. The open repairs, and how many sites stepped down.
fn revert_pins(
    set: &EditSet,
    blame: &blame::ReaderBlame,
    given: Forcing<'_>,
    (adopted, stay_set): (&BTreeSet<Digest>, &StaySetPart),
    outcome: &SiteOutcome,
    out: &mut Repairs,
) -> (BTreeSet<Digest>, u64) {
    let mut reverted = 0;
    for (place, site) in &blame.places {
        let key = site_key(set, place);
        // E1: only a written site steps, to rung 0; a site at rung 0 is
        // where it would step to.
        if given.e1 {
            if site.candidate && e1_back(given, out, key.clone()) {
                blame::note(&mut out.sites, key, outcome.clone());
                reverted += 1;
            }
            continue;
        }
        if before(given, &key).is_some() {
            blame::note(&mut out.sites, key.clone(), outcome.clone());
            out.steps.insert(key, Rung::Refuse);
            reverted += 1;
        }
    }
    let mut under = BTreeSet::new();
    for &i in blame.checks.keys() {
        let check = &given.fold[i];
        if check.at.is_none() {
            continue;
        }
        blame::note(&mut out.fold_sites, i, outcome.clone());
        for &key in &check.repair {
            if !adopted.contains(&key) && stay_set.get(&key).is_none() {
                under.insert(key);
                out.causes.entry(key).or_insert_with(|| format!("forced:{}", check.class));
            }
        }
    }
    (under, reverted)
}

/// The rung of the site `key` before this gate (the run's ladder), when it
/// is above its own refusal: what a gate steps down from, once per gate
/// whichever of its readers blame the site.
fn before(given: Forcing<'_>, key: &SiteKey) -> Option<Rung> {
    let rung = given.ladder.get(key).copied().unwrap_or(Rung::Forced);
    (rung < Rung::Refuse).then_some(rung)
}

/// WP-277 E1: steps the written site `key` to rung 0 ([`Rung::Back`]);
/// false when it was there before this gate.
fn e1_back(given: Forcing<'_>, out: &mut Repairs, key: SiteKey) -> bool {
    if given.ladder.get(&key).is_some_and(|rung| *rung >= Rung::Back) {
        return false;
    }
    out.steps.insert(key, Rung::Back);
    true
}

/// Steps the site `key` down the ladder from its rung before this gate;
/// false when it was at its own refusal already (step 3).
fn step(given: Forcing<'_>, out: &mut Repairs, key: SiteKey, candidate: bool) -> bool {
    let Some(current) = before(given, &key) else { return false };
    let next = step_down(current, candidate);
    let slot = out.steps.entry(key).or_insert(next);
    *slot = (*slot).max(next);
    true
}

/// A forced place's site key: its file's path and its range.
fn site_key(set: &EditSet, place: &(u64, u64, u64)) -> SiteKey {
    let path = usize::try_from(place.0).ok().and_then(|i| set.files.get(i));
    (path.map(|f| f.path.clone()).unwrap_or_default(), place.1, place.2)
}

/// WP-277: the forced sites of `set` (its `forced <class>` reports), by
/// `(file, lo, hi)`, with their class (E1: a declined name's by its
/// decline, `slip_model::force::DECLINE`).
fn forced_classes(set: &EditSet) -> BTreeMap<(u64, u64, u64), String> {
    let mut out = BTreeMap::new();
    let mut declines = BTreeMap::new();
    for r in &set.reports {
        let Some(p) = r.report.place else { continue };
        if let Some(class) = slip_model::force::decline_of(&r.report.message) {
            declines.entry((p.file, p.lo, p.hi)).or_insert(class);
        } else if let Some(class) = slip_model::force::class_of(&r.report.message) {
            out.entry((p.file, p.lo, p.hi)).or_insert_with(|| class.to_owned());
        }
    }
    // E1: a declined name's site is named by its decline's class.
    for (place, class) in &mut out {
        if let Some(decline) = declines.get(place) {
            (*decline).clone_into(class);
        }
    }
    out
}

/// The edits whose applied spans hold one of `points`.
fn edits_at<'a>(
    set: &'a EditSet,
    overlay: &Overlay,
    points: &[(usize, u64)],
) -> impl Iterator<Item = &'a Edit> {
    let mut hit = BTreeSet::new();
    for &(file, offset) in points {
        let Some(file) = overlay.files.get(file) else { continue };
        let Some(span) =
            file.spans.iter().find(|span| span.post_lo <= offset && offset < span.post_hi)
        else {
            continue;
        };
        let Some(index) = set.files.iter().position(|f| f.path == file.path) else { continue };
        for (i, edit) in set.edits.iter().enumerate() {
            let inside = edit.lo <= span.pre_lo && span.pre_hi <= edit.hi;
            let overlaps = edit.lo < span.pre_hi && span.pre_lo < edit.hi;
            if edit.file == index as u64 && (inside || overlaps) {
                hit.insert(i);
            }
        }
    }
    hit.into_iter().map(|i| &set.edits[i])
}

/// The edits in the overlay files `files`.
fn edits_in<'a>(
    set: &'a EditSet,
    overlay: &Overlay,
    files: &BTreeSet<usize>,
) -> impl Iterator<Item = &'a Edit> {
    let indices = set_indices(set, overlay, files);
    set.edits.iter().filter(move |edit| indices.contains(&edit.file))
}

/// The set's file indices of the overlay files `files`.
fn set_indices(set: &EditSet, overlay: &Overlay, files: &BTreeSet<usize>) -> BTreeSet<u64> {
    files
        .iter()
        .filter_map(|&file| overlay.files.get(file))
        .filter_map(|file| set.files.iter().position(|f| f.path == file.path))
        .map(|index| index as u64)
        .collect()
}

#[cfg(test)]
mod tests {
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};

    use super::*;

    fn golden_set() -> EditSet {
        let json = slip_model::json::parse(include_bytes!(
            "../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap();
        let set = EditSet::from_json(&json).unwrap();
        assert!(!set.edits[0].subjects.is_empty());
        set
    }

    /// An image of `set`'s first edit: one file, one span over the edit.
    fn image(set: &EditSet) -> Overlay {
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

    /// Written carets at `points`, error `i` at the `i`th.
    fn carets(points: Vec<(usize, u64)>) -> Vec<ErrorCaret> {
        let place = |(file, offset)| Some(CaretPlace::Image(file, offset));
        (0u32..)
            .zip(points)
            .map(|(i, at)| ErrorCaret {
                index: Some(i),
                spelling: place(at),
                caret: place(at),
                expansions: vec![],
            })
            .collect()
    }

    fn rejected(points: Vec<(usize, u64)>) -> Verdict {
        let rejection = Rejection {
            points: carets(points),
            files: BTreeSet::from([0]),
            ..Rejection::default()
        };
        Verdict { rejected: BTreeMap::from([(READER, rejection)]), ..Verdict::default() }
    }

    fn mains() -> BTreeMap<Digest, Vec<u8>> {
        BTreeMap::from([(READER, b"/src/main.cpp".to_vec()), (SECOND, b"/src/two.cpp".to_vec())])
    }

    const SECOND: Digest = Digest([8; 32]);

    /// [`READER`] and [`SECOND`] rejected, each with error 0 at `point`.
    fn both_rejected(point: (usize, u64)) -> Verdict {
        let mut out = rejected(vec![point]);
        let rejection = out.rejected[&READER].clone();
        out.rejected.insert(SECOND, rejection);
        out
    }

    fn subjects(set: &EditSet) -> BTreeSet<Digest> {
        set.edits
            .iter()
            .filter(|e| e.file == set.edits[0].file)
            .flat_map(|e| e.subjects.clone())
            .collect()
    }

    /// Two forced sites in the golden set's file: `[10, 20)` (a candidate
    /// written by force) and `[40, 50)`, a site kept as written (no edit),
    /// with an image whose span writes the first to `[10, 14)`.
    fn forced_shape() -> (EditSet, Overlay) {
        use slip_model::edits::{Place, Report, Severity};
        use slip_model::editset::Reported;
        let mut set = golden_set();
        set.edits.truncate(1);
        (set.edits[0].file, set.edits[0].lo, set.edits[0].hi) = (0, 10, 20);
        set.reports = [(10, 20, "requalify"), (40, 50, "macro_body")]
            .map(|(lo, hi, class)| Reported {
                report: Report {
                    place: Some(Place { file: 0, lo, hi }),
                    severity: Severity::Note,
                    message: slip_model::force::note(class),
                    attached: false,
                },
                observers: 1,
                first: vec![],
            })
            .into();
        let mut overlay = image(&set);
        overlay.files[0].spans[0] =
            OverlaySpan { pre_lo: 10, pre_hi: 20, post_lo: 10, post_hi: 14 };
        (set, overlay)
    }

    /// The gate under forced proposals over [`forced_shape`], with `ladder`.
    fn forced_repairs(
        set: &EditSet,
        overlay: &Overlay,
        at: &Verdict,
        ladder: &SiteLadder,
    ) -> Repairs {
        let stay = StaySetPart::default();
        let inputs = BTreeMap::new();
        repairs(
            set,
            overlay,
            at,
            (&BTreeSet::new(), &stay),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (2, false),
            Forcing {
                on: true,
                fold: &[],
                ladder,
                inputs: &inputs,
                back: &BTreeMap::new(),
                e1: false,
            },
        )
    }

    fn key(set: &EditSet, lo: u64, hi: u64) -> SiteKey {
        (set.files[0].path.clone(), lo, hi)
    }

    /// WP-277: the undo ladder, per site. A candidate error 0 blames steps
    /// to step 1 (kept as written), pins nothing and freezes nothing; blamed
    /// again it steps to step 2 (its own refusal); blamed at step 2 the
    /// reader goes to step 3, the gate's ordinary repair. A kept site
    /// blamed goes to step 2 at once. Only error 0 counts: error 1 at the
    /// kept site leaves it at its rung.
    #[test]
    fn wp277_a_refuted_site_steps_down_the_ladder() {
        let (set, overlay) = forced_shape();
        let (a, b) = (key(&set, 10, 20), key(&set, 40, 50));
        let at = rejected(vec![(0, 11), (0, 42)]);

        let out = forced_repairs(&set, &overlay, &at, &SiteLadder::new());
        assert_eq!(out.steps, BTreeMap::from([(a.clone(), Rung::Keep)]));
        assert!(out.pins.is_empty() && out.frozen.is_empty());
        assert_eq!(out.readers[&READER].blamed_from, "first_error");
        assert!(matches!(out.sites[&a], SiteOutcome::Refuted(Blame::Error { offset: 11, .. })));
        assert!(matches!(out.sites[&b], SiteOutcome::Collateral));

        let step1 = SiteLadder::from([(a.clone(), Rung::Keep)]);
        let out = forced_repairs(&set, &overlay, &at, &step1);
        assert_eq!(out.steps, BTreeMap::from([(a.clone(), Rung::Refuse)]));
        assert!(out.pins.is_empty() && out.frozen.is_empty());

        let step2 = SiteLadder::from([(a.clone(), Rung::Refuse)]);
        let out = forced_repairs(&set, &overlay, &at, &step2);
        assert!(out.steps.is_empty());
        assert_eq!(out.step3, BTreeSet::from([a.clone()]));
        assert_eq!(out.pins, set.edits[0].subjects.iter().copied().collect());

        let kept = rejected(vec![(0, 40)]);
        let out = forced_repairs(&set, &overlay, &kept, &SiteLadder::new());
        assert_eq!(out.steps, BTreeMap::from([(b, Rung::Refuse)]));
    }

    /// WP-277 (a): readers that share error 0 at a site kept as written
    /// (the `#define` body their expansions spell) all take it at the site:
    /// it steps once, from its rung before the gate, to its own refusal;
    /// no reader goes to step 3 or is frozen, and no other site moves.
    #[test]
    fn wp277_readers_sharing_error_0_step_its_site_once_and_none_freezes() {
        let (set, overlay) = forced_shape();
        let b = key(&set, 40, 50);
        let at = both_rejected((0, 42));
        let out = forced_repairs(&set, &overlay, &at, &SiteLadder::new());
        assert_eq!(out.steps, BTreeMap::from([(b.clone(), Rung::Refuse)]));
        assert!(out.step3.is_empty() && out.frozen.is_empty() && out.pins.is_empty());
        assert!(out.frozen_forced_left.is_empty());
        for reader in [READER, SECOND] {
            assert_eq!(out.readers[&reader].blamed_from, "first_error");
        }
        assert!(matches!(out.sites[&b], SiteOutcome::Refuted(Blame::Error { .. })));
    }

    /// WP-277 (b): readers whose error 0 no site, check or edit holds step
    /// every forced site of their files to its own refusal together, each
    /// counting the sites still above it before the gate (another reader of
    /// the gate stepping them first changes nothing): none is frozen. Only
    /// with nothing forced left do they go to step 3, frozen as the unforced
    /// planner would.
    #[test]
    fn wp277_readers_with_no_hit_step_their_sites_together_without_a_freeze() {
        let (set, overlay) = forced_shape();
        let (a, b) = (key(&set, 10, 20), key(&set, 40, 50));
        let at = both_rejected((0, 25));
        let out = forced_repairs(&set, &overlay, &at, &SiteLadder::new());
        assert_eq!(
            out.steps,
            BTreeMap::from([(a.clone(), Rung::Refuse), (b.clone(), Rung::Refuse)])
        );
        assert!(out.frozen.is_empty() && out.pins.is_empty() && out.step3.is_empty());
        assert_eq!(out.forced_units, BTreeMap::from([(READER, 2), (SECOND, 2)]));
        for reader in [READER, SECOND] {
            assert_eq!(out.readers[&reader].blamed_from, "file");
        }

        let reverted = SiteLadder::from([(a, Rung::Refuse), (b, Rung::Refuse)]);
        let out = forced_repairs(&set, &overlay, &at, &reverted);
        assert!(out.steps.is_empty());
        assert_eq!(out.frozen.keys().copied().collect::<Vec<_>>(), [READER, SECOND]);
        assert!(out.frozen_forced_left.is_empty());
    }

    /// WP-277 (a): error 0 in an ordinary planned edit (no forced site's)
    /// pins that edit's subjects (`verify_point`), as the gate does without
    /// forcing; no forced site steps and the reader is not frozen.
    #[test]
    fn wp277_error_0_in_an_ordinary_edit_pins_its_subjects() {
        let (mut set, mut overlay) = forced_shape();
        let subject = Digest([11; 32]);
        let mut ordinary = set.edits[0].clone();
        (ordinary.lo, ordinary.hi, ordinary.subjects) = (60, 70, vec![subject]);
        set.edits.push(ordinary);
        overlay.files[0].spans.push(OverlaySpan {
            pre_lo: 60,
            pre_hi: 70,
            post_lo: 54,
            post_hi: 58,
        });
        let at = rejected(vec![(0, 55)]);
        let out = forced_repairs(&set, &overlay, &at, &SiteLadder::new());
        assert_eq!(out.pins, BTreeSet::from([subject]));
        assert_eq!(out.causes[&subject], "verify_point");
        assert!(out.steps.is_empty() && out.frozen.is_empty());
        assert_eq!(out.readers[&READER].blamed_from, "first_error");
    }

    /// WP-277 (1c): a reader rejected for a spelling obligation it failed
    /// (its post-image parsed) takes the refutation at the obligation's
    /// place: under forcing the forced site there steps down (step 1, no pin,
    /// no freeze), `blamed_from: spelling`; without forcing the edit there
    /// pins its subjects, as an error point inside it would.
    #[test]
    fn wp277_a_failed_spelling_obligation_steps_its_site_or_pins_its_edit() {
        let (set, overlay) = forced_shape();
        let a = key(&set, 10, 20);
        let spelled = |offset| {
            let rejection = Rejection {
                files: BTreeSet::from([0]),
                spellings: vec![CaretPlace::Image(0, offset)],
                ..Rejection::default()
            };
            Verdict { rejected: BTreeMap::from([(READER, rejection)]), ..Verdict::default() }
        };
        let out = forced_repairs(&set, &overlay, &spelled(11), &SiteLadder::new());
        assert_eq!(out.steps, BTreeMap::from([(a.clone(), Rung::Keep)]));
        assert!(out.pins.is_empty() && out.frozen.is_empty());
        assert_eq!(out.readers[&READER].blamed_from, SPELLING);
        assert!(matches!(out.sites[&a], SiteOutcome::Refuted(Blame::Spelling { offset: 11, .. })));

        let plain = golden_set();
        let at = spelled(plain.edits[0].lo + 1);
        let stay = StaySetPart::default();
        let out = repairs(
            &plain,
            &image(&plain),
            &at,
            (&BTreeSet::new(), &stay),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (2, false),
            Forcing::none(),
        );
        assert_eq!(out.pins, plain.edits[0].subjects.iter().copied().collect());
        assert!(out.frozen.is_empty());
    }

    /// WP-277 (2): a forced site with no verdict lists the reasons of the
    /// checked readers of its file that verify left unverified; a site with
    /// a verdict lists none.
    #[test]
    fn wp277_a_no_verdict_site_lists_its_readers_reasons() {
        let (set, overlay) = forced_shape();
        let verdict = Verdict {
            reads: BTreeMap::from([(READER, BTreeSet::from([0])), (SECOND, BTreeSet::from([0]))]),
            reasons: BTreeMap::from([
                (READER, BTreeSet::from(["spelling"])),
                (SECOND, BTreeSet::from(["spelling", "coverage"])),
            ]),
            ..Verdict::default()
        };
        let (verdicts, reasons) = forced_reading(&set, &overlay, &verdict);
        assert!(verdicts.values().all(|slot| *slot == 2), "{verdicts:?}");
        assert_eq!(reasons.len(), verdicts.len());
        for counts in reasons.values() {
            let expected = BTreeMap::from([("readers", 2), ("spelling", 2), ("coverage", 1)]);
            assert_eq!(*counts, expected);
        }
        let verified = Verdict { verified: BTreeSet::from([READER]), ..verdict };
        let (verdicts, reasons) = forced_reading(&set, &overlay, &verified);
        assert!(verdicts.values().all(|slot| *slot == 0), "{verdicts:?}");
        assert!(reasons.is_empty());
    }

    /// WP-277 item 4: a reader whose error 0 has no place (the caret
    /// dropped) is not frozen first: the forced sites of its files go to
    /// step 2 together, as `collateral_reverted`, and it is recorded as
    /// `first_error_unplaced`. Error 1 at a forced site blames nothing.
    /// Only once no site is left to revert is it frozen, for that reason.
    #[test]
    fn wp277_an_unplaced_first_error_reverts_its_sites_before_freezing() {
        let (set, overlay) = forced_shape();
        let (a, b) = (key(&set, 10, 20), key(&set, 40, 50));
        let mut at = rejected(vec![(0, 30), (0, 11)]);
        at.rejected.get_mut(&READER).unwrap().points.remove(0);

        let out = forced_repairs(&set, &overlay, &at, &SiteLadder::new());
        assert_eq!(
            out.steps,
            BTreeMap::from([(a.clone(), Rung::Refuse), (b.clone(), Rung::Refuse)])
        );
        assert!(out.frozen.is_empty() && out.pins.is_empty());
        assert!(out.sites.values().all(|o| matches!(o, SiteOutcome::Reverted { .. })));
        let record = &out.readers[&READER];
        assert_eq!(
            (record.blamed_from, record.unattributed, record.frozen),
            ("none", Some(UNPLACED), None)
        );

        let reverted = SiteLadder::from([(a, Rung::Refuse), (b, Rung::Refuse)]);
        let out = forced_repairs(&set, &overlay, &at, &reverted);
        assert!(out.steps.is_empty());
        assert_eq!(out.frozen.keys().copied().collect::<Vec<_>>(), [READER]);
        assert_eq!(out.readers[&READER].frozen, Some(UNPLACED));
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
            (&BTreeSet::new(), &stay),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (2, false),
            Forcing::none(),
        );
        assert_eq!(out.pins, set.edits[0].subjects.iter().copied().collect());
        assert!(out.frozen.is_empty());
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
            (&BTreeSet::new(), &stay),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (4, true),
            Forcing::none(),
        );
        assert!(out.pins.is_empty());
        let frozen = &out.frozen[&READER];
        assert_eq!((frozen.round, frozen.cause.as_str()), (4, FROZEN_CAUSE));
        assert_eq!(frozen.main_file, b"/src/main.cpp");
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
            (&BTreeSet::new(), &stay),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (1, false),
            Forcing::none(),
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
                (&BTreeSet::new(), &stay),
                &BTreeMap::new(),
                (&mains(), brought),
                (2, last_round),
                Forcing::none(),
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
            (&BTreeSet::new(), &stay),
            &frozen,
            (&mains, &BroughtKeeps::new()),
            (3, false),
            Forcing::none(),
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
            (&BTreeSet::new(), &stay),
            &frozen,
            (&BTreeMap::new(), &BroughtKeeps::new()),
            (3, false),
            Forcing::none(),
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
                (&BTreeSet::new(), &stay),
                &frozen,
                (&mains(), &BroughtKeeps::new()),
                (2, last_round),
                Forcing::none(),
            );
            assert!(out.frozen.is_empty());
            assert_eq!(out.pins, subjects(&set));
        }
        // Nothing left to pin: no repair, so the caller withholds.
        let out = repairs(
            &set,
            &image,
            &at,
            (&subjects(&set), &stay),
            &frozen,
            (&mains(), &BroughtKeeps::new()),
            (3, false),
            Forcing::none(),
        );
        assert!(out.is_empty());
    }
}
