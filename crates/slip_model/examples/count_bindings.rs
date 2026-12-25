//! THROWAWAY (WP-799 count): the structured bindings outside of functions in
//! the front end's ownership rows of kept stores. `count_bindings <store>...`

use std::collections::{BTreeMap, BTreeSet};

use slip_model::keys::KeyKind;
use slip_model::migrate::{FACT_KIND_OWNERSHIP, FactBlob, OwnershipFact};

fn main() {
    for store in std::env::args().skip(1) {
        let (mut blobs, mut facts, mut unread) = (0u64, 0u64, 0u64);
        let mut files = BTreeSet::new();
        let mut kinds: BTreeMap<String, u64> = BTreeMap::new();
        let mut found = BTreeSet::new();
        for entry in std::fs::read_dir(format!("{store}/blobs")).expect("blobs").flatten() {
            blobs += 1;
            let Ok(bytes) = std::fs::read(entry.path()) else { continue };
            let Ok(blob) = FactBlob::from_bytes(&bytes) else { continue };
            facts += 1;
            for row in blob.rows.iter().filter(|r| r.kind == FACT_KIND_OWNERSHIP) {
                let Ok(fact) = OwnershipFact::from_bytes(&row.payload) else {
                    unread += 1;
                    continue;
                };
                files.insert(blob.file.clone());
                for e in fact.entities.iter().chain(&fact.local) {
                    *kinds.entry(format!("{:?}", e.kind)).or_default() += 1;
                    if e.kind == KeyKind::Decomposition {
                        let file = String::from_utf8_lossy(&blob.file).into_owned();
                        found.insert((file, e.name.clone()));
                    }
                }
            }
        }
        println!(
            "{store}\n  blobs {blobs}, fact blobs {facts}, unread {unread}, files {}, {kinds:?}\n  \
             structured bindings: {} {found:?}",
            files.len(),
            found.len()
        );
    }
}
