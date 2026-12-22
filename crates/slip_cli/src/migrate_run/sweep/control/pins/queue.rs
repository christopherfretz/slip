//! Each outstanding entry is a batch of entire families. No split
//! separates two keys of a family, even if a smaller set would improve
//! one reader on its own.
use super::{BTreeMap, BTreeSet, Family, Keys, Physical, Queue, Readers, Value};

impl Queue {
    pub(in crate::migrate_run::sweep::control) fn target(&self) -> Option<Keys> {
        self.active.clone()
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

    // Two independently closed sets can jointly remove the last ADL
    // route. Close again against the entire trial, including kept keys.
    // Retain the original units for bisection, even if the union grew.
    pub(super) fn take_ready(
        &mut self,
        table: &Physical,
        rejected: &Readers,
        report: &mut Vec<Value>,
    ) -> Option<Keys> {
        self.active = None;
        while !rejected.is_empty() {
            let mut batch = self.pending.pop()?;
            batch.retain(|f| !f.requesters.is_disjoint(rejected) && !f.keys.is_subset(&self.kept));
            if batch.is_empty() {
                continue;
            }
            let mut seeds = self.kept.clone();
            seeds.extend(batch.iter().flat_map(|f| f.keys.iter().copied()));
            let next = if batch.len() == 1 && self.kept.is_empty() {
                seeds.clone()
            } else {
                table.pin_family(&seeds, &self.original, &self.atomic)
            };
            if next != seeds && next.difference(&self.kept).count() as u64 > self.cap {
                if batch.len() > 1 {
                    self.split_or_grow(table, report, batch, Keys::new());
                } else {
                    let mut family = batch.pop().unwrap();
                    family.keys = next.difference(&self.kept).copied().collect();
                    report.push(family.event(
                        "closure_over_cap",
                        self.cap,
                        None,
                        &BTreeSet::new(),
                        &Readers::new(),
                    ));
                }
                continue;
            }
            if !self.tried.contains(&next) {
                self.pending.push(batch);
                self.active = Some(next.clone());
                return Some(next);
            }
        }
        None
    }
}
