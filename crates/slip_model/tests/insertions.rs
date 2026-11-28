//! WP-174: insertion claims in `SHRD` section 38 (`insertions`) and `EDTS`
//! section 2 (`insertions`) — round trips, normalise, backward compatibility,
//! and one reader-guard row per new field (`spec/edits.md` §4.7, §6.1).

#![forbid(unsafe_code)]

use slip_model::container::Writer;
use slip_model::edits::{
    Claim, Edits, Failure, FailureKind, GroupMember, InsertClaim, InsertStance, Piece, Place,
    Reason, SCHEME as EDITS_SCHEME, Side, Stance, TokenRange, tiers,
};
use slip_model::editset::{
    Cause, Edit, EditSet, InsertEdit, InsertRefusal, InsertSite, SCHEME as SET_SCHEME,
    SetInsertions, SetState,
};
use slip_model::formats::{content_id, dump, undump};
use slip_model::json::{self, Value};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Digest, FileRef, Outcome, Phase, Shard, Status};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn file(path: &[u8], size: u64, tag: u8) -> FileRef {
    FileRef { path: path.to_vec(), size, content: d(tag) }
}

fn place(file: u64, lo: u64, hi: u64) -> Place {
    Place { file, lo, hi }
}

fn ins_claim(file: u64, at: u64, side: Side, rank: u32, tok: (u64, u64)) -> InsertClaim {
    InsertClaim {
        file,
        at,
        side,
        rank,
        stance: InsertStance::Insert,
        token: Some(TokenRange { lo: tok.0, hi: tok.1 }),
        pieces: vec![Piece::Literal(b"using namespace acme;".to_vec())],
        subjects: vec![],
        reason: Reason::None,
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: vec![],
    }
}

fn empty_edits() -> Edits {
    Edits {
        scheme: EDITS_SCHEME,
        transform: d(0x44),
        failure: None,
        files: vec![file(b"/s/a.cc", 100, 1), file(b"/s/b.h", 80, 2)],
        subjects: vec![],
        links: vec![],
        claims: vec![Claim {
            file: 0,
            lo: 10,
            hi: 14,
            stance: Stance::Replace,
            pieces: vec![Piece::Literal(b"acme::Mine".to_vec())],
            subjects: vec![],
            reason: Reason::None,
            tiers: tiers::T0,
            macro_site: None,
            votes: 1,
            notes: vec![],
        }],
        groups: vec![],
        reports: vec![],
        changed: vec![],
        renamed: vec![],
        instances: vec![],
        insertions: vec![
            ins_claim(0, 10, Side::Before, 0, (10, 14)),
            InsertClaim {
                pieces: vec![
                    Piece::Literal(b"using ".to_vec()),
                    Piece::Spelled { key: d(0x10), text: b"acme::f".to_vec() },
                    Piece::Literal(b";".to_vec()),
                ],
                ..ins_claim(0, 20, Side::After, 0, (15, 20))
            },
        ],
        insert_groups: vec![vec![GroupMember::Replace(0), GroupMember::Insert(0)]],
    }
}

fn shard_with(edits: Edits) -> Shard {
    Shard {
        observer: d(0x33),
        phase: Phase::Map,
        round: 0,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(edits.files.clone()),
        counters: vec![],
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
    }
}

fn sample_set() -> EditSet {
    EditSet {
        scheme: SET_SCHEME,
        plan: d(0x01),
        round: 1,
        transform: d(0x02),
        basis: d(0x03),
        state: SetState::Accepted,
        files: vec![file(b"/s/a.cc", 100, 0x51), file(b"/s/b.h", 60, 0x52)],
        subjects: vec![],
        rules: vec![],
        edits: vec![Edit {
            file: 0,
            lo: 10,
            hi: 14,
            pieces: vec![Piece::Literal(b"acme::Mine".to_vec())],
            subjects: vec![],
            tiers: tiers::T0,
            macro_site: None,
            notes: vec![],
            observers: 1,
            votes: 1,
            first: vec![d(0xa0)],
        }],
        groups: vec![],
        changed: vec![],
        kept: vec![],
        unresolved: vec![],
        refusals: vec![],
        reports: vec![],
        failures: vec![],
        unparsed: vec![],
        counters: vec![],
        instances: vec![],
        unresolved_reasons: vec![],
        insertions: SetInsertions {
            edits: vec![
                InsertEdit {
                    file: 0,
                    at: 10,
                    side: Side::Before,
                    rank: 0,
                    token: TokenRange { lo: 10, hi: 14 },
                    pieces: vec![Piece::Literal(b"} namespace legacy {".to_vec())],
                    subjects: vec![],
                    tiers: tiers::T0,
                    macro_site: None,
                    notes: vec![b"wrap".to_vec()],
                    observers: 2,
                    votes: 2,
                    first: vec![d(0xa0), d(0xa1)],
                },
                InsertEdit {
                    file: 1,
                    at: 20,
                    side: Side::After,
                    rank: 1,
                    token: TokenRange { lo: 15, hi: 20 },
                    pieces: vec![Piece::Spelled { key: d(0x10), text: b"acme::f".to_vec() }],
                    subjects: vec![d(0x10)],
                    tiers: tiers::T0,
                    macro_site: None,
                    notes: vec![],
                    observers: 1,
                    votes: 1,
                    first: vec![d(0xa0)],
                },
            ],
            groups: vec![vec![GroupMember::Replace(0), GroupMember::Insert(0)]],
            kept: vec![InsertSite { file: 0, at: 30, side: Side::After, rank: 0 }],
            unresolved: vec![InsertSite { file: 0, at: 40, side: Side::Before, rank: 2 }],
            refusals: vec![InsertRefusal {
                cause: Cause::SiteRefused,
                file: 0,
                at: 50,
                side: Side::Before,
                rank: 0,
                reason: Reason::Directive,
                subject: None,
                display: None,
                macro_site: None,
                other: None,
                other_insert: None,
                observers: 1,
                first: vec![d(0xa0)],
            }],
        },
    }
}

fn check_shard_invalid(s: &Shard, expected_path: &str) {
    let v = s.validate().expect_err("expected validate to reject");
    assert!(
        v.starts_with(&format!("{expected_path}: ")),
        "expected path {expected_path}, got: {v}"
    );
    let err = Shard::from_json(&s.to_json()).expect_err("expected from_json to reject");
    assert_eq!(err.path, expected_path, "json path mismatch: {err}");
    assert_eq!(v, format!("{}: {}", err.path, err.message));
}

fn check_set_invalid(x: &EditSet, expected_path: &str) {
    let v = x.validate().expect_err("expected validate to reject");
    assert!(
        v.starts_with(&format!("{expected_path}: ")),
        "expected path {expected_path}, got: {v}"
    );
    let err = EditSet::from_json(&x.to_json()).expect_err("expected from_json to reject");
    assert_eq!(err.path, expected_path, "json path mismatch: {err}");
    assert_eq!(v, format!("{}: {}", err.path, err.message));
}

#[test]
fn shard_insertions_round_trip_and_normalise() {
    let mut e = empty_edits();
    // Reverse order and duplicate derivation to exercise `Edits::normalise`.
    e.insertions.push(e.insertions[0].clone());
    e.insertions.reverse();
    e.insert_groups = vec![vec![GroupMember::Insert(2), GroupMember::Replace(0)]];
    e.normalise();
    assert_eq!(e.insertions.len(), 2);
    assert_eq!(e.insertions[0].votes, 2, "equal derivations joined");
    assert_eq!(e.insert_groups, vec![vec![GroupMember::Replace(0), GroupMember::Insert(0)]]);

    let s = shard_with(e);
    s.validate().unwrap();
    let bytes = s.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"insertions\""), "{text}");
    let parsed = json::parse(text.as_bytes()).unwrap();
    assert_eq!(Shard::from_json(&parsed).unwrap(), s);
    assert_eq!(undump(&parsed).unwrap(), bytes);
    assert_eq!(content_id(&bytes).unwrap().as_bytes(), &bytes[bytes.len() - 32..]);

    // A shard with no insertions omits section 38 completely.
    let mut plain = empty_edits();
    plain.insertions.clear();
    plain.insert_groups.clear();
    let plain_shard = shard_with(plain);
    let plain_json = dump(&plain_shard.to_bytes()).unwrap();
    assert!(!plain_json.contains("\"insertions\""), "{plain_json}");
}

#[test]
fn editset_insertions_round_trip_and_omission() {
    let x = sample_set();
    x.validate().unwrap();
    let bytes = x.to_bytes();
    assert_eq!(EditSet::from_bytes(&bytes).unwrap(), x);
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"insertions\""), "{text}");
    let parsed = json::parse(text.as_bytes()).unwrap();
    assert_eq!(EditSet::from_json(&parsed).unwrap(), x);
    assert_eq!(undump(&parsed).unwrap(), bytes);
    assert_eq!(content_id(&bytes).unwrap().as_bytes(), &bytes[bytes.len() - 32..]);

    // An EditSet with ONLY insertions (no replace edits) is valid when Accepted.
    let mut ins_only = sample_set();
    ins_only.edits.clear();
    ins_only.insertions.groups.clear();
    ins_only.validate().unwrap();
    let b = ins_only.to_bytes();
    assert_eq!(EditSet::from_bytes(&b).unwrap(), ins_only);

    // An EditSet with no insertions omits section 2 completely.
    let mut no_ins = sample_set();
    no_ins.files.truncate(1);
    no_ins.insertions = SetInsertions::default();
    let plain_json = dump(&no_ins.to_bytes()).unwrap();
    assert!(!plain_json.contains("\"insertions\""), "{plain_json}");
}

#[test]
fn shard_section_38_wire_guards() {
    // 1. Section 38 without section 32 is Malformed.
    let mut plain_shard = shard_with(empty_edits());
    plain_shard.edits = None;
    let base = plain_shard.to_bytes();
    let reader = slip_model::container::Reader::open(&base, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in reader.ids() {
        w.section(id, reader.section(id).unwrap());
    }
    let mut p = Encoder::new();
    p.count(0).count(0);
    w.section(38, p.as_bytes());
    let err = Shard::from_bytes(&w.finish()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);

    // 2. Empty section 38 (with section 32 present) is Malformed (one encoding per value).
    let mut e = empty_edits();
    e.insertions.clear();
    e.insert_groups.clear();
    let base = shard_with(e).to_bytes();
    let reader = slip_model::container::Reader::open(&base, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in reader.ids() {
        w.section(id, reader.section(id).unwrap());
    }
    w.section(38, p.as_bytes());
    let err = Shard::from_bytes(&w.finish()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("empty"), "{err}");

    // 3. Unlisted Side value (2), rank > u32::MAX, unlisted InsertStance (4), unlisted GroupMember (2).
    let make_sec38 = |payload: &[u8]| {
        let mut w = Writer::new(Shard::KIND, Shard::VERSION);
        for id in reader.ids() {
            w.section(id, reader.section(id).unwrap());
        }
        w.section(38, payload);
        w.finish()
    };
    // Unlisted Side = 2
    let mut bad_side = Encoder::new();
    bad_side.count(1).uv(0).uv(0).uv(2);
    assert_eq!(
        Shard::from_bytes(&make_sec38(bad_side.as_bytes())).unwrap_err().kind,
        ErrorKind::Malformed
    );
    // rank > u32::MAX
    let mut bad_rank = Encoder::new();
    bad_rank.count(1).uv(0).uv(0).uv(0).uv(u64::from(u32::MAX) + 1);
    let err = Shard::from_bytes(&make_sec38(bad_rank.as_bytes())).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("rank"), "{err}");
    // Unlisted InsertStance = 4
    let mut bad_stance = Encoder::new();
    bad_stance.count(1).uv(0).uv(0).uv(0).uv(0).uv(4);
    assert_eq!(
        Shard::from_bytes(&make_sec38(bad_stance.as_bytes())).unwrap_err().kind,
        ErrorKind::Malformed
    );
    // Unlisted GroupMember = 2
    let mut bad_member = Encoder::new();
    bad_member.count(0).count(1).count(2).uv(2).uv(0);
    assert_eq!(
        Shard::from_bytes(&make_sec38(bad_member.as_bytes())).unwrap_err().kind,
        ErrorKind::Malformed
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn shard_insertions_reader_guards_per_field() {
    // failure + insertions
    let mut s = shard_with(empty_edits());
    let e = s.edits.as_mut().unwrap();
    e.failure = Some(Failure {
        kind: FailureKind::Uncaught,
        message: "err".into(),
        place: None,
        rendered: String::new(),
        refusal: None,
    });
    e.files.clear();
    e.claims.clear();
    e.insert_groups.clear();
    check_shard_invalid(&s, "sections.insertions");

    // file index out of range
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].file = 9;
    check_shard_invalid(&s, "sections.insertions.claims[0]");

    // at > file.size
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].at = 101;
    check_shard_invalid(&s, "sections.insertions.claims[0]");

    // token absent on Insert
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].token = None;
    check_shard_invalid(&s, "sections.insertions.claims[0].token");

    // token present on Keep
    let mut s = shard_with(empty_edits());
    let c = &mut s.edits.as_mut().unwrap().insertions[0];
    c.stance = InsertStance::Keep;
    c.pieces.clear();
    check_shard_invalid(&s, "sections.insertions.claims[0].token");

    // token empty (lo == hi) and past file size
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].token = Some(TokenRange { lo: 10, hi: 10 });
    check_shard_invalid(&s, "sections.insertions.claims[0].token");
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].token = Some(TokenRange { lo: 10, hi: 101 });
    check_shard_invalid(&s, "sections.insertions.claims[0].token");

    // Before with at > token.lo; After with token.hi > at
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].token = Some(TokenRange { lo: 5, hi: 9 });
    check_shard_invalid(&s, "sections.insertions.claims[0].token");
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[1].token = Some(TokenRange { lo: 15, hi: 25 });
    check_shard_invalid(&s, "sections.insertions.claims[1].token");

    // pieces empty on Insert; non-empty on Keep; bad piece
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].pieces.clear();
    check_shard_invalid(&s, "sections.insertions.claims[0].pieces");
    let mut s = shard_with(empty_edits());
    let c = &mut s.edits.as_mut().unwrap().insertions[0];
    c.stance = InsertStance::Keep;
    c.token = None;
    check_shard_invalid(&s, "sections.insertions.claims[0].pieces");
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].pieces = vec![Piece::Literal(vec![])];
    check_shard_invalid(&s, "sections.insertions.claims[0].pieces[0]");

    // reason non-none on Insert; reason none on Refuse
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].reason = Reason::Directive;
    check_shard_invalid(&s, "sections.insertions.claims[0].reason");
    let mut s = shard_with(empty_edits());
    let c = &mut s.edits.as_mut().unwrap().insertions[0];
    c.stance = InsertStance::Refuse;
    c.token = None;
    c.pieces.clear();
    check_shard_invalid(&s, "sections.insertions.claims[0].reason");

    // subjects and notes unsorted
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].subjects = vec![d(2), d(1)];
    check_shard_invalid(&s, "sections.insertions.claims[0].subjects");
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].notes = vec![b"b".to_vec(), b"a".to_vec()];
    check_shard_invalid(&s, "sections.insertions.claims[0].notes");

    // tiers: 0, tier 1 on Insert (Decision 4!), macro on tier 0 alone
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].tiers = 0;
    check_shard_invalid(&s, "sections.insertions.claims[0].tiers");
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].tiers = tiers::T1;
    check_shard_invalid(&s, "sections.insertions.claims[0].tiers");
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].macro_site =
        Some(slip_model::edits::MacroSite { name_start: 0, name: b"M".to_vec() });
    check_shard_invalid(&s, "sections.insertions.claims[0].tiers");

    // votes == 0
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions[0].votes = 0;
    check_shard_invalid(&s, "sections.insertions.claims[0].votes");

    // claims unsorted
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insertions.swap(0, 1);
    check_shard_invalid(&s, "sections.insertions.claims[1]");

    // insert_groups guards
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insert_groups = vec![vec![GroupMember::Insert(0)]];
    check_shard_invalid(&s, "sections.insertions.groups[0]");
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insert_groups =
        vec![vec![GroupMember::Insert(0), GroupMember::Replace(0)]];
    check_shard_invalid(&s, "sections.insertions.groups[0]");
    let mut s = shard_with(empty_edits());
    s.edits.as_mut().unwrap().insert_groups =
        vec![vec![GroupMember::Replace(0), GroupMember::Insert(9)]];
    check_shard_invalid(&s, "sections.insertions.groups[0]");

    // JSON rank > u32::MAX rejected
    let s = shard_with(empty_edits());
    let mut v = s.to_json();
    if let Value::Object(ref mut m) = v {
        for (k, sec) in m {
            if k == "sections"
                && let Value::Object(sm) = sec
            {
                for (sk, iv) in sm {
                    if sk == "insertions"
                        && let Value::Object(im) = iv
                    {
                        for (ik, cv) in im {
                            if ik == "claims"
                                && let Value::Array(arr) = cv
                                && let Value::Object(cm) = &mut arr[0]
                            {
                                for (fk, fv) in cm {
                                    if fk == "rank" {
                                        *fv = Value::Int(i128::from(u32::MAX) + 1);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let err = Shard::from_json(&v).unwrap_err();
    assert_eq!(err.path, "sections.insertions.claims[0].rank");
}

#[test]
#[allow(clippy::too_many_lines)]
fn editset_section_2_wire_and_field_guards() {
    // Empty EDTS section 2 is Malformed.
    let mut plain = sample_set();
    plain.files.truncate(1);
    plain.insertions = SetInsertions::default();
    let base = plain.to_bytes();
    let reader =
        slip_model::container::Reader::open(&base, EditSet::KIND, EditSet::VERSION).unwrap();
    let mut w = Writer::new(EditSet::KIND, reader.version());
    w.section(1, reader.section(1).unwrap());
    let mut empty2 = Encoder::new();
    empty2.count(0).count(0).count(0).count(0).count(0);
    w.section(2, empty2.as_bytes());
    let err = EditSet::from_bytes(&w.finish()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    assert!(err.what.contains("empty"), "{err}");

    // Refused state with insertion edits
    let mut x = sample_set();
    x.state = SetState::Refused;
    x.edits.clear();
    check_set_invalid(&x, "sections.insertions.edits[0]");

    // Insertion edits unsorted
    let mut x = sample_set();
    x.insertions.edits.swap(0, 1);
    check_set_invalid(&x, "sections.insertions.edits[1]");

    // Insertion edit offset > file.size
    let mut x = sample_set();
    x.insertions.edits[0].at = 101;
    check_set_invalid(&x, "sections.insertions.edits[0]");

    // Insertion edit token invalid
    let mut x = sample_set();
    x.insertions.edits[0].token = TokenRange { lo: 1, hi: 5 };
    check_set_invalid(&x, "sections.insertions.edits[0].token");

    // Insertion edit pieces empty
    let mut x = sample_set();
    x.insertions.edits[0].pieces.clear();
    check_set_invalid(&x, "sections.insertions.edits[0].pieces");

    // Insertion edit tiers != T0
    let mut x = sample_set();
    x.insertions.edits[0].tiers = tiers::T1;
    check_set_invalid(&x, "sections.insertions.edits[0].tiers");

    // Insertion edit notes > 8
    let mut x = sample_set();
    x.insertions.edits[0].notes = (0..9u8).map(|i| vec![b'a' + i]).collect();
    check_set_invalid(&x, "sections.insertions.edits[0].notes");

    // Insertion edit first > observers
    let mut x = sample_set();
    x.insertions.edits[0].observers = 1;
    check_set_invalid(&x, "sections.insertions.edits[0].first");

    // Insertion group with no insertion member
    let mut x = sample_set();
    x.insertions.groups = vec![vec![GroupMember::Replace(0), GroupMember::Replace(0)]];
    check_set_invalid(&x, "sections.insertions.groups[0]");

    // Insertion kept / unresolved out of range
    let mut x = sample_set();
    x.insertions.kept[0].at = 101;
    check_set_invalid(&x, "sections.insertions.kept[0]");
    let mut x = sample_set();
    x.insertions.unresolved[0].file = 9;
    check_set_invalid(&x, "sections.insertions.unresolved[0]");

    // Insertion refusal non-site cause
    let mut x = sample_set();
    x.insertions.refusals[0].cause = Cause::NoEdit;
    x.insertions.refusals[0].reason = Reason::None;
    check_set_invalid(&x, "sections.insertions.refusals[0].cause");

    // Insertion refusal reason mismatch
    let mut x = sample_set();
    x.insertions.refusals[0].reason = Reason::None;
    check_set_invalid(&x, "sections.insertions.refusals[0].reason");

    // Insertion refusal both other and other_insert
    let mut x = sample_set();
    let r = &mut x.insertions.refusals[0];
    r.cause = Cause::WithGroup;
    r.reason = Reason::None;
    r.other = Some(place(0, 10, 14));
    r.other_insert = Some(InsertSite { file: 0, at: 10, side: Side::Before, rank: 0 });
    check_set_invalid(&x, "sections.insertions.refusals[0].other_insert");

    // Insertion refusal other_insert on non-WithGroup
    let mut x = sample_set();
    let r = &mut x.insertions.refusals[0];
    r.cause = Cause::Contested;
    r.reason = Reason::None;
    r.other_insert = Some(InsertSite { file: 0, at: 10, side: Side::Before, rank: 0 });
    check_set_invalid(&x, "sections.insertions.refusals[0].other_insert");

    // Copy in insertion edit crossed by a replace edit is caught by geometry_violation!
    let mut x = sample_set();
    x.insertions.edits[0].pieces = vec![Piece::Copy(place(0, 12, 20))];
    check_set_invalid(&x, "sections.set.edits[0]");

    // Insertion refusal with Reason::OutcomeOnly is rejected.
    let mut x = sample_set();
    x.insertions.refusals[0].reason = Reason::OutcomeOnly;
    check_set_invalid(&x, "sections.insertions.refusals[0].reason");
}

#[test]
fn editset_v4_unresolved_reasons_with_section_2_insertions_round_trip() {
    let mut x = sample_set();
    x.unresolved = vec![place(0, 50, 55)];
    x.unresolved_reasons = vec![slip_model::editset::UnresolvedReason {
        place: place(0, 50, 55),
        reason: Reason::OutcomeOnly,
        text: "spec<int>".to_owned(),
        observers: 1,
        first: vec![d(0xa0)],
    }];
    assert_eq!(x.validate(), Ok(()));
    let bytes = x.to_bytes();
    let reader =
        slip_model::container::Reader::open(&bytes, EditSet::KIND, EditSet::VERSION).unwrap();
    assert_eq!(reader.version(), 4);
    assert!(reader.section(1).is_some());
    assert!(reader.section(2).is_some());
    assert_eq!(EditSet::from_bytes(&bytes).unwrap(), x);
    let dumped = dump(&bytes).unwrap();
    let parsed = json::parse(dumped.as_bytes()).unwrap();
    assert_eq!(EditSet::from_json(&parsed).unwrap(), x);
    assert_eq!(undump(&parsed).unwrap(), bytes);
}
