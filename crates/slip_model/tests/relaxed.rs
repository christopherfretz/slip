//! Section 45 (`relaxed`; 42 retired by WP-189 FR2) of a verify shard (`spec/model.md` §8; work package
//! WP-187): binary and JSON round-trips, reader guards, exact file offsets and
//! JSON paths, and confirmation that unassigned section IDs are refused as
//! `UnknownSection`.

use slip_model::agreement::Binding;
use slip_model::container::{Reader, Writer};
use slip_model::digests::{Digests, GroupClass, SCHEME, tu_digest};
use slip_model::formats::{MESSAGE_MAX, dump, undump};
use slip_model::json::Value;
use slip_model::names::Names;
use slip_model::relaxed::{
    Accepted, CHANGED_EXPOSED, CHANGED_MAIN_FILE, CHANGED_PREMISE, CHANGED_STRING, ChangedSite,
    DECLARATIONS, Declarations, Uninstantiated, frame_digest, pattern_digest, payload_digest,
    relaxed_digest,
};
use slip_model::verdict::{Finding, FindingKind, Verdict, VerdictKind};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn ok_verdict(kind: VerdictKind) -> Verdict {
    let findings = if kind == VerdictKind::Mismatch {
        vec![Finding {
            kind: FindingKind::Changed,
            key: Some(d(0x99)),
            file: b"/src/m.cpp".to_vec(),
            pre: Some(d(0x91)),
            post: Some(d(0x92)),
            name: "m()".to_owned(),
            location: None,
        }]
    } else {
        Vec::new()
    };
    Verdict {
        kind,
        pre: d(0x10),
        rules: d(0x20),
        reason: if kind == VerdictKind::Unverifiable {
            "guard failed".to_owned()
        } else {
            String::new()
        },
        only_pre: 0,
        only_post: 0,
        used: Vec::new(),
        total: findings.len() as u64,
        findings,
    }
}

fn empty_digests() -> Digests {
    Digests { scheme: SCHEME, tu: tu_digest(&[]), groups: Vec::new(), alt: None }
}

fn sample_entry(class: GroupClass, key: u8) -> Accepted {
    let sp = b"stream-prime";
    let lp = b"list-prime";
    let sel = b"sel";
    let frame = frame_digest(sp, lp);
    let relaxed = relaxed_digest(sp, lp, sel);
    let p_pre = payload_digest(b"pre-set");
    let p_post = payload_digest(b"post-set");
    let pattern = pattern_digest(class, &d(key), &frame, &[(p_pre, p_post)]);
    Accepted {
        class,
        key: d(key),
        relaxed,
        pattern,
        changed: vec![ChangedSite { index: 0, rows: 3, flags: CHANGED_EXPOSED }],
        strings: 0,
        file: b"/src/a.h".to_vec(),
        name: "f<T>".to_owned(),
        uninstantiated: Vec::new(),
    }
}

fn verify_shard(verdict: Option<Verdict>, relaxed: Option<Vec<Accepted>>) -> Shard {
    Shard {
        observer: d(0x01),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters: vec![Counter { name: "verify.findings".to_owned(), value: 0 }],
        digests: Some(empty_digests()),
        surplus: None,
        verdict,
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
        relaxed,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        base_image: None,
    }
}

fn encode_relaxed_payload(entries: &[Accepted]) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(entries.len());
    for a in entries {
        e.uv(a.class as u64).digest(&a.key).digest(&a.relaxed).digest(&a.pattern);
        e.count(a.changed.len());
        for c in &a.changed {
            e.uv(c.index).uv(c.rows).uv(c.flags);
        }
        e.uv(a.strings).bytes(&a.file).str(&a.name);
    }
    let rows: Vec<_> = (entries.iter().enumerate())
        .flat_map(|(i, a)| a.uninstantiated.iter().map(move |u| (i, u)))
        .collect();
    if !rows.is_empty() {
        e.count(rows.len());
        for (i, u) in rows {
            e.count(i).uv(u.index).uv(u.line);
            for d in [&u.lost, &u.gained] {
                e.count(d.names.len());
                for name in &d.names {
                    e.str(name);
                }
                e.uv(d.more);
            }
        }
    }
    e.into_bytes()
}

fn json_relaxed(entries: &[Accepted]) -> Value {
    let class_str = |c: GroupClass| match c {
        GroupClass::Declared => "declared",
        GroupClass::Derived => "derived",
        GroupClass::Tu => "tu",
    };
    let hex = |d: &Digest| Value::Str(d.to_string());
    let b64_or_bytes = |b: &[u8]| {
        // Use a valid round-tripped shard's JSON to format file bytes identically.
        let mut s = verify_shard(
            Some(ok_verdict(VerdictKind::Verified)),
            Some(vec![Accepted { file: b.to_vec(), ..sample_entry(GroupClass::Declared, 0x01) }]),
        );
        let j = s.to_json();
        s.relaxed = None;
        let Value::Object(top) = j else { unreachable!() };
        let Value::Object(secs) = &top.iter().find(|(k, _)| k == "sections").unwrap().1 else {
            unreachable!()
        };
        let Value::Array(arr) = &secs.iter().find(|(k, _)| k == "relaxed").unwrap().1 else {
            unreachable!()
        };
        let Value::Object(obj) = &arr[0] else { unreachable!() };
        obj.iter().find(|(k, _)| k == "file").unwrap().1.clone()
    };
    Value::Array(
        entries
            .iter()
            .map(|a| {
                let changed = a
                    .changed
                    .iter()
                    .map(|c| {
                        Value::Object(vec![
                            ("index".to_owned(), Value::Int(i128::from(c.index))),
                            ("rows".to_owned(), Value::Int(i128::from(c.rows))),
                            ("flags".to_owned(), Value::Int(i128::from(c.flags))),
                        ])
                    })
                    .collect();
                let mut members = vec![
                    ("class".to_owned(), Value::Str(class_str(a.class).to_owned())),
                    ("key".to_owned(), hex(&a.key)),
                    ("relaxed".to_owned(), hex(&a.relaxed)),
                    ("pattern".to_owned(), hex(&a.pattern)),
                    ("changed".to_owned(), Value::Array(changed)),
                    ("strings".to_owned(), Value::Int(i128::from(a.strings))),
                    ("file".to_owned(), b64_or_bytes(&a.file)),
                    ("name".to_owned(), Value::Str(a.name.clone())),
                ];
                if !a.uninstantiated.is_empty() {
                    let rows = a.uninstantiated.iter().map(json_uninstantiated).collect();
                    members.push(("uninstantiated".to_owned(), Value::Array(rows)));
                }
                Value::Object(members)
            })
            .collect(),
    )
}

fn json_uninstantiated(u: &Uninstantiated) -> Value {
    let int = |v: u64| Value::Int(i128::from(v));
    let found = |d: &Declarations| {
        let names = d.names.iter().map(|n| Value::Str(n.clone())).collect();
        Value::Object(vec![
            ("names".to_owned(), Value::Array(names)),
            ("more".to_owned(), int(d.more)),
        ])
    };
    Value::Object(vec![
        ("index".to_owned(), int(u.index)),
        ("line".to_owned(), int(u.line)),
        ("lost".to_owned(), found(&u.lost)),
        ("gained".to_owned(), found(&u.gained)),
    ])
}

/// Builds binary and JSON forms of a shard whose only invalidity is in `relaxed`
/// by encoding the valid base shard (without `relaxed`) and splicing section 45 in.
fn splice_relaxed(s: &Shard) -> (Vec<u8>, Value) {
    let mut base = s.clone();
    let entries = base.relaxed.take().expect("relaxed section to splice");
    base.validate().expect("base shard without relaxed must be valid");

    let base_bin = base.to_bytes();
    let reader = Reader::open(&base_bin, Shard::KIND, Shard::VERSION).expect("open base");
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in 1u64..=35 {
        if let Some(payload) = reader.section(id) {
            w.section(id, payload);
        }
    }
    w.section(45, &encode_relaxed_payload(&entries));
    let bin = w.finish();

    let mut json = base.to_json();
    let Value::Object(ref mut top) = json else { unreachable!() };
    let Value::Object(ref mut secs) = top.iter_mut().find(|(k, _)| k == "sections").unwrap().1
    else {
        unreachable!()
    };
    secs.push(("relaxed".to_owned(), json_relaxed(&entries)));
    (bin, json)
}

fn round_trip(s: &Shard) {
    s.validate().expect("valid shard");
    let bin = s.to_bytes();
    let back = Shard::from_bytes(&bin).expect("decode binary");
    assert_eq!(&back, s);
    let json = s.to_json();
    let back_json = Shard::from_json(&json).expect("decode json");
    assert_eq!(&back_json, s);
    let dumped = dump(&bin).expect("dump");
    let undumped =
        undump(&slip_model::json::parse(dumped.as_bytes()).expect("parse dump")).expect("undump");
    assert_eq!(undumped, bin);
}

#[test]
fn round_trip_set_and_string_entries() {
    let mut e1 = sample_entry(GroupClass::Declared, 0x11);
    e1.changed = vec![
        ChangedSite { index: 0, rows: 2, flags: CHANGED_EXPOSED },
        ChangedSite { index: 4, rows: 0, flags: CHANGED_EXPOSED },
    ];
    let mut e2 = sample_entry(GroupClass::Derived, 0x05);
    e2.changed.clear();
    e2.strings = 2;
    e2.file = b"/src/b.cpp".to_vec();
    e2.name = "g()".to_owned();
    let e3 = sample_entry(GroupClass::Tu, 0x01);

    let s = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![e1, e2, e3]));
    round_trip(&s);

    // Also valid with Mismatch verdict.
    let s_mis = verify_shard(Some(ok_verdict(VerdictKind::Mismatch)), s.relaxed.clone());
    round_trip(&s_mis);
}

#[test]
fn relaxed_hash_parts_are_length_prefixed() {
    // Moving a byte from stream' to list', or from list' to sel, MUST change the digest.
    let a = relaxed_digest(b"ab", b"c", b"d");
    let b = relaxed_digest(b"a", b"bc", b"d");
    let c = relaxed_digest(b"ab", b"", b"cd");
    assert_ne!(a, b);
    assert_ne!(a, c);
    assert_ne!(b, c);

    // Same for frame_digest.
    assert_ne!(frame_digest(b"ab", b"c"), frame_digest(b"a", b"bc"));
}

fn assert_invalid(s: &Shard, want_path: &str, want_msg: &str) {
    let err = s.validate().expect_err("expected validate error");
    assert!(err.contains(want_path), "validate err `{err}` missing path `{want_path}`");
    assert!(err.contains(want_msg), "validate err `{err}` missing `{want_msg}`");

    let (bin, json) = splice_relaxed(s);
    let berr = Shard::from_bytes(&bin).expect_err("expected binary decode error");
    assert_eq!(berr.kind, ErrorKind::Malformed, "binary err: {berr:?}");
    assert!(berr.what.contains(want_msg), "binary err `{}` missing `{want_msg}`", berr.what);
    assert!(berr.offset > 0 && berr.offset < bin.len(), "offset {} out of bounds", berr.offset);

    let jerr = Shard::from_json(&json).expect_err("expected json decode error");
    assert_eq!(jerr.path, want_path, "json err: {jerr:?}");
    assert!(jerr.message.contains(want_msg), "json err `{}` missing `{want_msg}`", jerr.message);
}

#[test]
fn rejects_wrong_phase_status_verdict_and_empty() {
    let mut map = verify_shard(None, Some(vec![sample_entry(GroupClass::Declared, 1)]));
    map.phase = Phase::Map;
    map.binding = None;
    assert_invalid(&map, "sections.relaxed", "phase is not verify");

    let mut diag = verify_shard(None, Some(vec![sample_entry(GroupClass::Declared, 1)]));
    diag.outcome.status = Status::Diagnosed;
    diag.outcome.errors = 1;
    diag.outcome.message = "err".to_owned();
    diag.digests = None;
    diag.names = None;
    assert_invalid(&diag, "sections.relaxed", "status is not ok");

    let unv = verify_shard(
        Some(ok_verdict(VerdictKind::Unverifiable)),
        Some(vec![sample_entry(GroupClass::Declared, 1)]),
    );
    assert_invalid(&unv, "sections.relaxed", "verdict is not verified or mismatch");

    let no_verdict = verify_shard(None, Some(vec![sample_entry(GroupClass::Declared, 1)]));
    assert_invalid(&no_verdict, "sections.relaxed", "verdict is not verified or mismatch");

    let empty = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(Vec::new()));
    assert_invalid(&empty, "sections.relaxed", "relaxed section is empty");
}

#[test]
fn rejects_bad_order_empty_diff_bad_changed_order_and_long_name() {
    // Out-of-order entries by (class, key).
    let s = verify_shard(
        Some(ok_verdict(VerdictKind::Verified)),
        Some(vec![
            sample_entry(GroupClass::Declared, 0x20),
            sample_entry(GroupClass::Declared, 0x10),
        ]),
    );
    assert_invalid(&s, "sections.relaxed[1]", "strictly ascending by (class, key)");

    // Duplicate (class, key).
    let dup = verify_shard(
        Some(ok_verdict(VerdictKind::Verified)),
        Some(vec![
            sample_entry(GroupClass::Declared, 0x10),
            sample_entry(GroupClass::Declared, 0x10),
        ]),
    );
    assert_invalid(&dup, "sections.relaxed[1]", "strictly ascending by (class, key)");

    // Entry with empty changed AND strings == 0.
    let mut zero = sample_entry(GroupClass::Declared, 0x10);
    zero.changed.clear();
    zero.strings = 0;
    let s_zero = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![zero]));
    assert_invalid(&s_zero, "sections.relaxed[0]", "no changed set site and strings is 0");

    // Non-ascending changed indices (duplicate and descending).
    let mut bad_idx = sample_entry(GroupClass::Declared, 0x10);
    bad_idx.changed = vec![
        ChangedSite { index: 2, rows: 1, flags: CHANGED_EXPOSED },
        ChangedSite { index: 2, rows: 1, flags: CHANGED_EXPOSED },
    ];
    let s_idx = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![bad_idx]));
    assert_invalid(&s_idx, "sections.relaxed[0].changed[1]", "strictly ascending by index");

    // WP-189 FR2: a changed site's flags outside CHANGED_FLAGS.
    let mut bad_flags = sample_entry(GroupClass::Declared, 0x10);
    bad_flags.changed = vec![
        ChangedSite { index: 0, rows: 1, flags: CHANGED_EXPOSED | CHANGED_MAIN_FILE },
        ChangedSite { index: 1, rows: 1, flags: 32 },
    ];
    let s_flags = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![bad_flags]));
    assert_invalid(&s_flags, "sections.relaxed[0].changed[1]", "unknown flag");

    // WP-526: a string site has no flag of a set site, and is counted.
    for (flag, strings, at, what) in [
        (CHANGED_EXPOSED, 1, "sections.relaxed[0].changed[0]", "a flag of a set site"),
        (CHANGED_MAIN_FILE, 1, "sections.relaxed[0].changed[0]", "a flag of a set site"),
        (CHANGED_PREMISE, 1, "sections.relaxed[0].changed[0]", "a flag of a set site"),
        (0, 0, "sections.relaxed[0]", "more string sites than strings"),
    ] {
        let mut string = sample_entry(GroupClass::Declared, 0x10);
        string.changed = vec![ChangedSite { index: 0, rows: 0, flags: CHANGED_STRING | flag }];
        string.strings = strings;
        let s = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![string]));
        assert_invalid(&s, at, what);
    }

    // Overlong name (> MESSAGE_MAX).
    let mut long = sample_entry(GroupClass::Declared, 0x10);
    long.name = "a".repeat(MESSAGE_MAX + 1);
    let s_long = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![long]));
    assert_invalid(&s_long, "sections.relaxed[0].name", "longer than 4096 bytes");
}

#[test]
fn unassigned_section_ids_are_unknown() {
    // Take a valid shard's sections and append clearly unassigned critical section ids
    // (id 30 is permanently unassigned; id 42 is retired by WP-189 FR2, `relaxed`
    // before `ChangedSite::flags`; id 63 is the top critical id (< 64) and unassigned).
    // Do not pin ids 38..=41 so parallel packages can assign them without conflict.
    let base = verify_shard(Some(ok_verdict(VerdictKind::Verified)), None);
    let bin = base.to_bytes();
    let reader = Reader::open(&bin, Shard::KIND, Shard::VERSION).unwrap();
    let existing: Vec<(u64, Vec<u8>)> =
        (1u64..=45).filter_map(|id| reader.section(id).map(|p| (id, p.to_vec()))).collect();
    for id in [30u64, 42u64, 63u64] {
        let mut w = Writer::new(Shard::KIND, Shard::VERSION);
        for (sid, payload) in &existing {
            w.section(*sid, payload);
        }
        w.section(id, &[0]);
        let bad = w.finish();
        let err = Shard::from_bytes(&bad).expect_err("unassigned section must fail");
        assert_eq!(err.kind, ErrorKind::UnknownSection, "section id {id}: {err:?}");
    }
}

#[test]
fn set_payload_digest_binds_sorted_refs_and_rejects_duplicates() {
    use slip_model::relaxed::{SetElem, set_payload_digest, set_payload_digest_checked};
    let a = SetElem { ref_bytes: b"\x01aaa".to_vec(), key: Some(d(1)), scoped: 2 };
    let b = SetElem { ref_bytes: b"\x01bbb".to_vec(), key: Some(d(2)), scoped: 2 };
    // Order-independent and equal to payload_digest(count(2) || a || b).
    let mut enc = Encoder::new();
    enc.count(2);
    for &byte in b"\x01aaa\x01bbb" {
        enc.u8(byte);
    }
    let want = payload_digest(enc.as_bytes());
    assert_eq!(set_payload_digest(&[b.clone(), a.clone()]), want);
    assert_eq!(set_payload_digest_checked(&[b.clone(), a.clone()]), Some(want));
    // Empty set encodes count(0) == [0].
    assert_eq!(set_payload_digest_checked(&[]), Some(payload_digest(&[0])));
    // Duplicate ref_bytes is rejected by checked helper.
    assert_eq!(set_payload_digest_checked(&[a.clone(), a]), None);
}

/// WP-189 FR4 (re-check c SF-c2, adopted from its `zz_c_q4_sections_44_and_45_round_trip`):
/// sections 44 (`ownership_pending`) and 45 (`relaxed`) in one verify shard
/// survive the binary, JSON and dump/undump round trips, in ascending id order
/// (the writer refuses an id out of order: kills a swap of the two sections'
/// encoding order).
#[test]
fn sections_44_and_45_round_trip_in_one_shard() {
    let mut s = verify_shard(
        Some(ok_verdict(VerdictKind::Verified)),
        Some(vec![
            sample_entry(GroupClass::Declared, 0x30),
            sample_entry(GroupClass::Declared, 0x31),
        ]),
    );
    if let Some(r) = s.relaxed.as_mut() {
        r[1].changed[0].flags = CHANGED_EXPOSED | CHANGED_MAIN_FILE;
    }
    s.ownership_pending = Some(slip_model::ownership::Pending {
        causes: vec!["unsupported ownership/skipped-group-in-tainted-file".to_owned()],
        file: b"/src/dep/dep.h".to_vec(),
        line: 4,
        column: 1,
    });
    round_trip(&s);
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).expect("open");
    let ids: Vec<u64> = r.ids().collect();
    let (at44, at45) = (
        ids.iter().position(|&i| i == 44).expect("44"),
        ids.iter().position(|&i| i == 45).expect("45"),
    );
    assert!(at44 < at45 && !ids.contains(&42), "{ids:?}");
    let text = dump(&bytes).expect("dump");
    assert!(text.contains("\"ownership_pending\"") && text.contains("\"relaxed\""), "{text}");
}

/// An entry whose sites 0, 4 and 6 have no instantiation, and 5 has one.
fn uninstantiated_entry(key: u8, indices: &[u64]) -> Accepted {
    let mut e = sample_entry(GroupClass::Declared, key);
    let site = |index, rows| ChangedSite { index, rows, flags: CHANGED_EXPOSED };
    e.changed = vec![site(0, 0), site(4, 0), site(5, 1), site(6, 0)];
    e.uninstantiated = (indices.iter())
        .map(|&index| Uninstantiated {
            index,
            line: 7 + index,
            lost: Declarations::new(vec!["n::f at a.h:3".to_owned()]),
            gained: Declarations::default(),
        })
        .collect();
    e
}

#[test]
fn wp730_what_an_uninstantiated_site_found_round_trips() {
    let plain = sample_entry(GroupClass::Declared, 0x10);
    let mut full = uninstantiated_entry(0x11, &[0, 6]);
    let names = (0..DECLARATIONS + 2).rev().map(|i| format!("n::f{i}"));
    full.uninstantiated[1].gained = Declarations::new(names.collect());
    assert_eq!(full.uninstantiated[1].gained.more, 2);
    assert_eq!(full.uninstantiated[1].gained.names[0], "n::f0");
    let entries = vec![plain, full, uninstantiated_entry(0x12, &[4])];
    let s = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(entries));
    round_trip(&s);
    let (bin, json) = splice_relaxed(&s);
    assert_eq!(Shard::from_bytes(&bin).unwrap(), s);
    assert_eq!(Shard::from_json(&json).unwrap(), s);
}

#[test]
fn wp730_rejects_a_malformed_uninstantiated_site() {
    let shard = |entry| verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![entry]));
    let bad = |entry: Accepted, at: usize, message| {
        assert_invalid(
            &shard(entry),
            &format!("sections.relaxed[0].uninstantiated[{at}]"),
            message,
        );
    };
    bad(uninstantiated_entry(1, &[4, 4]), 1, "strictly ascending by index");
    bad(uninstantiated_entry(1, &[4, 0]), 1, "strictly ascending by index");
    // It has an instantiation; it is no changed site; it is a string.
    bad(uninstantiated_entry(1, &[5]), 0, "no changed set site without a row");
    bad(uninstantiated_entry(1, &[3]), 0, "no changed set site without a row");
    let mut string = uninstantiated_entry(1, &[4]);
    string.changed[1].flags = CHANGED_STRING;
    string.strings = 1;
    bad(string, 0, "no changed set site without a row");
    let names = |n: usize| (0..n).map(|i| format!("f{i}")).collect::<Vec<_>>();
    for wrong in [
        Declarations { names: names(DECLARATIONS + 1), more: 0 },
        Declarations { names: names(DECLARATIONS - 1), more: 1 },
        Declarations { names: vec!["g".to_owned(), "f".to_owned()], more: 0 },
        Declarations { names: vec![String::new()], more: 0 },
        Declarations { names: vec!["f".repeat(4097)], more: 0 },
    ] {
        let mut entry = uninstantiated_entry(1, &[4]);
        entry.uninstantiated[0].lost = wrong.clone();
        bad(entry, 0, "malformed");
        let mut entry = uninstantiated_entry(1, &[0, 4]);
        entry.uninstantiated[1].gained = wrong;
        bad(entry, 1, "malformed");
    }
}

/// One form for each content: the binary list is left out when it is empty,
/// and its rows follow the entries.
#[test]
fn wp730_the_list_of_uninstantiated_sites_has_one_form() {
    let s = verify_shard(
        Some(ok_verdict(VerdictKind::Verified)),
        Some(vec![uninstantiated_entry(1, &[4]), uninstantiated_entry(2, &[4])]),
    );
    let bytes = |entries: &[Accepted], tail: &[u8]| {
        let mut base = s.clone();
        base.relaxed = None;
        let base = base.to_bytes();
        let reader = Reader::open(&base, Shard::KIND, Shard::VERSION).unwrap();
        let mut w = Writer::new(Shard::KIND, Shard::VERSION);
        for id in 1u64..=35 {
            if let Some(payload) = reader.section(id) {
                w.section(id, payload);
            }
        }
        let mut payload = encode_relaxed_payload(entries);
        payload.extend(tail);
        w.section(45, &payload);
        Shard::from_bytes(&w.finish())
    };
    let mut entries = s.relaxed.clone().unwrap();
    for e in &mut entries {
        e.uninstantiated.clear();
    }
    let row = |entry| [entry, 4, 0, 0, 0, 0, 0];
    let tail = |rows: &[u8]| {
        let mut tail = vec![rows.len() as u8];
        for &r in rows {
            tail.extend(row(r));
        }
        tail
    };
    assert!(bytes(&entries, &[]).is_ok());
    assert!(bytes(&entries, &tail(&[0, 1])).is_ok());
    for (rows, message) in [
        (&[][..], "empty list of uninstantiated sites"),
        (&[1, 0], "names no entry, or is late"),
        (&[2], "names no entry, or is late"),
    ] {
        let error = bytes(&entries, &tail(rows)).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Malformed);
        assert!(error.what.contains(message), "{error:?}");
    }
}
