//! What the uses of a macro want at one place of its text
//! (`spec/landed/migrate/WP-1055.md`).
//!
//! One place in a macro's body is read once by each expansion, in each unit, and two
//! readings can name two entities. That is no clash: the edit is one text, and the judge
//! compares what each reader finds in the image. It is one only where two readings want
//! different text.
//!
//! An argument is read by each unit too, and one unit can declare or paste the name there,
//! which no other text can do. Such a place is a clash with each edit
//! (`spec/landed/migrate/WP-1089.md`).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::wire::{Decoder, Encoder, Error};
use slip_reduce::ladder::{Range, Site};
use slip_refactor::relocate::blocks::{Part, PlaceReading};

pub(crate) fn encode(readings: &BTreeSet<PlaceReading>) -> Vec<u8> {
    let mut rows = Encoder::new();
    rows.count(readings.len());
    for row in readings {
        rows.bytes(&row.path).uv(row.lo).uv(row.hi).digest(&row.unit).str(&row.name);
        rows.bool(row.text.is_some()).bytes(row.text.as_deref().unwrap_or_default());
        rows.bool(row.edits);
        rows.bool(row.part == Part::Holds).bool(row.part == Part::Edits);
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
    pub part: Part,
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
            let text = written.then_some(text);
            let edits = rows.bool()?;
            let part = match (rows.bool()?, rows.bool()?) {
                (true, _) => Part::Holds,
                (false, true) => Part::Edits,
                (false, false) => Part::Compared,
            };
            let wanted = Wanted { unit, name, text, edits, part };
            self.0.entry(at).or_default().entry(wanted).or_default().insert(reader);
        }
        rows.finish()
    }

    /// The places where a reading wants an edit, and another one wants other text or
    /// holds the place.
    pub fn clashes(mut self) -> BTreeMap<Site, Clash> {
        self.0.retain(|_, wanted| {
            let held = wanted.keys().any(|w| w.part == Part::Holds);
            if held && wanted.keys().any(|w| w.edits) {
                return true;
            }
            // Two edits of an argument that differ in their root alone are no clash.
            wanted.retain(|w, _| w.part == Part::Compared);
            let texts: BTreeSet<_> = wanted.keys().map(|w| &w.text).collect();
            texts.len() > 1 && wanted.keys().any(|w| w.edits)
        });
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDIT: Option<&str> = Some("::acme");

    /// What one reader's rows, each `(unit, text, edits)`, are at one place.
    fn rows(all: &[(u8, Option<&str>, bool)]) -> Vec<u8> {
        told(all, Part::Compared)
    }

    fn told(all: &[(u8, Option<&str>, bool)], part: Part) -> Vec<u8> {
        let row = |&(unit, text, edits): &(u8, Option<&str>, bool)| PlaceReading {
            path: b"m.h".to_vec(),
            lo: 3,
            hi: 11,
            unit: Digest([unit; 32]),
            name: format!("legacy::f{unit}()"),
            text: text.map(|text| text.as_bytes().to_vec()),
            edits,
            part,
        };
        encode(&all.iter().map(row).collect())
    }

    /// The numbers of the units at the place, if it is a clash of `readers`.
    fn clash(readers: &[&[(u8, Option<&str>, bool)]]) -> Vec<(u8, usize)> {
        let mut all = Readings::default();
        for (id, reader) in (0..).zip(readers) {
            all.add(Digest([id; 32]), &rows(reader)).unwrap();
        }
        units(all)
    }

    fn units(all: Readings) -> Vec<(u8, usize)> {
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

    /// `spec/landed/migrate/WP-1089.md` §2: a holder clashes with each edit, whoever tells
    /// it, and with nothing else. The edits of arguments are not compared.
    #[test]
    fn wp1089_a_holder_and_an_edit_are_a_clash() {
        let holds = told(&[(1, None, false)], Part::Holds);
        let edit = told(&[(2, EDIT, true)], Part::Edits);
        let other = told(&[(3, Some("acme"), true)], Part::Edits);
        let of = |readers: &[&Vec<u8>]| {
            let mut all = Readings::default();
            for (id, reader) in (0..).zip(readers) {
                all.add(Digest([id; 32]), reader).unwrap();
            }
            units(all)
        };
        assert_eq!(of(&[&holds, &edit]), [(1, 1), (2, 1)]);
        assert_eq!(of(&[&edit, &holds, &holds, &other]), [(1, 2), (2, 1), (3, 1)]);
        assert_eq!(of(&[&holds, &rows(&[(2, EDIT, true)])]), [(1, 1), (2, 1)]);
        assert!(of(&[&edit, &other]).is_empty());
        assert!(of(&[&holds, &holds]).is_empty());
        assert!(of(&[&holds, &rows(&[(2, EDIT, false)])]).is_empty());
        // Beside a clash of the readings that are compared, only these are its texts.
        let clash = rows(&[(4, EDIT, true), (5, None, false)]);
        assert_eq!(of(&[&clash, &other]), [(4, 1), (5, 1)]);
    }

    #[test]
    fn wp1055_rows_that_are_cut_are_an_error() {
        let raw = rows(&[(1, EDIT, true)]);
        for len in 0..raw.len() {
            assert!(Readings::default().add(Digest([0; 32]), &raw[..len]).is_err(), "{len}");
        }
    }
}
