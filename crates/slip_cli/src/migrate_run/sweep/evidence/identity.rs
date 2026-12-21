//! A proposal is its physical effect, independent of the diagnostic which
//! requested it or the rank assigned to its insertion by a particular map.
use super::*;
use crate::migrate_run::UnitTrack;

#[derive(Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Identity {
    Pin(BTreeSet<Digest>),
    Write(&'static str, BTreeSet<(SiteId, ledger::WriteId)>),
}

impl Identity {
    pub(super) fn new(
        kind: &'static str,
        keys: &BTreeSet<Digest>,
        ladders: &Ladders,
        slots: impl IntoIterator<Item = Site>,
    ) -> Option<Self> {
        if kind == "no_subject" {
            return None;
        }
        let mut writes = BTreeSet::new();
        for at in slots {
            let rung = ladders.sites[&at].chosen();
            let site = SiteId::new(ladders, &at, rung);
            let write = match (&site, rung) {
                // The insertion already includes the rank-free text id.
                (SiteId::Insert { text, .. }, Rung::Write { .. }) => ledger::WriteId::Write(*text),
                _ => ledger::WriteId::from(rung),
            };
            writes.insert((site, write));
        }
        if !writes.is_empty() {
            Some(Self::Write(kind, writes))
        } else if !keys.is_empty() && kind != "wrap" {
            Some(Self::Pin(keys.clone()))
        } else {
            None
        }
    }
}

// Each judged control shares one small input signature per reader with
// all proposals tried against it. Files absent from the overlay and files
// present with their original bytes have the same effect.
type Inputs = Arc<BTreeMap<Digest, Digest>>;

#[derive(Default)]
pub(super) struct Owners {
    pub(super) ids: BTreeMap<Identity, usize>,
    control: Inputs,
    against: BTreeMap<usize, Inputs>,
    retried: BTreeSet<usize>,
}

impl Owners {
    pub(super) fn register(&mut self, id: usize, key: Identity) {
        self.ids.insert(key, id);
        self.against.insert(id, self.control.clone());
    }

    pub(super) fn retry(&mut self, element: &Element) -> bool {
        let id = element.id;
        if element.is_pin()
            || !matches!(element.state, "refuted" | "withdrawn" | "reverted")
            || !element.harmed.iter().any(|reader| {
                let before = self.against[&id].get(reader);
                let now = self.control.get(reader);
                before.is_some() && now.is_some() && before != now
            })
            || !self.retried.insert(id)
        {
            return false;
        }
        self.against.insert(id, self.control.clone());
        true
    }
}

impl Audit {
    pub(in super::super) fn adoptable(&self, id: usize) -> bool {
        matches!(self.elements[id].state, "trial" | "accepted" | "covered")
    }

    pub(in super::super) fn control_inputs(&mut self, tracks: &[UnitTrack], files: &[OverlayFile]) {
        use slip_model::wire::Encoder;
        let changed: BTreeMap<_, _> = files
            .iter()
            .filter(|f| f.pre != f.post)
            .map(|f| (f.path.as_slice(), f.post.content))
            .collect();
        self.owners.control = Arc::new(
            tracks
                .iter()
                .map(|t| {
                    let mut e = Encoder::new();
                    for path in &t.inputs {
                        if let Some(content) = changed.get(path.as_slice()) {
                            e.bytes(path).digest(content);
                        }
                    }
                    (t.observer, slip_model::hash::content_digest(&e.into_bytes()))
                })
                .collect(),
        );
    }
}
