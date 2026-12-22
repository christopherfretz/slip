//! Reconcile the forward ledger with the selected, judged edit set. These
//! observations have no bearing on which candidate or judgment is selected.
use super::{
    BTreeMap, BTreeSet, Change, Control, Delta, Digest, EditSet, Frame, Ladders, Rung, Site,
    proposals, protocol,
};
use slip_model::edits::Piece as Applied;
use slip_reduce::ladder::Piece;

type Locations = BTreeMap<Delta, BTreeSet<Site>>;
type Removed = BTreeMap<Delta, BTreeSet<protocol::Digest>>;

#[derive(Default)]
pub(super) struct Resets {
    before: Locations,
    trial: Removed,
    kept: Removed,
}

impl Resets {
    pub(super) fn reset(&mut self) {
        self.before.clear();
        self.trial.clear();
    }

    pub(super) fn keep(&mut self) {
        self.kept = std::mem::take(&mut self.trial);
    }

    // The site tier can already have replaced a forward write. Charge
    // a reader only for a write still present on entry to its file trial.
    pub(super) fn before_file(
        &mut self,
        c: &Control,
        changes: &BTreeMap<Delta, Change>,
        l: &Ladders,
    ) {
        self.before = installed(c, changes);
        self.before.retain(|_, slots| {
            slots.iter().all(|s| {
                l.sites.get(s).is_some_and(|r| {
                    r.number() != 0 && r.chosen() == c.image.frame.ladders.sites[s].chosen()
                })
            })
        });
    }

    pub(super) fn after_file(&mut self, l: &Ladders) {
        self.before.retain(|_, slots| {
            slots.retain(|s| l.sites.get(s).is_some_and(|r| r.number() == 0));
            !slots.is_empty()
        });
    }

    // Use the same per-reader closure as the cost report. A different
    // reset in the same trial is not evidence against this reader.
    pub(super) fn observe(&mut self, reader: Digest, l: &Ladders) {
        for (d, slots) in &self.before {
            if slots.iter().any(|s| l.sites.get(s).is_some_and(|r| r.number() == 0)) {
                self.trial.entry(d.clone()).or_default().insert(reader.0);
            }
        }
    }

    pub(super) fn publication(
        &self,
        c: &Control,
        changes: &BTreeMap<Delta, Change>,
    ) -> protocol::Publication {
        let live = installed(c, changes);
        let mut result = protocol::Publication {
            verify_round: c.judgment.evidence.verdict.verify_round,
            ..Default::default()
        };
        for d in c.accepted.iter().flatten() {
            if !matches!(d, Delta::Withdraw { .. }) && !live.contains_key(d) {
                result.absent.insert(d.clone(), self.kept.get(d).cloned().unwrap_or_default());
            }
        }
        result
    }
}

// Site identity is path-based. The same spelling with a different
// claim key, token or copy source is a different write.
fn applied(set: &EditSet, at: &Site, rung: &Rung) -> bool {
    let edit = match at {
        Site::Range(r) => set.file_index(&r.path).and_then(|file| {
            let rows = set.edits_of(file);
            let i = rows.binary_search_by_key(&(r.lo, r.hi), |e| (e.lo, e.hi)).ok()?;
            Some((None, &rows[i].pieces))
        }),
        Site::Insert(s) => set.file_index(&s.path).and_then(|file| {
            let rows = set.insertions_of(file);
            let i = rows
                .binary_search_by_key(&(s.at, s.side, s.rank), |e| (e.at, e.side, e.rank))
                .ok()?;
            Some((Some(rows[i].token), &rows[i].pieces))
        }),
    };
    let Rung::Write { pieces, token } = rung else { return edit.is_none() };
    let Some((bound, actual)) = edit else { return false };
    *token == bound
        && pieces.len() == actual.len()
        && pieces.iter().zip(actual).all(|(a, b)| match (a, b) {
            (Piece::Literal(x), Applied::Literal(y)) => x == y,
            (Piece::Spelled { key: a, text: x }, Applied::Spelled { key: b, text: y }) => {
                a == b && x == y
            }
            (Piece::Identifier { key: a, text: x }, Applied::Identifier { key: b, text: y }) => {
                a == b && x == y
            }
            (Piece::Dependent { was: a, text: x }, Applied::Dependent { was: b, text: y }) => {
                a == b && x == y
            }
            (Piece::Copy(x), Applied::Copy(y)) => {
                x.lo == y.lo && x.hi == y.hi && x.path == set.files[y.file as usize].path
            }
            _ => false,
        })
}

// A rank is local to one map. Recover the slots from the winning frame
// and rebuild the same content identities as proposal and replay.
fn single_slots(frame: &Frame, set: &EditSet) -> Locations {
    let l = &frame.ladders;
    let mut slots_by_delta = Locations::new();
    let imports = frame.trials.sources().map(|(at, kind, _)| (at, kind));
    let pairs = frame.paired.iter().map(|at| (at, "directive_pair"));
    let anchors = frame.trials.anchors.keys().map(|at| (at, "namespace_anchor"));
    for (at, kind) in imports.chain(pairs).chain(anchors) {
        let slots = BTreeSet::from([at.clone()]);
        if let Some(d) = proposals::insert(l, &slots, kind)
            && applied(set, at, l.sites[at].chosen())
        {
            slots_by_delta.entry(d).or_default().insert(at.clone());
        }
    }
    slots_by_delta
}

fn installed(c: &Control, changes: &BTreeMap<Delta, Change>) -> Locations {
    let mut live = Locations::new();
    if c.accepted.is_empty() {
        return live;
    }
    let frame = &c.image.frame;
    let l = &frame.ladders;
    let set = &c.image.set;
    let mut inserts = single_slots(frame, set);
    for d in c.accepted.iter().flatten() {
        match (d, changes.get(d)) {
            (Delta::Step { .. }, Some(Change::Step(at, ..))) => {
                if let Some(rung) = l.sites.get(at)
                    && proposals::step(l, at, rung.chosen()) == *d
                    && applied(set, at, rung.chosen())
                {
                    live.insert(d.clone(), BTreeSet::from([at.clone()]));
                }
            }
            (Delta::Insert { kind: "wrap", .. }, Some(Change::Soft { at, .. })) => {
                let slots = frame.trials.wrap_slots(at);
                if proposals::insert(l, &slots, "wrap").as_ref() == Some(d)
                    && slots.iter().all(|s| applied(set, s, l.sites[s].chosen()))
                {
                    live.insert(d.clone(), slots);
                }
            }
            (Delta::Insert { .. }, _) => {
                if let Some(slots) = inserts.remove(d) {
                    live.insert(d.clone(), slots);
                }
            }
            _ => (),
        }
    }
    live
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::edits::{Side, TokenRange};
    use slip_reduce::ladder::{Insertion, Range};

    #[test]
    fn wp551_published_step_requires_the_actual_range_copy_source_and_claim_key() {
        let json = slip_model::json::parse(include_bytes!(
            "../../../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap();
        let mut set = EditSet::from_json(&json).unwrap();
        let at = super::super::site(b"/s/a.cc", 10, 20);
        let rung = |path: &[u8], key| {
            Rung::replace(vec![
                Piece::Literal(b"x".to_vec()),
                Piece::Copy(Range { path: path.into(), lo: 0, hi: 5 }),
                Piece::Spelled { key: Digest([key; 32]), text: b"g".to_vec() },
            ])
        };
        let step = rung(b"/s/a.h", 0x10);
        assert!(applied(&set, &at, &step));
        assert!(!applied(&set, &at, &Rung::Base));
        assert!(!applied(&set, &at, &rung(b"/s/a.h", 0x11)));
        assert!(!applied(&set, &at, &rung(b"/s/a.cc", 0x10)));
        set.edits.remove(0);
        assert!(!applied(&set, &at, &step));
        assert!(applied(&set, &at, &Rung::Base));
    }

    #[test]
    fn wp551_readers_come_only_from_the_kept_joint_reset() {
        let mut l = Ladders::default();
        let mut rows = Resets::default();
        let slot = |rank| Insertion { path: b"/h".to_vec(), at: 7, side: Side::After, rank };
        for rank in [1, 2] {
            let s = slot(rank);
            assert!(l.insert_repair(
                &[(s.clone(), TokenRange { lo: 6, hi: 7 }, vec![rank as u8])],
                Digest([1; 32])
            ));
            let slots = BTreeSet::from([Site::Insert(s)]);
            let d = proposals::insert(&l, &slots, "directive_pair").unwrap();
            rows.before.insert(d, slots);
        }
        let first = Site::Insert(slot(1));
        let d = proposals::insert(&l, &BTreeSet::from([first.clone()]), "directive_pair").unwrap();
        l.undo(&first);
        rows.after_file(&l);
        // A per-reader reconstruction may contain another base slot. It
        // cannot prove removal if that write survived the actual reset.
        l.undo(&Site::Insert(slot(2)));
        rows.observe(Digest([7; 32]), &l);
        rows.observe(Digest([8; 32]), &l);
        rows.keep();
        rows.reset();
        // A failed later shrink cannot replace the kept attribution.
        rows.before.insert(d.clone(), BTreeSet::from([first]));
        rows.observe(Digest([9; 32]), &l);
        assert_eq!(rows.kept, BTreeMap::from([(d, BTreeSet::from([[7; 32], [8; 32]]))]));
    }
}
