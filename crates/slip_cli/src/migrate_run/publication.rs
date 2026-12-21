//! The publication gate (WP-250). A stop publishes its image only after
//! verify has read it. A reader whose post-image does not parse, or with a
//! changed, removed or added unit, is not converged: the edits under its
//! error points are pinned by their subjects, or the reader is frozen, and
//! the run plans again. A reader with no usable pre-image cannot be read:
//! it is frozen before the others are checked, never published unchecked.
//! Ownership and ordinary spelling failures refute their exact subjects.
//! Derived, indeterminate and residue findings are evidence,
//! reported and not gated.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::sync::Arc;

use slip_apply::{Blobs as _, LineCounts};
use slip_exec::store::{Object, Store};
use slip_model::Digest;
use slip_model::declared::Declared;
use slip_model::editset::{Edit, EditSet};
use slip_model::migrate::StaySetPart;
use slip_model::overlay::Overlay;
use slip_reduce::fold::FrozenMapFailure;
use slip_verify::run::Report;
use slip_verify::run::migration::{JudgeInput, MigrationReport, MigrationTier};

use super::judge::{Basis, Driver, FIRST_JUDGE_ROUND};
use super::{commands, head_obligations, kept_spellings};
use crate::args::{DEFAULT_FINDINGS, DEFAULT_LOCATE, ImageArgs, VerifyArgs};
use crate::commands::{Failure, Result};
use crate::image::Image;
use crate::transform::store::{DiskFiles, StoreBlobs};

// WP-543. Verify covers a content-identified overlay. Check the same
// binding before exporting any ladder artifact, even a VFS without a patch.
pub(super) fn check_judged(
    store: &Store,
    plan: Digest,
    set: &EditSet,
    id: Digest,
    judged: Option<&(Digest, Arc<Overlay>, LineCounts)>,
) -> Result<()> {
    let Some((overlay_id, image, _)) = judged else {
        return Err(Failure::Input("migrate run: no judged ladder image".into()));
    };
    if set.plan != plan
        || image.edits != id
        || slip_model::formats::content_id(&set.to_bytes()).ok() != Some(id)
        || slip_model::formats::content_id(&image.to_bytes()).ok() != Some(*overlay_id)
    {
        return Err(Failure::Input("migrate run: ladder image changed after judgment".into()));
    }
    for file in &image.files {
        if file.post != file.pre
            && store
                .read_blob(&file.post.content)
                .map_err(|e| commands::store_failure(store.root(), &e))?
                .is_none_or(|bytes| bytes.len() as u64 != file.post.size)
        {
            return Err(Failure::Input("migrate run: missing or truncated judged file".into()));
        }
    }
    Ok(())
}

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
    pub verify_round: u64,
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
}

#[derive(Clone, Debug, Default)]
pub(super) struct Rejection {
    /// Primary error points, as `(overlay file index, post offset)`.
    pub points: Vec<(usize, u64)>,
    /// The overlay files the reader read.
    pub files: BTreeSet<usize>,
    /// The units its listed direct findings name (changed, removed, added).
    pub units: BTreeSet<Digest>,
}

/// By reader: the units holding a name P0 kept this round only because its
/// dead routes died at a bringer (WP-264).
pub(super) type BroughtKeeps = BTreeMap<Digest, BTreeSet<Digest>>;

impl Verdict {
    pub fn accepts(&self) -> bool {
        self.checked
            && self.missing.is_empty()
            && self.rejected.is_empty()
            && self.issues.is_empty()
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
            None,
            None,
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
        let mut verdict = verdict_of(&report, &checked, &image.1, round, no_pre_image);
        if verdict.missing.is_empty() {
            super::pending::classify(self.store, self.tracks, &report, &image.1, &mut verdict)?;
        }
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
    image: &Overlay,
    round: u64,
    no_pre_image: BTreeSet<Digest>,
) -> Verdict {
    let mut definite = report.migration_definite_rejections();
    definite.rejected.retain(|observer| !no_pre_image.contains(observer));
    definite.nomination_only.retain(|observer| !no_pre_image.contains(observer));
    let mut points = report.migration_error_points();
    let mut files = report.migration_post_files();
    let mut units = report.migration_finding_keys();
    let rejected: BTreeMap<_, _> = definite
        .rejected
        .iter()
        .map(|&observer| {
            let points = points.remove(&observer).unwrap_or_default();
            let files = files.remove(&observer).unwrap_or_default();
            let units = units.remove(&observer).unwrap_or_default();
            (observer, Rejection { points, files, units })
        })
        .collect();
    let unverified = checked
        .observers
        .iter()
        .filter(|row| row.tier == MigrationTier::Unverified)
        .filter(|row| !rejected.contains_key(&row.observer))
        .filter(|row| !no_pre_image.contains(&row.observer))
        .count() as u64;
    let (missing, complete) = report.migration_coverage();
    Verdict {
        checked: complete,
        missing,
        carried: Vec::new(),
        issues: super::issues::collect(report, checked, image, !rejected.is_empty()),
        verify_round: round,
        no_pre_image,
        rejected,
        nomination_only: definite.nomination_only,
        unverified,
    }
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
    settled: (&BTreeSet<Digest>, &StaySetPart),
    frozen: &BTreeMap<Digest, FrozenMapFailure>,
    (mains, brought): (&BTreeMap<Digest, Vec<u8>>, &BroughtKeeps),
    (round, last_round): (u64, bool),
) -> Repairs {
    let (adopted, stay_set) = settled;
    let open = |edits: &mut dyn Iterator<Item = &Edit>| -> BTreeSet<Digest> {
        edits
            .flat_map(|edit| edit.subjects.iter().copied())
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
        let under = open(&mut edits_at(set, overlay, &rejection.points));
        // WP-264: verify's finding names a unit holding a name kept past a
        // bringer. That keep was optimistic: the unit reverts to WP-398.
        let revert: BTreeSet<Digest> = if under.is_empty() {
            let kept = brought.get(observer).into_iter().flatten();
            kept.filter(|u| rejection.units.contains(*u)).copied().collect()
        } else {
            BTreeSet::new()
        };
        if let Some(main) = main.filter(|_| (under.is_empty() && revert.is_empty()) || last_round) {
            let failure =
                FrozenMapFailure { main_file: main.clone(), round, cause: FROZEN_CAUSE.to_owned() };
            out.frozen.insert(*observer, failure);
        } else if !under.is_empty() {
            out.pins.extend(under);
        } else if !revert.is_empty() {
            out.holders.extend(revert);
        } else {
            out.pins.extend(open(&mut edits_in(set, overlay, &rejection.files)));
        }
    }
    out
}

/// The edits whose applied spans hold one of `points`.
pub(super) fn edits_at<'a>(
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
    let indices: BTreeSet<u64> = files
        .iter()
        .filter_map(|&file| overlay.files.get(file))
        .filter_map(|file| set.files.iter().position(|f| f.path == file.path))
        .map(|index| index as u64)
        .collect();
    set.edits.iter().filter(move |edit| indices.contains(&edit.file))
}

#[cfg(test)]
pub(super) mod tests {
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};

    use super::*;

    pub(in crate::migrate_run) fn golden_set() -> EditSet {
        let json = slip_model::json::parse(include_bytes!(
            "../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap();
        let set = EditSet::from_json(&json).unwrap();
        assert!(!set.edits[0].subjects.is_empty());
        set
    }

    /// An image of `set`'s first edit: one file, one span over the edit.
    pub(in crate::migrate_run) fn image(set: &EditSet) -> Overlay {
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

    #[test]
    fn wp543_export_requires_the_judged_set_overlay_and_blob() {
        let root = crate::case_scratch::Scratch::in_test_root_or_temp("wp543-export").unwrap();
        let store = Store::open(&root, slip_exec::store::Access::Exclusive).unwrap();
        let set = golden_set();
        let id = store.publish_object(Object::EditSet, &set.to_bytes()).unwrap();
        let mut overlay = image(&set);
        overlay.edits = id;
        let file = &mut overlay.files[0];
        let bytes = vec![b'a'; file.pre.size as usize];
        let content = store.publish_blob(&bytes).unwrap();
        file.post.content = content;
        file.spans[0].post_hi = file.spans[0].pre_hi;
        let oid = store.publish_object(Object::Overlay, &overlay.to_bytes()).unwrap();
        let judged = (oid, Arc::new(overlay), LineCounts::default());
        assert!(check_judged(&store, set.plan, &set, id, Some(&judged)).is_ok());
        assert!(check_judged(&store, set.plan, &set, id, None).is_err());
        assert!(check_judged(&store, Digest([13; 32]), &set, id, Some(&judged)).is_err());
        let mut other = set.clone();
        other.round += 1;
        assert!(check_judged(&store, set.plan, &other, id, Some(&judged)).is_err());
        let other_id = store.publish_object(Object::EditSet, &other.to_bytes()).unwrap();
        assert!(check_judged(&store, set.plan, &other, other_id, Some(&judged)).is_err());
        let mut changed = judged.clone();
        Arc::make_mut(&mut changed.1).files[0].path.push(b'x');
        assert!(check_judged(&store, set.plan, &set, id, Some(&changed)).is_err());
        std::fs::remove_file(store.blob_path(&content)).unwrap();
        assert!(check_judged(&store, set.plan, &set, id, Some(&judged)).is_err());
        std::fs::write(store.blob_path(&content), vec![b'b'; bytes.len()]).unwrap();
        assert!(check_judged(&store, set.plan, &set, id, Some(&judged)).is_err());
    }

    const READER: Digest = Digest([7; 32]);

    fn rejected(points: Vec<(usize, u64)>) -> Verdict {
        let rejection = Rejection { points, files: BTreeSet::from([0]), units: BTreeSet::new() };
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
        );
        assert_eq!(out.pins, set.edits[0].subjects.iter().copied().collect());
        assert!(out.frozen.is_empty());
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
                (&BTreeSet::new(), &StaySetPart::default()),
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
            (&BTreeSet::new(), &stay),
            &BTreeMap::new(),
            (&mains(), &BroughtKeeps::new()),
            (4, true),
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
        );
        assert!(out.is_empty());
    }
}
