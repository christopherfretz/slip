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
use slip_reduce::fold::FrozenMapFailure;
use slip_verify::run::Report;
use slip_verify::run::migration::{JudgeInput, MigrationReport, MigrationTier};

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
/// reads it as a failed map: it claims nothing.
pub(super) fn withholds(cause: &str) -> bool {
    cause == FROZEN_CAUSE || cause == NO_PRE_IMAGE_CAUSE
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
    /// Readers with no usable pre-image. Not checked: frozen, never
    /// published, and left out of every other field.
    pub no_pre_image: BTreeSet<Digest>,
    /// Readers with a definite rejection: a post-image that did not parse,
    /// or a changed, removed or added unit.
    pub rejected: BTreeMap<Digest, Rejection>,
    /// Readers whose only direct findings are differences on a
    /// using-directive or namespace alias: published unverified, counted.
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
}

impl Basis<'_> {
    /// Build `set`'s image and verify it against the pre-image. A reader with
    /// no usable pre-image that is not `frozen` yet stops the check: it is
    /// frozen first, and the next gate reads the others.
    pub fn publication(
        &self,
        set_id: Digest,
        set: &EditSet,
        make_declared: impl FnOnce() -> Result<Declared>,
        frozen: &BTreeSet<Digest>,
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
        if !no_pre_image.is_subset(frozen) {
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
        Ok(Publication { image, verdict: verdict_of(&report, &checked, round, no_pre_image) })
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
    let rejected: BTreeMap<_, _> = definite
        .rejected
        .iter()
        .map(|&observer| {
            let points = points.remove(&observer).unwrap_or_default();
            let files = files.remove(&observer).unwrap_or_default();
            (observer, Rejection { points, files })
        })
        .collect();
    let unverified = checked
        .observers
        .iter()
        .filter(|row| row.tier == MigrationTier::Unverified)
        .filter(|row| !rejected.contains_key(&row.observer))
        .filter(|row| !no_pre_image.contains(&row.observer))
        .count() as u64;
    Verdict {
        checked: true,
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
}

impl Repairs {
    pub fn is_empty(&self) -> bool {
        self.pins.is_empty() && self.frozen.is_empty()
    }
}

/// Each rejected reader's error points name the edits that broke it, and
/// their subjects not pinned or staying already are pinned. A reader with no
/// such subject is frozen, so its own files keep their text. A reader that
/// is frozen and still rejected was broken through a file it shares: the
/// subjects of every edit in the files it read are pinned. In the last round
/// a reader not yet frozen is frozen: one more fold is certain to drop its
/// edits, a pin is not. A reader with no usable pre-image is frozen first.
/// Empty when no repair is left: the caller withholds.
pub(super) fn repairs(
    set: &EditSet,
    overlay: &Overlay,
    verdict: &Verdict,
    settled: (&BTreeSet<Digest>, &StaySetPart),
    frozen: &BTreeMap<Digest, FrozenMapFailure>,
    mains: &BTreeMap<Digest, Vec<u8>>,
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
    for observer in verdict.no_pre_image.iter().filter(|o| !frozen.contains_key(o)) {
        if let Some(main) = mains.get(observer) {
            let cause = NO_PRE_IMAGE_CAUSE.to_owned();
            out.frozen
                .insert(*observer, FrozenMapFailure { main_file: main.clone(), round, cause });
        }
    }
    for (observer, rejection) in &verdict.rejected {
        let main = mains.get(observer).filter(|_| !frozen.contains_key(observer));
        let under = open(&mut edits_at(set, overlay, &rejection.points));
        if let Some(main) = main.filter(|_| under.is_empty() || last_round) {
            let failure =
                FrozenMapFailure { main_file: main.clone(), round, cause: FROZEN_CAUSE.to_owned() };
            out.frozen.insert(*observer, failure);
        } else if !under.is_empty() {
            out.pins.extend(under);
        } else {
            out.pins.extend(open(&mut edits_in(set, overlay, &rejection.files)));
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
    let indices: BTreeSet<u64> = files
        .iter()
        .filter_map(|&file| overlay.files.get(file))
        .filter_map(|file| set.files.iter().position(|f| f.path == file.path))
        .map(|index| index as u64)
        .collect();
    set.edits.iter().filter(move |edit| indices.contains(&edit.file))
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
        let rejection = Rejection { points, files: BTreeSet::from([0]) };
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
            &mains(),
            (2, false),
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
            &mains(),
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
            &mains(),
            (1, false),
        );
        assert!(out.pins.is_empty());
        assert_eq!(out.frozen.keys().copied().collect::<Vec<_>>(), [READER]);
    }

    #[test]
    fn wp250_a_reader_without_a_pre_image_is_frozen_unless_it_is_already() {
        let set = golden_set();
        let other = Digest([8; 32]);
        let no_pre =
            Verdict { no_pre_image: BTreeSet::from([READER, other]), ..Verdict::default() };
        let stay = StaySetPart::default();
        let failed = FrozenMapFailure {
            main_file: b"/src/other.cpp".to_vec(),
            round: 0,
            cause: "map_failed".to_owned(),
        };
        let out = repairs(
            &set,
            &image(&set),
            &no_pre,
            (&BTreeSet::new(), &stay),
            &BTreeMap::from([(other, failed)]),
            &mains(),
            (3, false),
        );
        assert!(out.pins.is_empty());
        assert_eq!(out.frozen.keys().copied().collect::<Vec<_>>(), [READER]);
        let frozen = &out.frozen[&READER];
        assert_eq!((frozen.round, frozen.cause.as_str()), (3, NO_PRE_IMAGE_CAUSE));
        assert!(withholds(&frozen.cause));
        // With no main file to freeze it by, nothing is left: the caller
        // withholds the whole set.
        let out = repairs(
            &set,
            &image(&set),
            &no_pre,
            (&BTreeSet::new(), &stay),
            &BTreeMap::new(),
            &BTreeMap::new(),
            (3, false),
        );
        assert!(out.is_empty());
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
                &mains(),
                (2, last_round),
            );
            assert!(out.frozen.is_empty());
            assert_eq!(out.pins, subjects(&set));
        }
        // Nothing left to pin: no repair, so the caller withholds.
        let out =
            repairs(&set, &image, &at, (&subjects(&set), &stay), &frozen, &mains(), (3, false));
        assert!(out.is_empty());
    }
}
