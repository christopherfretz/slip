//! WP-277: which forced site a rejected reader's verify output blames.
//!
//! Under forced proposals a rejected reader's refutation is attributed
//! first by what verify says: a forced edit or pair is blamed when one of the
//! reader's error points falls in its span, or when one of its subjects is a
//! unit the reader's findings name (a changed, removed or added unit, or a
//! derived difference on it). A fold check let through
//! (`FoldOutput::forced`) is blamed the same way, at its reference and by its
//! key and repair. A forced site of the reader's files that nothing blames is
//! cleared as collateral. Only a reader none of its sites is blamed for falls
//! back to the files it read (the gate's J2 and fold-check steps).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::editset::EditSet;
use slip_model::overlay::Overlay;
use slip_reduce::fold::ForcedFold;

use super::publication::Rejection;

/// What blamed a forced site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Blame {
    /// An error point of `observer`'s post-image parse: the overlay file's
    /// path and the post-image byte offset.
    Error { observer: Digest, path: Vec<u8>, offset: u64 },
    /// A finding of `observer` on the unit `key`, of `kind`.
    Finding { observer: Digest, kind: &'static str, key: Digest },
    /// No point or finding named a site: every forced site of the files
    /// `observer` read takes the refutation (the fallback).
    File { observer: Digest },
}

/// A forced site's outcome at a gate that rejected a reader of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SiteOutcome {
    Refuted(Blame),
    /// In a rejected reader's files, and blamed by no reader.
    Collateral,
}

/// Records `outcome` for `site`: a refutation stands over a collateral
/// clearing, and the first refutation stands.
pub(super) fn note<K: Ord>(outcomes: &mut BTreeMap<K, SiteOutcome>, site: K, outcome: SiteOutcome) {
    let slot = outcomes.entry(site).or_insert(SiteOutcome::Collateral);
    if *slot == SiteOutcome::Collateral {
        *slot = outcome;
    }
}

/// A forced place of the set: `(file, lo, hi)` in the set's coordinates.
pub(super) type Place = (u64, u64, u64);

/// A forced place's pre-image ranges (an edit's, or a pair's token and
/// insertion point) and the subjects of its edits.
type SiteRanges = (Vec<(u64, u64)>, BTreeSet<Digest>);

/// One reader's forced sites: those of the files it read, each with what
/// blamed it, if anything did.
#[derive(Debug, Default)]
pub(super) struct ReaderBlame {
    /// By place, the forced edits and pairs of the reader's files, with the
    /// union of their subjects.
    pub places: BTreeMap<Place, (BTreeSet<Digest>, Option<Blame>)>,
    /// By index in the fold's list, the checks let through in a file the
    /// reader read or naming a unit its findings name.
    pub checks: BTreeMap<usize, Option<Blame>>,
}

/// The finding kinds that say a unit differs: not the indeterminate ones.
fn differs(kind: &str) -> bool {
    !kind.ends_with("indeterminate")
}

/// Whether two pre-image ranges meet. An empty range (an insertion, or a
/// fold check's reference) meets a range that holds it.
fn meets((a_lo, a_hi): (u64, u64), (b_lo, b_hi): (u64, u64)) -> bool {
    match (a_lo == a_hi, b_lo == b_hi) {
        (false, false) => a_lo < b_hi && b_lo < a_hi,
        (true, false) => b_lo <= a_lo && a_lo < b_hi,
        (false, true) => a_lo <= b_lo && b_lo < a_hi,
        (true, true) => a_lo == b_lo,
    }
}

/// Each error point's file path and the pre-image range it falls in: the
/// applied span holding it, or the one byte it is when no span holds it.
fn point_ranges<'a>(
    overlay: &'a Overlay,
    points: &[(usize, u64)],
) -> Vec<(&'a [u8], (u64, u64), u64)> {
    let mut out = Vec::new();
    for &(file, offset) in points {
        let Some(file) = overlay.files.get(file) else { continue };
        let range = if let Some(span) =
            file.spans.iter().find(|s| s.post_lo <= offset && offset < s.post_hi)
        {
            (span.pre_lo, span.pre_hi)
        } else {
            let prior = file.spans.iter().rev().find(|s| s.post_hi <= offset);
            let pre = prior.map_or(offset, |s| offset - s.post_hi + s.pre_hi);
            (pre, pre + 1)
        };
        out.push((file.path.as_slice(), range, offset));
    }
    out
}

/// What blames the forced sites of `observer`'s files (`rejection`): the
/// set's forced places (`classes`) and the fold's checks let through.
pub(super) fn reader(
    set: &EditSet,
    overlay: &Overlay,
    observer: Digest,
    rejection: &Rejection,
    classes: &BTreeMap<Place, String>,
    fold: &[ForcedFold],
) -> ReaderBlame {
    let read: BTreeSet<&[u8]> = rejection
        .files
        .iter()
        .filter_map(|&i| overlay.files.get(i))
        .map(|f| f.path.as_slice())
        .collect();
    let path_of = |file: u64| {
        usize::try_from(file).ok().and_then(|i| set.files.get(i)).map(|f| f.path.as_slice())
    };
    // By place: the ranges that stand for it, and its subjects.
    let mut sites: BTreeMap<Place, SiteRanges> = BTreeMap::new();
    for e in &set.edits {
        let place = (e.file, e.lo, e.hi);
        if classes.contains_key(&place) && path_of(e.file).is_some_and(|p| read.contains(p)) {
            let site = sites.entry(place).or_default();
            site.0.push((e.lo, e.hi));
            site.1.extend(e.subjects.iter().copied());
        }
    }
    for e in &set.insertions.edits {
        // A forced pair: its note is at its directive's `;`.
        let place = (e.file, e.token.lo, e.token.hi);
        if classes.contains_key(&place) && path_of(e.file).is_some_and(|p| read.contains(p)) {
            let site = sites.entry(place).or_default();
            site.0.extend([(e.token.lo, e.token.hi), (e.at, e.at)]);
            site.1.extend(e.subjects.iter().copied());
        }
    }
    let points = point_ranges(overlay, &rejection.points);
    let at_point = |path: &[u8], range: (u64, u64)| {
        points
            .iter()
            .find(|(p, r, _)| *p == path && meets(range, *r))
            .map(|(p, _, offset)| Blame::Error { observer, path: p.to_vec(), offset: *offset })
    };
    let named = |keys: &mut dyn Iterator<Item = &Digest>| {
        for key in keys {
            if let Some(kind) = rejection.findings.get(key).filter(|k| differs(k)) {
                return Some(Blame::Finding { observer, kind, key: *key });
            }
        }
        None
    };
    let mut out = ReaderBlame::default();
    for (place, (ranges, subjects)) in sites {
        let path = path_of(place.0).unwrap_or_default();
        let blame = ranges
            .iter()
            .find_map(|range| at_point(path, *range))
            .or_else(|| named(&mut subjects.iter()));
        out.places.insert(place, (subjects, blame));
    }
    for (i, check) in fold.iter().enumerate() {
        let in_read = check.at.as_ref().filter(|(path, _)| read.contains(path.as_slice()));
        let blame = in_read
            .and_then(|(path, at)| at_point(path, (*at, *at)))
            .or_else(|| named(&mut check.key.iter().chain(&check.repair)));
        if in_read.is_some() || blame.is_some() {
            out.checks.insert(i, blame);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};

    use super::*;

    const READER: Digest = Digest([7; 32]);
    const OTHER: Digest = Digest([9; 32]);

    /// The golden set with two forced edits in `/s/a.cc`: `[10, 20)`, as
    /// golden, and `[40, 50)` with the subject `OTHER`; and an image whose
    /// spans write them to `[10, 14)` and `[34, 38)`.
    fn shape() -> (EditSet, Overlay, BTreeMap<Place, String>) {
        let json = slip_model::json::parse(include_bytes!(
            "../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap();
        let mut set = EditSet::from_json(&json).unwrap();
        set.edits.truncate(2);
        (set.edits[1].lo, set.edits[1].hi, set.edits[1].subjects) = (40, 50, vec![OTHER]);
        let content = Content { size: 100, content: Digest([3; 32]) };
        let span =
            |pre_lo, pre_hi, post_lo, post_hi| OverlaySpan { pre_lo, pre_hi, post_lo, post_hi };
        let overlay = Overlay {
            edits: Digest([4; 32]),
            files: vec![OverlayFile {
                path: set.files[0].path.clone(),
                pre: content,
                post: content,
                spans: vec![span(10, 20, 10, 14), span(40, 50, 34, 38)],
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        };
        let classes =
            [(0, 10, 20), (0, 40, 50)].map(|place| (place, "macro_body".to_owned())).into();
        (set, overlay, classes)
    }

    fn rejection(points: Vec<(usize, u64)>, findings: &[(Digest, &'static str)]) -> Rejection {
        Rejection {
            points,
            files: BTreeSet::from([0]),
            findings: findings.iter().copied().collect(),
            ..Rejection::default()
        }
    }

    /// Defect 2 (a): an error point in one forced edit's span blames that
    /// edit only; a finding on the other's subject blames it (an
    /// indeterminate one does not); a point past every span blames nothing,
    /// and a fold check is blamed at its reference.
    #[test]
    fn a_point_or_a_finding_blames_its_own_site_only() {
        let (set, overlay, classes) = shape();
        let blamed = |r: &ReaderBlame| -> Vec<(u64, Option<Blame>)> {
            r.places.iter().map(|(place, (_, by))| (place.1, by.clone())).collect()
        };
        let path = set.files[0].path.clone();
        let error = |offset| Some(Blame::Error { observer: READER, path: path.clone(), offset });

        let at = reader(&set, &overlay, READER, &rejection(vec![(0, 11)], &[]), &classes, &[]);
        assert_eq!(blamed(&at), [(10, error(11)), (40, None)]);

        let named = rejection(vec![], &[(OTHER, "changed")]);
        let at = reader(&set, &overlay, READER, &named, &classes, &[]);
        let finding = Blame::Finding { observer: READER, kind: "changed", key: OTHER };
        assert_eq!(blamed(&at), [(10, None), (40, Some(finding))]);

        let unsure = rejection(vec![(0, 30)], &[(OTHER, "derived_indeterminate")]);
        let at = reader(&set, &overlay, READER, &unsure, &classes, &[]);
        assert_eq!(blamed(&at), [(10, None), (40, None)]);

        let check = |offset| ForcedFold {
            class: "adl_hold:ordinary_lookup".to_owned(),
            at: Some((path.clone(), offset)),
            key: None,
            repair: vec![Digest([5; 32])],
        };
        let fold = [check(45), check(60)];
        let at = reader(&set, &overlay, READER, &rejection(vec![(0, 36)], &[]), &classes, &fold);
        assert_eq!(at.checks, BTreeMap::from([(0, error(36)), (1, None)]));
        assert_eq!(blamed(&at), [(10, None), (40, error(36))]);
    }

    #[test]
    fn ranges_meet_when_they_overlap_or_hold_an_insertion() {
        assert!(meets((2, 5), (4, 9)));
        assert!(!meets((2, 5), (5, 9)));
        assert!(meets((4, 4), (2, 5)));
        assert!(!meets((5, 5), (2, 5)));
        assert!(meets((2, 5), (2, 2)));
        assert!(meets((3, 3), (3, 3)));
        assert!(!differs("derived_indeterminate"));
        assert!(differs("derived_changed"));
    }
}
