//! WP-1120 (`spec/landed/migrate/WP-1120.md`): which readers declare which units, as the
//! facts record it. A reader (one observer) has one blob for each file, and the blob's
//! ownership row has the units under `--from` that the reader declares in that file.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::{OwnershipFact, local_unit_key};

/// The readers of each blob, and the blobs that declare each unit. Blobs and readers are
/// numbered within one fold. Kept only where the fold proposes and the destination has an
/// entity already; empty otherwise.
#[derive(Clone, Debug, Default)]
pub struct Readers {
    /// By blob.
    readers: Vec<Vec<u32>>,
    /// The blobs with an ownership entry of a unit (`local_unit_key` for one of a file).
    declaring: BTreeMap<Digest, Vec<u32>>,
}

impl Readers {
    /// Notes what `blob`, of `file`, declares.
    pub(crate) fn declares(&mut self, blob: u32, file: &[u8], fact: &OwnershipFact) {
        let wide = fact.entities.iter().map(|e| e.key);
        for key in wide.chain(fact.local.iter().map(|e| local_unit_key(&e.key, file))) {
            self.declaring.entry(key).or_default().push(blob);
        }
    }

    /// Notes the blobs of each reader.
    pub(crate) fn read(&mut self, blobs_of: &[Vec<u32>]) {
        for (reader, blobs) in (0u32..).zip(blobs_of) {
            for &blob in blobs {
                let at = blob as usize;
                if self.readers.len() <= at {
                    self.readers.resize_with(at + 1, Vec::new);
                }
                self.readers[at].push(reader);
            }
        }
    }

    /// The readers that have one of `blobs`; `None` where one of them has no known reader.
    pub(crate) fn of_blobs(&self, blobs: impl IntoIterator<Item = u32>) -> Option<BTreeSet<u32>> {
        let mut out = BTreeSet::new();
        for blob in blobs {
            let of = self.readers.get(blob as usize).filter(|of| !of.is_empty())?;
            out.extend(of);
        }
        Some(out)
    }

    /// The readers that declare one of `units`; `None` where no fact here declares one of them.
    pub(crate) fn declaring<'a>(
        &self,
        units: impl IntoIterator<Item = &'a Digest>,
    ) -> Option<BTreeSet<u32>> {
        let mut blobs = BTreeSet::new();
        for unit in units {
            blobs.extend(self.declaring.get(unit)?);
        }
        self.of_blobs(blobs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the facts do not say is no answer, and not the answer "nobody".
    #[test]
    fn wp1120_readers_are_unknown_where_a_fact_is_missing() {
        let unit = |n| Digest([n; 32]);
        let declaring = BTreeMap::from([(unit(1), vec![0]), (unit(2), vec![1, 2, 4])]);
        let mut readers = Readers { declaring, ..Readers::default() };
        readers.read(&[vec![0, 2], vec![1, 2], vec![1]]);

        assert_eq!(readers.of_blobs([0]), Some(BTreeSet::from([0])));
        assert_eq!(readers.of_blobs([0, 1]), Some(BTreeSet::from([0, 1, 2])));
        assert_eq!(readers.of_blobs([]), Some(BTreeSet::new()));
        // Blob 3 has no reader, and neither has blob 4.
        assert_eq!(readers.of_blobs([0, 3]), None);

        assert_eq!(readers.declaring([&unit(1)]), Some(BTreeSet::from([0])));
        assert_eq!(readers.declaring([&unit(1), &unit(2)]), None);
        readers.read(&[vec![], vec![], vec![], vec![4]]);
        assert_eq!(readers.declaring([&unit(1), &unit(2)]), Some(BTreeSet::from([0, 1, 2, 3])));
        // No fact declares the third.
        assert_eq!(readers.declaring([&unit(1), &unit(3)]), None);
        assert_eq!(Readers::default().of_blobs([0]), None);
    }
}
