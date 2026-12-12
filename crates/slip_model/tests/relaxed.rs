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
    Accepted, BindingChange, BindingEvidence, CHANGED_EXPOSED, CHANGED_MAIN_FILE,
    CandidateDirection, ChangedSite, SelectionOutcome, SelectionTarget, frame_digest,
    pattern_digest, payload_digest, relaxed_digest,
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
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        by_outcome: None,
        binding_changes: None,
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
                Value::Object(vec![
                    ("class".to_owned(), Value::Str(class_str(a.class).to_owned())),
                    ("key".to_owned(), hex(&a.key)),
                    ("relaxed".to_owned(), hex(&a.relaxed)),
                    ("pattern".to_owned(), hex(&a.pattern)),
                    ("changed".to_owned(), Value::Array(changed)),
                    ("strings".to_owned(), Value::Int(i128::from(a.strings))),
                    ("file".to_owned(), b64_or_bytes(&a.file)),
                    ("name".to_owned(), Value::Str(a.name.clone())),
                ])
            })
            .collect(),
    )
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

// spec/verify.md §6.2: binding witnesses extend a verify mismatch in an ignorable section.
#[test]
fn binding_changes_round_trip_and_old_reader() {
    let control = verify_shard(Some(ok_verdict(VerdictKind::Mismatch)), None);
    let mut shard = control.clone();
    let witness = BindingChange {
        key: d(0x99),
        site: u64::MAX,
        evidence: BindingEvidence::Selection {
            slot: 1,
            specialization: d(0x77),
            before: SelectionOutcome {
                target: SelectionTarget::Entity(d(0x42)),
                rewritten: false,
                reversed: false,
            },
            after: SelectionOutcome {
                target: SelectionTarget::Builtin,
                rewritten: true,
                reversed: true,
            },
        },
        before_unit: Some(d(0x43)),
        after_unit: None,
        holder: Some(d(0x44)),
    };
    let candidate = BindingChange {
        key: witness.key,
        site: witness.site,
        evidence: BindingEvidence::Candidate {
            direction: CandidateDirection::Gained,
            key: d(0x45),
        },
        before_unit: None,
        after_unit: Some(d(0x46)),
        holder: None,
    };
    shard.binding_changes = Some(vec![witness, candidate]);
    round_trip(&shard);
    let report = witness.report_json(&shard.observer);
    assert_eq!(report.get("observer"), Some(&Value::Str(shard.observer.to_string())));
    assert_eq!(report.get("finding"), Some(&Value::Str(witness.key.to_string())));
    assert_eq!(report.get("site"), Some(&Value::Int(i128::from(u64::MAX))));
    assert_eq!(report.get("after_unit"), Some(&Value::Null));
    assert_eq!(report.get("kind").unwrap().as_str(), Some("selection"));
    assert_eq!(
        report.get("after").unwrap().get("target").unwrap().get("kind"),
        Some(&Value::Str("builtin".to_owned()))
    );
    let report = candidate.report_json(&shard.observer);
    assert_eq!(report.get("kind").unwrap().as_str(), Some("candidate"));
    assert_eq!(report.get("direction").unwrap().as_str(), Some("gained"));
    assert_eq!(report.get("candidate"), Some(&Value::Str(d(0x45).to_string())));
    assert_eq!(report.get("after_unit"), Some(&Value::Str(d(0x46).to_string())));
    assert!(!BindingChange { after_unit: None, ..candidate }.valid());
    assert!(!BindingChange { before_unit: candidate.after_unit, ..candidate }.valid());

    let bytes = shard.to_bytes();
    let reader = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert_eq!(reader.ids().last(), Some(66));
    let mut old = Writer::new(Shard::KIND, Shard::VERSION);
    for id in reader.ids().filter(|&id| id != 66) {
        old.section(id, reader.section(id).unwrap());
    }
    reader.finish().expect("the older reader skips the new section");
    assert_eq!(old.finish(), control.to_bytes());

    let mut truncated = shard.clone();
    truncated.verdict.as_mut().unwrap().findings.clear();
    let error = Shard::from_json(&truncated.to_json()).unwrap_err().to_string();
    assert!(error.contains("binding change has no stored changed finding"), "{error}");

    let mut duplicate = shard;
    duplicate.binding_changes.as_mut().unwrap().push(witness);
    let error = Shard::from_json(&duplicate.to_json()).unwrap_err().to_string();
    assert!(error.contains("binding_changes coordinates are not strictly ascending"), "{error}");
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
        ChangedSite { index: 1, rows: 1, flags: 4 },
    ];
    let s_flags = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![bad_flags]));
    assert_invalid(&s_flags, "sections.relaxed[0].changed[1]", "unknown flag");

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
