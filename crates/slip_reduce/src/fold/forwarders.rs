use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::designator::Designator;
use slip_model::forwarders::{
    BridgeLimit, BridgePair, BridgeUse, FileForwarders, Forwarder, ForwarderHalf, ForwarderState,
    OrdinaryBridge,
};
use slip_model::migrate::{FileBasisPart, MigrateRule};

type Readers = BTreeSet<usize>;
type FileReaders = BTreeMap<Vec<u8>, Readers>;

#[derive(Default)]
pub(super) struct Bridges {
    by_pair: BTreeMap<BridgePair, Witnesses>,
    pub(super) ties: BTreeMap<BridgePair, BridgeLimit>,
}

#[derive(Default)]
struct Witnesses {
    sites: BTreeMap<BridgeUse, Readers>,
    target: Option<Designator>,
}

impl Bridges {
    pub(super) fn record(&mut self, file: &[u8], observation: OrdinaryBridge, readers: &Readers) {
        let OrdinaryBridge { pair, site, target } = observation;
        match target {
            Ok(target) => {
                let witness = self.by_pair.entry(pair).or_default();
                if witness.target.as_ref().is_some_and(|known| known != &target) {
                    self.ties.insert(pair, BridgeLimit::NotNamespaceFunction);
                } else {
                    witness.target = Some(target);
                    witness
                        .sites
                        .entry(BridgeUse { file: file.to_vec(), site, pair })
                        .or_default()
                        .extend(readers);
                }
            }
            Err(limit) => {
                self.ties.entry(pair).and_modify(|old| *old = (*old).min(limit)).or_insert(limit);
            }
        }
    }

    pub(super) fn keep(&self, pair: BridgePair, state: &ForwarderState) -> Option<BridgeLimit> {
        if let Ok(index) = state.reinstated.binary_search_by_key(&pair, |&(key, _)| key) {
            return Some(state.reinstated[index].1);
        }
        self.ties
            .get(&pair)
            .copied()
            .or_else(|| (!self.by_pair.contains_key(&pair)).then_some(BridgeLimit::LegacyFact))
    }

    pub(super) fn place(
        &self,
        stays: impl Fn(&Digest) -> bool,
        state: &ForwarderState,
        parts: &BTreeMap<Vec<u8>, FileBasisPart>,
        readers: &FileReaders,
        rule: &MigrateRule,
    ) -> (BTreeMap<Vec<u8>, FileForwarders>, BTreeMap<BridgePair, BridgeLimit>) {
        let runs = index_runs(parts);
        let mut groups = BTreeMap::<_, Planned>::new();
        let mut refused = BTreeMap::new();
        for (&pair, witness) in &self.by_pair {
            if self.keep(pair, state).is_some() || stays(&pair.holder) == stays(&pair.candidate) {
                continue;
            }
            let target = witness.target.as_ref().expect("recorded target");
            let scope: Vec<_> = target.scope.iter().map(|seg| seg.name.as_slice()).collect();
            if scope.len() < rule.from.len() || !scope.iter().zip(&rule.from).all(|(a, b)| *a == b)
            {
                refused.insert(pair, BridgeLimit::NoAnchor);
                continue;
            }
            let half = if stays(&pair.holder) { ForwarderHalf::Lead } else { ForwarderHalf::Trail };
            for (site, seen) in &witness.sites {
                let run = match half {
                    ForwarderHalf::Lead => lead_anchor(&runs, site),
                    ForwarderHalf::Trail => trail_anchor(&runs, site, seen, readers),
                };
                let Some(run) = run else {
                    refused.insert(pair, BridgeLimit::NoAnchor);
                    break;
                };
                let at = if half == ForwarderHalf::Lead { run.lo } else { run.hi };
                let group =
                    groups.entry((run.file, run.opening, at, half, target.clone())).or_default();
                group.uses.insert(site.clone());
                group.witnessed.extend(seen);
            }
        }

        let mut files = BTreeMap::<_, FileForwarders>::new();
        for ((file, opening, at, half, target), group) in groups {
            if half == ForwarderHalf::Lead
                && !readers.get(file).is_some_and(|all| all.is_subset(&group.witnessed))
            {
                for site in group.uses {
                    refused.entry(site.pair).or_insert(BridgeLimit::NotDeclaredBefore);
                }
                continue;
            }
            let uses = group.uses.into_iter().collect();
            files.entry(file.to_vec()).or_default().entries.push(Forwarder {
                opening,
                at,
                half,
                target,
                uses,
            });
        }
        (files, refused)
    }
}

#[derive(Default)]
struct Planned {
    uses: BTreeSet<BridgeUse>,
    witnessed: Readers,
}

#[derive(Clone, Copy)]
struct Run<'a> {
    file: &'a [u8],
    opening: u64,
    lo: u64,
    hi: u64,
}

type Runs<'a> = BTreeMap<Digest, Vec<Run<'a>>>;

fn index_runs(parts: &BTreeMap<Vec<u8>, FileBasisPart>) -> Runs<'_> {
    let mut runs = BTreeMap::<_, Vec<_>>::new();
    for (file, part) in parts {
        for block in &part.blocks {
            for run in &block.runs {
                let anchor = Run { file, opening: block.open_offset, lo: run.lo, hi: run.hi };
                for &key in &run.keys {
                    runs.entry(key).or_default().push(anchor);
                }
            }
        }
    }
    runs
}

fn lead_anchor<'p>(runs: &Runs<'p>, site: &BridgeUse) -> Option<Run<'p>> {
    let mut matches = runs
        .get(&site.pair.holder)?
        .iter()
        .filter(|r| r.file == site.file && r.lo <= site.site && site.site < r.hi);
    let first = *matches.next()?;
    matches.next().is_none().then_some(first)
}

fn trail_anchor<'p>(
    runs: &Runs<'p>,
    site: &BridgeUse,
    seen: &Readers,
    readers: &FileReaders,
) -> Option<Run<'p>> {
    runs.get(&site.pair.candidate)?
        .iter()
        .copied()
        .filter(|r| {
            if r.file == site.file {
                r.hi <= site.site
            } else {
                readers.get(r.file).is_some_and(|all| seen.is_subset(all))
            }
        })
        .min_by_key(|r| (r.file != site.file, r.file, r.hi, r.opening))
}

pub(super) fn readers(
    observer_blobs: &[Vec<u32>],
    owned_inputs: &[Vec<Vec<u8>>],
) -> (BTreeMap<u32, Readers>, FileReaders) {
    let mut by_blob = BTreeMap::<_, Readers>::new();
    let mut by_file = FileReaders::new();
    for (observer, ids) in observer_blobs.iter().enumerate() {
        for &id in ids {
            by_blob.entry(id).or_default().insert(observer);
        }
        for file in &owned_inputs[observer] {
            by_file.entry(file.clone()).or_default().insert(observer);
        }
    }
    (by_blob, by_file)
}
