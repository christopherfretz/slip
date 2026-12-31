//! What the uses of a macro want at one place of its text
//! (`spec/landed/migrate/WP-1055.md`).
//!
//! One place in a macro's body is read once by each expansion, in each unit, and two
//! readings can name two entities. That is no clash: the edit is one text, and the judge
//! compares what each reader finds in the image. It is one only where two readings want
//! different text.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::wire::{Decoder, Encoder, Error};
use slip_reduce::ladder::{Range, Site};
use slip_refactor::relocate::blocks::PlaceReading;

pub(crate) fn encode(readings: &BTreeSet<PlaceReading>) -> Vec<u8> {
    let mut rows = Encoder::new();
    rows.count(readings.len());
    for row in readings {
        rows.bytes(&row.path).uv(row.lo).uv(row.hi).digest(&row.unit).str(&row.name);
        rows.bool(row.text.is_some()).bytes(row.text.as_deref().unwrap_or_default());
        rows.bool(row.edits);
    }
    rows.into_bytes()
}

/// An entity that a place is read as, and the text that the reading wants there.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Wanted {
    pub unit: Digest,
    pub name: String,
    /// None for the text that is there.
    pub text: Option<Vec<u8>>,
    /// The text that is there is wrong for it.
    pub edits: bool,
}

/// What is wanted at one place, each with its readers.
pub(super) type Clash = BTreeMap<Wanted, BTreeSet<Digest>>;

/// What is wanted at each place, of all readers.
#[derive(Debug, Default)]
pub(super) struct Readings(BTreeMap<Site, Clash>);

impl Readings {
    /// The rows of one reader, as [`encode`] wrote them.
    pub fn add(&mut self, reader: Digest, raw: &[u8]) -> Result<(), Error> {
        let mut rows = Decoder::new(raw);
        for _ in 0..rows.count()? {
            let path = rows.bytes()?.to_vec();
            let at = Site::Range(Range { path, lo: rows.uv()?, hi: rows.uv()? });
            let (unit, name) = (rows.digest()?, rows.str()?.to_owned());
            let (written, text) = (rows.bool()?, rows.bytes()?.to_vec());
            let wanted = Wanted { unit, name, text: written.then_some(text), edits: rows.bool()? };
            self.0.entry(at).or_default().entry(wanted).or_default().insert(reader);
        }
        rows.finish()
    }

    /// The places where a reading wants an edit, and another one wants other text.
    pub fn clashes(self) -> BTreeMap<Site, Clash> {
        let clash = |wanted: &Clash| {
            let texts: BTreeSet<_> = wanted.keys().map(|w| &w.text).collect();
            texts.len() > 1 && wanted.keys().any(|w| w.edits)
        };
        self.0.into_iter().filter(|(_, wanted)| clash(wanted)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDIT: Option<&str> = Some("::acme");

    /// What one reader's rows, each `(unit, text, edits)`, are at one place.
    fn rows(all: &[(u8, Option<&str>, bool)]) -> Vec<u8> {
        let row = |&(unit, text, edits): &(u8, Option<&str>, bool)| PlaceReading {
            path: b"m.h".to_vec(),
            lo: 3,
            hi: 11,
            unit: Digest([unit; 32]),
            name: format!("legacy::f{unit}()"),
            text: text.map(|text| text.as_bytes().to_vec()),
            edits,
        };
        encode(&all.iter().map(row).collect())
    }

    /// The numbers of the units at the place, if it is a clash of `readers`.
    fn clash(readers: &[&[(u8, Option<&str>, bool)]]) -> Vec<(u8, usize)> {
        let mut all = Readings::default();
        for (id, reader) in (0..).zip(readers) {
            all.add(Digest([id; 32]), &rows(reader)).unwrap();
        }
        let clashes = all.clashes();
        let of = clashes.values().flatten();
        of.map(|(wanted, readers)| (wanted.unit.0[0], readers.len())).collect()
    }

    /// `spec/landed/migrate/WP-1055.md` §1 and §2: the texts are compared, not the
    /// entities, and over all readers.
    #[test]
    fn wp1055_only_different_texts_are_a_clash() {
        assert!(clash(&[&[(1, EDIT, true), (2, EDIT, true)]]).is_empty());
        // Another reader's name stays, and the edit is right for it too.
        assert!(clash(&[&[(1, EDIT, true)], &[(2, EDIT, false)]]).is_empty());
        // Nothing is edited, so each has its text.
        assert!(clash(&[&[(1, Some("::a"), false), (2, None, false)]]).is_empty());
        assert_eq!(clash(&[&[(1, EDIT, true), (2, None, false)]]), [(1, 1), (2, 1)]);
        let stays: &[_] = &[(2, Some("::legacy"), false)];
        assert_eq!(clash(&[&[(1, EDIT, true)], stays, stays]), [(1, 1), (2, 2)]);
        assert_eq!(clash(&[&[(1, EDIT, true)], &[(2, Some("::b"), true)]]), [(1, 1), (2, 1)]);
    }

    #[test]
    fn wp1055_rows_that_are_cut_are_an_error() {
        let raw = rows(&[(1, EDIT, true)]);
        for len in 0..raw.len() {
            assert!(Readings::default().add(Digest([0; 32]), &raw[..len]).is_err(), "{len}");
        }
    }
}
