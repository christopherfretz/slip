//! WP-590. A text of the plan that several readers read. What is right for one
//! of them can be wrong for another: a `using namespace legacy;` in a header
//! nominates the part that stays in one file, and in the other the part that
//! moves. No text at that place serves both, so the units it serves stay.
//!
//! All of this is read from what the plan recorded: its sites with their
//! subjects, and the survey's facts of each directive and of each reading.
use super::{
    BTreeSet, Digest, Measured, Physical, Projection, Shard, Site, Value, blame, protocol,
};
use crate::migrate_run::UnitTrack;
use crate::migrate_run::judge::Basis;
use slip_model::migrate::{FACT_KIND_READING, FactBlob, ReadingFact};
use slip_reduce::Shards as _;
use slip_reduce::ladder::Range;
use slip_refactor::relocate::requalify::PAIR_ORDER;

/// A text at which a reader is rejected, and what stays for it.
pub(super) struct Text {
    at: Range,
    /// Another reader of it.
    pub other: Digest,
    pub units: BTreeSet<Digest>,
}

impl Text {
    pub fn place(&self) -> Value {
        blame::location(&Site::Range(self.at.clone()))
    }
}

pub(super) struct Texts<'a> {
    pub p: &'a Projection,
    pub m: &'a Measured,
    pub movers: &'a BTreeSet<Digest>,
    pub table: &'a Physical,
    pub basis: &'a Basis<'a>,
    pub rejected: &'a protocol::Readers,
}

impl Texts<'_> {
    /// The texts at which the errors and findings of a reader lie. Its own
    /// file is not one of them.
    pub fn of_rows(&self, track: &UnitTrack) -> Vec<Text> {
        let places = self.m.places.get(&track.observer).into_iter().flatten();
        let places = places.filter(|(path, _)| *path != track.main_path);
        let texts: BTreeSet<_> =
            places.filter_map(|(path, offset)| self.text(path, *offset)).collect();
        texts.into_iter().filter_map(|at| self.shared(at, track)).collect()
    }

    /// The using-directive at an offset, or else the smallest site of the
    /// plan there. On any other text the plan had no choice.
    fn text(&self, path: &[u8], offset: u64) -> Option<Range> {
        let rows = self.table.directives.get(path);
        // The second directive of a pair is written where the first one ends.
        let row = rows.and_then(|rows| rows.range(..=(offset, u64::MAX)).next_back());
        let directive = row.map(|(&at, _)| at).filter(|&(_, hi)| offset <= hi);
        let found = directive.or_else(|| {
            let sites = self.p.ladders.sites.keys().filter_map(|at| match at {
                Site::Range(r) if r.path == path => Some((r.lo, r.hi)),
                _ => None,
            });
            sites.filter(|&(lo, hi)| (lo..hi).contains(&offset)).min_by_key(|(lo, hi)| hi - lo)
        });
        found.map(|(lo, hi)| Range { path: path.to_vec(), lo, hi })
    }

    fn shared(&self, at: Range, track: &UnitTrack) -> Option<Text> {
        let units = self.served(&at);
        if units.is_empty() {
            return None;
        }
        let other = self.other_reader(&at, track.observer)?;
        Some(Text { at, other, units })
    }

    /// The movers that a text was written or kept for. A directive's target
    /// may have no subject: then those that a reader found through it, and if
    /// none is left, those of the nominee's other units that are recorded.
    fn served(&self, at: &Range) -> BTreeSet<Digest> {
        let within = |site: &Site| match site {
            Site::Range(r) => r.path == at.path && at.lo <= r.lo && r.hi <= at.hi,
            Site::Insert(i) => i.path == at.path && i.at == at.hi && (i.side, i.rank) == PAIR_ORDER,
        };
        let sites = self.p.ladders.sites.iter().filter(|(site, _)| within(site));
        let named: BTreeSet<_> = sites.flat_map(|(_, l)| &l.subjects).copied().collect();
        let directive = self.p.survey.served.get(&(at.path.clone(), at.lo));
        let recorded = directive.into_iter().flat_map(|d| [&d.reached, &d.others]);
        let mut found = [&named].into_iter().chain(recorded);
        let moved = found.by_ref().map(|units| self.p.survey.moved(units, self.movers));
        moved.into_iter().find(|units| !units.is_empty()).unwrap_or_default()
    }

    /// Another reader of a text, one that is not rejected if there is one. A
    /// reader whose `#if` skips the text does not read it.
    fn other_reader(&self, at: &Range, id: Digest) -> Option<Digest> {
        let readings = self.readings(at);
        [false, true].into_iter().find_map(|rejected| {
            let mut tracks = self.basis.tracks.iter().enumerate().filter(|(_, t)| {
                t.observer != id && self.rejected.contains(&t.observer.0) == rejected
            });
            tracks.find(|(i, t)| self.reads(*i, t, at, &readings)).map(|(_, t)| t.observer)
        })
    }

    /// The recorded readings of the file that contain the text.
    fn readings(&self, at: &Range) -> BTreeSet<Digest> {
        let contains = |id: &Digest| {
            let bytes = self.basis.store.read_blob(id).ok().flatten()?;
            let blob = FactBlob::from_bytes(&bytes).ok()?;
            let fact = ReadingFact::from_bytes(blob.row(FACT_KIND_READING)?).ok()?;
            Some(fact.instances.iter().any(|reading| reading.lexes(at.lo, at.hi)))
        };
        let blobs = self.p.survey.blobs.get(&at.path).into_iter().flatten();
        blobs.copied().filter(|id| contains(id) == Some(true)).collect()
    }

    /// Whether the reader at this place in `tracks` has one of `readings`.
    fn reads(&self, i: usize, t: &UnitTrack, at: &Range, readings: &BTreeSet<Digest>) -> bool {
        if !t.inputs.contains(&at.path) {
            return false;
        }
        let survey = self.basis.refold.and_then(|(_, surveys)| surveys.open(i).ok().flatten());
        let facts = survey.and_then(|bytes| Shard::from_bytes(&bytes).ok()?.facts);
        facts.is_some_and(|facts| facts.blobs.iter().any(|id| readings.contains(id)))
    }
}
