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

use slip_model::Digest;
use slip_model::overlay::Overlay;
use slip_verify::run::Report;
use slip_verify::run::acceptance::Tier;
use slip_verify::run::migration::{
    MigrationReport, MigrationTier, ReaderFindings, Undecided, Unplaced,
};
use slip_verify::run::skipped_includes::Fold;

/// The cause recorded for a reader the gate freezes.
pub(super) const FROZEN_CAUSE: &str = "verify_rejected";

/// The first rejection or slot failure came on a withdrawal recheck.
pub(super) const WITHDRAWAL_CASCADE: &str = "withdrawal_cascade";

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
    /// (`spec/verify.md` §7.4), the rejected ones among them. A reader of
    /// tier `unchanged` is never one, and no other tier is exempt: verify
    /// may be unable to decide a reader whose files no edit reached.
    /// Whoever asks for the acceptance of every reader reads this set.
    pub unaccepted: BTreeSet<Digest>,
    /// The readers of `unaccepted` against which only rows speak that say what
    /// a template could find, and these rows (WP-794, WP-799). They stay in
    /// `unaccepted`, and in `rejected` for a row that differs, until
    /// [`Verdict::accept`]; an ordinary run has nothing that calls it.
    pub undecided: BTreeMap<Digest, Undecided>,
    /// The same readers, for the report of a run they hold back.
    pub held_back_by: super::unaccepted::Unaccepted,
    /// Why each rejected or unverified reader is not verified.
    pub why: BTreeMap<Digest, Why>,
    /// The readers of `unaccepted` that the comparison of what is emitted
    /// refuses, and verify does not, or cannot decide (WP-713, WP-794).
    pub emitted: BTreeMap<Digest, super::second::Refusal>,
    /// The readers that verify refuses, with what their outcome digests say. Only a
    /// run that asks for these has any (WP-979).
    pub over: BTreeMap<Digest, super::second::Over>,
}

/// What verify says of a reader it did not accept (WP-609).
#[derive(Clone, Debug, Default)]
pub(super) struct Why {
    pub reasons: BTreeSet<&'static str>,
    pub findings: ReaderFindings,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Rejection {
    /// Primary error points, as `(overlay file index, post offset)`.
    pub points: Vec<(usize, u64)>,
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

impl Verdict {
    /// Nothing is certainly wrong. `unaccepted` is not asked: the ordinary
    /// gate reports readers that verify cannot decide, and publishes.
    pub fn accepts(&self) -> bool {
        self.whole() && self.rejected.is_empty()
    }

    /// Every reader has a verdict, and nothing speaks against the image itself.
    pub fn whole(&self) -> bool {
        self.checked && self.missing.is_empty() && self.issues.is_empty()
    }

    /// Accepts a reader that verify cannot decide, by what its compiler emits
    /// (`spec/landed/migrate/WP-794.md`) or by its outcome digest, or one whose rows
    /// verify refuses and whose digest is equal (`spec/landed/migrate/WP-979.md`).
    pub fn accept(&mut self, covered: &super::second::Covered) {
        self.take_out(covered.reader());
    }

    /// Accepts a reader whose compiled code is equal, because a line of the steps
    /// file accepts each of its rows (`spec/landed/migrate/WP-952.md`).
    pub fn waive(&mut self, waived: &super::waive::Waived) {
        self.take_out(waived.reader());
    }

    /// Accepts each reader of `over` whose digest speaks for it over verify's records
    /// (`spec/landed/migrate/WP-979.md`).
    pub fn overrule(&mut self, over: &super::second::Overruled) {
        for reader in over.accepted.keys() {
            let covered = self.over.get(reader).and_then(|over| over.speaks()?.ok()).cloned();
            if let Some(covered) = covered {
                self.accept(&covered);
            }
        }
    }

    /// The one way out of `unaccepted`.
    fn take_out(&mut self, reader: Digest) {
        self.unaccepted.remove(&reader);
        // Verify has nothing else against a reader of `undecided`, nor against one
        // that is accepted over its rows.
        self.rejected.remove(&reader);
        self.unverified.remove(&reader);
        self.nomination_only.remove(&reader);
        self.held_back_by.remove(reader);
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
    let mut units = report.migration_finding_keys();
    let mut unplaced = report.migration_unplaced();
    let rejected: BTreeMap<_, _> = definite
        .rejected
        .iter()
        .map(|&observer| {
            let points = points.remove(&observer).unwrap_or_default();
            let units = units.remove(&observer).unwrap_or_default();
            let unplaced = unplaced.remove(&observer).unwrap_or_default();
            (observer, Rejection { points, units, unplaced })
        })
        .collect();
    let unverified: BTreeSet<Digest> = checked
        .observers
        .iter()
        .filter(|row| row.tier == MigrationTier::Unverified)
        .filter(|row| !rejected.contains_key(&row.observer))
        .filter(|row| !no_pre_image.contains(&row.observer))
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
    let mut undecided = report.migration_undecided();
    undecided.retain(|id, _| !no_pre_image.contains(id));
    let (missing, complete) = report.migration_coverage();
    let acceptance = report.acceptance();
    // A reader that the comparison may still accept repairs nothing.
    let repairing = rejected.keys().any(|id| !undecided.contains_key(id));
    issues.extend(super::issues::collect(report, checked, image, repairing));
    Verdict {
        checked: complete,
        missing,
        carried: Vec::new(),
        issues,
        skipped_includes: report.skipped_includes().clone(),
        verify_round: round,
        no_pre_image,
        rejected,
        nomination_only: definite.nomination_only,
        unverified,
        unaccepted: acceptance
            .observers
            .iter()
            .filter(|o| o.tier == Tier::NotAccepted)
            .map(|o| o.observer)
            .collect(),
        undecided,
        held_back_by: super::unaccepted::Unaccepted::of(acceptance),
        why,
        emitted: BTreeMap::new(),
        over: BTreeMap::new(),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use slip_model::editset::EditSet;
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
}
