//! Tests for the map shard section `c_homes` (id 53, WP-622,
//! `spec/model.md` §8).

use std::collections::HashMap;

use slip_model::c_homes::{CEntity, CHome, PlacedEntity, PlacedHome, section};
use slip_model::container::{TRAILER_LEN, Writer};
use slip_model::digests::GroupClass;
use slip_model::formats::{content_id, dump, undump};
use slip_model::json;
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Digest, Outcome, Phase, Shard, Status};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn shard_with(phase: Phase, status: Status, c_homes: Option<Vec<CEntity>>) -> Shard {
    Shard {
        observer: d(0x33),
        phase,
        round: 1,
        outcome: if status == Status::Ok {
            Outcome { status, errors: 0, warnings: 0, message: String::new() }
        } else {
            Outcome { status, errors: 1, warnings: 0, message: "err".to_owned() }
        },
        inputs: None,
        counters: vec![],
        digests: None,
        verdict: None,
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        sites: None,
        token_homes: None,
        c_homes,
        base_image: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
    }
}

fn sample() -> Vec<CEntity> {
    let home = |namespace, defines| CHome { namespace, defines };
    vec![
        CEntity { key: d(1), homes: vec![home(Some(d(9)), true)] },
        CEntity {
            key: d(2),
            homes: vec![home(None, false), home(Some(d(9)), true), home(Some(d(8)), false)],
        },
    ]
}

/// An independent encoder of a shard with section 53 only: the sealed
/// bytes and each JSON path's byte offset.
fn raw(shard: &Shard) -> (Vec<u8>, HashMap<String, usize>) {
    let mut header = Encoder::new();
    header.digest(&shard.observer).uv(shard.phase as u64).uv(shard.round);
    let mut outcome = Encoder::new();
    outcome
        .uv(shard.outcome.status as u64)
        .uv(shard.outcome.errors)
        .uv(shard.outcome.warnings)
        .str(&shard.outcome.message);
    let mut counters = Encoder::new();
    counters.count(0);
    let mut writer = Writer::new(*b"SHRD", Shard::VERSION);
    writer.section(1, &header.into_bytes());
    writer.section(2, &outcome.into_bytes());
    writer.section(4, &counters.into_bytes());
    let c = shard.c_homes.as_ref().unwrap();
    let mut enc = Encoder::new();
    let mut local = HashMap::new();
    local.insert("sections.c_homes".to_owned(), 0usize);
    enc.count(c.len());
    for (i, e) in c.iter().enumerate() {
        local.insert(format!("sections.c_homes[{i}]"), enc.as_bytes().len());
        enc.digest(&e.key);
        local.insert(format!("sections.c_homes[{i}].homes"), enc.as_bytes().len());
        enc.uv(e.homes.len() as u64);
        for h in &e.homes {
            match h.namespace {
                Some(ns) => enc.uv(1).digest(&ns),
                None => enc.uv(0),
            };
            enc.bool(h.defines);
        }
    }
    let payload = enc.into_bytes();
    writer.section(53, &payload);
    let bytes = writer.finish();
    let base = bytes.len() - TRAILER_LEN - 1 - payload.len();
    (bytes, local.into_iter().map(|(p, o)| (p, base + o)).collect())
}

fn assert_rejected(s: &Shard, path: &str, want: &str) {
    let err = s.validate().expect_err(want);
    assert!(err.contains(path) && err.contains(want), "validate: {err}");
    let (bytes, marks) = raw(s);
    let off = *marks.get(path).unwrap_or_else(|| panic!("no mark for {path}"));
    let e = Shard::from_bytes(&bytes).expect_err(want);
    assert_eq!((e.kind, e.offset, e.what), (ErrorKind::Malformed, off, want), "binary: {path}");
    let je = Shard::from_json(&s.to_json()).expect_err(want);
    assert_eq!((je.path.as_str(), je.message.as_str()), (path, want), "json: {path}");
}

// Round trip in binary and JSON, against the independent encoder.
#[test]
fn c_homes_round_trip() {
    let s = shard_with(Phase::Map, Status::Ok, Some(sample()));
    s.validate().unwrap();
    let bytes = s.to_bytes();
    assert_eq!(bytes, raw(&s).0, "to_bytes agrees with the independent encoder");
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let v = json::parse(dump(&bytes).unwrap().as_bytes()).unwrap();
    assert_eq!(Shard::from_json(&v).unwrap(), s);
    assert_eq!(undump(&v).unwrap(), bytes);
    assert_eq!(content_id(&bytes).unwrap().as_bytes(), &bytes[bytes.len() - 32..]);
}

// Every invariant of §8, in binary (the offset named) and JSON (the path
// named).
#[test]
fn c_homes_rejects_every_violation() {
    let ok = |c| shard_with(Phase::Map, Status::Ok, Some(c));
    assert_rejected(
        &shard_with(Phase::Verify, Status::Ok, Some(sample())),
        "sections.c_homes",
        "a c_homes section in a shard whose phase is not map",
    );
    assert_rejected(
        &shard_with(Phase::Map, Status::Failed, Some(sample())),
        "sections.c_homes",
        "a c_homes section in a shard whose status is not ok",
    );
    assert_rejected(&ok(vec![]), "sections.c_homes", "an empty c_homes");
    for key in [d(1), d(0)] {
        let mut c = sample();
        c[1].key = key;
        assert_rejected(
            &ok(c),
            "sections.c_homes[1]",
            "entities are not strictly ascending by key",
        );
    }
    for homes in [vec![], vec![CHome { namespace: None, defines: true }]] {
        let mut c = sample();
        c[1].homes = homes;
        assert_rejected(&ok(c), "sections.c_homes[1].homes", "no home is a namespace");
    }
}

// The section a map shard has of the homes of a walk: none of an entity of
// the global namespace alone, and none when it would be empty.
#[test]
fn c_homes_of_a_walk() {
    let placed = |key, homes: &[(&[Option<Digest>], bool)]| PlacedEntity {
        key,
        class: GroupClass::Declared,
        file: b"a.cpp".to_vec(),
        homes: homes
            .iter()
            .map(|&(s, defines)| PlacedHome { stands_for: s.to_vec(), defines })
            .collect(),
    };
    let global = placed(d(1), &[(&[None], true)]);
    assert_eq!(section(std::slice::from_ref(&global)), None);
    let named = placed(d(2), &[(&[None], false), (&[Some(d(9))], true)]);
    // One whose key is not determinate stands for nothing: no image agrees
    // with the zero it is written as.
    let unkeyed = placed(d(3), &[(&[], true)]);
    let home = |namespace, defines| CHome { namespace, defines };
    assert_eq!(
        section(&[global, named, unkeyed]),
        Some(vec![
            CEntity { key: d(2), homes: vec![home(None, false), home(Some(d(9)), true)] },
            CEntity { key: d(3), homes: vec![home(Some(d(0)), true)] },
        ])
    );
}
