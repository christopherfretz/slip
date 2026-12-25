//! Section 54 (`relaxed`; 42 and 45 retired) of a verify shard (`spec/model.md` §8.11; work packages
//! WP-187 and WP-799): binary and JSON round-trips, reader guards, exact file offsets and
//! JSON paths, and confirmation that unassigned section IDs are refused as
//! `UnknownSection`.

use slip_model::agreement::Binding;
use slip_model::container::{Reader, Writer};
use slip_model::digests::{Digests, GroupClass, SCHEME, tu_digest};
use slip_model::formats::{MESSAGE_MAX, dump, undump};
use slip_model::json::Value;
use slip_model::names::Names;
use slip_model::relaxed::{
    Accepted, CHANGED_EXPOSED, CHANGED_MAIN_FILE, CHANGED_STRING, ChangedSite, DifferingRow,
    Relaxed, RowHolder, RowSites, frame_digest, pattern_digest, payload_digest, relaxed_digest,
    text_digest,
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
        texts: Vec::new(),
        file: b"/src/a.h".to_vec(),
        name: "f<T>".to_owned(),
    }
}

/// A row that both images have, with a place in each.
fn sample_row(key: u8) -> DifferingRow {
    let holder = RowHolder {
        units: vec![d(0x41), d(0x42)],
        file: b"/src/a.h".to_vec(),
        line: 7,
        compiled: true,
        symbol: "_Z1fv".to_owned(),
    };
    let sites = RowSites { further: false, unknown: String::new(), holders: vec![holder] };
    DifferingRow {
        key: d(key),
        kind: FindingKind::DerivedChanged,
        file: b"/src/b.h".to_vec(),
        name: "bindings in the match of S for [T = int]".to_owned(),
        pre: Some(sites.clone()),
        post: Some(sites),
    }
}

fn unknown_sites(why: &str) -> RowSites {
    RowSites { further: false, unknown: why.to_owned(), holders: Vec::new() }
}

fn verify_shard(verdict: Option<Verdict>, accepted: Option<Vec<Accepted>>) -> Shard {
    shard_with(verdict, accepted.map(|accepted| Relaxed { accepted, rows: Vec::new() }))
}

fn shard_with(verdict: Option<Verdict>, relaxed: Option<Relaxed>) -> Shard {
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

fn encode_relaxed_payload(x: &Relaxed) -> Vec<u8> {
    let sites = |e: &mut Encoder, s: &Option<RowSites>| {
        e.u8(u8::from(s.is_some()));
        let Some(s) = s else { return };
        e.u8(u8::from(s.further)).str(&s.unknown).count(s.holders.len());
        for h in &s.holders {
            e.count(h.units.len());
            for u in &h.units {
                e.digest(u);
            }
            e.bytes(&h.file).uv(h.line).u8(u8::from(h.compiled)).str(&h.symbol);
        }
    };
    let mut e = Encoder::new();
    e.count(x.accepted.len());
    for a in &x.accepted {
        e.uv(a.class as u64).digest(&a.key).digest(&a.relaxed).digest(&a.pattern);
        e.count(a.changed.len());
        for c in &a.changed {
            e.uv(c.index).uv(c.rows).uv(c.flags);
        }
        e.uv(a.strings).count(a.texts.len());
        for (before, after) in &a.texts {
            e.digest(before).digest(after);
        }
        e.bytes(&a.file).str(&a.name);
    }
    e.count(x.rows.len());
    for r in &x.rows {
        // `derived_changed` is 4 (`spec/model.md` §8.2).
        assert_eq!(r.kind, FindingKind::DerivedChanged);
        e.digest(&r.key).uv(4).bytes(&r.file).str(&r.name);
        sites(&mut e, &r.pre);
        sites(&mut e, &r.post);
    }
    e.into_bytes()
}

fn hex(d: &Digest) -> Value {
    Value::Str(d.to_string())
}

fn object(members: Vec<(&str, Value)>) -> Value {
    Value::Object(members.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn int(n: u64) -> Value {
    Value::Int(i128::from(n))
}

/// A path as a valid shard's JSON writes it.
fn path(b: &[u8]) -> Value {
    let entry = Accepted { file: b.to_vec(), ..sample_entry(GroupClass::Declared, 0x01) };
    let json = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![entry])).to_json();
    let member = |v: &Value, name: &str| {
        let Value::Object(o) = v else { unreachable!() };
        o.iter().find(|(k, _)| k == name).unwrap().1.clone()
    };
    let Value::Array(entries) = member(&member(&member(&json, "sections"), "relaxed"), "accepted")
    else {
        unreachable!()
    };
    member(&entries[0], "file")
}

fn json_relaxed(x: &Relaxed) -> Value {
    let accepted = |a: &Accepted| {
        let class = match a.class {
            GroupClass::Declared => "declared",
            GroupClass::Derived => "derived",
            GroupClass::Tu => "tu",
        };
        let changed = |c: &ChangedSite| {
            object(vec![("index", int(c.index)), ("rows", int(c.rows)), ("flags", int(c.flags))])
        };
        let text = |(b, a): &(Digest, Digest)| object(vec![("before", hex(b)), ("after", hex(a))]);
        object(vec![
            ("class", Value::Str(class.to_owned())),
            ("key", hex(&a.key)),
            ("relaxed", hex(&a.relaxed)),
            ("pattern", hex(&a.pattern)),
            ("changed", Value::Array(a.changed.iter().map(changed).collect())),
            ("strings", int(a.strings)),
            ("texts", Value::Array(a.texts.iter().map(text).collect())),
            ("file", path(&a.file)),
            ("name", Value::Str(a.name.clone())),
        ])
    };
    let holder = |h: &RowHolder| {
        object(vec![
            ("units", Value::Array(h.units.iter().map(hex).collect())),
            ("file", path(&h.file)),
            ("line", int(h.line)),
            ("compiled", Value::Bool(h.compiled)),
            ("symbol", Value::Str(h.symbol.clone())),
        ])
    };
    let sites = |s: &Option<RowSites>| {
        s.as_ref().map_or(Value::Null, |s| {
            object(vec![
                ("further", Value::Bool(s.further)),
                ("unknown", Value::Str(s.unknown.clone())),
                ("holders", Value::Array(s.holders.iter().map(holder).collect())),
            ])
        })
    };
    let row = |r: &DifferingRow| {
        object(vec![
            ("key", hex(&r.key)),
            ("kind", Value::Str("derived_changed".to_owned())),
            ("file", path(&r.file)),
            ("name", Value::Str(r.name.clone())),
            ("pre", sites(&r.pre)),
            ("post", sites(&r.post)),
        ])
    };
    object(vec![
        ("accepted", Value::Array(x.accepted.iter().map(accepted).collect())),
        ("rows", Value::Array(x.rows.iter().map(row).collect())),
    ])
}

/// Builds binary and JSON forms of a shard whose only invalidity is in `relaxed`
/// by encoding the valid base shard (without `relaxed`) and splicing section 54 in.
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
    w.section(54, &encode_relaxed_payload(&entries));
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
    // Two literals that change alike are two texts; one may have none.
    let changed = (text_digest(b"legacy::x"), text_digest(b"acme::x"));
    e2.texts = vec![changed, changed];
    e2.file = b"/src/b.cpp".to_vec();
    e2.name = "g()".to_owned();
    let e3 = sample_entry(GroupClass::Tu, 0x01);

    let s = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![e1, e2, e3]));
    round_trip(&s);

    // Also valid with Mismatch verdict.
    let s_mis = shard_with(Some(ok_verdict(VerdictKind::Mismatch)), s.relaxed.clone());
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
    assert_invalid(&s, "sections.relaxed.accepted[1]", "strictly ascending by (class, key)");

    // Duplicate (class, key).
    let dup = verify_shard(
        Some(ok_verdict(VerdictKind::Verified)),
        Some(vec![
            sample_entry(GroupClass::Declared, 0x10),
            sample_entry(GroupClass::Declared, 0x10),
        ]),
    );
    assert_invalid(&dup, "sections.relaxed.accepted[1]", "strictly ascending by (class, key)");

    // Entry with empty changed AND strings == 0.
    let mut zero = sample_entry(GroupClass::Declared, 0x10);
    zero.changed.clear();
    zero.strings = 0;
    let s_zero = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![zero]));
    assert_invalid(&s_zero, "sections.relaxed.accepted[0]", "no changed set site and strings is 0");

    // Non-ascending changed indices (duplicate and descending).
    let mut bad_idx = sample_entry(GroupClass::Declared, 0x10);
    bad_idx.changed = vec![
        ChangedSite { index: 2, rows: 1, flags: CHANGED_EXPOSED },
        ChangedSite { index: 2, rows: 1, flags: CHANGED_EXPOSED },
    ];
    let s_idx = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![bad_idx]));
    assert_invalid(
        &s_idx,
        "sections.relaxed.accepted[0].changed[1]",
        "strictly ascending by index",
    );

    // WP-189 FR2: a changed site's flags outside CHANGED_FLAGS.
    let mut bad_flags = sample_entry(GroupClass::Declared, 0x10);
    bad_flags.changed = vec![
        ChangedSite { index: 0, rows: 1, flags: CHANGED_EXPOSED | CHANGED_MAIN_FILE },
        ChangedSite { index: 1, rows: 1, flags: 16 },
    ];
    let s_flags = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![bad_flags]));
    assert_invalid(&s_flags, "sections.relaxed.accepted[0].changed[1]", "unknown flag");

    // WP-526: a string site has no flag of a set site, and is counted.
    for (flag, strings, at, what) in [
        (CHANGED_EXPOSED, 1, "sections.relaxed.accepted[0].changed[0]", "a flag of a set site"),
        (CHANGED_MAIN_FILE, 1, "sections.relaxed.accepted[0].changed[0]", "a flag of a set site"),
        (0, 0, "sections.relaxed.accepted[0]", "more string sites than strings"),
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
    assert_invalid(&s_long, "sections.relaxed.accepted[0].name", "longer than 4096 bytes");
}

#[test]
fn unassigned_section_ids_are_unknown() {
    // Take a valid shard's sections and append clearly unassigned critical section ids
    // (id 30 is permanently unassigned; ids 42 and 45 are retired, `relaxed`
    // before `ChangedSite::flags` and before the texts; id 63 is the top critical id (< 64) and unassigned).
    // Do not pin ids 38..=41 so parallel packages can assign them without conflict.
    let base = verify_shard(Some(ok_verdict(VerdictKind::Verified)), None);
    let bin = base.to_bytes();
    let reader = Reader::open(&bin, Shard::KIND, Shard::VERSION).unwrap();
    let existing: Vec<(u64, Vec<u8>)> =
        (1u64..=54).filter_map(|id| reader.section(id).map(|p| (id, p.to_vec()))).collect();
    for id in [30u64, 42u64, 45u64, 63u64] {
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
/// sections 44 (`ownership_pending`) and 54 (`relaxed`) in one verify shard
/// survive the binary, JSON and dump/undump round trips, in ascending id order
/// (the writer refuses an id out of order: kills a swap of the two sections'
/// encoding order).
#[test]
fn sections_44_and_54_round_trip_in_one_shard() {
    let mut s = verify_shard(
        Some(ok_verdict(VerdictKind::Verified)),
        Some(vec![
            sample_entry(GroupClass::Declared, 0x30),
            sample_entry(GroupClass::Declared, 0x31),
        ]),
    );
    if let Some(r) = s.relaxed.as_mut() {
        r.accepted[1].changed[0].flags = CHANGED_EXPOSED | CHANGED_MAIN_FILE;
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
    let (at44, at54) = (
        ids.iter().position(|&i| i == 44).expect("44"),
        ids.iter().position(|&i| i == 54).expect("54"),
    );
    assert!(at44 < at54 && !ids.contains(&42) && !ids.contains(&45), "{ids:?}");
    let text = dump(&bytes).expect("dump");
    assert!(text.contains("\"ownership_pending\"") && text.contains("\"relaxed\""), "{text}");
}

fn rows_shard(rows: Vec<DifferingRow>) -> Shard {
    let relaxed = Relaxed { accepted: Vec::new(), rows };
    shard_with(Some(ok_verdict(VerdictKind::Mismatch)), Some(relaxed))
}

#[test]
fn differing_rows_round_trip_with_and_without_accepted_pairs() {
    let mut one_sided = sample_row(0x20);
    one_sided.pre = None;
    // A place that no unit of a function holds, and a row that can have further
    // places than those recorded.
    let mut open = sample_row(0x30);
    open.pre = Some(unknown_sites("place/no-holder-unit"));
    let post = open.post.as_mut().unwrap();
    post.further = true;
    let mut second = post.holders[0].clone();
    second.units = vec![d(0x43)];
    second.compiled = false;
    second.symbol = String::new();
    post.holders.push(second);
    let rows = vec![sample_row(0x10), one_sided, open];
    round_trip(&rows_shard(rows.clone()));

    let accepted = vec![sample_entry(GroupClass::Declared, 0x10)];
    let both = shard_with(
        Some(ok_verdict(VerdictKind::Mismatch)),
        Some(Relaxed { accepted: accepted.clone(), rows }),
    );
    round_trip(&both);
    assert_eq!(both.relaxed_pairs(), accepted);
}

/// The spliced forms of the tests below are those that the writer writes.
#[test]
fn the_written_forms_are_the_ones_of_the_spec() {
    let mut entry = sample_entry(GroupClass::Declared, 0x10);
    entry.strings = 1;
    entry.texts = vec![(text_digest(b"a"), text_digest(b"b"))];
    let mut row = sample_row(0x10);
    row.pre = Some(unknown_sites("place/no-holder-unit"));
    let s = shard_with(
        Some(ok_verdict(VerdictKind::Mismatch)),
        Some(Relaxed { accepted: vec![entry], rows: vec![row, sample_row(0x20)] }),
    );
    let (bin, json) = splice_relaxed(&s);
    assert_eq!(s.to_bytes(), bin);
    assert_eq!(Shard::from_json(&json).expect("the spliced JSON"), s);
}

#[test]
fn rejects_texts_that_are_not_those_of_the_strings() {
    let [a, b] = [text_digest(b"a"), text_digest(b"b")];
    for (strings, texts) in [(1, vec![(a, b), (a, b)]), (2, vec![(a.max(b), a), (a.min(b), a)])] {
        let mut entry = sample_entry(GroupClass::Declared, 0x10);
        entry.strings = strings;
        entry.texts = texts;
        let s = verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![entry]));
        assert_invalid(&s, "sections.relaxed.accepted[0]", "more texts than strings");
    }
    // A literal without a recorded text is no error: nothing rests on it.
    let mut entry = sample_entry(GroupClass::Declared, 0x10);
    entry.strings = 1;
    round_trip(&verify_shard(Some(ok_verdict(VerdictKind::Verified)), Some(vec![entry])));
}

/// Makes a valid row invalid.
type Break = fn(&mut DifferingRow);

#[test]
fn rejects_differing_rows_that_say_nothing_or_two_things() {
    let verified = shard_with(
        Some(ok_verdict(VerdictKind::Verified)),
        Some(Relaxed { accepted: Vec::new(), rows: vec![sample_row(0x10)] }),
    );
    assert_invalid(&verified, "sections.relaxed.rows[0]", "verdict that is not mismatch");

    for keys in [[0x20, 0x10], [0x10, 0x10]] {
        let s = rows_shard(keys.map(sample_row).to_vec());
        assert_invalid(&s, "sections.relaxed.rows[1]", "strictly ascending by key");
    }

    let cases: [(Break, &str); 9] = [
        (|r| (r.pre, r.post) = (None, None), "stands in neither image"),
        (|r| r.pre.as_mut().unwrap().holders.clear(), "not either holders or a reason"),
        (|r| r.post.as_mut().unwrap().unknown = "x".to_owned(), "not either holders or a reason"),
        (|r| r.post = Some(unknown_sites(&"x".repeat(MESSAGE_MAX + 1))), "longer than 4096 bytes"),
        (|r| r.name = "a".repeat(MESSAGE_MAX + 1), "longer than 4096 bytes"),
        (
            |r| {
                let holders = &mut r.pre.as_mut().unwrap().holders;
                holders.push(holders[0].clone());
            },
            "holders of a differing row are not strictly ascending",
        ),
        (|r| r.pre.as_mut().unwrap().holders[0].units.clear(), "units of a holder are empty"),
        (|r| r.pre.as_mut().unwrap().holders[0].units.reverse(), "not strictly ascending"),
        (
            |r| r.post.as_mut().unwrap().holders[0].symbol = "a".repeat(MESSAGE_MAX + 1),
            "the symbol of a holder is longer",
        ),
    ];
    for (make, what) in cases {
        let mut row = sample_row(0x20);
        make(&mut row);
        assert_invalid(&rows_shard(vec![sample_row(0x10), row]), "sections.relaxed.rows[1]", what);
    }
}
