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
            reasons: vec![Reason::MacroBody, Reason::NestedOpening],
        },
        PinEntry {
            site: PinSite::Range(Place { file: 0, lo: 30, hi: 40 }),
            pins: Vec::new(),
            reasons: vec![Reason::Crossing],
        },
        PinEntry {
            site: PinSite::Insert(InsertSite { file: 0, at: 60, side: Side::Before, rank: 0 }),
            pins: vec![d(3)],
            reasons: vec![Reason::Directive],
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
        read_only_cuts: None,
        made_by: None,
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
                reasons: vec![Reason::MacroBody, Reason::NestedOpening],
            },
            PinEntry {
                site: PinSite::Range(Place { file: 0, lo: 30, hi: 40 }),
                pins: Vec::new(),
                reasons: vec![Reason::Crossing],
            },
            PinEntry {
                site: PinSite::Insert(InsertSite { file: 0, at: 60, side: Side::Before, rank: 0 }),
                pins: vec![d(3)],
                reasons: vec![Reason::Directive],
            },
        ],
    }
}

fn shard_broken(mutate: impl FnOnce(&mut Shard), expected_path: &str) -> String {
    let mut s = sample_shard();
    mutate(&mut s);
    let err = s.validate().expect_err("expected validate error");
    assert!(
        err.starts_with(&format!("{expected_path}: ")),
        "expected path `{expected_path}`, got `{err}`"
    );
    let j = s.to_json();
    let jerr = Shard::from_json(&j).expect_err("expected from_json error");
    assert_eq!(jerr.path, expected_path, "from_json path mismatch: {jerr}");
    jerr.message
}

fn editset_broken(mutate: impl FnOnce(&mut EditSet), expected_path: &str) -> String {
    let mut x = sample_editset();
    mutate(&mut x);
    let err = x.validate().expect_err("expected validate error");
    assert!(
        err.starts_with(&format!("{expected_path}: ")),
        "expected path `{expected_path}`, got `{err}`"
    );
    let j = x.to_json();
    let jerr = EditSet::from_json(&j).expect_err("expected from_json error");
    assert_eq!(jerr.path, expected_path, "from_json path mismatch: {jerr}");
    jerr.message
}

/// Helper: rebuilds an `EDTS` container with a custom raw section 3 payload.
fn editset_with_raw_pins(raw_pins: &[u8]) -> Vec<u8> {
    let mut base = sample_editset();
    base.pins.clear();
    let base_bytes = base.to_bytes();
    let reader = slip_model::container::Reader::open(&base_bytes, EditSet::KIND, EditSet::VERSION)
        .expect("open base");
    let mut w = Writer::new(EditSet::KIND, reader.version());
    for id in reader.ids() {
        w.section(id, reader.section(id).expect("sec"));
    }
    w.section(3, raw_pins);
    w.finish()
}

/// Helper: rebuilds a `SHRD` container with a custom raw section 46 payload.
fn shard_with_raw_pins(raw_pins: &[u8]) -> Vec<u8> {
    let mut base = sample_shard();
    base.pins = None;
    let base_bytes = base.to_bytes();
    let reader = slip_model::container::Reader::open(&base_bytes, Shard::KIND, Shard::VERSION)
        .expect("open base");
    let mut w = Writer::new(Shard::KIND, reader.version());
    for id in reader.ids() {
        w.section(id, reader.section(id).expect("sec"));
    }
    w.section(46, raw_pins);
    w.finish()
}

#[test]
fn section_46_round_trip_and_absent_preserves_bytes() {
    let s = sample_shard();
    s.validate().expect("valid sample shard");
    let bytes = s.to_bytes();
    let decoded = Shard::from_bytes(&bytes).expect("decode section 46");
    assert_eq!(decoded, s);

    let j = s.to_json();
    let from_j = Shard::from_json(&j).expect("from_json section 46");
    assert_eq!(from_j, s);

    let dumped = dump(&bytes).expect("dump");
    let parsed_dumped = json::parse(dumped.as_bytes()).expect("parse dump");
    let undumped = undump(&parsed_dumped).expect("undump");
    assert_eq!(undumped, bytes);

    // Omitting section 46 produces a shard with no section 46 on wire (valid when
    // section 41 `consulted` is absent, i.e. non-migration shards).
    let mut without = s;
    without.pins = None;
    let bytes_without = without.to_bytes();
    let reader =
        slip_model::container::Reader::open(&bytes_without, Shard::KIND, Shard::VERSION).unwrap();
    assert!(reader.section(46).is_none());
    assert_eq!(Shard::from_bytes(&bytes_without).unwrap(), without);
}

#[test]
#[allow(clippy::too_many_lines, reason = "exhaustive reader-guard table for section 46")]
fn section_46_reader_guards_every_field() {
    // 1. Phase must be map.
    let m = shard_broken(
        |s| {
            s.phase = Phase::Verify;
            s.edits = None;
        },
        "sections.pins",
    );
    assert!(m.contains("phase is not map"), "{m}");

    // 2. Status must be ok.
    let m = shard_broken(
        |s| {
            s.outcome.status = Status::Diagnosed;
            s.outcome.errors = 1;
            s.outcome.message = "err".to_owned();
            s.edits = None;
        },
        "sections.pins",
    );
    assert!(m.contains("status is not ok"), "{m}");

    // 3. `edits` must be present.
    let m = shard_broken(|s| s.edits = None, "sections.pins");
    assert!(m.contains("no edits section"), "{m}");

    // 4. `edits.failure` must be absent.
    let m = shard_broken(
        |s| {
            let e = s.edits.as_mut().unwrap();
            e.failure = Some(Failure {
                kind: FailureKind::HostFailure,
                message: "boom".to_owned(),
                place: None,
                rendered: String::new(),
                refusal: None,
            });
            e.files.clear();
            e.subjects.clear();
            e.claims.clear();
            e.insertions.clear();
        },
        "sections.pins",
    );
    assert!(m.contains("failed run"), "{m}");

    // 5. Empty section 46 refused (validate, JSON, binary).
    let m = shard_broken(|s| s.pins = Some(Vec::new()), "sections.pins");
    assert!(m.contains("empty"), "{m}");
    let mut enc = Encoder::new();
    enc.count(0);
    let err = Shard::from_bytes(&shard_with_raw_pins(enc.as_bytes())).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("empty"), "{err}");

    // 6. Unlisted PinSite tag on wire & bad JSON shape.
    let mut enc = Encoder::new();
    enc.count(1).uv(2);
    let err = Shard::from_bytes(&shard_with_raw_pins(enc.as_bytes())).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("PinSite"), "{err}");

    let mut bad_json = sample_shard().to_json();
    if let json::Value::Object(top) = &mut bad_json
        && let Some((_, json::Value::Object(secs))) = top.iter_mut().find(|(k, _)| k == "sections")
        && let Some((_, json::Value::Array(pins))) = secs.iter_mut().find(|(k, _)| k == "pins")
        && let json::Value::Object(entry) = &mut pins[0]
        && let Some((_, site)) = entry.iter_mut().find(|(k, _)| k == "site")
    {
        *site = json::Value::Object(vec![("unknown".to_owned(), json::Value::Null)]);
    }
    let jerr = Shard::from_json(&bad_json).unwrap_err();
    assert_eq!(jerr.path, "sections.pins[0].site");

    // 7. Site out of bounds: Range file, Range lo>hi, Range hi>size, Insert file, Insert at>size.
    shard_broken(
        |s| s.pins.as_mut().unwrap()[0].site = PinSite::Range(Place { file: 9, lo: 0, hi: 1 }),
        "sections.pins[0].site",
    );
    shard_broken(
        |s| s.pins.as_mut().unwrap()[0].site = PinSite::Range(Place { file: 0, lo: 20, hi: 10 }),
        "sections.pins[0].site",
    );
    shard_broken(
        |s| s.pins.as_mut().unwrap()[0].site = PinSite::Range(Place { file: 0, lo: 0, hi: 101 }),
        "sections.pins[0].site",
    );
    shard_broken(
        |s| {
            s.pins.as_mut().unwrap()[2].site =
                PinSite::Insert(InsertSite { file: 0, at: 101, side: Side::Before, rank: 0 });
        },
        "sections.pins[2].site",
    );
    // Insert rank > u32::MAX on wire.
    let mut enc = Encoder::new();
    enc.count(1).uv(1).uv(0).uv(60).uv(1).uv(u64::from(u32::MAX) + 1).count(0);
    let err = Shard::from_bytes(&shard_with_raw_pins(enc.as_bytes())).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("rank"), "{err}");

    // 8. Entries not strictly ascending by site (duplicate & swapped).
    shard_broken(
        |s| {
            let p = s.pins.as_mut().unwrap();
            p.swap(0, 1);
        },
        "sections.pins[1]",
    );
    shard_broken(
        |s| {
            let p = s.pins.as_mut().unwrap();
            p[1].site = p[0].site;
        },
        "sections.pins[1]",
    );

    // 9. Entry pins not strictly ascending (duplicate & descending).
    shard_broken(
        |s| s.pins.as_mut().unwrap()[0].pins = vec![d(2), d(1)],
        "sections.pins[0].pins[1]",
    );
    shard_broken(
        |s| s.pins.as_mut().unwrap()[0].pins = vec![d(1), d(1)],
        "sections.pins[0].pins[1]",
    );

    // 10. Site has no refuse claim in edits (points to replace claim site).
    let m = shard_broken(
        |s| s.pins.as_mut().unwrap()[1].site = PinSite::Range(Place { file: 0, lo: 50, hi: 56 }),
        "sections.pins[1].site",
    );
    assert!(m.contains("no refuse claim"), "{m}");

    // 11. Refuse claim in edits missing from section 46.
    let m = shard_broken(
        |s| {
            s.pins.as_mut().unwrap().pop();
        },
        "sections.pins",
    );
    assert!(m.contains("has no pin entry"), "{m}");

    // 12. SF6: pin key not in `edits.subjects` is refused (validate, JSON, binary).
    let m = shard_broken(
        |s| s.pins.as_mut().unwrap()[0].pins = vec![d(1), d(0x99)],
        "sections.pins[0].pins[1]",
    );
    assert!(m.contains("not a subject"), "{m}");
    let mut enc = Encoder::new();
    enc.count(3)
        .uv(0)
        .uv(0)
        .uv(10)
        .uv(20)
        .count(1)
        .digest(&d(0x99))
        .count(1)
        .uv(1)
        .uv(0)
        .uv(0)
        .uv(30)
        .uv(40)
        .count(0)
        .count(1)
        .uv(3)
        .uv(1)
        .uv(0)
        .uv(60)
        .uv(1)
        .uv(0)
        .count(1)
        .digest(&d(3))
        .count(1)
        .uv(10);
    let err = Shard::from_bytes(&shard_with_raw_pins(enc.as_bytes())).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("not a subject"), "{err}");

    // 12b. N-B2 (WP-193 FR2): a refuse claim's reason must be among its entry's
    //      reasons (the claim carries the least of them), and the entry's reasons
    //      are guarded as in EDTS 3.
    let m = shard_broken(
        |s| s.pins.as_mut().unwrap()[1].reasons = vec![Reason::MacroBody],
        "sections.pins[1]",
    );
    assert!(m.contains("not among"), "{m}");
    let m = shard_broken(|s| s.pins.as_mut().unwrap()[2].reasons.clear(), "sections.pins[2]");
    assert!(m.contains("no reason"), "{m}");

    // 13. SF6: migration shard (section 41 `consulted` present) with a `refuse` claim
    //     and NO section 46 (`pins`) is refused — both for range and insertion refuses.
    let m = shard_broken(
        |s| {
            s.consulted = Some(Consulted { basis: d(0x44), keys: vec![d(0x55)] });
            s.pins = None;
        },
        "sections.pins",
    );
    assert!(m.contains("no pins section"), "{m}");

    let m = shard_broken(
        |s| {
            s.consulted = Some(Consulted { basis: d(0x44), keys: vec![d(0x55)] });
            s.edits.as_mut().unwrap().claims.retain(|c| c.stance != Stance::Refuse);
            s.pins = None;
        },
        "sections.pins",
    );
    assert!(m.contains("no pins section"), "{m}");

    // Migration shard with `consulted` and NO refuse claims (only `replace`) is valid without pins.
    let mut ok_mig = sample_shard();
    ok_mig.consulted = Some(Consulted { basis: d(0x44), keys: vec![d(0x55)] });
    ok_mig.edits.as_mut().unwrap().claims.retain(|c| c.stance != Stance::Refuse);
    ok_mig.edits.as_mut().unwrap().insertions.clear();
    ok_mig.pins = None;
    ok_mig.validate().expect("migration shard without refuses needs no pins section");
    assert_eq!(Shard::from_bytes(&ok_mig.to_bytes()).unwrap(), ok_mig);

    // Binary error offset for a site with no refuse claim points into section 46.
    let mut enc = Encoder::new();
    enc.count(1).uv(0).uv(0).uv(50).uv(56).count(0).count(1).uv(1);
    let bad_bytes = shard_with_raw_pins(enc.as_bytes());
    let err = Shard::from_bytes(&bad_bytes).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("no refuse claim"), "{err}");
}

#[test]
fn edts_section_3_round_trip_and_absent_preserves_bytes() {
    let x = sample_editset();
    x.validate().expect("valid sample editset");
    assert_eq!(
        x.pins_of(PinSite::Range(Place { file: 0, lo: 10, hi: 20 })),
        Some([d(1), d(2)].as_slice())
    );
    assert_eq!(x.pins_of(PinSite::Range(Place { file: 0, lo: 30, hi: 40 })), Some([].as_slice()));
    assert_eq!(
        x.pins_of(PinSite::Insert(InsertSite { file: 0, at: 60, side: Side::Before, rank: 0 })),
        Some([d(3)].as_slice())
    );
    assert_eq!(x.pins_of(PinSite::Range(Place { file: 0, lo: 0, hi: 1 })), None);

    let bytes = x.to_bytes();
    let decoded = EditSet::from_bytes(&bytes).expect("decode EDTS 3");
    assert_eq!(decoded, x);

    let j = x.to_json();
    let from_j = EditSet::from_json(&j).expect("from_json EDTS 3");
    assert_eq!(from_j, x);

    let dumped = dump(&bytes).expect("dump");
    let parsed_dumped = json::parse(dumped.as_bytes()).expect("parse dump");
    let undumped = undump(&parsed_dumped).expect("undump");
    assert_eq!(undumped, bytes);

    // Empty `pins` omits section 3 cleanly.
    let mut without = x;
    without.pins.clear();
    let bytes_without = without.to_bytes();
    let reader =
        slip_model::container::Reader::open(&bytes_without, EditSet::KIND, EditSet::VERSION)
            .unwrap();
    assert!(reader.section(3).is_none());
    assert_eq!(EditSet::from_bytes(&bytes_without).unwrap(), without);
}

#[test]
#[allow(clippy::too_many_lines)]
fn edts_section_3_reader_guards_every_field() {
    // 1. Empty section 3 on wire and in JSON is refused.
    let mut enc = Encoder::new();
    enc.count(0);
    let err = EditSet::from_bytes(&editset_with_raw_pins(enc.as_bytes())).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("empty"), "{err}");

    let mut bad_json = sample_editset().to_json();
    if let json::Value::Object(top) = &mut bad_json
        && let Some((_, json::Value::Object(secs))) = top.iter_mut().find(|(k, _)| k == "sections")
        && let Some((_, pins)) = secs.iter_mut().find(|(k, _)| k == "pins")
    {
        *pins = json::Value::Array(Vec::new());
    }
    let jerr = EditSet::from_json(&bad_json).unwrap_err();
    assert_eq!(jerr.path, "sections.pins");

    // 2. Unlisted PinSite tag on wire.
    let mut enc = Encoder::new();
    enc.count(1).uv(2);
    let err = EditSet::from_bytes(&editset_with_raw_pins(enc.as_bytes())).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("PinSite"), "{err}");

    // 3. Site out of bounds: Range file, Range lo>hi, Range hi>size, Insert at>size.
    editset_broken(
        |x| x.pins[0].site = PinSite::Range(Place { file: 7, lo: 0, hi: 1 }),
        "sections.pins[0].site",
    );
    editset_broken(
        |x| x.pins[0].site = PinSite::Range(Place { file: 0, lo: 25, hi: 20 }),
        "sections.pins[0].site",
    );
    editset_broken(
        |x| x.pins[0].site = PinSite::Range(Place { file: 0, lo: 0, hi: 101 }),
        "sections.pins[0].site",
    );
    editset_broken(
        |x| {
            x.pins[2].site =
                PinSite::Insert(InsertSite { file: 0, at: 101, side: Side::Before, rank: 0 });
        },
        "sections.pins[2].site",
    );

    // 4. Entries not strictly ascending by site (swapped & duplicate).
    editset_broken(|x| x.pins.swap(0, 1), "sections.pins[1]");
    editset_broken(|x| x.pins[1].site = x.pins[0].site, "sections.pins[1]");

    // 5. Entry pins not strictly ascending (descending & duplicate).
    editset_broken(|x| x.pins[0].pins = vec![d(2), d(1)], "sections.pins[0].pins[1]");
    editset_broken(|x| x.pins[0].pins = vec![d(1), d(1)], "sections.pins[0].pins[1]");

    // 6. SF6: pin key not in `EditSet.subjects` is refused (validate, JSON, binary).
    let m = editset_broken(|x| x.pins[0].pins = vec![d(1), d(0x99)], "sections.pins[0].pins[1]");
    assert!(m.contains("not a subject"), "{m}");
    let mut enc = Encoder::new();
    enc.count(1).uv(0).uv(0).uv(10).uv(20).count(1).digest(&d(0x99)).count(1).uv(1);
    let err = EditSet::from_bytes(&editset_with_raw_pins(enc.as_bytes())).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("not a subject"), "{err}");

    // 7. Site has no refusal in the edit set (range & insertion).
    let m = editset_broken(
        |x| x.pins[1].site = PinSite::Range(Place { file: 0, lo: 50, hi: 55 }),
        "sections.pins[1].site",
    );
    assert!(m.contains("no refusal"), "{m}");
    let m = editset_broken(
        |x| {
            x.pins[2].site =
                PinSite::Insert(InsertSite { file: 0, at: 70, side: Side::After, rank: 1 });
        },
        "sections.pins[2].site",
    );
    assert!(m.contains("no refusal"), "{m}");

    // 8. N-B2 (WP-193 FR2): reasons not empty, strictly ascending, never none or
    //    outcome_only; an unlisted reason code on wire and an unknown name in JSON.
    let m = editset_broken(|x| x.pins[0].reasons.clear(), "sections.pins[0]");
    assert!(m.contains("no reason"), "{m}");
    // WP-193 FR4 (OPEN-1): a `contested` site's entry pins the contested claim's
    // subjects and gives no reason; one with a reason is refused, and every other
    // site's entry still needs one.
    let contested = |x: &mut EditSet| {
        x.refusals[1].cause = Cause::Contested;
        x.refusals[1].reason = Reason::None;
        x.pins[1].pins = vec![d(2)];
        x.pins[1].reasons.clear();
        x.insertions.refusals[0].cause = Cause::Contested;
        x.insertions.refusals[0].reason = Reason::None;
        x.pins[2].reasons.clear();
    };
    let mut x = sample_editset();
    contested(&mut x);
    x.validate().unwrap();
    assert_eq!(EditSet::from_bytes(&x.to_bytes()).unwrap(), x);
    assert_eq!(EditSet::from_json(&x.to_json()).unwrap(), x);
    let m = editset_broken(
        |x| {
            contested(x);
            x.pins[1].reasons = vec![Reason::Crossing];
        },
        "sections.pins[1]",
    );
    assert!(m.contains("contested site's pin entry has a reason"), "{m}");
    let m = editset_broken(
        |x| {
            contested(x);
            x.pins[2].reasons = vec![Reason::Directive];
        },
        "sections.pins[2]",
    );
    assert!(m.contains("contested site's pin entry has a reason"), "{m}");
    let m = editset_broken(
        |x| {
            contested(x);
            x.pins[0].reasons.clear();
        },
        "sections.pins[0]",
    );
    assert!(m.contains("no reason"), "{m}");
    editset_broken(
        |x| x.pins[0].reasons = vec![Reason::NestedOpening, Reason::MacroBody],
        "sections.pins[0].reasons[1]",
    );
    editset_broken(
        |x| x.pins[0].reasons = vec![Reason::MacroBody, Reason::MacroBody],
        "sections.pins[0].reasons[1]",
    );
    let m =
        editset_broken(|x| x.pins[1].reasons = vec![Reason::None], "sections.pins[1].reasons[0]");
    assert!(m.contains("none or outcome_only"), "{m}");
    editset_broken(
        |x| x.pins[1].reasons = vec![Reason::Crossing, Reason::OutcomeOnly],
        "sections.pins[1].reasons[1]",
    );
    let mut enc = Encoder::new();
    enc.count(1).uv(0).uv(0).uv(10).uv(20).count(0).count(1).uv(12);
    let err = EditSet::from_bytes(&editset_with_raw_pins(enc.as_bytes())).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("Reason"), "{err}");
    let mut bad_json = sample_editset().to_json();
    if let json::Value::Object(top) = &mut bad_json
        && let Some((_, json::Value::Object(secs))) = top.iter_mut().find(|(k, _)| k == "sections")
        && let Some((_, json::Value::Array(pins))) = secs.iter_mut().find(|(k, _)| k == "pins")
        && let json::Value::Object(entry) = &mut pins[0]
        && let Some((_, json::Value::Array(reasons))) =
            entry.iter_mut().find(|(k, _)| k == "reasons")
    {
        reasons[0] = json::Value::Str("no_such_reason".to_owned());
    }
    let jerr = EditSet::from_json(&bad_json).unwrap_err();
    assert_eq!(jerr.path, "sections.pins[0].reasons[0]");
    assert_eq!(
        sample_editset().pin_reasons_of(PinSite::Range(Place { file: 0, lo: 10, hi: 20 })),
        Some([Reason::MacroBody, Reason::NestedOpening].as_slice())
    );

    // Binary check for unmatched site reports Malformed cleanly.
    let mut enc = Encoder::new();
    enc.count(1).uv(0).uv(0).uv(50).uv(55).count(0).count(1).uv(1);
    let err = EditSet::from_bytes(&editset_with_raw_pins(enc.as_bytes())).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("no refusal"), "{err}");
}

// ---------------------------------------------------------------------------
// WP-194 fix round 2, SF-B2 (re-check b's Q6): sections 45 (`relaxed`), 46
// (`pins`) and 47 (`cmdline_skipped`) in order after the merge.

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
        digests: Some(Digests {
            scheme: SCHEME,
            tu: tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        }),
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
        read_only_cuts: None,
        made_by: None,
    }
}

/// `relaxed` (verify) and `pins` (map, with `edits`) cannot be in one valid
/// shard; the merged order is checked on (1) a verify shard with 45 and 47, both
/// round trips, (2) a map shard with 46, and (3) a container spliced with 45, 46
/// and 47 together, which each decoder must refuse for the phase, not for the
/// section order.
#[test]
fn sections_45_46_47_in_order_and_refused_in_the_wrong_shard_kind() {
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
    let js = format!("{jerr:?}");
    assert!(js.contains("pins") && !js.contains("order"), "{js}");
}
