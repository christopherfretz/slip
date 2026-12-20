//! Keep the physical edges needed to withdraw writes without a second fold.
use super::{BarrierKind, BlockAcc, Digest, EntityInfo, MigrateRule};
use std::collections::{BTreeMap, BTreeSet};

type Links = BTreeMap<Digest, BTreeSet<Digest>>;

#[derive(Clone, Debug, Default)]
pub struct Physical {
    links: Links,
    /// Owned declarations grouped by the physical root whose name (or
    /// leading cut) moves them. A refused opening remains in this inventory.
    pub roots: BTreeMap<Vec<u8>, Vec<DeclarationRoot>>,
    /// Units with a file-scope qualified declaration outside any root.
    pub outside: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
    pub declarations: BTreeMap<Vec<u8>, BTreeSet<Digest>>,
    pub names: BTreeMap<Digest, String>,
}

#[derive(Clone, Debug)]
pub struct DeclarationRoot {
    pub open: u64,
    pub end: u64,
    /// Kiln's name ranges, or the empty interval of a leading macro cut.
    pub sites: BTreeSet<(u64, u64)>,
    pub units: BTreeSet<Digest>,
}

impl Physical {
    pub(super) fn record(
        rule: &MigrateRule,
        blocks: &BTreeMap<Vec<u8>, BTreeMap<u64, BlockAcc>>,
        entities: &BTreeMap<Digest, EntityInfo>,
        links: &Links,
    ) -> Self {
        let mut table = Self::default();
        for (&a, bs) in links {
            for &b in bs {
                table.tie(a, b);
            }
        }
        for (file, openings) in blocks {
            for b in openings.values() {
                if !b.views.iter().any(|(path, _)| path.starts_with(&rule.from)) {
                    continue;
                }
                for m in &b.members {
                    if b.barriers
                        .iter()
                        .any(|v| v.kind == BarrierKind::Include && v.lo == m.lo && v.hi == m.hi)
                    {
                        continue;
                    }
                    table.declarations.entry(file.clone()).or_default().insert(m.key);
                    if let Some(info) = entities.get(&m.key) {
                        table.names.entry(m.key).or_insert_with(|| info.name.clone());
                    }
                }
            }
        }
        table
    }

    /// Record the same-side constraint of a primary and its dependent.
    pub fn tie(&mut self, primary: Digest, dependent: Digest) {
        self.links.entry(primary).or_default().insert(dependent);
        self.links.entry(dependent).or_default().insert(primary);
    }

    /// Close a single judge repair without consulting any other site's ties.
    pub fn close(&self, roots: impl IntoIterator<Item = Digest>) -> BTreeSet<Digest> {
        let mut todo: Vec<_> = roots.into_iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(key) = todo.pop() {
            if seen.insert(key) {
                todo.extend(self.links.get(&key).into_iter().flatten().copied());
            }
        }
        seen
    }
}
