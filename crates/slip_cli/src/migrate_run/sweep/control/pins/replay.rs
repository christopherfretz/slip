//! An accepted insertion has a slot, but its unedited nominee need not
//! have a spelling ladder. Recover the owner from the new declaration map.
use super::*;
use blame::directives::Split;

#[derive(Default)]
pub(super) struct Replay {
    pub lost: BTreeSet<protocol::UnitId>,
    pub retired: BTreeSet<protocol::UnitId>,
}

impl Replay {
    pub fn can_judge(&self) -> bool {
        self.lost.is_empty()
    }

    pub fn report(&self, event: &mut Value) {
        let Value::Object(fields) = event else { return };
        if !self.can_judge() {
            fields.push(("trial_declined".into(), Value::Str("lost_element".into())));
        }
        fields.push((
            "retired_by_pin".into(),
            Value::Array(self.retired.iter().map(protocol::unit_id).collect()),
        ));
    }
}

impl Projection {
    fn pair_owner(&self, table: &Physical, at: &Site, pair: &Split) -> bool {
        let Site::Range(r) = at else { return false };
        let Some(rows) = table.directives.get(&r.path) else { return false };
        let Some((&(start, end), owners)) = rows.range(..=(r.lo, u64::MAX)).next_back() else {
            return false;
        };
        end == pair.end
            && owners.len() == 1
            && owners
                .first()
                .is_some_and(|&(lo, hi, key, _)| (lo, hi, key) == (r.lo, r.hi, pair.key))
            && self
                .survey
                .directives
                .get(&(r.path.clone(), start))
                .is_some_and(|names| names.len() == 1 && names.contains(&pair.path))
            && !self.ladders.dropped.contains_key(at)
    }
}

fn retired(change: &Change, previous: &Frame, target: &Keys) -> bool {
    let at = match change {
        Change::Pair(_, pair) => return target.contains(&pair.key),
        Change::Step(at, ..)
        | Change::Soft { at, .. }
        | Change::Anchor(at, ..)
        | Change::FileAnchor(at) => at,
        Change::NewOnly(write) => &write.at,
    };
    previous
        .ladders
        .sites
        .get(at)
        .is_some_and(|l| !l.subjects.is_empty() && l.subjects.is_subset(target))
}

impl Engine<'_, '_> {
    // Unit identities include all of their deltas. A pin may retire a
    // repair, but failure to regenerate its exact content is not retirement.
    pub(super) fn reapply(&mut self, c: &Control, target: &Keys) -> Replay {
        let mut replay = Replay::default();
        for id in &c.accepted {
            if id.iter().any(|d| {
                self.changes.get(d).is_some_and(|change| retired(change, &c.image.frame, target))
            }) {
                replay.retired.insert(id.clone());
                continue;
            }
            let before = Frame::cached(self.p, &self.initial);
            for delta in id {
                if let Some(change) = self.changes.get(delta) {
                    self.p.restore_nomination(&c.image.frame, self.context.table, change);
                }
            }
            let present = id.iter().all(|d| match self.changes.get(d) {
                Some(Change::Pair(at, pair)) => self.p.pair_owner(self.context.table, at, pair),
                Some(
                    Change::Step(at, ..)
                    | Change::Soft { at, .. }
                    | Change::Anchor(at, ..)
                    | Change::FileAnchor(at),
                ) => self.p.ladders.sites.contains_key(at),
                Some(Change::NewOnly(write)) => self.p.ladders.sites.contains_key(&write.at),
                None => matches!(d, Delta::Withdraw { .. }),
            });
            // apply_units compares the reconstructed anchor and write to
            // the accepted Delta, including the side and inserted text.
            if !present || !self.apply_units(c, &[Unit::new(id.clone())]) {
                before.restore(self.p);
                replay.lost.insert(id.clone());
            }
        }
        replay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::migrate::MigrateRule;

    #[test]
    fn wp552_pair_replay_uses_the_directive_record_and_requires_a_free_slot() {
        let path = b"/u.cpp".to_vec();
        let at = site(&path, 16, 22);
        let key = Digest([1; 32]);
        let pair = Split { key, path: vec![b"legacy".to_vec()], end: 23 };
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let mut p = Projection::default();
        p.survey.directives.insert((path.clone(), 0), BTreeSet::from([pair.path.clone()]));
        assert!(!p.ladders.sites.contains_key(&at));
        let mut table = Physical::default();
        assert!(!p.pair_owner(&table, &at, &pair));
        table
            .directives
            .entry(path.clone())
            .or_default()
            .insert((0, 23), BTreeSet::from([(16, 22, key, true)]));
        assert!(p.pair_owner(&table, &at, &pair));
        for other in [
            Split { key: Digest([2; 32]), ..pair.clone() },
            Split { end: 24, ..pair.clone() },
            Split { path: vec![b"other".to_vec()], ..pair.clone() },
        ] {
            assert!(!p.pair_owner(&table, &at, &other));
        }
        assert!(!p.pair_owner(&table, &site(&path, 16, 21), &pair));
        let slot = pair.try_pair(&at, &mut p.ladders, &rule).unwrap();
        let first = p.ladders.sites[&slot].clone();
        assert!(pair.try_pair(&at, &mut p.ladders, &rule).is_none());
        assert_eq!(p.ladders.sites[&slot], first);
        let change = Change::Pair(at, pair);
        let frame = Frame::capture(&p);
        assert!(retired(&change, &frame, &Keys::from([key])));
        assert!(!retired(&change, &frame, &Keys::from([Digest([2; 32])])));
    }

    #[test]
    fn wp552_lost_and_retired_elements_are_distinct_at_the_trial_gate() {
        let elem = protocol::UnitId::from([Delta::Insert {
            kind: "directive_pair",
            anchor: [1; 32],
            text: [2; 32],
        }]);
        let mut replay = Replay::default();
        replay.retired.insert(elem.clone());
        assert!(replay.can_judge());
        replay.retired.clear();
        replay.lost.insert(elem.clone());
        assert!(!replay.can_judge());
        let mut event =
            Family::default().event("trial_declined", 1, None, &replay.lost, &Readers::new());
        replay.report(&mut event);
        assert_eq!(event.get("verify_round"), Some(&Value::Null));
        assert_eq!(event.get("trial_declined"), Some(&Value::Str("lost_element".into())));
        assert_eq!(event.get("not_reapplied"), Some(&Value::Array(vec![protocol::unit_id(&elem)])));
    }
}
