//! Close one retreat proposal on the recorded pre-image. The result
//! is input to a new plan, never a verdict on that plan.
use super::{BTreeMap, BTreeSet, Digest, Physical, choose_row_repair, row_is_alive};

type Keys = BTreeSet<Digest>;

impl Physical {
    /// Only a newly split family or a previously working lookup can add
    /// keys. An unrelated broken lookup must not enlarge every proposal.
    /// Opening replacements can be cut anew by the planner. The atomic
    /// groups passed here are indivisible even after that cut.
    pub fn pin_family(&self, requested: &Keys, movers: &Keys, atomic: &[Keys]) -> Keys {
        let mut families = BTreeMap::<_, Keys>::new();
        for (&key, (ns, d)) in &self.names {
            if !d.scope.iter().any(|part| part.unnamed) {
                families.entry((ns, &d.scope, &d.name)).or_default().insert(key);
            }
        }
        let families: Vec<_> =
            families.into_values().filter(|g| g.len() > 1 && g.is_subset(movers)).collect();
        let stayed = |k: &Digest| !movers.contains(k);
        let mut pins: Keys = requested.intersection(movers).copied().collect();
        loop {
            let mut next = self.close(pins.iter().copied());
            for group in atomic.iter().chain(&families) {
                if !group.is_disjoint(&pins) {
                    next.extend(group);
                }
            }
            let stays = |k: &Digest| stayed(k) || pins.contains(k);
            for rows in self.lookups.values() {
                for row in rows.values().flatten() {
                    if !row_is_alive(row, &stays)
                        && row_is_alive(row, &stayed)
                        && let Some(needed) = choose_row_repair(row, &stays)
                    {
                        next.extend(needed);
                    }
                }
            }
            next.retain(|k| movers.contains(k));
            if next == pins {
                return pins;
            }
            pins = next;
        }
    }
}
