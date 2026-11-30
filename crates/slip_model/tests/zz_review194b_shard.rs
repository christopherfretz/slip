//! Reader guards and round-trips for shard section **46** (`pins`) and
//! edit-set section **EDTS 3** (`pins`) (`spec/migrate.md` §8, `spec/model.md` §8,
//! `spec/edits.md` §6; work package WP-193).

use slip_model::container::Writer;
use slip_model::edits::{
    Claim, Edits, Failure, FailureKind, InsertClaim, InsertStance, Piece, PinEntry, PinSite, Place,
    Reason, Role, SCHEME as EDITS_SCHEME, Side, Stance, Subject, tiers,
};
use slip_model::editset::{
    Cause, EditSet, InsertRefusal, InsertSite, Refusal, SCHEME as SET_SCHEME, SetInsertions,
    SetState,
};
use slip_model::formats::{dump, undump};
use slip_model::json;
use slip_model::migrate::Consulted;
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Digest, FileRef, Outcome, Phase, Shard, Status};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn seed(b: u8, display: &str) -> Subject {
    Subject {
        id: d(b),
        rule: None,
        role: Role::Seed,
        of: Vec::new(),
        flags: 0,
        display: display.to_owned(),
    }
}

fn file_ref(path: &[u8], size: u64, content: u8) -> FileRef {
    FileRef { path: path.to_vec(), size, content: d(content) }
}

fn refuse_claim(file: u64, lo: u64, hi: u64, reason: Reason) -> Claim {
    Claim {
        file,
        lo,
        hi,
        stance: Stance::Refuse,
        pieces: Vec::new(),
        subjects: Vec::new(),
        reason,
        tiers: tiers::T2,
        macro_site: None,
        votes: 1,
        notes: Vec::new(),
    }
}

fn replace_claim(file: u64, lo: u64, hi: u64) -> Claim {
    Claim {
        file,
        lo,
        hi,
        stance: Stance::Replace,
        pieces: vec![Piece::Identifier { text: b"acme".to_vec(), key: None }],
        subjects: Vec::new(),
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: Vec::new(),
    }
}

fn insert_refuse_claim(file: u64, at: u64, side: Side, rank: u32) -> InsertClaim {
    InsertClaim {
        file,
        at,
        side,
        rank,
        stance: InsertStance::Refuse,
        token: None,
        pieces: Vec::new(),
        subjects: Vec::new(),
        reason: Reason::Directive,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: Vec::new(),
    }
}

fn sample_shard() -> Shard {
    let f = file_ref(b"/src/a.cpp", 100, 0x11);
    let edits = Edits {
        scheme: EDITS_SCHEME,
        transform: d(0x22),
        failure: None,
        files: vec![f.clone()],
        subjects: vec![seed(1, "legacy::a()"), seed(2, "legacy::b()"), seed(3, "legacy::c()")],
        links: Vec::new(),
        claims: vec![
            refuse_claim(0, 10, 20, Reason::MacroBody),
            refuse_claim(0, 30, 40, Reason::Crossing),
            replace_claim(0, 50, 56),
        ],
        groups: Vec::new(),
        reports: Vec::new(),
        changed: Vec::new(),
        renamed: Vec::new(),
        instances: Vec::new(),
        insertions: vec![insert_refuse_claim(0, 60, Side::Before, 0)],
        insert_groups: Vec::new(),
    };
    let pins = vec![
        PinEntry {
            site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
            pins: vec![d(1), d(2)],
        },
        PinEntry { site: PinSite::Range(Place { file: 0, lo: 30, hi: 40 }), pins: Vec::new() },
        PinEntry {
            site: PinSite::Insert(InsertSite { file: 0, at: 60, side: Side::Before, rank: 0 }),
            pins: vec![d(3)],
        },
    ];
    Shard {
        observer: d(0x01),
        phase: Phase::Map,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(vec![f]),
        counters: Vec::new(),
        digests: None,
        verdict: None,
        edits: Some(edits),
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
        pins: Some(pins),
        cmdline_skipped: None,
    }
}


// ---------------------------------------------------------------------------
// Re-check b of WP-194 FR1, Q6: sections 45 (`relaxed`), 46 (`pins`) and 47
// (`cmdline_skipped`) together after the merge.

fn relaxed_entry() -> slip_model::relaxed::Accepted {
    use slip_model::digests::GroupClass;
    use slip_model::relaxed::{
        Accepted, CHANGED_EXPOSED, ChangedSite, frame_digest, pattern_digest, payload_digest,
        relaxed_digest,
    };
    let (sp, lp, sel) = (b"stream-prime", b"list-prime", b"sel");
    let frame = frame_digest(sp, lp);
    let pattern = pattern_digest(
        GroupClass::Declared,
        &d(0x44),
        &frame,
        &[(payload_digest(b"pre"), payload_digest(b"post"))],
    );
    Accepted {
        class: GroupClass::Declared,
        key: d(0x44),
        relaxed: relaxed_digest(sp, lp, sel),
        pattern,
        changed: vec![ChangedSite { index: 0, rows: 3, flags: CHANGED_EXPOSED }],
        strings: 0,
        file: b"/src/a.h".to_vec(),
        name: "f<T>".to_owned(),
    }
}

fn verify_shard_with(relaxed: Vec<slip_model::relaxed::Accepted>) -> Shard {
    use slip_model::agreement::Binding;
    use slip_model::digests::{Digests, SCHEME, tu_digest};
    use slip_model::names::Names;
    use slip_model::verdict::{Verdict, VerdictKind};
    Shard {
        observer: d(0x01),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters: vec![slip_model::Counter { name: "verify.findings".to_owned(), value: 0 }],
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
        facts: None,
        consulted: None,
        relaxed: Some(relaxed),
        owned_lists: None,
        ownership_pending: None,
        pins: None,
        cmdline_skipped: Some(vec![slip_model::ownership::CmdlineSkipped {
            file: b"/src/a.h".to_vec(),
            line: 3,
            column: 1,
            count: 1,
            macros: vec!["A".to_owned()],
        }]),
    }
}

/// `relaxed` (verify) and `pins` (map, with `edits`) cannot be in one valid
/// shard; the merged order is checked on (1) a verify shard with 45 and 47, both
/// round trips, (2) a map shard with 46, and (3) a container spliced with 45, 46
/// and 47 together, which each decoder must refuse for the phase, not for the
/// section order.
#[test]
fn zz_review194b_sections_45_46_47_after_merge() {
    let v = verify_shard_with(vec![relaxed_entry()]);
    v.validate().expect("verify shard with relaxed + cmdline_skipped");
    let vb = v.to_bytes();
    assert_eq!(Shard::from_bytes(&vb).unwrap(), v);
    assert_eq!(Shard::from_json(&v.to_json()).unwrap(), v);
    let undumped = undump(&json::parse(dump(&vb).unwrap().as_bytes()).unwrap()).unwrap();
    assert_eq!(undumped, vb);
    let rv = slip_model::container::Reader::open(&vb, Shard::KIND, Shard::VERSION).unwrap();
    let ids: Vec<u64> = rv.ids().filter(|&i| i >= 40).collect();
    assert_eq!(ids, vec![45, 47]);

    let m = sample_shard();
    let mb = m.to_bytes();
    let rm = slip_model::container::Reader::open(&mb, Shard::KIND, Shard::VERSION).unwrap();
    assert_eq!(rm.ids().filter(|&i| i >= 40).collect::<Vec<_>>(), vec![46]);
    assert_eq!(Shard::from_bytes(&mb).unwrap(), m);
    assert_eq!(Shard::from_json(&m.to_json()).unwrap(), m);

    // Splice 46 into the verify shard: 45, 46, 47 in ascending order.
    let mut w = Writer::new(Shard::KIND, rv.version());
    for id in rv.ids() {
        if id == 47 {
            w.section(46, rm.section(46).unwrap());
        }
        w.section(id, rv.section(id).unwrap());
    }
    let spliced = w.finish();
    let err = Shard::from_bytes(&spliced).unwrap_err();
    eprintln!("spliced 45+46+47 binary: {err:?}");
    let es = format!("{err:?}");
    assert!(es.contains("pins") && !es.contains("order") && !es.contains("Unknown"), "{es}");

    // JSON: add `pins` to the verify shard's sections.
    let mut j = v.to_json();
    let mj = m.to_json();
    let json::Value::Object(mtop) = &mj else { unreachable!() };
    let json::Value::Object(msecs) = &mtop.iter().find(|(k, _)| k == "sections").unwrap().1 else {
        unreachable!()
    };
    let pins_json = msecs.iter().find(|(k, _)| k == "pins").unwrap().1.clone();
    let json::Value::Object(top) = &mut j else { unreachable!() };
    let json::Value::Object(secs) = &mut top.iter_mut().find(|(k, _)| k == "sections").unwrap().1
    else {
        unreachable!()
    };
    let at = secs.iter().position(|(k, _)| k == "cmdline_skipped").unwrap();
    secs.insert(at, ("pins".to_owned(), pins_json));
    let jerr = Shard::from_json(&j).unwrap_err();
    eprintln!("spliced 45+46+47 json: {jerr:?}");
    let js = format!("{jerr:?}");
    assert!(js.contains("pins") && !js.contains("order"), "{js}");
}
