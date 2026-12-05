//! Fold rule `U1Directives`: the fold-level decision for each owned
//! `using namespace` directive under `--from` (WP-305, design `09` §7 U1,
//! `docs/design/notes/conv-plan-2.md` §3 step 1, `spec/migrate.md` §2.2).
//!
//! Reads fact kind 21 (`directives`) from every blob and, once the stay set has
//! converged, writes per-file basis extension 21 ([`DirectiveDecisions`]) with the
//! directives that are not `keep`. P0 reads it as the after-image directive set; P0
//! walks every name again, so this decision only says what the image writes at the
//! directive, never whether a name keeps its meaning.
//!
//! The decision is a union over observers (every blob of the file):
//!
//! - `retarget` when some unit reached through it moves, none stays (no stayer key, no
//!   `reached_unkeyed`), no unkeyed member is declared before it (`before_unkeyed`),
//!   and every observer shows a moving member declared before it (the movers' view
//!   exists there in the image). A directive that reaches nothing is retargeted under
//!   the same view rules when its sample shows movers only: kept, it could name a
//!   namespace the image no longer declares.
//! - `pair` when some reached unit moves and one stays (or `reached_unkeyed`, or
//!   `before_unkeyed`), with the movers' view in every observer. Its subjects are
//!   the moving units reached through it (the image directive serves them).
//! - `keep` otherwise, and whenever observers disagree on the nominated namespace, or
//!   the destination already holds entities (a resident could be found through the
//!   image directive: a reach limit, `SF-1` of the WP-245 review).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::{
    BASIS_EXT_DIRECTIVES, DirectiveAfter, DirectiveDecision, DirectiveDecisions, DirectivesFact,
    FACT_KIND_DIRECTIVES, FactRow, StayReason,
};

use crate::fold::{FoldContext, FoldRule};

/// What one observer (blob) recorded for one directive.
#[derive(Clone, Debug)]
struct Seen {
    nominated: Vec<Vec<u8>>,
    reached: Vec<Digest>,
    before_sample: Vec<Digest>,
    has_more_before: bool,
    reached_unkeyed: bool,
    before_unkeyed: bool,
}

/// Fold rule `u1-directives` (WP-305). Adds nothing to the stay set.
#[derive(Clone, Debug, Default)]
pub struct U1Directives {
    /// By file, then by the directive's byte offset: every observer's record.
    seen: BTreeMap<Vec<u8>, BTreeMap<u64, Vec<Seen>>>,
}

impl U1Directives {
    /// Creates an empty rule.
    pub fn new() -> Self {
        Self::default()
    }
}

/// The decision for one directive from its observers' records under `stays`
/// (module docs). `residents`: the destination already holds entities.
pub fn decide(
    seen: &[SeenDirective<'_>],
    residents: bool,
    stays: &dyn Fn(&Digest) -> bool,
) -> DirectiveAfter {
    let Some(first) = seen.first() else { return DirectiveAfter::Keep };
    if residents || seen.iter().any(|s| s.nominated != first.nominated) {
        return DirectiveAfter::Keep;
    }
    let mut moves = false;
    let mut stay = false;
    let mut before_unkeyed = false;
    let mut view = true;
    let mut sample_stay = false;
    for s in seen {
        for k in s.reached {
            if stays(k) {
                stay = true;
            } else {
                moves = true;
            }
        }
        stay |= s.reached_unkeyed;
        before_unkeyed |= s.before_unkeyed;
        // The movers' view: some member declared before the directive moves.
        view &= s.before_sample.iter().any(|k| !stays(k));
        sample_stay |= s.has_more_before || s.before_sample.iter().any(|k| stays(k));
    }
    if !view {
        return DirectiveAfter::Keep;
    }
    match (moves, stay || before_unkeyed) {
        (true, false) => DirectiveAfter::Retarget,
        (true, true) => DirectiveAfter::Pair,
        // Reaches nothing: retarget only when the image may lack the stayers' view.
        (false, false) if !sample_stay => DirectiveAfter::Retarget,
        (false, _) => DirectiveAfter::Keep,
    }
}

/// One observer's record of a directive, as [`decide`] reads it.
#[derive(Clone, Copy, Debug)]
pub struct SeenDirective<'a> {
    pub nominated: &'a [Vec<u8>],
    pub reached: &'a [Digest],
    pub before_sample: &'a [Digest],
    pub has_more_before: bool,
    pub reached_unkeyed: bool,
    pub before_unkeyed: bool,
}

impl FoldRule for U1Directives {
    fn name(&self) -> &'static str {
        "u1-directives"
    }

    fn fact_kinds(&self) -> &[u64] {
        &[FACT_KIND_DIRECTIVES]
    }

    fn reset(&mut self) {
        self.seen.clear();
    }

    fn ingest(
        &mut self,
        file: &[u8],
        kind: u64,
        payload: &[u8],
        _multiplicity: u64,
    ) -> Result<(), String> {
        if kind != FACT_KIND_DIRECTIVES {
            return Ok(());
        }
        let fact = DirectivesFact::from_bytes(payload).map_err(|e| e.to_string())?;
        let by_offset = self.seen.entry(file.to_vec()).or_default();
        for e in fact.entries {
            by_offset.entry(e.file_offset).or_default().push(Seen {
                nominated: e.nominated,
                reached: e.reached,
                before_sample: e.before_sample,
                has_more_before: e.has_more_before,
                reached_unkeyed: e.reached_unkeyed,
                before_unkeyed: e.before_unkeyed,
            });
        }
        Ok(())
    }

    fn step_stay(&mut self, _ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
        Ok(Vec::new())
    }

    fn finish_file(&mut self, file: &[u8], ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        let Some(by_offset) = self.seen.get(file) else { return Ok(Vec::new()) };
        let residents = !ctx.residents.is_empty() || !ctx.local_residents.is_empty();
        let stays = |k: &Digest| ctx.stay_set.contains_key(k);
        let mut entries = Vec::new();
        for (&file_offset, seen) in by_offset {
            let views: Vec<SeenDirective<'_>> = seen
                .iter()
                .map(|s| SeenDirective {
                    nominated: &s.nominated,
                    reached: &s.reached,
                    before_sample: &s.before_sample,
                    has_more_before: s.has_more_before,
                    reached_unkeyed: s.reached_unkeyed,
                    before_unkeyed: s.before_unkeyed,
                })
                .collect();
            let after = decide(&views, residents, &stays);
            if after == DirectiveAfter::Keep {
                continue;
            }
            // A pair's image directive serves the moving units reached through it.
            let subjects: Vec<(Digest, String)> = if after == DirectiveAfter::Pair {
                let movers: BTreeSet<&Digest> =
                    seen.iter().flat_map(|s| &s.reached).filter(|k| !stays(k)).collect();
                movers
                    .into_iter()
                    .map(|k| (*k, ctx.entities.get(k).map_or_else(String::new, |e| e.name.clone())))
                    .collect()
            } else {
                Vec::new()
            };
            entries.push(DirectiveDecision { file_offset, after, subjects });
        }
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let decisions = DirectiveDecisions { entries };
        decisions.validate().map_err(str::to_owned)?;
        Ok(vec![FactRow { kind: BASIS_EXT_DIRECTIVES, payload: decisions.to_bytes() }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(n: u8) -> Digest {
        Digest([n; 32])
    }

    /// One observer: reaches `reached`, its before-sample is `before`.
    fn seen<'a>(nominated: &'a [Vec<u8>], reached: &'a [Digest], before: &'a [Digest]) -> SeenDirective<'a> {
        SeenDirective {
            nominated,
            reached,
            before_sample: before,
            has_more_before: false,
            reached_unkeyed: false,
            before_unkeyed: false,
        }
    }

    /// The decision table of the module docs, one row per arm (WP-305 scope 2).
    #[test]
    fn u1_decide_table() {
        use DirectiveAfter::{Keep, Pair, Retarget};
        let legacy = vec![b"legacy".to_vec()];
        let other = vec![b"legacy".to_vec(), b"sub".to_vec()];
        let stays = |x: &Digest| *x == k(9);
        let (mv, st) = ([k(1)], [k(9)]);
        let both = [k(1), k(9)];
        let none: [Digest; 0] = [];
        // Every reached unit moves: retarget; one stays: pair; all stay: keep.
        assert_eq!(decide(&[seen(&legacy, &mv, &mv)], false, &stays), Retarget);
        assert_eq!(decide(&[seen(&legacy, &both, &both)], false, &stays), Pair);
        assert_eq!(decide(&[seen(&legacy, &st, &both)], false, &stays), Keep);
        // The union over observers: one sees the mover, one the stayer.
        assert_eq!(
            decide(&[seen(&legacy, &mv, &both), seen(&legacy, &st, &both)], false, &stays),
            Pair
        );
        // An unkeyed reach or an unkeyed member before it rules out retarget.
        let mut s = seen(&legacy, &mv, &mv);
        s.reached_unkeyed = true;
        assert_eq!(decide(&[s], false, &stays), Pair);
        let mut s = seen(&legacy, &mv, &mv);
        s.before_unkeyed = true;
        assert_eq!(decide(&[s], false, &stays), Pair);
        // No mover declared before it in some observer: the image lacks the view.
        assert_eq!(decide(&[seen(&legacy, &mv, &st)], false, &stays), Keep);
        assert_eq!(decide(&[seen(&legacy, &mv, &mv), seen(&legacy, &mv, &none)], false, &stays), Keep);
        // Residents in the destination, or observers naming different namespaces: keep.
        assert_eq!(decide(&[seen(&legacy, &mv, &mv)], true, &stays), Keep);
        assert_eq!(decide(&[seen(&legacy, &mv, &mv), seen(&other, &mv, &mv)], false, &stays), Keep);
        // Reaches nothing: retarget when the sample shows movers only, else keep.
        assert_eq!(decide(&[seen(&legacy, &none, &mv)], false, &stays), Retarget);
        assert_eq!(decide(&[seen(&legacy, &none, &both)], false, &stays), Keep);
        let mut s = seen(&legacy, &none, &mv);
        s.has_more_before = true;
        assert_eq!(decide(&[s], false, &stays), Keep);
        // No observer: keep.
        assert_eq!(decide(&[], false, &stays), Keep);
    }
}
