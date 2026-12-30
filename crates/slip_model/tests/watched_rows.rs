//! Tests for the map shard section `watched_rows` (id 37, WP-154 §5.5).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use slip_model::container::{TRAILER_LEN, Writer};
use slip_model::digests::GroupClass;
use slip_model::formats::{content_id, dump, undump};
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::watched::{Seat, Watched, WatchedRecord, WatchedRows, WatchedSpec};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Digest, Outcome, Phase, Shard, Status};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn ok() -> Outcome {
    Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() }
}

fn parse(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap()
}

fn shard_with(phase: Phase, status: Status, watched_rows: Option<WatchedRows>) -> Shard {
    Shard {
        observer: d(0x33),
        phase,
        round: 0,
        outcome: if status == Status::Ok {
            ok()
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
        watched_rows,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    }
}

/// Independent encoder of `watched_rows` (section 37), returning the sealed
/// shard bytes and JSON path -> byte offset map.
fn raw_shard_with_offsets(s: &Shard) -> (Vec<u8>, HashMap<String, usize>) {
    let mut header = Encoder::new();
    header.digest(&s.observer).uv(s.phase as u64).uv(s.round);
    let mut outcome = Encoder::new();
    outcome
        .uv(s.outcome.status as u64)
        .uv(s.outcome.errors)
        .uv(s.outcome.warnings)
        .str(&s.outcome.message);
    let mut counters = Encoder::new();
    counters.count(s.counters.len());
    for c in &s.counters {
        counters.str(&c.name).uv(c.value);
    }
    let mut w = Writer::new(*b"SHRD", Shard::VERSION);
    w.section(1, &header.into_bytes());
    w.section(2, &outcome.into_bytes());
    w.section(4, &counters.into_bytes());

    let mut marks = HashMap::new();
    if let Some(wr) = &s.watched_rows {
        let mut e = Encoder::new();
        let mut local = HashMap::new();
        local.insert("sections.watched_rows".to_owned(), 0usize);
        e.count(wr.strings.len());
        for (i, st) in wr.strings.iter().enumerate() {
            local.insert(format!("sections.watched_rows.strings[{i}]"), e.as_bytes().len());
            e.bytes(st);
        }
        e.count(wr.entries.len());
        for (i, entry) in wr.entries.iter().enumerate() {
            let p = format!("sections.watched_rows.entries[{i}]");
            local.insert(p.clone(), e.as_bytes().len());
            local.insert(format!("{p}.file"), e.as_bytes().len());
            e.uv(entry.file).uv(entry.lo).uv(entry.hi);
            local.insert(format!("{p}.name"), e.as_bytes().len());
            e.uv(entry.name);
            e.count(entry.seats.len());
            for (k, seat) in entry.seats.iter().enumerate() {
                local.insert(format!("{p}.seats[{k}]"), e.as_bytes().len());
                e.uv(seat.class as u64).digest(&seat.key).digest(&seat.digest).uv(seat.off);
            }
            e.count(entry.specs.len());
            for (k, sp) in entry.specs.iter().enumerate() {
                local.insert(format!("{p}.specs[{k}]"), e.as_bytes().len());
                match &sp.spec {
                    None => e.u8(0),
                    Some(id) => e.u8(1).digest(id),
                };
                local.insert(format!("{p}.specs[{k}].display"), e.as_bytes().len());
                e.uv(sp.display);
            }
        }
        let payload = e.into_bytes();
        w.section(37, &payload);
        let bytes = w.finish();
        let base = bytes.len() - TRAILER_LEN - 1 - payload.len();
        for (k, off) in local {
            marks.insert(k, base + off);
        }
        return (bytes, marks);
    }
    (w.finish(), marks)
}

fn reseal(mut bytes: Vec<u8>) -> Vec<u8> {
    let body = bytes.len() - TRAILER_LEN;
    let t = content_digest(&bytes[..body]);
    bytes[body..].copy_from_slice(t.as_bytes());
    bytes
}

fn patch(bytes: &[u8], at: usize, from: u8, to: u8) -> Vec<u8> {
    let mut b = bytes.to_vec();
    assert_eq!(b[at], from);
    b[at] = to;
    reseal(b)
}

fn round_trip(s: &Shard) {
    s.validate().unwrap();
    let bytes = s.to_bytes();
    let (raw_bytes, _) = raw_shard_with_offsets(s);
    assert_eq!(bytes, raw_bytes, "to_bytes agrees with independent encoder");
    let back = Shard::from_bytes(&bytes).unwrap();
    assert_eq!(&back, s);
    let text = dump(&bytes).unwrap();
    let v = parse(&text);
    let from_json = Shard::from_json(&v).unwrap();
    assert_eq!(&from_json, s);
    assert_eq!(undump(&v).unwrap(), bytes);
    assert_eq!(content_id(&bytes).unwrap().as_bytes(), &bytes[bytes.len() - 32..]);
}

fn assert_rejected(s: &Shard, path: &str, want: &str) {
    let err = s.validate().expect_err(want);
    assert!(err.contains(path) && err.contains(want), "validate: {err}");
    let (bytes, marks) = raw_shard_with_offsets(s);
    let off = *marks.get(path).unwrap_or_else(|| panic!("no mark for {path}"));
    let e = Shard::from_bytes(&bytes).expect_err(want);
    assert_eq!((e.kind, e.offset, e.what), (ErrorKind::Malformed, off, want), "binary: {path}");
    let je = Shard::from_json(&s.to_json()).expect_err(want);
    assert_eq!((je.path.as_str(), je.message.as_str()), (path, want), "json: {path}");
}

// Round-trip of empty section, multi-entry section, specs preserved faithfully,
// and `WatchedRows::from_records` merging equal `(file, lo, hi, name, seats)`
// records by taking the sorted union of `specs` (fourth review M2).
#[test]
fn watched_rows_round_trip_and_from_records_merge() {
    // Empty section (no record) is valid.
    round_trip(&shard_with(Phase::Map, Status::Ok, Some(WatchedRows::default())));

    let seat_a = Seat { class: GroupClass::Declared, key: d(0x10), digest: d(0x20), off: 12 };
    let seat_b = Seat { class: GroupClass::Declared, key: d(0x10), digest: d(0x20), off: 24 };

    // Two unseated records with identical (file, lo, hi, name, seats) merge
    // their specs; a third with a seat stays separate; an entry with empty
    // specs is preserved.
    let wr = WatchedRows::from_records(vec![
        WatchedRecord {
            file: b"/s/a.h".to_vec(),
            lo: 10,
            hi: 11,
            name: b"f".to_vec(),
            seats: vec![],
            specs: vec![(Some(d(0x41)), "call<S>".to_owned())],
        },
        WatchedRecord {
            file: b"/s/a.h".to_vec(),
            lo: 10,
            hi: 11,
            name: b"f".to_vec(),
            seats: vec![],
            specs: vec![
                (None, "(lambda)".to_owned()),
                (Some(d(0x42)), "call<X>".to_owned()),
                (Some(d(0x41)), "call<S>".to_owned()), // duplicate deduplicated
            ],
        },
        WatchedRecord {
            file: b"/s/a.h".to_vec(),
            lo: 10,
            hi: 11,
            name: b"f".to_vec(),
            seats: vec![seat_b, seat_a, seat_a], // sorted & deduped
            specs: vec![],                       // empty specs valid
        },
        WatchedRecord {
            file: b"/s/\xffb.h".to_vec(), // non-UTF-8 canonical file path
            lo: 0,
            hi: 3,
            name: b"foo".to_vec(),
            seats: vec![seat_a],
            specs: vec![(Some(d(0x50)), "m<int>".to_owned())],
        },
    ]);
    assert_eq!(wr.entries.len(), 3, "equal records merged into one");
    assert_eq!(wr.entries[0].specs.len(), 3, "merged record holds union of specs");
    assert_eq!(wr.entries[1].seats, vec![seat_a, seat_b]);
    assert!(wr.entries[1].specs.is_empty());
    assert_eq!(wr.entries[2].specs.len(), 1);

    let s = shard_with(Phase::Map, Status::Ok, Some(wr.clone()));
    round_trip(&s);

    // Explicit read-back check that every `specs` entry survives binary & JSON
    // decoding intact (kills any mutation that drops `specs` on read).
    let bytes = s.to_bytes();
    let back = Shard::from_bytes(&bytes).unwrap();
    let got = back.watched_rows.unwrap();
    assert_eq!(got.entries[0].specs, wr.entries[0].specs);
    assert_eq!(got.entries[2].specs, wr.entries[2].specs);

    // WP-154 FR1 (SF4): pin map shard golden with section 37 `watched_rows`.
    let text = dump(&bytes).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/shard-watched-rows.json");
    if std::env::var_os("SLIP_BLESS").is_some() {
        fs::write(&path, &text).unwrap();
    } else {
        let expected = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}; run with SLIP_BLESS=1 to create", path.display()));
        assert_eq!(
            text, expected,
            "shard-watched-rows.json differs from its golden; SLIP_BLESS=1 rewrites it"
        );
    }
    assert_eq!(undump(&parse(&text)).unwrap(), bytes);
    assert_eq!(Shard::from_json(&parse(&text)).unwrap(), s);
}

// Every invariant check of `watched_rows` (WP-154 §5.5), verified in binary
// (exact offset), JSON (exact path) and `validate()`.
#[test]
#[allow(clippy::too_many_lines, reason = "one assertion per invariant row of watched_rows")]
fn watched_rows_rejects_every_violation() {
    // Strings sorted: 0 = "/a", 1 = "S<int>", 2 = "f".
    let sample = || WatchedRows {
        strings: vec![b"/a".to_vec(), b"S<int>".to_vec(), b"f".to_vec()],
        entries: vec![Watched {
            file: 0,
            lo: 1,
            hi: 2,
            name: 2,
            seats: vec![Seat { class: GroupClass::Declared, key: d(1), digest: d(2), off: 5 }],
            specs: vec![WatchedSpec { spec: Some(d(3)), display: 1 }],
        }],
    };
    let map = |w: WatchedRows| shard_with(Phase::Map, Status::Ok, Some(w));
    round_trip(&map(sample()));

    // Phase / status.
    assert_rejected(
        &shard_with(Phase::Verify, Status::Ok, Some(WatchedRows::default())),
        "sections.watched_rows",
        "a watched_rows section in a shard whose phase is not map",
    );
    assert_rejected(
        &shard_with(Phase::Map, Status::Diagnosed, Some(WatchedRows::default())),
        "sections.watched_rows",
        "a watched_rows section in a shard whose status is not ok",
    );

    // Unlisted GroupClass (3) on seat.
    let s = map(sample());
    let (bytes, marks) = raw_shard_with_offsets(&s);
    let seat_off = marks["sections.watched_rows.entries[0].seats[0]"];
    let e = Shard::from_bytes(&patch(&bytes, seat_off, 0, 3)).unwrap_err();
    assert_eq!(
        (e.kind, e.offset, e.what),
        (ErrorKind::Malformed, seat_off, "unlisted GroupClass value")
    );

    // Strings not strictly ascending (unsorted and duplicate).
    assert_rejected(
        &map(WatchedRows {
            strings: vec![b"f".to_vec(), b"/a".to_vec()],
            entries: vec![Watched { file: 1, lo: 0, hi: 1, name: 0, seats: vec![], specs: vec![] }],
        }),
        "sections.watched_rows.strings[1]",
        "strings are not strictly ascending",
    );
    assert_rejected(
        &map(WatchedRows {
            strings: vec![b"/a".to_vec(), b"/a".to_vec(), b"f".to_vec()],
            entries: vec![Watched { file: 0, lo: 0, hi: 1, name: 2, seats: vec![], specs: vec![] }],
        }),
        "sections.watched_rows.strings[1]",
        "strings are not strictly ascending",
    );

    // Unreferenced string in `strings`.
    assert_rejected(
        &map(WatchedRows {
            strings: vec![b"/a".to_vec(), b"f".to_vec(), b"unused".to_vec()],
            entries: vec![Watched { file: 0, lo: 0, hi: 1, name: 1, seats: vec![], specs: vec![] }],
        }),
        "sections.watched_rows.strings[2]",
        "an unreferenced string in strings",
    );

    // String index past table: file, name, display.
    let mut w = sample();
    w.entries[0].file = 3;
    assert_rejected(&map(w), "sections.watched_rows.entries[0].file", "file index is past strings");

    let mut w = sample();
    w.entries[0].name = 3;
    assert_rejected(&map(w), "sections.watched_rows.entries[0].name", "name index is past strings");

    let mut w = sample();
    w.entries[0].specs[0].display = 3;
    assert_rejected(
        &map(w),
        "sections.watched_rows.entries[0].specs[0].display",
        "display index is past strings",
    );

    // File not canonical / root.
    assert_rejected(
        &map(WatchedRows {
            strings: vec![b"a.h".to_vec(), b"f".to_vec()],
            entries: vec![Watched { file: 0, lo: 0, hi: 1, name: 1, seats: vec![], specs: vec![] }],
        }),
        "sections.watched_rows.entries[0].file",
        "not a canonical absolute path",
    );
    assert_rejected(
        &map(WatchedRows {
            strings: vec![b"/".to_vec(), b"f".to_vec()],
            entries: vec![Watched { file: 0, lo: 0, hi: 1, name: 1, seats: vec![], specs: vec![] }],
        }),
        "sections.watched_rows.entries[0].file",
        "the root / is not a file",
    );

    // lo >= hi.
    let mut w = sample();
    w.entries[0].lo = 2;
    w.entries[0].hi = 2;
    assert_rejected(&map(w), "sections.watched_rows.entries[0]", "lo is not below hi");

    let mut w = sample();
    w.entries[0].lo = 3;
    w.entries[0].hi = 2;
    assert_rejected(&map(w), "sections.watched_rows.entries[0]", "lo is not below hi");

    // Name not plain identifier.
    assert_rejected(
        &map(WatchedRows {
            strings: vec![b"/a".to_vec(), b"class".to_vec()],
            entries: vec![Watched { file: 0, lo: 0, hi: 5, name: 1, seats: vec![], specs: vec![] }],
        }),
        "sections.watched_rows.entries[0].name",
        "name is not a plain identifier",
    );

    // Display not valid UTF-8.
    assert_rejected(
        &map(WatchedRows {
            strings: vec![b"/a".to_vec(), b"f".to_vec(), b"\xff".to_vec()],
            entries: vec![Watched {
                file: 0,
                lo: 0,
                hi: 1,
                name: 1,
                seats: vec![],
                specs: vec![WatchedSpec { spec: Some(d(1)), display: 2 }],
            }],
        }),
        "sections.watched_rows.entries[0].specs[0].display",
        "display is not UTF-8",
    );

    // Seats not strictly ascending (unsorted and duplicate).
    let seat1 = Seat { class: GroupClass::Declared, key: d(1), digest: d(2), off: 5 };
    let seat2 = Seat { class: GroupClass::Declared, key: d(1), digest: d(2), off: 10 };
    let mut w = sample();
    w.entries[0].seats = vec![seat2, seat1];
    assert_rejected(
        &map(w),
        "sections.watched_rows.entries[0].seats[1]",
        "seats are not strictly ascending",
    );
    let mut w = sample();
    w.entries[0].seats = vec![seat1, seat1];
    assert_rejected(
        &map(w),
        "sections.watched_rows.entries[0].seats[1]",
        "seats are not strictly ascending",
    );

    // Specs not strictly ascending (unsorted and duplicate).
    let mut w = sample();
    w.entries[0].specs = vec![
        WatchedSpec { spec: Some(d(4)), display: 1 },
        WatchedSpec { spec: Some(d(3)), display: 1 },
    ];
    assert_rejected(
        &map(w),
        "sections.watched_rows.entries[0].specs[1]",
        "specs are not strictly ascending",
    );
    let mut w = sample();
    w.entries[0].specs = vec![
        WatchedSpec { spec: Some(d(3)), display: 1 },
        WatchedSpec { spec: Some(d(3)), display: 1 },
    ];
    assert_rejected(
        &map(w),
        "sections.watched_rows.entries[0].specs[1]",
        "specs are not strictly ascending",
    );

    // Entries not strictly ascending (out of order AND equal `(file, lo, hi, name, seats)`
    // even when their `specs` differ!).
    let mut w = sample();
    let e0 = w.entries[0].clone();
    let mut e1 = e0.clone();
    e1.lo = 5;
    e1.hi = 6;
    w.entries = vec![e1, e0];
    assert_rejected(
        &map(w),
        "sections.watched_rows.entries[1]",
        "entries are not strictly ascending by (file, lo, hi, name, seats)",
    );

    // Two records with EQUAL `(file, lo, hi, name, seats)` and different `specs` MUST be rejected!
    let mut w = sample();
    let mut dup = w.entries[0].clone();
    dup.specs = vec![WatchedSpec { spec: Some(d(9)), display: 1 }];
    w.entries.push(dup);
    assert_rejected(
        &map(w),
        "sections.watched_rows.entries[1]",
        "entries are not strictly ascending by (file, lo, hi, name, seats)",
    );
}
