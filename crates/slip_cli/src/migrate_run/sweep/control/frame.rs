//! What a trial can change of the projection. Every judgment keeps a frame, and most of
//! what two frames hold is equal: it is there once (WP-1014).
use super::*;

/// A map, held as what differs from another one that other maps share.
pub(super) struct Since<K, V> {
    first: Rc<BTreeMap<K, V>>,
    /// The entries that are not those of `first`. `None` stands for one that is gone.
    changed: BTreeMap<K, Option<V>>,
}

/// The entries of `now` that are not those of `first`, with `None` for one that is gone.
fn differences<'a, K: Ord, V: PartialEq>(
    first: &'a BTreeMap<K, V>,
    now: &'a BTreeMap<K, V>,
) -> Vec<(&'a K, Option<&'a V>)> {
    let mut out = Vec::new();
    let mut old = first.iter().peekable();
    for (key, value) in now {
        while let Some((gone, _)) = old.next_if(|(k, _)| *k < key) {
            out.push((gone, None));
        }
        if old.next_if(|(k, _)| *k == key).is_none_or(|(_, before)| before != value) {
            out.push((key, Some(value)));
        }
    }
    out.extend(old.map(|(gone, _)| (gone, None)));
    out
}

impl<K: Ord + Clone, V: Clone + PartialEq> Since<K, V> {
    fn whole(now: &BTreeMap<K, V>) -> Self {
        Self { first: Rc::new(now.clone()), changed: BTreeMap::new() }
    }

    /// `now`, with the shared map of `other` if most of it is the same.
    fn like(now: &BTreeMap<K, V>, other: &Self) -> Self {
        let changed = differences(&other.first, now);
        if changed.len() > now.len() / 2 {
            return Self::whole(now);
        }
        let changed = changed.into_iter().map(|(k, v)| (k.clone(), v.cloned())).collect();
        Self { first: Rc::clone(&other.first), changed }
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.changed.get(key).map_or_else(|| self.first.get(key), Option::as_ref)
    }

    /// Every entry, those that differ from the shared map last.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        let same = self.first.iter().filter(|(k, _)| !self.changed.contains_key(k));
        same.chain(self.changed.iter().filter_map(|(k, v)| Some((k, v.as_ref()?))))
    }

    /// Make `map` this one. An entry that it has already is left alone.
    fn restore(&self, map: &mut BTreeMap<K, V>) {
        let apart = differences(&self.first, map).into_iter().map(|(k, _)| k.clone());
        let apart: Vec<_> = apart.chain(self.changed.keys().cloned()).collect();
        for key in apart {
            match self.get(&key) {
                Some(value) if map.get(&key) == Some(value) => {}
                Some(value) => {
                    map.insert(key, value.clone());
                }
                None => {
                    map.remove(&key);
                }
            }
        }
    }
}

/// All of the projection that a trial can change.
pub(super) struct Frame {
    splits: BTreeMap<Site, BTreeSet<blame::directives::Split>>,
    paired: BTreeSet<Site>,
    nominations: BTreeMap<Site, BTreeSet<directives::Choice>>,
    guards: BTreeMap<Site, (Digest, String)>,
    /// `Ladders::sites`.
    pub sites: Since<Site, Ladder>,
    /// The ladders without their sites.
    ladders: Rc<Ladders>,
    trials: Trials,
    withdrawal: withdraw::Withdrawal,
    checked_slots: Since<Site, SiteAnswer>,
    base_readers: Since<Site, BTreeSet<Digest>>,
    pins: BTreeSet<Digest>,
    held: BTreeMap<Digest, Hold>,
}

impl Frame {
    pub fn capture(p: &Projection) -> Self {
        Self::new(p, None)
    }

    /// The same frame, which holds what is equal in `other` together with it.
    pub fn like(p: &Projection, other: &Self) -> Self {
        Self::new(p, Some(other))
    }

    // No `..`: whoever adds a field to the projection decides here whether a
    // failed trial has to undo it.
    fn new(p: &Projection, other: Option<&Self>) -> Self {
        let Projection {
            splits,
            paired,
            nominations,
            guards,
            ladders,
            trials,
            withdrawal,
            checked_slots,
            base_readers,
            pins,
            held,
            // Facts of the map. No comparison writes them.
            declarations: _,
            definitions: _,
            stringized: _,
            refusals: _,
            refused: _,
            contested: _,
            // The same, but for `directive_sites` and `alias_slots`, which each
            // comparison fills afresh before it reads them.
            survey: _,
            // Records of the whole run, for the report.
            trace: _,
            blame: _,
            impacts: _,
            evidence: _,
            history: _,
            steps: _,
            explain: _,
            // Only the ladder loop's repairs read or write it.
            exhausted_units: _,
            // Set once, from the published comparison.
            placement: _,
            last_round: _,
            clashes: _,
        } = p;
        let rest = ladders.without_sites();
        let (sites, rest, checked_slots, base_readers) = match other {
            Some(o) => (
                Since::like(&ladders.sites, &o.sites),
                if rest == *o.ladders { Rc::clone(&o.ladders) } else { Rc::new(rest) },
                Since::like(checked_slots, &o.checked_slots),
                Since::like(base_readers, &o.base_readers),
            ),
            None => (
                Since::whole(&ladders.sites),
                Rc::new(rest),
                Since::whole(checked_slots),
                Since::whole(base_readers),
            ),
        };
        Self {
            splits: splits.clone(),
            paired: paired.clone(),
            nominations: nominations.clone(),
            guards: guards.clone(),
            sites,
            ladders: rest,
            trials: trials.clone(),
            withdrawal: withdrawal.clone(),
            checked_slots,
            base_readers,
            pins: pins.clone(),
            held: held.clone(),
        }
    }

    pub fn restore(&self, p: &mut Projection) {
        let Self {
            splits,
            paired,
            nominations,
            guards,
            sites,
            ladders,
            trials,
            withdrawal,
            checked_slots,
            base_readers,
            pins,
            held,
        } = self;
        p.splits.clone_from(splits);
        p.paired.clone_from(paired);
        p.nominations.clone_from(nominations);
        p.guards.clone_from(guards);
        sites.restore(&mut p.ladders.sites);
        p.ladders.restore_but_sites(ladders);
        p.trials.clone_from(trials);
        p.withdrawal.clone_from(withdrawal);
        checked_slots.restore(&mut p.checked_slots);
        base_readers.restore(&mut p.base_readers);
        p.pins.clone_from(pins);
        p.held.clone_from(held);
    }
}

#[cfg(test)]
mod tests;
