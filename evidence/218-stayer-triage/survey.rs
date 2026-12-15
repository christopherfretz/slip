// Read original Map.0 facts before sanitizing paths so TU-local digests still join.
use slip_model::Shard;
use slip_model::migrate::{
    FACT_KIND_ORDINARY_LOOKUP, FACT_KIND_OWNERSHIP, FactBlob, LookupHoldsFact, OwnershipFact,
    UnitRef, local_unit_key,
};
use std::{collections::BTreeSet, fs, path::PathBuf};

fn main() {
    let mut args = std::env::args_os().skip(1);
    let store = PathBuf::from(args.next().unwrap());
    let plan = args.next().unwrap();
    let mut blobs = BTreeSet::new();
    let mut rows = BTreeSet::new();
    let mut count = 0;
    for entry in fs::read_dir(store.join("shards").join(plan).join("map.0")).unwrap() {
        let path = entry.unwrap().path();
        if !path.extension().is_some_and(|e| e == "shard") {
            continue;
        }
        let shard = Shard::from_bytes(&fs::read(path).unwrap()).unwrap();
        blobs.extend(shard.facts.unwrap().blobs);
        count += 1;
    }
    eprintln!("{count} shards, {} distinct blobs", blobs.len());
    assert!(count > 0);
    for id in blobs {
        let bytes = fs::read(store.join("blobs").join(id.to_string())).unwrap();
        assert_eq!(slip_model::hash::content_digest(&bytes), id);
        let b = FactBlob::from_bytes(&bytes).unwrap();
        let path = std::str::from_utf8(&b.file).unwrap();
        let Some((_, file)) = path.split_once("/corpus/llvm/").or_else(|| {
            path.split_once("/llvm/")
                .filter(|(_, f)| f.starts_with("src/") || f.starts_with("build/"))
        }) else {
            continue;
        };
        if let Some(data) = b.row(FACT_KIND_OWNERSHIP) {
            let fact = OwnershipFact::from_bytes(data).unwrap();
            for (local, items) in [(false, fact.entities), (true, fact.local)] {
                for e in items {
                    let key = if local { local_unit_key(&e.key, &b.file) } else { e.key };
                    rows.insert(format!("owner\t{key}\t{file}\t{}\t{}", !e.dependency, e.is_unit));
                }
            }
        }
        if let Some(data) = b.row(FACT_KIND_ORDINARY_LOOKUP) {
            for row in LookupHoldsFact::from_ordinary_lookup_bytes(data).unwrap().rows {
                if let (Some(UnitRef::Keyed(a)), UnitRef::Keyed(z)) =
                    (row.holder, row.routes[0].found)
                {
                    rows.insert(format!("edge\t{a}\t{z}\t{file}\t{}", row.site));
                }
            }
        }
    }
    assert!(!rows.is_empty());
    for row in rows {
        println!("{row}")
    }
}
