//! Lift the membership of each occurrence before comparing multisets. A
//! missing feed is not an empty set of outcomes. A key can be produced on
//! one side and reached only through an attempt on the other.
use super::{AttemptFeed, Digest, Occ, RelaxedContext};

pub(super) fn records(feeds: &[AttemptFeed], key: Digest) -> &[AttemptFeed] {
    &feeds[feeds.partition_point(|f| f.key < key)..feeds.partition_point(|f| f.key <= key)]
}

pub(super) fn equal(
    cx: Option<&RelaxedContext<'_>>,
    key: Digest,
    p: &[Occ<'_>],
    q: &[Occ<'_>],
) -> Option<bool> {
    let left = cx.map_or(&[][..], |c| records(c.pre_attempts, key));
    let right = cx.map_or(&[][..], |c| records(c.post_attempts, key));
    if left.is_empty() && right.is_empty() {
        // The detailed-groups API has no membership information. It cannot
        // discard a one-sided failure or waive an indeterminate result.
        if p.iter().chain(q).any(|o| o.indeterminate) {
            return None;
        }
        return p.iter().chain(q).any(|o| o.substitution_attempt).then(|| {
            let (removed, added) = super::differences(p, q);
            removed.is_empty() && added.is_empty()
        });
    }
    let bound = |units: &[Occ<'_>], feeds: &[AttemptFeed]| {
        units.iter().map(|u| u.digest).eq(feeds.iter().map(|f| f.digest))
    };
    if !bound(p, left) || !bound(q, right) {
        return Some(false);
    }
    if selected(left) != selected(right) {
        return Some(false);
    }
    Some(![(left, right), (right, left)].into_iter().any(|(here, there)| {
        here.iter().enumerate().any(|(i, _)| unmatched_incomplete(here, i, there))
    }))
}

/// An unplaced occurrence needs a strict counterpart even when the mapped
/// outcome agrees. This includes all attempt edges and the exact diagnostic.
/// Both lists are ordered by (key, digest), as in the comparison.
fn unmatched_incomplete(here: &[AttemptFeed], i: usize, there: &[AttemptFeed]) -> bool {
    let Some(f) = here.get(i).filter(|f| f.unplaced.is_some()) else { return false };
    let id = (f.key, f.digest);
    let first = |rows: &[AttemptFeed]| rows.partition_point(|r| (r.key, r.digest) < id);
    let rank = i - first(here);
    there.get(first(there) + rank).is_none_or(|r| (r.key, r.digest) != id)
}

/// Whether this side record refused an otherwise equal mapped outcome.
/// Report separately from an actual difference in the selected rows.
pub fn place_refused(here: &[AttemptFeed], i: usize, there: &[AttemptFeed]) -> bool {
    if !unmatched_incomplete(here, i, there) {
        return false;
    }
    let key = here[i].key;
    selected(records(here, key)) == selected(records(there, key))
}

fn selected(
    feeds: &[AttemptFeed],
) -> Vec<(&slip_model::relaxed::SubstitutionOutcome, Option<Digest>)> {
    let mut out: Vec<_> = feeds
        .iter()
        .filter_map(|f| {
            let o = f.outcome.as_ref()?;
            Some((o, o.incomplete.then_some(f.digest)))
        })
        .collect();
    out.sort();
    out
}
