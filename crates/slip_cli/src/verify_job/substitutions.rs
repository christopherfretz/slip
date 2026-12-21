//! Translate pre-image coordinates before the comparison. No FileId or
//! entry ordinal is meaningful between two parses.
use slip_model::overlay::Overlay;
use slip_model::relaxed::{AttemptFeed, EntryPoint};
use slip_model::verdict::AttemptBlame;

fn translate(point: &mut Option<EntryPoint>, overlay: &Overlay, end: bool) -> bool {
    let Some((path, offset)) = point else { return true };
    let Some(index) = overlay.find(path) else { return true };
    let file = &overlay.files[index];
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
                places: f.places.clone(),
                failure: f.failure.clone(),
                diagnostic: f.diagnostic.clone(),
            });
        }
    }
    records.sort();
    records
}
