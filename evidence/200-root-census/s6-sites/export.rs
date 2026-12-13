use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_exec::store::{Access, Store};
use slip_model::hash::content_digest;
use slip_model::migrate::{
    BasisRoot, FACT_KIND_ORDINARY_LOOKUP, FactBlob, LookupHoldsFact, UnitRef,
};
use slip_model::{Digest, Phase, Shard};

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args.len(), 4, "usage: export STORE PROPAGATION.tsv SOURCE_ROOT SITE_OUT.tsv");
    let store = Store::open(Path::new(&args[0]), Access::Shared).expect("open store");
    let groups = fs::read_to_string(&args[1]).expect("read propagation replay");
    let mut cohorts = BTreeMap::<_, BTreeSet<_>>::new();
    for line in groups.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        if let ["alone", seed, unit] = fields.as_slice() {
            cohorts.entry(*seed).or_default().insert(Digest::from_hex(unit).expect("unit key"));
        }
    }
    let cohort = cohorts.values().next().expect("shared cohort");
    assert_eq!(cohorts.len(), 3);
    assert_eq!(cohort.len(), 1137);
    assert!(cohorts.values().all(|group| group == cohort));
    let root = args[2].trim_end_matches('/').to_owned() + "/";
    let recorded = fs::read(store.root().join("basis.5")).expect("read recorded basis");
    let basis = BasisRoot::from_bytes(&recorded).expect("decode recorded basis");
    assert_eq!(
        basis.root_digest().to_string(),
        "44ed1f88c2ffbafeed24a8d17f36343355974ba2142ac7322fcc4e2475872fe1"
    );
    let plan = Digest::from_hex("d15887cde2468208b400fed78f2596d378ec5fd14be597ca68c8009e80c53582")
        .expect("recorded plan");
    let mut readers = BTreeMap::new();
    let mut inputs = BTreeMap::new();
    for observer in basis.observers {
        let bytes = store
            .read_shard(&plan, Phase::Map, 0, &observer)
            .expect("open survey shard")
            .expect("survey shard present");
        let shard = Shard::from_bytes(&bytes).expect("decode survey shard");
        let paths: BTreeMap<_, _> = shard
            .inputs
            .expect("input identities")
            .into_iter()
            .filter(|input| input.path.starts_with(root.as_bytes()))
            .map(|input| (input.path, input.content))
            .collect();
        inputs.insert(observer, paths);
        for id in shard.facts.expect("survey facts section").blobs {
            readers.entry(id).or_insert(observer);
        }
    }

    let mut sites = BTreeMap::new();
    let mut pairs = BTreeSet::new();
    let mut outside = 0;
    for (id, observer) in readers {
        let bytes = store.read_blob(&id).expect("read fact blob").expect("fact blob present");
        assert_eq!(content_digest(&bytes), id);
        let blob = FactBlob::from_bytes(&bytes).expect("decode fact blob");
        for part in blob.rows.iter().filter(|part| part.kind == FACT_KIND_ORDINARY_LOOKUP) {
            let rows = LookupHoldsFact::from_ordinary_lookup_bytes(&part.payload)
                .expect("decode kind-35 rows");
            for row in rows.rows {
                let (Some(UnitRef::Keyed(holder)), UnitRef::Keyed(found)) =
                    (row.holder, row.routes[0].found)
                else {
                    continue;
                };
                if holder == found || !cohort.contains(&holder) || !cohort.contains(&found) {
                    continue;
                }
                pairs.insert((holder.min(found), holder.max(found)));
                let Some(file) = blob.file.strip_prefix(root.as_bytes()) else {
                    outside += 1;
                    continue;
                };
                let file = std::str::from_utf8(file).expect("relative source path");
                let input = inputs[&observer].get(&blob.file).copied();
                sites.entry((holder, found, file.to_owned(), row.site, input)).or_insert(observer);
            }
        }
    }
    assert_eq!(pairs.len(), 4263, "match the independently counted internal pairs");
    assert!(!sites.is_empty(), "no source paths matched SOURCE_ROOT");
    let mut output = String::from("holder\tcandidate\tfile\tbyte\tinput_digest\tobserver\n");
    for ((holder, found, file, site, input), observer) in &sites {
        let input = input.map_or_else(|| "-".to_owned(), |digest| digest.to_string());
        use std::fmt::Write;
        writeln!(&mut output, "{holder}\t{found}\t{file}\t{site}\t{input}\t{observer}").unwrap();
    }
    fs::write(&args[3], output).expect("write site ledger");
    eprintln!(
        "{} pairs, {} source rows, {outside} out-of-tree row occurrences",
        pairs.len(),
        sites.len()
    );
}
