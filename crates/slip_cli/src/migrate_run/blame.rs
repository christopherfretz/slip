//! WP-277: which forced site a rejected reader's verify output blames.
//!
//! Under forced proposals a rejected reader's refutation is attributed
//! first by what verify says: a forced site is blamed when its reader's
//! FIRST error (its error 0, Kiln's first in emission order) falls in its
//! range, or when one of its subjects is a unit the reader's findings name
//! (a changed, removed or added unit, or a derived difference on it). A
//! later error is most often a consequence of the first, and blames
//! nothing. Error 0 is placed where its token is spelled (a macro body's
//! `#define`) when a forced site holds that, else at its caret. A fold check
//! let through (`FoldOutput::forced`) is blamed the same way, at its
//! reference and by its key and repair. A forced site of the reader's files
//! that nothing blames is cleared as collateral. A reader none of its sites
//! is blamed for falls back to the files it read (the gate's revert of their
//! forced sites, then its ordinary repair).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::editset::EditSet;
use slip_model::overlay::Overlay;
use slip_reduce::fold::ForcedFold;

use slip_verify::run::migration::CaretPlace;

use super::publication::Rejection;

/// What blamed a forced site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Blame {
    /// An error point of `observer`'s post-image parse: the overlay file's
    /// path and the post-image byte offset.
    Error { observer: Digest, path: Vec<u8>, offset: u64 },
    /// WP-277 (1c): a spelling obligation `observer` failed (its post-image
    /// parsed): the overlay file's path and the obligation's post-image
    /// place.
    Spelling { observer: Digest, path: Vec<u8>, offset: u64 },
    /// A finding of `observer` on the unit `key`, of `kind`.
    Finding { observer: Digest, kind: &'static str, key: Digest },
    /// No point or finding named a site: every forced site of the files
    /// `observer` read takes the refutation (the fallback).
    File { observer: Digest },
}

impl Blame {
    /// The blame of a reader's point: the spelling obligation it failed
    /// when it was rejected for one ([`Rejection::by_spelling`]), else its
    /// error 0.
    fn point(by_spelling: bool, observer: Digest, path: Vec<u8>, offset: u64) -> Self {
        if by_spelling {
            Self::Spelling { observer, path, offset }
        } else {
            Self::Error { observer, path, offset }
        }
    }
}

/// A forced site's outcome at a gate that rejected a reader of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SiteOutcome {
    Refuted(Blame),
    /// In a rejected reader's files, and blamed by no reader.
    Collateral,
    /// `collateral_reverted`: read by `observer`, whose error 0 has no place
    /// (its first error is unattributed) and blames no site by a finding:
    /// the forced sites it reads step down to their own refusal together.
    Reverted {
        observer: Digest,
    },
}

/// Records `outcome` for `site`: a refutation or a revert stands over a
/// collateral clearing, and the first of them stands.
pub(super) fn note<K: Ord>(outcomes: &mut BTreeMap<K, SiteOutcome>, site: K, outcome: SiteOutcome) {
    let slot = outcomes.entry(site).or_insert(SiteOutcome::Collateral);
    if *slot == SiteOutcome::Collateral {
        *slot = outcome;
    }
}

/// A forced place of the set: `(file, lo, hi)` in the set's coordinates.
pub(super) type Place = (u64, u64, u64);

/// A forced place of a reader's files: whether it holds a candidate (an
/// edit written by force, not a pair or a site kept as written), and what
/// blamed it, if anything did.
#[derive(Debug, Default)]
pub(super) struct PlaceBlame {
    pub candidate: bool,
    pub by: Option<Blame>,
    /// The subjects of the edits at the place (none for a site kept as
    /// written): what the gate's ordinary repair pins at step 3. E1: a site
    /// kept at rung 0 has those its subject reports name
    /// (`slip_model::force::SUBJECT`).
    pub subjects: Vec<Digest>,
    /// Its forced class.
    pub class: String,
}

/// One reader's forced sites: those of the files it read, each with what
/// blamed it, if anything did.
#[derive(Debug, Default)]
pub(super) struct ReaderBlame {
    /// By place, the forced sites of the reader's files.
    pub places: BTreeMap<Place, PlaceBlame>,
    /// By index in the fold's list, the checks let through in a file the
    /// reader read or naming a unit its findings name.
    pub checks: BTreeMap<usize, Option<Blame>>,
    /// The ordinary planned edits (no forced site's) of the reader's files
    /// error 0 falls in, each with its subjects: the gate pins them as
    /// without forcing. E1: with its place (an insertion's at its point),
    /// which the gate steps to rung 0 instead.
    pub ordinary: Vec<(Vec<Digest>, Blame, Place)>,
}

impl ReaderBlame {
    /// Whether a site, a check or an ordinary edit took the refutation.
    pub fn blamed(&self) -> bool {
        self.places.values().any(|p| p.by.is_some())
            || self.checks.values().any(Option::is_some)
            || !self.ordinary.is_empty()
    }
}

/// The finding kinds that say a unit differs: not the indeterminate ones.
fn differs(kind: &str) -> bool {
    !kind.ends_with("indeterminate")
}

/// Whether two pre-image ranges meet. An empty range (an insertion, or a
/// fold check's reference) meets a range that holds it.
pub(super) fn meets((a_lo, a_hi): (u64, u64), (b_lo, b_hi): (u64, u64)) -> bool {
    match (a_lo == a_hi, b_lo == b_hi) {
        (false, false) => a_lo < b_hi && b_lo < a_hi,
        (true, false) => b_lo <= a_lo && a_lo < b_hi,
        (false, true) => a_lo <= b_lo && b_lo < a_hi,
        (true, true) => a_lo == b_lo,
    }
}

/// The places of `rejection`'s error 0: its spelling, then the macro
/// expansion sites it came through (innermost first), then its caret; none
/// when error 0 has no place in the image (a caret dropped, outside the
/// parse's inputs, or an index not known). Later errors never count.
/// WP-277 (1c): a reader whose post-image parsed and failed a spelling
/// obligation ([`Rejection::by_spelling`]) is placed at the obligations it
/// failed, in their order.
pub(super) fn first_places(rejection: &Rejection) -> Vec<&CaretPlace> {
    if rejection.by_spelling() {
        return rejection.spellings.iter().collect();
    }
    let Some(first) = rejection.first_error() else { return Vec::new() };
    let mut out: Vec<&CaretPlace> = Vec::new();
    let places = first.spelling.iter().chain(&first.expansions).chain(&first.caret);
    for place in places {
        if !out.contains(&place) {
            out.push(place);
        }
    }
    out
}

/// A caret place's file path, the pre-image range it falls in (the applied
/// span holding it, or the one byte it is when no span holds it), and its
/// offset.
pub(super) fn place_range(
    overlay: &Overlay,
    place: &CaretPlace,
) -> Option<(Vec<u8>, (u64, u64), u64)> {
    match place {
        CaretPlace::Unchanged(path, offset) => Some((path.clone(), (*offset, offset + 1), *offset)),
        &CaretPlace::Image(file, offset) => {
            let file = overlay.files.get(file)?;
            let range = if let Some(span) =
                file.spans.iter().find(|s| s.post_lo <= offset && offset < s.post_hi)
            {
                (span.pre_lo, span.pre_hi)
            } else {
                let prior = file.spans.iter().rev().find(|s| s.post_hi <= offset);
                let pre = prior.map_or(offset, |s| offset - s.post_hi + s.pre_hi);
                (pre, pre + 1)
            };
            Some((file.path.clone(), range, offset))
        }
    }
}

/// A forced site's ranges (its edits', its pairs' token and `;`, or its own
/// when it is kept as written), its subjects, and whether an edit holds a
/// candidate there.
type SiteRanges = (Vec<(u64, u64)>, BTreeSet<Digest>, bool);

/// An ordinary planned edit: its file, its ranges (a pair's token and `;`)
/// and its subjects.
type OrdinaryEdit<'a> = (u64, Vec<(u64, u64)>, &'a [Digest], Place);

/// What blames the forced sites of `observer`'s files (`rejection`; also
/// the files `inputs` names, the ones it read that the image left alone):
/// the set's forced places (`classes`) and the fold's checks let through.
/// Only error 0 blames by its place: at its spelling when a forced site or
/// check holds that, else at its caret.
#[allow(clippy::too_many_lines)]
pub(super) fn reader(
    set: &EditSet,
    overlay: &Overlay,
    (observer, inputs): (Digest, &BTreeSet<Vec<u8>>),
    rejection: &Rejection,
    classes: &BTreeMap<Place, String>,
    fold: &[ForcedFold],
) -> ReaderBlame {
    let points: Vec<_> =
        first_places(rejection).into_iter().filter_map(|p| place_range(overlay, p)).collect();
    let mut read: BTreeSet<&[u8]> = rejection
        .files
        .iter()
        .filter_map(|&i| overlay.files.get(i))
        .map(|f| f.path.as_slice())
        .collect();
    read.extend(inputs.iter().map(Vec::as_slice));
    read.extend(points.iter().map(|(path, _, _)| path.as_slice()));
    let path_of = |file: u64| {
        usize::try_from(file).ok().and_then(|i| set.files.get(i)).map(|f| f.path.as_slice())
    };
    // By place: the ranges that stand for it, its subjects, and whether an
    // edit holds a candidate there.
    let mut sites: BTreeMap<Place, SiteRanges> = BTreeMap::new();
    for place in classes.keys() {
        if path_of(place.0).is_some_and(|p| read.contains(p)) {
            sites.insert(*place, (Vec::new(), BTreeSet::new(), false));
        }
    }
    for e in &set.edits {
        if let Some(site) = sites.get_mut(&(e.file, e.lo, e.hi)) {
            site.0.push((e.lo, e.hi));
            site.1.extend(e.subjects.iter().copied());
            site.2 = true;
        }
    }
    for e in &set.insertions.edits {
        // A forced pair: its note is at its directive's `;`.
        if let Some(site) = sites.get_mut(&(e.file, e.token.lo, e.token.hi)) {
            site.0.extend([(e.token.lo, e.token.hi), (e.at, e.at)]);
            site.1.extend(e.subjects.iter().copied());
        }
    }
    // E1: a site kept at rung 0 names its subjects in reports at its place.
    for r in &set.reports {
        if let (Some(key), Some(p)) =
            (slip_model::force::subject_of(&r.report.message), r.report.place)
            && let Some(site) = sites.get_mut(&(p.file, p.lo, p.hi))
        {
            site.1.insert(key);
        }
    }
    for (place, site) in &mut sites {
        // A site kept as written: its own range.
        if site.0.is_empty() {
            site.0.push((place.1, place.2));
        }
    }
    // The ordinary planned edits of the reader's files: those at no forced
    // place, each with its ranges (a pair's token and `;`) and subjects.
    let mut ordinary: Vec<OrdinaryEdit<'_>> = Vec::new();
    let read_file = |file: u64| path_of(file).is_some_and(|p| read.contains(p));
    for e in &set.edits {
        if !classes.contains_key(&(e.file, e.lo, e.hi)) && read_file(e.file) {
            ordinary.push((e.file, vec![(e.lo, e.hi)], &e.subjects, (e.file, e.lo, e.hi)));
        }
    }
    for e in &set.insertions.edits {
        if !classes.contains_key(&(e.file, e.token.lo, e.token.hi)) && read_file(e.file) {
            let ranges = vec![(e.token.lo, e.token.hi), (e.at, e.at)];
            ordinary.push((e.file, ranges, &e.subjects, (e.file, e.at, e.at)));
        }
    }
    // The one point of error 0 that blames: the first of its spelling, its
    // expansion sites (innermost first) and its caret that a site, a check
    // or an ordinary edit holds, else its caret.
    let holds = |(path, range, _): &(Vec<u8>, (u64, u64), u64)| {
        let at = |file: u64, ranges: &[(u64, u64)]| {
            path_of(file) == Some(path.as_slice()) && ranges.iter().any(|r| meets(*r, *range))
        };
        sites.iter().any(|(place, (ranges, _, _))| at(place.0, ranges))
            || ordinary.iter().any(|(file, ranges, _, _)| at(*file, ranges))
            || fold.iter().any(|check| {
                check.at.as_ref().is_some_and(|(p, at)| p == path && meets((*at, *at), *range))
            })
    };
    let point = points.iter().find(|p| holds(p)).or(points.last());
    let by_spelling = rejection.by_spelling();
    let at_point = |path: &[u8], range: (u64, u64)| {
        point
            .filter(|(p, r, _)| p.as_slice() == path && meets(range, *r))
            .map(|(p, _, offset)| Blame::point(by_spelling, observer, p.clone(), *offset))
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
    for (place, (ranges, subjects, candidate)) in sites {
        let path = path_of(place.0).unwrap_or_default();
        let by = ranges
            .iter()
            .find_map(|range| at_point(path, *range))
            .or_else(|| named(&mut subjects.iter()));
        let subjects = subjects.into_iter().collect();
        let class = classes.get(&place).cloned().unwrap_or_default();
        out.places.insert(place, PlaceBlame { candidate, by, subjects, class });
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
    for (file, ranges, subjects, place) in ordinary {
        let path = path_of(file).unwrap_or_default();
        if let Some(by) = ranges.iter().find_map(|range| at_point(path, *range)) {
            out.ordinary.push((subjects.to_vec(), by, place));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
    use slip_verify::run::migration::ErrorCaret;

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

    static NONE: BTreeSet<Vec<u8>> = BTreeSet::new();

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

    fn rejection(points: Vec<(usize, u64)>, findings: &[(Digest, &'static str)]) -> Rejection {
        Rejection {
            points: carets(points),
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
            r.places.iter().map(|(place, p)| (place.1, p.by.clone())).collect()
        };
        let path = set.files[0].path.clone();
        let error = |offset| Some(Blame::Error { observer: READER, path: path.clone(), offset });

        let at =
            reader(&set, &overlay, (READER, &NONE), &rejection(vec![(0, 11)], &[]), &classes, &[]);
        assert_eq!(blamed(&at), [(10, error(11)), (40, None)]);

        let named = rejection(vec![], &[(OTHER, "changed")]);
        let at = reader(&set, &overlay, (READER, &NONE), &named, &classes, &[]);
        let finding = Blame::Finding { observer: READER, kind: "changed", key: OTHER };
        assert_eq!(blamed(&at), [(10, None), (40, Some(finding))]);

        let unsure = rejection(vec![(0, 30)], &[(OTHER, "derived_indeterminate")]);
        let at = reader(&set, &overlay, (READER, &NONE), &unsure, &classes, &[]);
        assert_eq!(blamed(&at), [(10, None), (40, None)]);

        let check = |offset| ForcedFold {
            class: "adl_hold:ordinary_lookup".to_owned(),
            at: Some((path.clone(), offset)),
            key: None,
            repair: vec![Digest([5; 32])],
        };
        let fold = [check(45), check(60)];
        let at = reader(
            &set,
            &overlay,
            (READER, &NONE),
            &rejection(vec![(0, 36)], &[]),
            &classes,
            &fold,
        );
        assert_eq!(at.checks, BTreeMap::from([(0, error(36)), (1, None)]));
        assert_eq!(blamed(&at), [(10, None), (40, error(36))]);
    }

    /// WP-277 (a): only error 0 blames by its place. Error 0 at forced site
    /// A and error 1 at site B blame A only, B is cleared; error 0 outside
    /// every site blames nothing, whatever error 1 holds; an error 0 with no
    /// place (a dropped caret) blames nothing by points either.
    #[test]
    fn wp277_only_error_0_blames_by_its_place() {
        let (set, overlay, classes) = shape();
        let blamed = |r: &ReaderBlame| -> Vec<(u64, Option<Blame>)> {
            r.places.iter().map(|(place, p)| (place.1, p.by.clone())).collect()
        };
        let path = set.files[0].path.clone();
        let error = |offset| Some(Blame::Error { observer: READER, path: path.clone(), offset });
        let blame = |r: &Rejection| reader(&set, &overlay, (READER, &NONE), r, &classes, &[]);

        let at = blame(&rejection(vec![(0, 11), (0, 36)], &[]));
        assert_eq!(blamed(&at), [(10, error(11)), (40, None)]);
        let at = blame(&rejection(vec![(0, 36), (0, 11)], &[]));
        assert_eq!(blamed(&at), [(10, None), (40, error(36))]);

        let at = blame(&rejection(vec![(0, 30), (0, 11)], &[]));
        assert_eq!(blamed(&at), [(10, None), (40, None)]);
        assert!(!at.blamed());

        // Error 0 dropped: only error 1 carries a place.
        let mut dropped = rejection(vec![(0, 30), (0, 11)], &[]);
        dropped.points.remove(0);
        assert!(first_places(&dropped).is_empty());
        let at = blame(&dropped);
        assert_eq!(blamed(&at), [(10, None), (40, None)]);
        // An old sidecar's carets have no index: none is error 0.
        let mut old = rejection(vec![(0, 11)], &[]);
        old.points[0].index = None;
        assert!(!blame(&old).blamed());
    }

    /// WP-277 (1c): a reader whose post-image parsed and failed a spelling
    /// obligation is blamed at the obligation's place: the forced site there
    /// (by `Blame::Spelling`), not the other; a reader with an error 0 is
    /// placed by error 0 only, whatever obligation it failed.
    #[test]
    fn wp277_a_failed_spelling_obligation_blames_the_site_it_falls_in() {
        let (set, overlay, classes) = shape();
        let blamed = |r: &ReaderBlame| -> Vec<(u64, Option<Blame>)> {
            r.places.iter().map(|(place, p)| (place.1, p.by.clone())).collect()
        };
        let path = set.files[0].path.clone();
        let blame = |r: &Rejection| reader(&set, &overlay, (READER, &NONE), r, &classes, &[]);

        let failed =
            Rejection { spellings: vec![CaretPlace::Image(0, 11)], ..rejection(vec![], &[]) };
        assert!(failed.by_spelling());
        assert_eq!(first_places(&failed), [&CaretPlace::Image(0, 11)]);
        let spelling = Some(Blame::Spelling { observer: READER, path: path.clone(), offset: 11 });
        assert_eq!(blamed(&blame(&failed)), [(10, spelling), (40, None)]);

        let both = Rejection {
            spellings: vec![CaretPlace::Image(0, 11)],
            ..rejection(vec![(0, 36)], &[])
        };
        assert!(!both.by_spelling());
        let error = Some(Blame::Error { observer: READER, path, offset: 36 });
        assert_eq!(blamed(&blame(&both)), [(10, None), (40, error)]);
    }

    /// WP-277 (b): error 0's spelling blames the forced site that holds it
    /// before its caret (a macro's expansion is the caret, the `#define`
    /// body the spelling); a spelling no site holds leaves the caret.
    #[test]
    fn wp277_error_0_blames_at_its_spelling_first() {
        let (set, overlay, classes) = shape();
        let path = set.files[0].path.clone();
        let error = |offset| Some(Blame::Error { observer: READER, path: path.clone(), offset });
        let blame = |spelling, caret| {
            let first = ErrorCaret {
                index: Some(0),
                spelling: Some(CaretPlace::Image(0, spelling)),
                caret: Some(CaretPlace::Image(0, caret)),
                expansions: vec![],
            };
            let r = Rejection { points: vec![first], ..rejection(vec![], &[]) };
            let at = reader(&set, &overlay, (READER, &NONE), &r, &classes, &[]);
            at.places.iter().map(|(place, p)| (place.1, p.by.clone())).collect::<Vec<_>>()
        };
        assert_eq!(blame(36, 11), [(10, None), (40, error(36))]);
        assert_eq!(blame(60, 11), [(10, error(11)), (40, None)]);
    }

    /// WP-277 (a): error 0's macro expansion sites blame too, after its
    /// spelling and before its caret: an expansion site a forced site holds
    /// (a site kept as written, the `#define` use) blames it when neither
    /// the spelling nor an earlier expansion site is held; the innermost
    /// held one wins.
    #[test]
    fn wp277_error_0_blames_at_an_expansion_site() {
        let (set, overlay, classes) = shape();
        let path = set.files[0].path.clone();
        let error = |offset| Some(Blame::Error { observer: READER, path: path.clone(), offset });
        let blame = |expansions: &[u64]| {
            let first = ErrorCaret {
                index: Some(0),
                spelling: Some(CaretPlace::Image(0, 60)),
                caret: Some(CaretPlace::Image(0, 70)),
                expansions: expansions.iter().map(|&at| CaretPlace::Image(0, at)).collect(),
            };
            let r = Rejection { points: vec![first], ..rejection(vec![], &[]) };
            let at = reader(&set, &overlay, (READER, &NONE), &r, &classes, &[]);
            at.places.iter().map(|(place, p)| (place.1, p.by.clone())).collect::<Vec<_>>()
        };
        assert_eq!(blame(&[]), [(10, None), (40, None)]);
        assert_eq!(blame(&[80, 36]), [(10, None), (40, error(36))]);
        assert_eq!(blame(&[11, 36]), [(10, error(11)), (40, None)]);
    }

    /// WP-277 (a): error 0 in an ordinary planned edit (no forced site's)
    /// of the reader's files blames that edit, with its subjects; it blames
    /// no forced site, and an edit it does not fall in is not blamed.
    #[test]
    fn wp277_error_0_in_an_ordinary_edit_blames_it() {
        let (set, overlay, mut classes) = shape();
        classes.remove(&(0, 40, 50));
        let path = set.files[0].path.clone();
        let blame = |offset| {
            let r = rejection(vec![(0, offset)], &[]);
            reader(&set, &overlay, (READER, &NONE), &r, &classes, &[])
        };
        let at = blame(36);
        let by = Blame::Error { observer: READER, path, offset: 36 };
        assert_eq!(at.ordinary, [(vec![OTHER], by, (0, 40, 50))]);
        assert!(at.blamed() && at.places.values().all(|p| p.by.is_none()));
        let at = blame(11);
        assert!(at.ordinary.is_empty());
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
