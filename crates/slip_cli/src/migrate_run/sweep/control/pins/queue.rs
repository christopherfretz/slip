//! Each outstanding entry is a batch of entire families. No split
//! separates two keys of a family, even if a smaller set would improve
//! one reader on its own.
use super::{BTreeMap, BTreeSet, Family, Keys, Physical, Queue, Readers, Value};

impl Queue {
    pub(in crate::migrate_run::sweep::control) fn target(&self) -> Option<Keys> {
        let batch = self.pending.last()?;
        Some(
            self.kept
                .iter()
                .copied()
                .chain(batch.iter().flat_map(|f| f.keys.iter().copied()))
                .collect(),
        )
    }

    pub(super) fn candidates(
        &self,
        table: &Physical,
        requested: BTreeMap<Keys, Family>,
    ) -> Vec<Family> {
        let mut unique = BTreeMap::<Keys, Family>::new();
        for (seeds, request) in requested {
            let keys = table.pin_family(&seeds, &self.original, &self.atomic);
            if keys.is_empty() {
                continue;
            }
            let f = unique.entry(keys.clone()).or_default();
            f.keys = keys;
            f.requesters.extend(request.requesters);
            f.causes.extend(request.causes);
        }
        unique.into_values().collect()
    }
    pub(super) fn split_or_grow(
        &mut self,
        table: &Physical,
        report: &mut Vec<Value>,
        mut batch: Vec<Family>,
        mut growth: Keys,
    ) {
        if batch.len() > 1 {
            let tail = batch.split_off(batch.len().div_ceil(2));
            self.pending.push(tail);
            self.pending.push(batch);
        } else if !growth.is_empty() && !batch[0].grown {
            let mut family = batch.pop().unwrap();
            growth.extend(&family.keys);
            let keys = table.pin_family(&growth, &self.original, &self.atomic);
            if keys == family.keys {
                return;
            }
            family.keys = keys;
            family.grown = true;
            family.causes.insert("regression");
            if family.keys.len() as u64 > self.cap {
                report.push(family.event(
                    "closure_over_cap",
                    self.cap,
                    None,
                    &BTreeSet::new(),
                    &Readers::new(),
                ));
            } else {
                self.pending.push(vec![family]);
            }
        }
    }

    pub(super) fn take_ready(&mut self, rejected: &Readers) -> Option<Keys> {
        while !rejected.is_empty() {
            let batch = self.pending.last_mut()?;
            batch.retain(|f| !f.requesters.is_disjoint(rejected) && !f.keys.is_subset(&self.kept));
            if !batch.is_empty()
                && let Some(next) = self.target()
                && !self.tried.contains(&next)
            {
                return Some(next);
            }
            self.pending.pop();
        }

        None
    }
}
