//! Re-check b of WP-193: reader-guard probes (zz_).
#![allow(dead_code, unused_imports)]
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
    }
}

fn sample_editset() -> EditSet {
    let f = file_ref(b"/src/a.cpp", 100, 0x11);
    EditSet {
        scheme: SET_SCHEME,
        plan: d(0x01),
        round: 1,
        transform: d(0x22),
        basis: d(0x33),
        state: SetState::Refused,
        files: vec![f],
        subjects: vec![seed(1, "legacy::a()"), seed(2, "legacy::b()"), seed(3, "legacy::c()")],
        rules: Vec::new(),
        edits: Vec::new(),
        groups: Vec::new(),
        changed: Vec::new(),
        kept: Vec::new(),
        unresolved: Vec::new(),
        refusals: vec![
            Refusal {
                cause: Cause::SiteRefused,
                file: Some(0),
                lo: 10,
                hi: 20,
                reason: Reason::MacroBody,
                subject: None,
                display: None,
                macro_site: None,
                other: None,
                observers: 1,
                first: vec![d(0x01)],
            },
            Refusal {
                cause: Cause::SiteRefused,
                file: Some(0),
                lo: 30,
                hi: 40,
                reason: Reason::Crossing,
                subject: None,
                display: None,
                macro_site: None,
                other: None,
                observers: 1,
                first: vec![d(0x01)],
            },
        ],
        reports: Vec::new(),
        failures: Vec::new(),
        unparsed: Vec::new(),
        counters: Vec::new(),
        instances: Vec::new(),
        unresolved_reasons: Vec::new(),
        insertions: SetInsertions {
            edits: Vec::new(),
            groups: Vec::new(),
            kept: Vec::new(),
            unresolved: Vec::new(),
            refusals: vec![InsertRefusal {
                cause: Cause::SiteRefused,
                file: 0,
                at: 60,
                side: Side::Before,
                rank: 0,
                reason: Reason::Directive,
                subject: None,
                display: None,
                macro_site: None,
                other: None,
                other_insert: None,
                observers: 1,
                first: vec![d(0x01)],
            }],
        },
        pins: vec![
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 10, hi: 20 }),
                pins: vec![d(1), d(2)],
            },
            PinEntry { site: PinSite::Range(Place { file: 0, lo: 30, hi: 40 }), pins: Vec::new() },
            PinEntry {
                site: PinSite::Insert(InsertSite { file: 0, at: 60, side: Side::Before, rank: 0 }),
                pins: vec![d(3)],
            },
        ],
    }
}


fn rebuild(bytes: &[u8], kind: [u8; 4], ver: u32, f: impl Fn(u64, &[u8]) -> Option<(u64, Vec<u8>)>) -> Vec<u8> {
    let reader = slip_model::container::Reader::open(bytes, kind, ver).unwrap();
    let mut secs: Vec<(u64, Vec<u8>)> =
        reader.ids().filter_map(|id| f(id, reader.section(id).unwrap())).collect();
    secs.sort_by_key(|x| x.0);
    let mut w = Writer::new(kind, reader.version());
    for (id, b) in &secs {
        w.section(*id, b);
    }
    w.finish()
}

fn swap_digest(b: &[u8], from: u8, to: u8) -> Vec<u8> {
    let pat = [from; 32];
    let mut v = b.to_vec();
    let mut n = 0;
    let mut i = 0;
    while i + 32 <= v.len() {
        if v[i..i + 32] == pat {
            v[i..i + 32].copy_from_slice(&[to; 32]);
            n += 1;
            i += 32;
        } else {
            i += 1;
        }
    }
    eprintln!("  swapped {n} digest(s)");
    v
}

fn migr_shard() -> Shard {
    let mut s = sample_shard();
    s.consulted = Some(Consulted { basis: d(0x44), keys: vec![d(0x45)] });
    s
}

#[test]
fn zz_b_forged_pin_not_subject_shard() {
    let b = migr_shard().to_bytes();
    let forged = rebuild(&b, Shard::KIND, Shard::VERSION, |id, p| {
        Some((id, if id == 46 { swap_digest(p, 2, 9) } else { p.to_vec() }))
    });
    eprintln!("shard forged pin: {:?}", Shard::from_bytes(&forged).err());
}

#[test]
fn zz_b_forged_pin_not_subject_editset() {
    let b = sample_editset().to_bytes();
    let forged = rebuild(&b, EditSet::KIND, EditSet::VERSION, |id, p| {
        Some((id, if id == 3 { swap_digest(p, 2, 9) } else { p.to_vec() }))
    });
    eprintln!("editset forged pin: {:?}", EditSet::from_bytes(&forged).err());
}

#[test]
fn zz_b_refuse_no_pins_with_consulted() {
    let b = migr_shard().to_bytes();
    let dropped = rebuild(&b, Shard::KIND, Shard::VERSION, |id, p| (id != 46).then(|| (id, p.to_vec())));
    eprintln!("consulted, no 46: {:?}", Shard::from_bytes(&dropped).err());
    let b = sample_shard().to_bytes();
    let dropped = rebuild(&b, Shard::KIND, Shard::VERSION, |id, p| (id != 46).then(|| (id, p.to_vec())));
    eprintln!("no consulted, no 46: {:?}", Shard::from_bytes(&dropped).err());
}

#[test]
fn zz_b_old_section_ids() {
    for consulted in [false, true] {
        let b = if consulted { migr_shard() } else { sample_shard() }.to_bytes();
        for to in [44u64, 45u64] {
            let moved = rebuild(&b, Shard::KIND, Shard::VERSION, |id, p| {
                Some((if id == 46 { to } else { id }, p.to_vec()))
            });
            let r = std::panic::catch_unwind(|| Shard::from_bytes(&moved).map(|_| ()));
            eprintln!("pins at {to}, consulted={consulted}: {r:?}");
            // Also: pins at old id AND at 46.
            let both = rebuild(&b, Shard::KIND, Shard::VERSION, |id, p| Some((id, p.to_vec())));
            let _ = both;
        }
    }
}
