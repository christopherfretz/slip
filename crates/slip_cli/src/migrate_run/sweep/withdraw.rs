//! After the last choice, remove writes monotonically. No new candidate
//! enters this phase, and every image still goes through the whole judge.
use super::*;
use crate::migrate_run::UnitTrack;
use slip_reduce::fold::{FrozenFile, FrozenMapFailure, FrozenObserver, Physical};

#[derive(Default)]
pub(super) struct Withdrawal {
    pub(super) readers: BTreeMap<Digest, FrozenObserver>,
    pub(super) entities: BTreeSet<Digest>,
    pub(super) rechecks: Vec<u64>,
    events: Vec<Value>,
}

fn path(at: &Site) -> &[u8] {
    match at {
        Site::Range(r) => &r.path,
        Site::Insert(i) => &i.path,
    }
}

fn ids(keys: impl Iterator<Item = Digest>) -> Value {
    Value::Array(keys.map(|k| Value::Str(k.to_string())).collect())
}

impl Withdrawal {
    pub(super) fn frozen(self) -> Vec<FrozenObserver> {
        let mut users = BTreeMap::<Digest, usize>::new();
        let mut rows: Vec<_> = self.readers.into_values().collect();
        for reader in &rows {
            for &key in reader.units.keys() {
                *users.entry(key).or_default() += 1;
            }
        }
        for reader in &mut rows {
            reader.files.sort_by(|a, b| a.path.cmp(&b.path));
            reader.marginal_units = reader.units.keys().filter(|k| users[k] == 1).count();
        }
        rows.sort_by(|a, b| {
            b.marginal_units
                .cmp(&a.marginal_units)
                .then_with(|| a.failure.main_file.cmp(&b.failure.main_file))
                .then_with(|| a.observer.cmp(&b.observer))
        });
        rows
    }

    pub(super) fn active(&self) -> bool {
        !self.events.is_empty()
    }

    pub(super) fn json(&self) -> Value {
        json_obj(vec![
            ("readers", ids(self.readers.keys().copied())),
            ("entities", ids(self.entities.iter().copied())),
            ("recheck_rounds", Value::Array(self.rechecks.iter().copied().map(json_u64).collect())),
            ("multiple_rechecks", Value::Bool(self.rechecks.len() > 1)),
            ("events", Value::Array(self.events.clone())),
        ])
    }
}

/// Refuted slots are attributed even when their candidate-only obligation
/// does not make any one observer a publication rejection.
#[derive(Default)]
pub(super) struct Refuted {
    pub(super) keys: BTreeSet<Digest>,
    pub(super) readers: BTreeSet<Digest>,
}

impl Projection {
    /// Withdraw a refuted binding's live targets before freezing its readers.
    /// A definite rejection or an unrepairable slot first withdraws a reader's
    /// unvouched files. A reader that still fails may have been broken by
    /// a shared file. In that case include shared writes and check again.
    pub(super) fn withdraw(
        &mut self,
        tracks: &[UnitTrack],
        verdict: &publication::Verdict,
        table: &Physical,
        movers: &BTreeSet<Digest>,
        plan_round: u64,
        mut slots: Refuted,
    ) -> bool {
        // Prefer the existing reader withdrawal when there is a definite
        // rejection. Recheck any other slot against the resulting image.
        if !verdict.rejected.is_empty() {
            slots = Refuted::default();
        }
        slots.keys.retain(|key| {
            movers.contains(key)
                && !self.pins.contains(key)
                && !self.withdrawal.entities.contains(key)
        });
        if !slots.keys.is_empty()
            && self.remove_writes(&BTreeMap::new(), table, movers, verdict, slots.keys)
        {
            return true;
        }
        let mut rejected = slots.readers;
        rejected.extend(verdict.rejected.keys());
        if rejected.is_empty() {
            return false;
        }
        let mut repeated = BTreeSet::new();
        for track in tracks.iter().filter(|t| rejected.contains(&t.observer)) {
            if self.withdrawal.readers.contains_key(&track.observer) {
                repeated.insert(track.observer);
            }
            self.withdrawal.readers.entry(track.observer).or_insert_with(|| FrozenObserver {
                observer: track.observer,
                failure: FrozenMapFailure {
                    main_file: track.main_path.clone(),
                    round: plan_round,
                    cause: publication::FROZEN_CAUSE.into(),
                },
                files: vec![],
                units: BTreeMap::new(),
                marginal_units: 0,
            });
        }
        let vouched: BTreeSet<_> = tracks
            .iter()
            .filter(|t| !self.withdrawal.readers.contains_key(&t.observer))
            .flat_map(|t| &t.inputs)
            .collect();
        let mut files = BTreeMap::<&[u8], BTreeSet<Digest>>::new();
        for shared in [false, true] {
            for t in tracks.iter().filter(|t| rejected.contains(&t.observer)) {
                for f in &t.inputs {
                    if shared || repeated.contains(&t.observer) || !vouched.contains(f) {
                        files.entry(f).or_default().insert(t.observer);
                    }
                }
            }
            if self.remove_writes(&files, table, movers, verdict, BTreeSet::new()) {
                return true;
            }
        }
        false
    }

    fn remove_writes(
        &mut self,
        files: &BTreeMap<&[u8], BTreeSet<Digest>>,
        table: &Physical,
        movers: &BTreeSet<Digest>,
        verdict: &publication::Verdict,
        mut roots: BTreeSet<Digest>,
    ) -> bool {
        let mut removed = BTreeSet::new();
        let mut affected = BTreeSet::new();
        for &file in files.keys() {
            if let Some(decls) = table.declarations.get(file) {
                for decl in decls {
                    for key in decl.keys.intersection(movers) {
                        if !self.pins.contains(key) && !self.withdrawal.entities.contains(key) {
                            roots.insert(*key);
                            affected.insert(file);
                        }
                    }
                }
            }
        }
        // An independent reference does not hold its target. Only
        // declarations, their physical ties and atomic writes propagate.
        loop {
            roots = table.close(roots);
            let before = roots.len();
            for (at, l) in &self.ladders.sites {
                if l.number() == 0 || removed.contains(at) {
                    continue;
                }
                let file = path(at);
                let local = files.get_key_value(file);
                if local.is_none()
                    && l.subjects.is_disjoint(&roots)
                    && !self.trials.source_in(at, files)
                {
                    continue;
                }
                if let Some((&f, _)) = local {
                    affected.insert(f);
                }
                removed.insert(at.clone());
                if let Some(id) = l.unit {
                    for member in &self.ladders.units[&id] {
                        removed.insert(member.clone());
                        roots.extend(&self.ladders.sites[member].subjects);
                    }
                }
            }
            if before == roots.len() {
                break;
            }
        }
        let keys: BTreeSet<_> = roots
            .intersection(movers)
            .copied()
            .filter(|k| !self.pins.contains(k) && !self.withdrawal.entities.contains(k))
            .collect();
        if removed.is_empty() && keys.is_empty() {
            return false;
        }
        for at in &removed {
            self.ladders.undo(at);
        }
        for f in &affected {
            for id in &files[f] {
                let reader = self.withdrawal.readers.get_mut(id).unwrap();
                if !reader.files.iter().any(|p| p.path == *f) {
                    reader
                        .files
                        .push(FrozenFile { path: f.to_vec(), incomplete_blobs: BTreeSet::new() });
                }
                for row in table.declarations.get(*f).into_iter().flatten() {
                    for k in row.keys.intersection(&keys) {
                        let name = table.names.get(k).map_or_else(String::new, |(_, d)| {
                            String::from_utf8_lossy(&d.spelling).into_owned()
                        });
                        reader.units.insert(*k, name);
                    }
                }
            }
        }
        self.withdrawal.events.push(json_obj(vec![
            ("verify_round", json_u64(verdict.verify_round)),
            (
                "readers",
                ids(files.values().flatten().copied().collect::<BTreeSet<_>>().into_iter()),
            ),
            ("entities", ids(keys.iter().copied())),
            ("writes", json_u64(removed.len() as u64)),
            (
                "files",
                Value::Array(
                    affected
                        .into_iter()
                        .map(|f| Value::Str(String::from_utf8_lossy(f).into_owned()))
                        .collect(),
                ),
            ),
        ]));
        self.withdrawal.entities.extend(keys);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_reduce::ladder::{Piece, Proposal, Rung};

    #[test]
    fn wp463_withdrawing_a_dependent_undoes_its_primary_in_another_file() {
        let mut pass = Sweep::default();
        let [primary, dependent, other] = [1, 2, 3].map(|n| Digest([n; 32]));
        let a = site(b"/primary.h", 1, 2);
        let b = site(b"/private.cpp", 1, 2);
        let c = site(b"/primary.h", 4, 5);
        for (at, key) in [(&a, primary), (&b, dependent), (&c, other)] {
            pass.proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
                subjects: vec![key],
                unit: vec![],
            });
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let mut table = Physical::default();
        table.tie(primary, dependent);
        table.declarations.insert(
            b"/private.cpp".to_vec(),
            vec![slip_reduce::fold::Written {
                lo: 0,
                hi: 16,
                keys: BTreeSet::from([dependent]),
                root_name: None,
                root_close: None,
            }],
        );
        let movers = BTreeSet::from([primary, dependent, other]);
        let files = BTreeMap::from([(b"/private.cpp".as_slice(), BTreeSet::new())]);
        let verdict = publication::Verdict::default();
        assert!(p.remove_writes(&files, &table, &movers, &verdict, BTreeSet::new()));
        assert_eq!(p.withdrawal.entities, BTreeSet::from([primary, dependent]));
        assert_eq!(p.ladders.sites[&a].number(), 0);
        assert_eq!(p.ladders.sites[&b].number(), 0);
        assert_eq!(p.ladders.sites[&c].number(), 1);
    }

    #[test]
    fn wp463_withdrawal_closes_units_but_not_independent_reference_targets() {
        let mut pass = Sweep::default();
        let [a, b, c] = [1, 2, 3].map(|n| Digest([n; 32]));
        let left = site(b"/x", 1, 2);
        let right = site(b"/y", 1, 2);
        let dependent = site(b"/a", 1, 2);
        let reference = site(b"/x", 4, 5);
        let survivor = site(b"/y", 4, 5);
        pass.proposals.tie([&left, &right]);
        for (at, key) in [(&left, a), (&right, b), (&dependent, b), (&reference, c), (&survivor, c)]
        {
            pass.proposals.add(Proposal {
                site: at.clone(),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"x".to_vec())]))],
                subjects: vec![key],
                unit: vec![],
            });
        }
        let mut p = pass.finish(&Offers::default(), &ContestTally::default());
        let table = Physical::default();
        let movers = BTreeSet::from([a, b, c]);
        let files = BTreeMap::from([(b"/x".as_slice(), BTreeSet::new())]);
        let verdict = publication::Verdict::default();
        assert!(p.remove_writes(&files, &table, &movers, &verdict, BTreeSet::new()));
        assert_eq!(p.withdrawal.entities, BTreeSet::from([a, b]));
        assert!(p.pins.is_empty());
        for at in [left, right, dependent, reference] {
            assert_eq!(p.ladders.sites[&at].number(), 0);
        }
        assert_eq!(p.ladders.sites[&survivor].number(), 1);
        assert!(!p.remove_writes(&files, &table, &movers, &verdict, BTreeSet::new()));
        assert_eq!(p.withdrawal.events.len(), 1);
    }
}
