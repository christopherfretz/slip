//! Keep the provenance of a parked repair together with its exact slots.
use super::{BTreeSet, Digest, Site, Trials};

impl Trials {
    pub fn live_slots(&self) -> impl Iterator<Item = &Site> {
        self.origins.keys()
    }

    pub fn wrap_slots(&self, origin: &Site) -> BTreeSet<Site> {
        self.wraps.get(origin).map(|w| w.halves.clone()).unwrap_or_default()
    }

    pub fn park(&mut self, slots: &BTreeSet<Site>, pins: &mut BTreeSet<Digest>) {
        for slot in slots {
            self.origins.remove(slot);
            self.creators.remove(slot);
            self.created.remove(slot);
            self.attempts.remove(slot);
            self.observed.remove(slot);
            self.aliases.remove(slot);
        }
        self.wraps.retain(|_, w| w.halves.is_disjoint(slots));
        self.pending.retain(|key, _| {
            if self.wraps.values().any(|w| w.closed.contains(key)) {
                return true;
            }
            pins.remove(key);
            false
        });
    }

    pub fn restore_slots(
        &mut self,
        source: &Self,
        slots: &BTreeSet<Site>,
        pins: &mut BTreeSet<Digest>,
    ) {
        for slot in slots {
            if let Some(sites) = source.origins.get(slot) {
                self.origins.insert(slot.clone(), sites.clone());
                self.widened.extend(sites.intersection(&source.widened).cloned());
            }
            if let Some(owner) = source.creators.get(slot) {
                self.creators.insert(slot.clone(), owner.clone());
            }
            if let Some(created) = source.created.get(slot) {
                self.created.insert(slot.clone(), created.clone());
                self.attempts.insert(slot.clone(), source.attempts[slot].clone());
            }
            if let Some(alias) = source.aliases.get(slot) {
                self.aliases.insert(slot.clone(), alias.clone());
            }
        }
        for (origin, wrap) in &source.wraps {
            if !wrap.halves.is_subset(slots) {
                continue;
            }
            self.wraps.insert(origin.clone(), wrap.clone());
            for key in &wrap.closed {
                if let Some(row) = source.pending.get(key) {
                    self.pending.insert(*key, row.clone());
                    pins.insert(*key);
                }
            }
        }
    }
}
