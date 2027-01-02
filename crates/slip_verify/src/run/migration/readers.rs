//! The readers of a candidate site. A header has the same readers at each of its
//! places, and most often they all say the same of a place. So the places share one
//! list of readers, and what is said is there once (WP-1050).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use slip_model::Digest;

use super::CandidateReading;

/// The reader lists that places were given, each once.
#[derive(Debug, Default)]
pub struct ReaderLists(BTreeSet<Arc<[Digest]>>);

/// Readers in ascending order, each once, with what each says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CandidateReaders {
    readers: Arc<[Digest]>,
    given: Given,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Given {
    /// Every reader says this.
    One(CandidateReading),
    /// What each says, in the order of the readers. Two of them differ, or there is none.
    Each(Box<[CandidateReading]>),
}

impl CandidateReaders {
    fn new(readers: Arc<[Digest]>, each: Vec<CandidateReading>) -> Self {
        let given = match each.first() {
            Some(&one) if each.iter().all(|reading| *reading == one) => Given::One(one),
            _ => Given::Each(each.into()),
        };
        Self { readers, given }
    }

    pub fn len(&self) -> usize {
        self.readers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.readers.is_empty()
    }

    pub fn iter(&self) -> Readings<'_> {
        Readings { of: self, at: 0 }
    }

    pub fn keys(&self) -> std::slice::Iter<'_, Digest> {
        self.readers.iter()
    }

    /// The readers, which places can share.
    pub fn shared(&self) -> Arc<[Digest]> {
        Arc::clone(&self.readers)
    }

    pub fn values(&self) -> impl Iterator<Item = &CandidateReading> {
        (0..self.len()).map(|at| self.reading(at))
    }

    pub fn contains_key(&self, reader: &Digest) -> bool {
        self.readers.binary_search(reader).is_ok()
    }

    fn reading(&self, at: usize) -> &CandidateReading {
        match &self.given {
            Given::One(reading) => reading,
            Given::Each(each) => &each[at],
        }
    }

    /// Adds readers that all say `reading`, also those that said something else.
    pub fn extend_with(
        &mut self,
        readers: impl IntoIterator<Item = Digest>,
        reading: CandidateReading,
    ) {
        let old = self.iter().map(|(&id, &reading)| (id, reading));
        *self = old.chain(readers.into_iter().map(|id| (id, reading))).collect();
    }

    /// Holds the list of readers together with the places that have the same one.
    pub fn share(&mut self, lists: &mut ReaderLists) {
        if let Some(list) = lists.0.get(&*self.readers) {
            self.readers = Arc::clone(list);
        } else {
            lists.0.insert(Arc::clone(&self.readers));
        }
    }

    /// Whether both hold one list, and not two equal ones.
    pub fn shares_list(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.readers, &other.readers)
    }

    /// Whether what the readers say is held once for all of them.
    pub fn is_uniform(&self) -> bool {
        matches!(self.given, Given::One(_))
    }
}

/// As a map does, a reader that comes twice says what it says last.
impl FromIterator<(Digest, CandidateReading)> for CandidateReaders {
    fn from_iter<I: IntoIterator<Item = (Digest, CandidateReading)>>(readers: I) -> Self {
        let readers: BTreeMap<_, _> = readers.into_iter().collect();
        let each = readers.values().copied().collect();
        Self::new(readers.into_keys().collect(), each)
    }
}

impl<'a> IntoIterator for &'a CandidateReaders {
    type Item = (&'a Digest, &'a CandidateReading);
    type IntoIter = Readings<'a>;

    fn into_iter(self) -> Readings<'a> {
        self.iter()
    }
}

/// The readers and what they say, in the order of the readers.
#[derive(Debug)]
pub struct Readings<'a> {
    of: &'a CandidateReaders,
    at: usize,
}

impl<'a> Iterator for Readings<'a> {
    type Item = (&'a Digest, &'a CandidateReading);

    fn next(&mut self) -> Option<Self::Item> {
        let reader = self.of.readers.get(self.at)?;
        self.at += 1;
        Some((reader, self.of.reading(self.at - 1)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::SiteAnswer;
    use super::*;

    fn readings() -> [CandidateReading; 3] {
        [
            CandidateReading::Slot(3),
            CandidateReading::Slot(4),
            CandidateReading::Answer(SiteAnswer::Unobserved),
        ]
    }

    /// Every map of four readers to three readings or none, against the map itself.
    #[test]
    fn wp1050_the_compact_form_reads_as_the_map_it_was_made_of() {
        for n in 0..4_usize.pow(4) {
            let map: BTreeMap<Digest, CandidateReading> = (0..4_u8)
                .filter_map(|id| {
                    let reading = n / 4_usize.pow(u32::from(id)) % 4;
                    Some((Digest([id; 32]), *readings().get(reading)?))
                })
                .collect();
            let compact: CandidateReaders = map.iter().rev().map(|(&id, &r)| (id, r)).collect();
            assert!(map.iter().eq(&compact));
            assert!(map.keys().eq(compact.keys()) && map.values().eq(compact.values()));
            assert_eq!((map.len(), map.is_empty()), (compact.len(), compact.is_empty()));
            for id in 0..5 {
                let id = Digest([id; 32]);
                assert_eq!(map.contains_key(&id), compact.contains_key(&id));
            }
            let same = map.values().all(|r| Some(r) == map.values().next());
            assert_eq!(compact.is_uniform(), same && !map.is_empty());
            let (mut more, mut wide) = (map.clone(), compact.clone());
            let added = [Digest([1; 32]), Digest([9; 32])];
            more.extend(added.map(|id| (id, CandidateReading::BaseInputs)));
            wide.extend_with(added, CandidateReading::BaseInputs);
            assert!(more.iter().eq(&wide));
        }
    }

    #[test]
    fn wp1050_equal_reader_lists_are_held_once() {
        let of = |ids: &[u8], slot| {
            let reading = CandidateReading::Slot(slot);
            ids.iter().map(|&id| (Digest([id; 32]), reading)).collect::<CandidateReaders>()
        };
        let mut lists = ReaderLists::default();
        let mut places = [of(&[1, 2], 0), of(&[1, 2], 1), of(&[1], 2)];
        for place in &mut places {
            place.share(&mut lists);
        }
        assert!(places[0].shares_list(&places[1]) && !places[0].shares_list(&places[2]));
        assert_eq!(places, [of(&[1, 2], 0), of(&[1, 2], 1), of(&[1], 2)]);
    }
}
