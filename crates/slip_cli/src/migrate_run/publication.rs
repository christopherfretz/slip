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
use slip_model::migrate::StaySetPart;
use slip_model::overlay::Overlay;
use slip_reduce::fold::{ForcedFold, FrozenMapFailure};
use slip_verify::run::Report;
use slip_verify::run::migration::{JudgeInput, MigrationReport, MigrationTier};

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
    /// WP-277: verify's post-image parses (one per reader read) and their
    /// second parses (`verify.reparsed`).
    pub parses: (u64, u64),
}

#[derive(Clone, Debug, Default)]
pub(super) struct Rejection {
    /// Primary error points, as `(overlay file index, post offset)`.
    pub points: Vec<(usize, u64)>,
    /// The overlay files the reader read.
    pub files: BTreeSet<usize>,
    /// The units its listed direct findings name (changed, removed, added).
    pub units: BTreeSet<Digest>,
    /// WP-277: every unit its findings name, with the finding's kind, and
    /// verify's message for it (its parse's first error when its post-image
    /// did not parse): what blames a forced site, and its audit record.
    pub findings: BTreeMap<Digest, &'static str>,
    pub message: String,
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
    let rejected: BTreeMap<_, _> = definite
        .rejected
        .iter()
        .map(|&observer| {
            let rejection = Rejection {
                points: points.remove(&observer).unwrap_or_default(),
                files: files.remove(&observer).unwrap_or_default(),
                units: units.remove(&observer).unwrap_or_default(),
                findings: findings.remove(&observer).unwrap_or_default(),
                message: messages.remove(&observer).unwrap_or_default(),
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
        parses: report.parses(),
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

/// What one gate does about its rejected readers.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Repairs {
    /// Subjects of the edits under the readers' error points.
    pub pins: BTreeSet<Digest>,
    pub frozen: BTreeMap<Digest, FrozenMapFailure>,
    /// WP-264: units that become bringer holders, whose names the next round
    /// walks with every bringer held (basis root extension 34).
    pub holders: BTreeSet<Digest>,
    /// WP-277 (J2): the readers refuted as a unit, each with the forced
    /// edits of the files it read, whose subjects it pins.
    pub forced_units: BTreeMap<Digest, u64>,
    /// WP-277: under forced proposals, the cause of each pin a refutation
    /// attributed to a site: `forced:<class>` for a forced edit or a fold
    /// check let through (`FoldOutput::forced`), `verify_point` for an edit
    /// under an error point.
    pub causes: BTreeMap<Digest, String>,
    /// WP-277: under forced proposals, the readers frozen whole because no
    /// site took their refutation (the only freeze a refutation makes there).
    pub unattributed: BTreeSet<Digest>,
    /// WP-277: under forced proposals, the outcome of each forced site of a
    /// rejected reader's files, by `(path, lo, hi)`, and of each fold check
    /// let through in one, by its index in the fold's list.
    pub sites: BTreeMap<(Vec<u8>, u64, u64), SiteOutcome>,
    pub fold_sites: BTreeMap<usize, SiteOutcome>,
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
///
/// WP-277: under forced proposals a refutation a site takes never freezes the
/// reader. First (a) the forced sites and the fold checks let through (`fold`,
/// `FoldOutput::forced`) that verify's output blames ([`blame::reader`]: an
/// error point in the site's span or at the check's reference, a finding on a
/// subject or on the check's units) pin their subjects or the check's repair
/// (`ForcedFold::repair`: the end of a split hold its stayer left behind); the
/// reader's other forced sites are cleared as collateral and pin nothing.
/// Only for a reader (a) blames no site, (c) the file fallback: the forced
/// edits of its files (J2), then the fold checks in a file it read. Then the
/// edits under its error points are pinned, also in the last round. Only a
/// reader none of these take is frozen, and listed in `Repairs::unattributed`.
/// Every forced site of a rejected reader's files gets its outcome in
/// `Repairs::sites` (`fold_sites` for the checks).
#[allow(clippy::too_many_arguments, reason = "the gate's inputs, one per source")]
pub(super) fn repairs(
    set: &EditSet,
    overlay: &Overlay,
    verdict: &Verdict,
    settled: (&BTreeSet<Digest>, &StaySetPart),
    frozen: &BTreeMap<Digest, FrozenMapFailure>,
    (mains, brought): (&BTreeMap<Digest, Vec<u8>>, &BroughtKeeps),
    (round, last_round): (u64, bool),
    fold: &[ForcedFold],
) -> Repairs {
    let (adopted, stay_set) = settled;
    let open = |edits: &mut dyn Iterator<Item = &Edit>| -> BTreeSet<Digest> {
        edits
            .flat_map(|edit| edit.subjects.iter().copied())
            .filter(|key| !adopted.contains(key) && stay_set.get(key).is_none())
            .collect()
    };
    let mut out = Repairs::default();
    let forcing = slip_model::force::propose();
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
        // WP-277 (a): a forced site verify's output blames (an error point in
        // its span, a finding on one of its subjects) takes the refutation;
        // the reader's other forced sites are cleared as collateral.
        let mut blamed = false;
        if forcing {
            let blame = blame::reader(set, overlay, *observer, rejection, &classes, fold);
            blamed = blame.places.values().any(|(_, by)| by.is_some())
                || blame.checks.values().any(Option::is_some);
            let under = blamed_pins(set, &blame, fold, &classes, settled, &mut out);
            if !under.is_empty() {
                out.pins.extend(under);
                continue;
            }
        }
        // WP-277 (J2, the file fallback, only for a reader (a) left): a reader
        // with a new post-image error no site's span holds refutes, as a unit,
        // every forced edit of the files it read: Kiln's carets under-report
        // (a macro body's error is at its invocation, an overload's at its
        // callee).
        if !blamed && !classes.is_empty() && !rejection.points.is_empty() {
            let (under, edits, places) =
                j2_pins(set, overlay, rejection, &classes, settled, &mut out.causes);
            if !under.is_empty() {
                for (file, lo, hi) in places {
                    let path = set.files[usize::try_from(file).unwrap_or(0)].path.clone();
                    let refuted = SiteOutcome::Refuted(Blame::File { observer: *observer });
                    blame::note(&mut out.sites, (path, lo, hi), refuted);
                }
                out.forced_units.insert(*observer, edits);
                out.pins.extend(under);
                continue;
            }
        }
        // WP-277 (the file fallback): a fold check let through in a file the
        // reader read takes the refutation: its repair is pinned.
        if forcing && !blamed {
            let (under, used) = fold_pins(fold, overlay, rejection, settled, &mut out.causes);
            for i in used {
                let refuted = SiteOutcome::Refuted(Blame::File { observer: *observer });
                blame::note(&mut out.fold_sites, i, refuted);
            }
            if !under.is_empty() {
                out.pins.extend(under);
                continue;
            }
        }
        let main = mains.get(observer).filter(|_| !frozen.contains_key(observer));
        let under = open(&mut edits_at(set, overlay, &rejection.points));
        // WP-264: verify's finding names a unit holding a name kept past a
        // bringer. That keep was optimistic: the unit reverts to WP-398.
        let revert: BTreeSet<Digest> = if under.is_empty() {
            let kept = brought.get(observer).into_iter().flatten();
            kept.filter(|u| rejection.units.contains(*u)).copied().collect()
        } else {
            BTreeSet::new()
        };
        // WP-277: under forced proposals a site that takes the refutation is
        // pinned in the last round too; only a refutation no site takes freezes.
        let unattributed = under.is_empty() && revert.is_empty();
        if let Some(main) = main.filter(|_| unattributed || (last_round && !forcing)) {
            let failure =
                FrozenMapFailure { main_file: main.clone(), round, cause: FROZEN_CAUSE.to_owned() };
            out.frozen.insert(*observer, failure);
            if forcing && unattributed {
                out.unattributed.insert(*observer);
            }
        } else if !under.is_empty() {
            if forcing {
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
    }
    out
}

/// WP-277 (J2): the open subjects of the forced edits and pairs of the files
/// `rejection` read, each with its site's cause, and how many forced edits
/// they are.
fn j2_pins(
    set: &EditSet,
    overlay: &Overlay,
    rejection: &Rejection,
    classes: &BTreeMap<(u64, u64, u64), String>,
    (adopted, stay_set): (&BTreeSet<Digest>, &StaySetPart),
    causes: &mut BTreeMap<Digest, String>,
) -> (BTreeSet<Digest>, u64, BTreeSet<(u64, u64, u64)>) {
    let open = |key: &Digest| !adopted.contains(key) && stay_set.get(key).is_none();
    let mut under = BTreeSet::new();
    let mut places = BTreeSet::new();
    let mut add = |subjects: &[Digest], place: (u64, u64, u64)| {
        places.insert(place);
        for key in subjects.iter().filter(|k| open(k)) {
            under.insert(*key);
            causes.entry(*key).or_insert_with(|| format!("forced:{}", classes[&place]));
        }
    };
    let mut count = 0;
    for edit in edits_in(set, overlay, &rejection.files) {
        if classes.contains_key(&(edit.file, edit.lo, edit.hi)) {
            add(&edit.subjects, (edit.file, edit.lo, edit.hi));
            count += 1;
        }
    }
    // A forced pair: its note is at its directive's `;`.
    let indices = set_indices(set, overlay, &rejection.files);
    for e in set.insertions.edits.iter().filter(|e| indices.contains(&e.file)) {
        if classes.contains_key(&(e.file, e.token.lo, e.token.hi)) {
            add(&e.subjects, (e.file, e.token.lo, e.token.hi));
            count += 1;
        }
    }
    (under, count, places)
}

/// WP-277: the open repairs (`ForcedFold::repair`) of the fold checks let
/// through in a file `rejection` read or naming a unit it names, each with
/// its check's cause, and the checks' indices.
fn fold_pins(
    fold: &[ForcedFold],
    overlay: &Overlay,
    rejection: &Rejection,
    (adopted, stay_set): (&BTreeSet<Digest>, &StaySetPart),
    causes: &mut BTreeMap<Digest, String>,
) -> (BTreeSet<Digest>, Vec<usize>) {
    let mut under = BTreeSet::new();
    let mut used = Vec::new();
    for (i, check) in fold.iter().enumerate() {
        let read = check.at.as_ref().is_some_and(|(path, _)| {
            let index = overlay.files.iter().position(|f| f.path == *path);
            index.is_some_and(|i| rejection.files.contains(&i))
        });
        let named = check.key.iter().chain(&check.repair).any(|k| rejection.units.contains(k));
        if !read && !named {
            continue;
        }
        used.push(i);
        for &key in &check.repair {
            if !adopted.contains(&key) && stay_set.get(&key).is_none() {
                under.insert(key);
                causes.entry(key).or_insert_with(|| format!("forced:{}", check.class));
            }
        }
    }
    (under, used)
}

/// WP-277 (a): the open subjects of the forced sites and the open repairs of
/// the fold checks `blame` blames, each with its site's cause. Every site and
/// check of `blame` gets its outcome in `out`: refuted when blamed, else
/// collateral.
fn blamed_pins(
    set: &EditSet,
    blame: &blame::ReaderBlame,
    fold: &[ForcedFold],
    classes: &BTreeMap<(u64, u64, u64), String>,
    (adopted, stay_set): (&BTreeSet<Digest>, &StaySetPart),
    out: &mut Repairs,
) -> BTreeSet<Digest> {
    let open = |key: &&Digest| !adopted.contains(*key) && stay_set.get(key).is_none();
    let mut under = BTreeSet::new();
    let outcome =
        |b: &Option<Blame>| b.clone().map_or(SiteOutcome::Collateral, SiteOutcome::Refuted);
    for (place, (subjects, by)) in &blame.places {
        let path = set.files[usize::try_from(place.0).unwrap_or(0)].path.clone();
        blame::note(&mut out.sites, (path, place.1, place.2), outcome(by));
        if by.is_some() {
            for key in subjects.iter().filter(open) {
                under.insert(*key);
                out.causes.entry(*key).or_insert_with(|| format!("forced:{}", classes[place]));
            }
        }
    }
    for (&i, by) in &blame.checks {
        blame::note(&mut out.fold_sites, i, outcome(by));
        if by.is_some() {
            for key in fold[i].repair.iter().filter(open) {
                under.insert(*key);
                out.causes.entry(*key).or_insert_with(|| format!("forced:{}", fold[i].class));
            }
        }
    }
    under
}

/// WP-277: the forced sites of `set` (its `forced <class>` reports), by
/// `(file, lo, hi)`, with their class.
fn forced_classes(set: &EditSet) -> BTreeMap<(u64, u64, u64), String> {
    let mut out = BTreeMap::new();
    for r in &set.reports {
        if let (Some(class), Some(p)) =
            (slip_model::force::class_of(&r.report.message), r.report.place)
        {
            out.entry((p.file, p.lo, p.hi)).or_insert_with(|| class.to_owned());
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
            (&BTreeSet::new(), &stay),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (2, false),
            &[],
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
            &[],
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
            &[],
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
                &[],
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
            &[],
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
            &[],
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
                &[],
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
            &[],
        );
        assert!(out.is_empty());
    }
}
