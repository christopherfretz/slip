//! Translate pre-image coordinates before the comparison. No `FileId` or
//! entry ordinal is meaningful between two parses.
use slip_model::overlay::Overlay;
use slip_model::relaxed::{AttemptFeed, EntryPoint};
use slip_model::verdict::AttemptBlame;

fn translate(point: &mut Option<EntryPoint>, overlay: &Overlay, end: bool) -> bool {
    let Some((path, offset)) = point else { return true };
    let Some(index) = overlay.find(path) else { return true };
    let file = &overlay.files[index];
    // A single opaque replacement of the entire file conveys precisely
    // the coordinates available on a two-tree comparison. Leave the
    // original location intact. It must compare exactly, including path,
    // both endpoints and occurrence order. Never pair by shape or offset
    // from the start of an arbitrary replacement.
    if let [span] = file.spans.as_slice()
        && span.pre_lo == 0
        && span.pre_hi == file.pre.size
        && span.post_lo == 0
        && span.post_hi == file.post.size
    {
        return true;
    }
    let at = file.spans.partition_point(|s| {
        s.pre_hi < *offset || (s.pre_hi == *offset && (!end || s.pre_lo < *offset))
    });
    if let Some(span) = file.spans.get(at) {
        if *offset == span.pre_lo && !end {
            *offset = span.post_lo;
            return true;
        }
        if *offset > span.pre_lo {
            return false;
        }
    }
    if let Some(prior) = at.checked_sub(1).map(|n| file.spans[n]) {
        let Some(pos) = prior.post_hi.checked_add(*offset - prior.pre_hi) else { return false };
        *offset = pos;
    }
    *offset <= file.post.size
}

pub(super) fn align(feeds: &mut [AttemptFeed], overlay: Option<&Overlay>) {
    for outcome in feeds.iter_mut().filter_map(|f| f.outcome.as_mut()) {
        if let Some(overlay) = overlay {
            outcome.incomplete |= !translate(&mut outcome.failure, overlay, false);
            for row in &mut outcome.rows {
                outcome.incomplete |= !translate(&mut row.lo, overlay, false)
                    || !translate(&mut row.hi, overlay, true)
                    || !translate(&mut row.directive, overlay, false);
            }
        }
        // Stable sort: a tied spelling position retains Kiln's recorded order.
        outcome.rows.sort_by(|a, b| a.lo.cmp(&b.lo));
    }
}

pub(super) fn records(left: &[AttemptFeed], right: &[AttemptFeed]) -> Vec<AttemptBlame> {
    let mut records = Vec::new();
    for (pre, here, there) in [(true, left, right), (false, right, left)] {
        for (i, f) in here.iter().enumerate() {
            if f.unplaced.is_none() {
                if f.outcome.is_some() {
                    continue;
                }
                let first = there.partition_point(|x| (x.key, x.digest) < (f.key, f.digest));
                let same = |x: &&AttemptFeed| x.key == f.key && x.digest == f.digest;
                let rank =
                    here[..i].iter().rev().take_while(same).filter(|x| x.outcome.is_none()).count();
                if there[first..]
                    .iter()
                    .take_while(same)
                    .filter(|x| x.outcome.is_none())
                    .nth(rank)
                    .is_some()
                {
                    continue;
                }
            }
            records.push(AttemptBlame {
                key: f.key,
                kind: f.kind.clone(),
                pre,
                unplaced: f.unplaced.clone(),
                place_refused: slip_verify::compare::place_refused(here, i, there),
                places: f.places.clone(),
                failure: f.failure.clone(),
                diagnostic: f.diagnostic.clone(),
            });
        }
    }
    records.sort();
    records
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::Digest;
    use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
    use slip_model::relaxed::{OutcomeRow, SubstitutionOutcome};

    fn overlay(spans: Vec<OverlaySpan>) -> Overlay {
        let content = Digest([0; 32]);
        Overlay {
            edits: content,
            files: vec![OverlayFile {
                path: b"/a.h".to_vec(),
                pre: Content { size: 40, content },
                post: Content { size: 43, content },
                spans,
            }],
            spellings: vec![],
            heads: vec![],
            spelling_roles: vec![],
            residue: vec![],
        }
    }

    fn edits() -> Overlay {
        overlay(vec![
            OverlaySpan { pre_lo: 3, pre_hi: 5, post_lo: 3, post_hi: 6 },
            OverlaySpan { pre_lo: 12, pre_hi: 12, post_lo: 13, post_hi: 15 },
        ])
    }

    fn interior(point: impl FnOnce(&mut SubstitutionOutcome) -> &mut Option<EntryPoint>) {
        let digest = Digest([1; 32]);
        let mut outcome = SubstitutionOutcome {
            head: digest,
            failure: None,
            rows: vec![OutcomeRow { lo: None, hi: None, directive: None, payload: digest }],
            incomplete: false,
        };
        *point(&mut outcome) = Some((b"/a.h".to_vec(), 4));
        let mut feeds = [AttemptFeed {
            key: digest,
            digest,
            outcome: Some(outcome),
            census: ("deduction", "pick".into()),
            unplaced: None,
            kind: "Deduction".into(),
            places: vec![],
            failure: None,
            diagnostic: None,
        }];
        align(&mut feeds, None);
        assert!(!feeds[0].outcome.as_ref().unwrap().incomplete);
        align(&mut feeds, Some(&edits()));
        assert!(feeds[0].outcome.as_ref().unwrap().incomplete);
    }

    #[test]
    fn wp494_interior_failure_marks_outcome_incomplete() {
        interior(|o| &mut o.failure);
    }

    #[test]
    fn wp494_interior_lo_marks_outcome_incomplete() {
        interior(|o| &mut o.rows[0].lo);
    }

    #[test]
    fn wp494_interior_hi_marks_outcome_incomplete() {
        interior(|o| &mut o.rows[0].hi);
    }

    #[test]
    fn wp494_interior_directive_marks_outcome_incomplete() {
        interior(|o| &mut o.rows[0].directive);
    }

    #[test]
    fn wp494_entry_translation_observes_both_boundaries_and_insertion_affinity() {
        let edits = edits();
        for (before, end, expected) in [
            (2, false, 2),
            (3, false, 3),
            (5, true, 6),
            (12, true, 13),
            (12, false, 15),
            (13, false, 16),
            (40, true, 43),
        ] {
            let mut p = Some((b"/a.h".to_vec(), before));
            assert!(translate(&mut p, &edits, end));
            assert_eq!(p.unwrap().1, expected);
        }
        let mut interior = Some((b"/a.h".to_vec(), 4));
        assert!(!translate(&mut interior, &edits, false));
        let mut untouched = Some((b"/b.h".to_vec(), 4));
        assert!(translate(&mut untouched, &edits, false));
        assert_eq!(untouched.unwrap().1, 4);
    }

    #[test]
    fn wp494_opaque_whole_file_keeps_original_positions() {
        let edits = overlay(vec![OverlaySpan { pre_lo: 0, pre_hi: 40, post_lo: 0, post_hi: 43 }]);
        for offset in [0, 11, 40] {
            let mut p = Some((b"/a.h".to_vec(), offset));
            assert!(translate(&mut p, &edits, false));
            assert_eq!(p.unwrap().1, offset);
        }
    }
}
