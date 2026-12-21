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

// Only a new proposal after a verdict spends this retry. Isolation and
// cost deferral are comparisons of an outstanding proposal.
pub(super) struct Memory {
    against: Inputs,
    pub(super) retried: bool,
}

#[derive(Default)]
pub(super) struct Owners {
    pub(super) ids: BTreeMap<Identity, usize>,
    control: Inputs,
    candidates: BTreeMap<SiteId, Vec<usize>>,
}

impl Owners {
    pub(super) fn memory(&self) -> Memory {
        Memory { against: self.control.clone(), retried: false }
    }

    pub(super) fn compare(&self, e: &mut Element) {
        e.memory.against = self.control.clone();
    }

    pub(super) fn eligible(&self, e: &Element) -> bool {
        !e.is_pin()
            && matches!(e.state, "refuted" | "withdrawn" | "reverted")
            && !e.memory.retried
            && e.harmed.iter().any(|reader| {
                matches!((e.memory.against.get(reader), self.control.get(reader)),
                    (Some(old), Some(now)) if old != now)
            })
    }
}

impl Audit {
    pub(in super::super) fn adoptable(&self, id: usize) -> bool {
        matches!(self.elements[id].state, "trial" | "accepted" | "covered")
    }

    // A direct singleton rejection can go straight to the next repair
    // without isolation. Its own insertion is not an input change on
    // the retained control. Pin decisions are settled separately.
    pub(in super::super) fn kept_writes(&self) -> bool {
        self.measured.iter().all(|&id| {
            let e = &self.elements[id];
            e.is_pin() || self.adoptable(id)
        })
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
        self.owners.candidates.clear();
        for e in &self.elements {
            if matches!(e.kind, "wrap" | "forwarder" | "old_spelling_alias")
                && self.owners.eligible(e)
            {
                for requester in e.requesters.keys() {
                    if let Origin::Site(site) = requester {
                        self.owners.candidates.entry(site.clone()).or_default().push(e.id);
                    }
                }
            }
        }
    }

    pub(in super::super) fn can_reopen(&self, at: &Site) -> bool {
        let Site::Range(range) = at else { return false };
        self.owners
            .candidates
            .get(&SiteId::Range(range.clone()))
            .is_some_and(|ids| ids.iter().any(|&id| self.owners.eligible(&self.elements[id])))
    }

    // Open only the previously tried kind at this requester. Regeneration
    // still has to prove its route and anchor, and propose_write checks
    // the actual content before spending the single retry.
    pub(in super::super) fn reopen(&self, at: &Site, trials: &mut Trials) -> bool {
        let Site::Range(range) = at else { return false };
        let mut alias = false;
        for &id in self.owners.candidates.get(&SiteId::Range(range.clone())).into_iter().flatten() {
            let e = &self.elements[id];
            if self.owners.eligible(e) {
                trials.reopen(at, e.kind);
                alias |= e.kind == "old_spelling_alias";
            }
        }
        alias
    }
}
