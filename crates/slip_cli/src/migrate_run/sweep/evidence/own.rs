//! Compare the same observer's votes at the same pre-image sites. Diagnostic
//! prose and the order in which the parser surfaced errors play no part.
use super::*;
use slip_model::migrate::{RouteKind, UnitRef};

fn subjects(origin: &Origin, ladders: &Ladders, table: &Physical) -> BTreeSet<Digest> {
    let mut result = BTreeSet::new();
    match origin {
        Origin::Reader(_) | Origin::Site(SiteId::Insert { .. }) => {}
        Origin::Unit(k) => {
            result.insert(*k);
        }
        Origin::Site(SiteId::Range(r)) => {
            // A written nomination has a content key shared by equal
            // directives. Match the write by its exact range. A lookup
            // through it can still name the directive in its route.
            if !ladders.nominations.contains_key(r)
                && let Some(l) = ladders.sites.get(&Site::Range(r.clone()))
            {
                result.extend(&l.subjects);
            }
            if let Some(pairs) = table.old_names.get(&r.path).and_then(|s| s.get(&(r.lo, r.hi))) {
                for &(entity, unit) in pairs {
                    result.extend([entity, unit]);
                }
            }
            if let Some(rows) = table.lookups.get(&r.path) {
                for row in rows.range(r.lo..r.hi).flat_map(|(_, rows)| rows) {
                    for route in &row.routes {
                        if let UnitRef::Keyed(key) = route.found {
                            result.insert(key);
                        }
                        if let RouteKind::OrdUdir { directives } = &route.kind {
                            for d in directives {
                                if let UnitRef::Keyed(key) = d {
                                    result.insert(*key);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    result
}

impl Audit {
    pub(super) fn compare_sites(
        &mut self,
        trial: &[usize],
        previous: &Baseline,
        current: &Baseline,
        ladders: &Ladders,
        table: &Physical,
        blame: &blame::Round,
    ) {
        let both: BTreeSet<_> =
            previous.rejected.intersection(&current.rejected).copied().collect();
        for &id in trial {
            let e = &mut self.elements[id];
            e.grew = false;
            e.progress = false;
        }
        if both.is_empty() || trial.is_empty() {
            return;
        }
        let observed: BTreeSet<_> =
            both.iter().chain(previous.rejected.intersection(&current.accepted)).copied().collect();
        let origins = |round| {
            self.signals
                .range((round, Origin::Reader(Digest([0; 32])))..)
                .take_while(move |((r, _), _)| *r == round)
                .map(|((_, origin), _)| origin)
        };
        let sites: BTreeMap<_, _> = origins(previous.verify_round)
            .chain(origins(current.verify_round))
            .map(|origin| (origin, subjects(origin, ladders, table)))
            .collect();
        for &id in trial {
            let e = &mut self.elements[id];
            if e.kind == "withdrawal" {
                continue;
            }
            let mut keys = e.keys.clone();
            let write = e.change.as_ref().and_then(|at| {
                let l = ladders.sites.get(at)?;
                keys.extend(&l.subjects);
                Some(Origin::Site(SiteId::new(ladders, at, l.chosen())))
            });
            let name = |key: &Digest| table.names.get(key).map(|(scope, d)| (scope, &d.name));
            let names: BTreeSet<_> = keys.iter().filter_map(name).collect();
            e.signals.helped.retain(|reader| !observed.contains(reader));
            // Charge a failed lookup to the introduction on its route,
            // comparing the lookup itself across images. Its projection
            // back to the repair is not an extra diagnostic.
            let mut routes = BTreeMap::<Origin, BTreeSet<Digest>>::new();
            if let Some(seen) = e.change.as_ref().and_then(|at| blame.routes.get(at)) {
                for (&reader, uses) in seen {
                    for at in uses {
                        let origin = Origin::of(&Source::Site(at.clone()), ladders);
                        routes.entry(origin).or_default().insert(reader);
                    }
                }
            }
            for (&origin, participants) in &sites {
                let own = &e.origin == origin
                    || e.requesters.contains_key(origin)
                    || write.as_ref() == Some(origin)
                    || !keys.is_disjoint(participants)
                    || participants.iter().filter_map(name).any(|n| names.contains(&n));
                let linked = routes.get(origin);
                if !own && linked.is_none() {
                    continue;
                }
                let counts = |round| self.signals.get(&(round, origin.clone())).map(|s| &s.counts);
                let before = counts(previous.verify_round);
                let after = counts(current.verify_round);
                for (rows, other, growth) in [(before, after, false), (after, before, true)] {
                    for (key, n) in rows.into_iter().flatten() {
                        let reader = key.0;
                        if observed.contains(&reader)
                            && (own || linked.is_some_and(|readers| readers.contains(&reader)))
                            && other.and_then(|o| o.get(key)).is_none_or(|m| n > m)
                        {
                            if growth {
                                e.grew = true;
                                e.harmed.insert(reader);
                            } else {
                                e.progress = true;
                                e.signals.helped.insert(reader);
                            }
                        }
                    }
                }
            }
            if e.grew {
                e.progress = false;
                e.signals.helped.retain(|r| !e.harmed.contains(r));
            }
        }
    }
}
