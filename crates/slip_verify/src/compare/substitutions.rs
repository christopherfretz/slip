//! Lift the membership of each occurrence before comparing multisets. A
//! missing feed is not an empty set of outcomes. A key can be produced on
//! one side and reached only through an attempt on the other.
use super::{AttemptFeed, Digest, Occ, RelaxedContext};

fn records(feeds: &[AttemptFeed], key: Digest) -> &[AttemptFeed] {
    &feeds[feeds.partition_point(|f| f.key < key)..feeds.partition_point(|f| f.key <= key)]
}

pub(super) fn equal(
    cx: &RelaxedContext<'_>,
    key: Digest,
    p: &[Occ<'_>],
    q: &[Occ<'_>],
) -> Option<bool> {
    let left = records(cx.pre_attempts, key);
    let right = records(cx.post_attempts, key);
    if left.is_empty() && right.is_empty() {
        return p
            .iter()
            .chain(q)
            .any(|o| o.substitution_attempt)
            .then(|| super::differences(p, q) == (vec![], vec![]));
    }
    let bound = |units: &[Occ<'_>], feeds: &[AttemptFeed]| {
        units.iter().map(|u| u.digest).eq(feeds.iter().map(|f| f.digest))
    };
    if !bound(p, left) || !bound(q, right) {
        return Some(false);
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
    Some(selected(left) == selected(right))
}
