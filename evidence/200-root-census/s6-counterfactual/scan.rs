use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_exec::store::{Access, Store};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::migrate::{BasisRoot, FACT_KIND_ORDINARY_LOOKUP, FactBlob};
use slip_model::transform::Transform;
use slip_model::{Digest, FileRef, Phase, Plan, Shard};

const PLAN: &str = "d15887cde2468208b400fed78f2596d378ec5fd14be597ca68c8009e80c53582";
const TRANSFORM: &str = "89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461";
const BASIS: &str = "44ed1f88c2ffbafeed24a8d17f36343355974ba2142ac7322fcc4e2475872fe1";

fn kind35<'a>(blobs: impl Iterator<Item = &'a FactBlob>) -> BTreeMap<Vec<u8>, Vec<Vec<u8>>> {
    let mut result = BTreeMap::<_, Vec<_>>::new();
    for blob in blobs {
        for row in blob.rows.iter().filter(|row| row.kind == FACT_KIND_ORDINARY_LOOKUP) {
            result.entry(blob.file.clone()).or_default().push(row.payload.clone());
        }
    }
    for rows in result.values_mut() {
        rows.sort_unstable();
        rows.dedup();
    }
    result
}

fn input_identities(inputs: &BTreeSet<FileRef>) -> Vec<(bool, &[u8], u64, Digest)> {
    const RESOURCE_DIR: &[u8] = b"/kiln/resource/";
    let mut identities: Vec<_> = inputs
        .iter()
        .map(|input| {
            let resource = input.path.windows(RESOURCE_DIR.len()).rposition(|w| w == RESOURCE_DIR);
            let path = resource
                .map_or(input.path.as_slice(), |index| &input.path[index + RESOURCE_DIR.len()..]);
            (resource.is_some(), path, input.size, input.content)
        })
        .collect();
    identities.sort_unstable();
    identities
}

fn main() {
    let path = std::env::args_os().nth(1).expect("usage: scan STORE");
    assert!(std::env::var_os("SLIP_S6_AUDIT").is_some(), "set SLIP_S6_AUDIT=1");
    let store = Store::open(Path::new(&path), Access::Shared).expect("open retained survey");
    let basis = BasisRoot::from_bytes(&fs::read(store.root().join("basis.5")).unwrap()).unwrap();
    assert_eq!(basis.root_digest().to_string(), BASIS);
    let plan_id = Digest::from_hex(PLAN).unwrap();
    let plan = Plan::from_bytes(&fs::read(store.plan_path(&plan_id)).unwrap()).unwrap();
    let transform = Transform::from_bytes(
        &fs::read(store.root().join("transforms").join(format!("{TRANSFORM}.trfm"))).unwrap(),
    )
    .unwrap();
    let mut done = 0;
    for observer in
        plan.observers.iter().filter(|obs| basis.observers.binary_search(&obs.id).is_ok())
    {
        let stored = Shard::from_bytes(
            &store.read_shard(&plan_id, Phase::Map, 0, &observer.id).unwrap().unwrap(),
        )
        .unwrap();
        let facts = stored.facts.expect("recorded survey facts");
        let original: Vec<_> = facts
            .blobs
            .into_iter()
            .map(|id| {
                let bytes = store.read_blob(&id).unwrap().unwrap();
                FactBlob::from_bytes(&bytes).unwrap()
            })
            .collect();
        let mut options = ParseOptions::default();
        options.lookups = true;
        options.written = true;
        options.pp_record = true;
        options.odr_uses = true;
        let (parsed, checked) = parse_observer_with(observer, Phase::Map, 0, options, |unit| {
            let path = |file| {
                if let Some(real) = unit.real_path(file) {
                    return real.to_vec();
                }
                let name = unit.sm().file_name(file);
                if name.starts_with('<') { name.as_bytes().to_vec() } else { Vec::new() }
            };
            let fresh = slip_refactor::relocate::extract_facts(
                unit,
                &basis.rule,
                &transform.ownership,
                &path,
            )
            .expect("extract ordinary facts from original observer");
            assert!(
                kind35(original.iter()) == kind35(fresh.blobs.values().map(|(blob, _)| blob)),
                "recorded kind-35 site rows differed for {}",
                observer.id
            );
        })
        .expect("reparse original observer");
        assert_eq!(parsed.outcome.errors, 0, "diagnostics for {}", observer.id);
        assert!(checked.is_some(), "observer skipped {}", observer.id);
        let old: BTreeSet<_> = stored.inputs.expect("recorded inputs").into_iter().collect();
        let new: BTreeSet<_> = parsed.inputs.expect("replay inputs").into_iter().collect();
        if input_identities(&old) != input_identities(&new) {
            for input in old.difference(&new) {
                eprintln!(
                    "recorded_only\t{}\t{}\t{}",
                    String::from_utf8_lossy(&input.path),
                    input.size,
                    input.content
                );
            }
            for input in new.difference(&old) {
                eprintln!(
                    "reparsed_only\t{}\t{}\t{}",
                    String::from_utf8_lossy(&input.path),
                    input.size,
                    input.content
                );
            }
            panic!("input identities differed for {}", observer.id);
        }
        done += 1;
        eprintln!("checked_observer\t{}", observer.id);
    }
    assert_eq!(done, basis.observers.len());
    assert_eq!(done, 151);
    eprintln!("scan_complete\t{BASIS}\t{done}");
}
