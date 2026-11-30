//! Re-check c of WP-189 (review probe; not for merge): sections 44
//! (`ownership_pending`) and 45 (`relaxed`) in one verify shard, both forms;
//! the retired id 42 and an FR2-era `relaxed` payload under id 44.

use slip_model::agreement::Binding;
use slip_model::container::{Reader, Writer};
use slip_model::digests::{Digests, GroupClass, SCHEME, tu_digest};
use slip_model::formats::{dump, undump};
use slip_model::json;
use slip_model::names::Names;
use slip_model::ownership::Pending;
use slip_model::relaxed::{
    Accepted, CHANGED_EXPOSED, CHANGED_MAIN_FILE, ChangedSite, frame_digest, pattern_digest,
    payload_digest, relaxed_digest,
};
use slip_model::verdict::{Verdict, VerdictKind};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn entry(key: u8) -> Accepted {
    let (sp, lp, sel) = (b"stream-prime", b"list-prime", b"sel");
    let frame = frame_digest(sp, lp);
    let p = (payload_digest(b"pre-set"), payload_digest(b"post-set"));
    Accepted {
        class: GroupClass::Declared,
        key: d(key),
        relaxed: relaxed_digest(sp, lp, sel),
        pattern: pattern_digest(GroupClass::Declared, &d(key), &frame, &[p]),
        changed: vec![ChangedSite { index: 0, rows: 3, flags: CHANGED_EXPOSED | CHANGED_MAIN_FILE }],
        strings: 0,
        file: b"/src/a.h".to_vec(),
        name: "f<T>".to_owned(),
    }
}

fn shard() -> Shard {
    Shard {
        observer: d(0x01),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters: vec![Counter { name: "verify.findings".to_owned(), value: 0 }],
        digests: Some(Digests { scheme: SCHEME, tu: tu_digest(&[]), groups: Vec::new(), alt: None }),
        surplus: None,
        verdict: Some(Verdict {
            kind: VerdictKind::Verified,
            pre: d(0x10),
            rules: d(0x20),
            reason: String::new(),
            only_pre: 0,
            only_post: 0,
            used: Vec::new(),
            total: 0,
            findings: Vec::new(),
        }),
        edits: None,
        binding: Some(Binding { overlay: None, declared: d(0x02), pre: 0 }),
        rule_use: None,
        spellings: None,
        names: Some(Names { units: Vec::new(), notes: Vec::new() }),
        negatives: None,
        found: None,
        rebuilt_use: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        relaxed: Some(vec![entry(0x30), entry(0x31)]),
        owned_lists: None,
        ownership_pending: Some(Pending {
            causes: vec!["unsupported ownership/skipped-group-in-tainted-file".to_owned()],
            file: b"/src/dep/dep.h".to_vec(),
            line: 4,
            column: 1,
        }),
    }
}

#[test]
fn zz_c_q4_sections_44_and_45_round_trip() {
    let s = shard();
    s.validate().unwrap();
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let ids: Vec<u64> = r.ids().collect();
    println!("ids {ids:?}");
    assert!(ids.contains(&44) && ids.contains(&45) && !ids.contains(&42));
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let text = dump(&bytes).unwrap();
    let v = json::parse(text.as_bytes()).unwrap();
    assert_eq!(Shard::from_json(&v).unwrap(), s);
    assert_eq!(undump(&v).unwrap(), bytes);
    assert!(text.contains("\"ownership_pending\"") && text.contains("\"relaxed\""));
}

/// The shard's sections with `relaxed`'s payload moved to `to` (and 45 dropped).
fn moved(to: u64) -> Vec<u8> {
    let bytes = shard().to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let rel = r.section(45).unwrap().to_vec();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    let mut ids: Vec<u64> = r.ids().filter(|&i| i != 45 && i != to).collect();
    ids.push(to);
    ids.sort_unstable();
    for id in ids {
        if id == to {
            w.section(id, &rel);
        } else {
            w.section(id, r.section(id).unwrap());
        }
    }
    w.finish()
}

#[test]
fn zz_c_q4_old_ids_refuse() {
    // Re-check b era: `relaxed` at 42.
    let e42 = Shard::from_bytes(&moved(42)).expect_err("42 refused");
    println!("42: {e42:?}");
    // FR2 era (never on main): `relaxed` at 44, read as `ownership_pending`.
    let e44 = Shard::from_bytes(&moved(44));
    println!("44: {e44:?}");
    assert!(e44.is_err(), "an FR2-era relaxed payload under 44 must not read");
}
