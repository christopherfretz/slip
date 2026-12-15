use std::collections::{BTreeMap, BTreeSet};

use slip_model::designator::Designator;
use slip_model::forwarders::{
    BridgeLimit, BridgePair, BridgeUse, FileForwarders, Forwarder, ForwarderHalf, ForwarderState,
    Introduction, IntroductionsFact, LookupForwardersFact, NameLimit, OrdinaryBridge,
};
use slip_model::migrate::{BlockDisposition, FileBasisPart, HoldRow, MigrateRule};
use slip_model::{Counter, Digest};

#[derive(Default)]
pub(super) struct Bridges {
    by_pair: BTreeMap<BridgePair, Witnesses>,
    introductions: BTreeMap<Digest, BTreeSet<(Vec<u8>, Introduction)>>,
    name_limits: BTreeMap<Designator, BridgeLimit>,
    hold_sites: BTreeMap<(Vec<u8>, BridgePair), BTreeSet<BridgeUse>>,
    poi: BTreeMap<BridgeUse, BTreeSet<(Vec<u8>, u64)>>,
    unproved_holds: BTreeSet<(Vec<u8>, BridgePair)>,
    pub(super) ties: BTreeMap<BridgePair, BridgeLimit>,
}

#[derive(Default)]
struct Witnesses {
    sites: BTreeSet<BridgeUse>,
    target: Option<Designator>,
}

impl Bridges {
    pub(super) fn record_introductions(&mut self, file: &[u8], facts: IntroductionsFact) {
        for introduction in facts.members {
            self.introductions
                .entry(introduction.key)
                .or_default()
                .insert((file.to_vec(), introduction));
        }
        for (name, limit) in facts.limits {
            let limit = match limit {
                NameLimit::NotFunction => BridgeLimit::NotFunction,
                NameLimit::DestinationResident => BridgeLimit::DestinationResident,
            };
            self.name_limits
                .entry(name)
                .and_modify(|old| *old = (*old).min(limit))
                .or_insert(limit);
        }
    }

    pub(super) fn record(&mut self, file: &[u8], observation: OrdinaryBridge) {
        let OrdinaryBridge { pair, site, target } = observation;
        match target {
            Ok(target) => {
                let witness = self.by_pair.entry(pair).or_default();
                if witness.target.as_ref().is_some_and(|known| known != &target) {
                    self.ties.insert(pair, BridgeLimit::NotNamespaceFunction);
                } else {
                    witness.target = Some(target);
                    witness.sites.insert(BridgeUse { file: file.to_vec(), site, pair });
                }
            }
            Err(limit) => {
                self.ties.entry(pair).and_modify(|old| *old = (*old).min(limit)).or_insert(limit);
            }
        }
    }

    pub(super) fn record_hold_bridges(
        &mut self,
        file: &[u8],
        holds: &[HoldRow],
        fact: LookupForwardersFact,
    ) -> Result<(), &'static str> {
        let routes: BTreeSet<_> =
            holds.iter().flat_map(slip_model::forwarders::hold_bridge_pairs).collect();
        let typed: BTreeSet<_> = fact.0.iter().map(|mark| mark.pair).collect();
        if !typed.is_subset(&routes) {
            return Err("forwarder does not match an observer's lookup hold");
        }
        self.unproved_holds.extend(routes.difference(&typed).map(|&pair| (file.to_vec(), pair)));
        for mark in fact.0 {
            let witness = self.by_pair.entry(mark.pair).or_default();
            if witness.target.as_ref().is_some_and(|target| *target != mark.target) {
                self.ties.insert(mark.pair, BridgeLimit::NotNamespaceFunction);
            } else {
                witness.target = Some(mark.target);
            }
            let site = BridgeUse { file: file.to_vec(), site: mark.site, pair: mark.pair };
            self.hold_sites.entry((file.to_vec(), mark.pair)).or_default().insert(site.clone());
            self.poi.entry(site).or_default().extend(mark.poi);
        }
        Ok(())
    }

    pub(super) fn hold_bridge(
        &self,
        file: &[u8],
        row: &HoldRow,
        stays: &dyn Fn(&Digest) -> bool,
        state: &ForwarderState,
    ) -> Option<&BTreeSet<BridgeUse>> {
        slip_model::forwarders::hold_bridge_pairs(row)
            .filter(|pair| {
                stays(&pair.holder) != stays(&pair.candidate) && self.keep(*pair, state).is_none()
            })
            .filter_map(|pair| {
                let key = (file.to_vec(), pair);
                (!self.unproved_holds.contains(&key)).then(|| self.hold_sites.get(&key)).flatten()
            })
            .min()
    }

    pub(super) fn keep(&self, pair: BridgePair, state: &ForwarderState) -> Option<BridgeLimit> {
        if let Ok(index) = state.reinstated.binary_search_by_key(&pair, |&(key, _)| key) {
            return Some(state.reinstated[index].1);
        }
        if let Some(&limit) = self.ties.get(&pair) {
            return Some(limit);
        }
        let Some(target) = self.by_pair.get(&pair).and_then(|witness| witness.target.as_ref())
        else {
            return Some(BridgeLimit::LegacyFact);
        };
        self.name_limits.get(target).copied().or_else(|| {
            (!self.introductions.contains_key(&pair.candidate))
                .then_some(BridgeLimit::NoIntroduction)
        })
    }

    pub(super) fn counters(&self, state: &ForwarderState) -> Vec<Counter> {
        let mut limits = BTreeMap::new();
        for &pair in self.by_pair.keys() {
            if let Some(limit) = self.keep(pair, state)
                && matches!(
                    limit,
                    BridgeLimit::NoIntroduction
                        | BridgeLimit::NoSeam
                        | BridgeLimit::DestinationResident
                        | BridgeLimit::NotFunction
                        | BridgeLimit::InlineNamespace
                )
            {
                *limits.entry(limit).or_insert(0) += 1;
            }
        }
        std::iter::once(Counter {
            name: "forwarders.requested_pairs".into(),
            value: self.by_pair.len() as u64,
        })
        .chain(limits.into_iter().map(|(limit, value)| Counter {
            name: format!("forwarders.fold_limit.{}", limit.name()),
            value,
        }))
        .collect()
    }

    pub(super) fn place(
        &self,
        stays: impl Fn(&Digest) -> bool,
        state: &ForwarderState,
        parts: &BTreeMap<Vec<u8>, FileBasisPart>,
        rule: &MigrateRule,
        hold_demands: &BTreeSet<BridgeUse>,
    ) -> (BTreeMap<Vec<u8>, FileForwarders>, BTreeMap<BridgePair, BridgeLimit>, u64) {
        let mut groups = BTreeMap::<_, BTreeSet<_>>::new();
        let mut refused = BTreeMap::new();
        let mut early_points = BTreeSet::new();
        let mut holds_by_pair = BTreeMap::<_, Vec<_>>::new();
        for site in hold_demands {
            holds_by_pair.entry(site.pair).or_default().push(site);
        }
        for (&pair, witness) in &self.by_pair {
            let candidate_stays = stays(&pair.candidate);
            if self.keep(pair, state).is_some() || stays(&pair.holder) == candidate_stays {
                continue;
            }
            let hold_sites = holds_by_pair.get(&pair).map_or(&[][..], Vec::as_slice);
            if witness.sites.is_empty() && hold_sites.is_empty() {
                continue;
            }
            let target = witness.target.as_ref().expect("recorded target");
            if target.scope.len() < rule.from.len()
                || !target.scope.iter().zip(&rule.from).all(|(a, b)| a.name == *b)
            {
                refused.insert(pair, BridgeLimit::NoSeam);
                continue;
            }
            let Some(anchors) = self.introductions[&pair.candidate]
                .iter()
                .map(|(file, introduction)| {
                    anchor(parts.get(file)?, *introduction, candidate_stays)
                        .map(|(opening, at, half)| (file, opening, at, half, introduction.hi))
                })
                .collect::<Option<BTreeSet<_>>>()
            else {
                refused.insert(pair, BridgeLimit::NoSeam);
                continue;
            };
            for &(file, opening, at, half, introduction_end) in &anchors {
                for site in hold_sites {
                    for (poi_file, poi) in &self.poi[*site] {
                        if poi_file == file
                            && introduction_end <= *poi
                            && *poi < at
                            && !anchors
                                .iter()
                                .any(|(other, _, earlier, _, _)| *other == file && earlier <= poi)
                        {
                            early_points.insert(((*site).clone(), poi_file.clone(), *poi));
                        }
                    }
                }
                groups
                    .entry((file, opening, at, half, target.clone()))
                    .or_default()
                    .extend(witness.sites.iter().chain(hold_sites.iter().copied()).cloned());
            }
        }
        let mut files = BTreeMap::<_, FileForwarders>::new();
        for ((file, opening, at, half, target), uses) in groups {
            files.entry(file.clone()).or_default().entries.push(Forwarder {
                opening,
                at,
                half,
                target,
                uses: uses.into_iter().collect(),
            });
        }
        (files, refused, early_points.len() as u64)
    }
}

/// Finds a seam after the first introduction in its own file. A W1 run
/// represents retained text; text outside these runs in a renamed root
/// moves. A seam can carry a forwarder to an enclosing namespace.
fn anchor(
    part: &FileBasisPart,
    introduction: Introduction,
    candidate_stays: bool,
) -> Option<(u64, u64, ForwarderHalf)> {
    let opening = part.blocks.iter().find(|block| block.open_offset == introduction.opening)?;
    if part.blocks.iter().any(|block| {
        block.open_offset <= introduction.opening
            && opening.close_offset <= block.close_offset
            && !block.refusals.is_empty()
    }) || introduction.lo < opening.body_lo
        || introduction.hi > opening.body_hi
    {
        return None;
    }
    let covering = part
        .blocks
        .iter()
        .flat_map(|block| block.runs.iter().map(move |run| (block.open_offset, run)))
        .filter(|(_, run)| run.lo <= introduction.lo && introduction.hi <= run.hi)
        .min_by_key(|(offset, run)| (run.hi, *offset));

    if candidate_stays {
        if let Some((offset, run)) = covering {
            return Some((offset, run.hi, ForwarderHalf::NextNew));
        }
        return (opening.disposition == BlockDisposition::AllStayers).then_some((
            opening.open_offset,
            opening.body_hi,
            ForwarderHalf::EndNew,
        ));
    }

    if covering.is_some() || opening.disposition == BlockDisposition::AllStayers {
        return None;
    }
    let next = part
        .blocks
        .iter()
        .flat_map(|block| block.runs.iter().map(move |run| (block.open_offset, run)))
        .filter(|(_, run)| introduction.hi <= run.lo && run.lo < opening.body_hi)
        .min_by_key(|(offset, run)| (run.lo, *offset));
    Some(
        next.map_or(
            (opening.open_offset, opening.body_hi, ForwarderHalf::EndOld),
            |(offset, run)| (offset, run.lo, ForwarderHalf::NextOld),
        ),
    )
}
