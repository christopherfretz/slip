//! Section 43 (`owned_lists`) of a map shard, the content-addressed
//! `OwnedList` blob format (`spec/model.md` §8, §8.12), and the standalone
//! `Ownership` v3 blob codec (`spec/edits.md` §2.1, `spec/exec.md` §5.2;
//! work package WP-172 stage 1).
//!
//! Covers: round trips, goldens (`owned-list.bin`, `owned-list.json`,
//! `shard-owned-lists.json`), every reader row with exact byte offset and
//! JSON path, format rule, property round-trip test `decode(encode(x)) == x`,
//! byte-level corruption/truncation resilience, and standalone `Ownership` v3
//! blob validation.

use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use slip_model::container::{HEADER_LEN, TRAILER_LEN, Writer};
use slip_model::digests::SCHEME;
use slip_model::formats::{JsonFormError, MESSAGE_MAX, content_id, dump, undump};
use slip_model::json::{self, Value};
use slip_model::keys::{Key, KeyKind, Name, Parent};
use slip_model::owned_lists::{Entry, OwnedList, OwnedLists, Space, decode, encode};
use slip_model::transform::Ownership;
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Digest, Outcome, Phase, Shard, Status};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn d2(a: u8, b: u8) -> Digest {
    let mut bytes = [0u8; 32];
    bytes[0] = a;
    bytes[31] = b;
    Digest(bytes)
}

fn parse(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap()
}

fn golden(name: &str, actual: &[u8]) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name);
    if std::env::var_os("SLIP_BLESS").is_some() {
        fs::write(&path, actual).unwrap();
        eprintln!("blessed {}", path.display());
        return;
    }
    let expected = fs::read(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; run with SLIP_BLESS=1 to create", path.display()));
    assert_eq!(
        actual,
        expected.as_slice(),
        "{name} differs from its golden; SLIP_BLESS=1 rewrites"
    );
}

fn map_shard(owned_lists: Option<OwnedLists>) -> Shard {
    Shard {
        observer: d(0x44),
        phase: Phase::Map,
        round: 0,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: None,
        counters: Vec::new(),
        digests: None,
        surplus: None,
        verdict: None,
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
        negatives: None,
        found: None,
        rebuilt_use: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists,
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

/// Builds a `SHRD` container directly from raw section payloads (so invalid
/// shards can be encoded and checked at exact file offsets).
fn raw_shard(s: &Shard) -> Vec<u8> {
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
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    w.section(1, header.as_bytes());
    w.section(2, outcome.as_bytes());
    w.section(4, counters.as_bytes());
    if let Some(ol) = &s.owned_lists {
        let mut o = Encoder::new();
        o.digest(&ol.files).count(ol.lists.len());
        for id in &ol.lists {
            o.digest(id);
        }
        w.section(43, o.as_bytes());
    }
    w.finish()
}

/// File offset of section `id`'s payload in a container `bytes`.
fn payload_at(bytes: &[u8], want: u64) -> usize {
    fn uv(bytes: &[u8], at: &mut usize) -> u64 {
        let (mut v, mut shift) = (0u64, 0);
        loop {
            let b = bytes[*at];
            *at += 1;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return v;
            }
            shift += 7;
        }
    }
    let mut at = HEADER_LEN;
    loop {
        let id = uv(bytes, &mut at);
        assert_ne!(id, 0, "section {want} not found");
        let len = usize::try_from(uv(bytes, &mut at)).unwrap();
        if id == want {
            return at;
        }
        at += len;
    }
}

fn ns_key(parent: Parent, name: Name) -> Key {
    Key { kind: KeyKind::Namespace, parent, name, disc: None }
}

fn sample_list() -> OwnedList {
    let acme = ns_key(Parent::Root, Name::Identifier(b"acme".to_vec()));
    let detail = ns_key(Parent::Unit(acme.id()), Name::Identifier(b"detail".to_vec()));
    let anon = ns_key(Parent::Unit(detail.id()), Name::Anonymous);
    let mut spaces = vec![
        Space {
            space: acme,
            opened: true,
            wide: vec![
                Entry { key: d(0x10), line: 3, column: 5, name: "acme::f(int)".to_owned() },
                Entry { key: d(0x20), line: 4, column: 8, name: "acme::S".to_owned() },
            ],
            local: vec![Entry {
                key: d(0x30),
                line: 5,
                column: 12,
                name: "acme::helper()".to_owned(),
            }],
        },
        Space { space: detail, opened: false, wide: Vec::new(), local: Vec::new() },
        Space {
            space: anon,
            opened: true,
            wide: Vec::new(),
            local: vec![Entry {
                key: d(0x40),
                line: 8,
                column: 5,
                name: "acme::detail::(anonymous namespace)::k".to_owned(),
            }],
        },
    ];
    spaces.sort_by_key(|sp| sp.space.id());
    OwnedList { scheme: SCHEME, file: b"/src/own/a.h".to_vec(), spaces }
}

#[derive(Default)]
struct RawSpaceAt {
    start: usize,
    wide: Vec<usize>,
    wide_line: Vec<usize>,
    wide_name: Vec<usize>,
    local: Vec<usize>,
    local_line: Vec<usize>,
    local_name: Vec<usize>,
}

#[derive(Default)]
struct RawListAt {
    file: usize,
    spaces_list: usize,
    spaces: Vec<RawSpaceAt>,
}

fn raw_list(format: u64, list: &OwnedList) -> (Vec<u8>, RawListAt) {
    let mut e = Encoder::new();
    let mut at = RawListAt::default();
    e.uv(format).uv(list.scheme);
    at.file = e.as_bytes().len();
    e.bytes(&list.file);
    at.spaces_list = e.as_bytes().len();
    e.count(list.spaces.len());
    for sp in &list.spaces {
        let mut sat = RawSpaceAt { start: e.as_bytes().len(), ..RawSpaceAt::default() };
        sp.space.encode(&mut e);
        e.bool(sp.opened).count(sp.wide.len());
        for entry in &sp.wide {
            sat.wide.push(e.as_bytes().len());
            e.digest(&entry.key);
            sat.wide_line.push(e.as_bytes().len());
            e.uv(entry.line).uv(entry.column);
            sat.wide_name.push(e.as_bytes().len());
            e.str(&entry.name);
        }
        e.count(sp.local.len());
        for entry in &sp.local {
            sat.local.push(e.as_bytes().len());
            e.digest(&entry.key);
            sat.local_line.push(e.as_bytes().len());
            e.uv(entry.line).uv(entry.column);
            sat.local_name.push(e.as_bytes().len());
            e.str(&entry.name);
        }
        at.spaces.push(sat);
    }
    (e.into_bytes(), at)
}

// ---------------------------------------------------------------------------
// Section 43 (spec/model.md §8, §8.11)

#[test]
fn section_43_round_trip_and_golden() {
    let files = d(0xaa);
    for lists in [vec![], vec![d(0x11)], vec![d(0x11), d(0x22), d(0xff)]] {
        let s = map_shard(Some(OwnedLists { files, lists }));
        s.validate().unwrap();
        let bytes = s.to_bytes();
        assert_eq!(bytes, raw_shard(&s));
        let back = Shard::from_bytes(&bytes).unwrap();
        assert_eq!(back, s);
        let text = dump(&bytes).unwrap();
        let v = parse(&text);
        assert_eq!(Shard::from_json(&v).unwrap(), s);
        assert_eq!(undump(&v).unwrap(), bytes);
        assert_eq!(content_id(&bytes).unwrap().as_bytes(), &bytes[bytes.len() - TRAILER_LEN..]);
    }
    let s = map_shard(Some(OwnedLists { files, lists: vec![d(0x11), d(0x22)] }));
    let text = dump(&s.to_bytes()).unwrap();
    golden("shard-owned-lists.json", text.as_bytes());
}

#[test]
fn section_43_invariants() {
    let files = d(0xaa);

    // 1. Phase != map.
    let mut shard = map_shard(Some(OwnedLists { files, lists: vec![d(0x11)] }));
    shard.phase = Phase::Verify;
    let bytes = raw_shard(&shard);
    let payload_off = payload_at(&bytes, 43);
    let err = Shard::from_bytes(&bytes).unwrap_err();
    assert_eq!((err.kind, err.offset), (ErrorKind::Malformed, payload_off), "{err}");
    assert_eq!(err.what, "an owned_lists section in a shard whose phase is not map");
    let json_err = Shard::from_json(&shard.to_json()).unwrap_err();
    assert_eq!(
        json_err,
        JsonFormError { path: "sections.owned_lists".into(), message: err.what.into() }
    );
    assert_eq!(
        shard.validate().unwrap_err(),
        "sections.owned_lists: an owned_lists section in a shard whose phase is not map"
    );

    // 2. Status != ok (diagnosed, rejected, failed).
    for status in [Status::Diagnosed, Status::Rejected, Status::Failed] {
        let mut bad_shard = map_shard(Some(OwnedLists { files, lists: vec![] }));
        bad_shard.outcome = Outcome { status, errors: 1, warnings: 0, message: "err".to_owned() };
        let raw = raw_shard(&bad_shard);
        let off = payload_at(&raw, 43);
        let wire_err = Shard::from_bytes(&raw).unwrap_err();
        assert_eq!((wire_err.kind, wire_err.offset), (ErrorKind::Malformed, off), "{wire_err}");
        assert_eq!(wire_err.what, "an owned_lists section in a shard whose status is not ok");
        let jerr = Shard::from_json(&bad_shard.to_json()).unwrap_err();
        assert_eq!(
            jerr,
            JsonFormError { path: "sections.owned_lists".into(), message: wire_err.what.into() }
        );
    }

    // 3. List ids unsorted or duplicated.
    for bad in [vec![d(0x22), d(0x11)], vec![d(0x11), d(0x22), d(0x22)]] {
        let idx = bad.len() - 1;
        let bad_shard = map_shard(Some(OwnedLists { files, lists: bad }));
        let raw = raw_shard(&bad_shard);
        let off = payload_at(&raw, 43);
        let wire_err = Shard::from_bytes(&raw).unwrap_err();
        // 32 bytes files + 1 byte count + idx * 32 bytes.
        assert_eq!(
            (wire_err.kind, wire_err.offset),
            (ErrorKind::Malformed, off + 32 + 1 + idx * 32),
            "{wire_err}"
        );
        assert_eq!(wire_err.what, "owned_lists blob ids are not strictly ascending");
        let jerr = Shard::from_json(&bad_shard.to_json()).unwrap_err();
        assert_eq!(
            jerr,
            JsonFormError {
                path: format!("sections.owned_lists.lists[{idx}]"),
                message: wire_err.what.into(),
            }
        );
    }

    // Order of checks: phase before status before list ordering.
    let mut ordered = map_shard(Some(OwnedLists { files, lists: vec![d(0x22), d(0x11)] }));
    ordered.phase = Phase::Verify;
    ordered.outcome =
        Outcome { status: Status::Diagnosed, errors: 1, warnings: 0, message: "e".into() };
    let wire_err = Shard::from_bytes(&raw_shard(&ordered)).unwrap_err();
    assert_eq!(wire_err.what, "an owned_lists section in a shard whose phase is not map");
}

// ---------------------------------------------------------------------------
// OwnedList blob format (spec/model.md §8.11)

#[test]
fn owned_list_round_trip_and_goldens() {
    let x = sample_list();
    x.validate().unwrap();
    let bytes = encode(&x);
    assert_eq!(bytes, raw_list(OwnedList::FORMAT, &x).0);
    golden("owned-list.bin", &bytes);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, x);
    let text = json::write_pretty(&x.to_json()).unwrap();
    golden("owned-list.json", text.as_bytes());
    let from_json = OwnedList::from_json(&parse(&text)).unwrap();
    assert_eq!(from_json, x);
    assert_eq!(from_json.to_bytes(), bytes);

    // Non-UTF-8 canonical file path round-trips.
    let non_utf8 = OwnedList {
        scheme: SCHEME,
        file: vec![b'/', 0xff, b'a'],
        spaces: vec![Space {
            space: ns_key(Parent::Root, Name::Identifier(b"n".to_vec())),
            opened: true,
            wide: Vec::new(),
            local: Vec::new(),
        }],
    };
    non_utf8.validate().unwrap();
    assert_eq!(decode(&encode(&non_utf8)).unwrap(), non_utf8);
    assert_eq!(OwnedList::from_json(&non_utf8.to_json()).unwrap(), non_utf8);
}

#[test]
fn owned_list_format_rule() {
    let list = sample_list();
    for bad_fmt in [0u64, 2, 99] {
        let (bytes, _) = raw_list(bad_fmt, &list);
        let err = decode(&bytes).unwrap_err();
        assert_eq!((err.kind, err.offset), (ErrorKind::UnsupportedVersion, 0), "{err}");
        let mut val = list.to_json();
        let Value::Object(members) = &mut val else { unreachable!() };
        members[0].1 = Value::Int(i128::from(bad_fmt));
        let jerr = OwnedList::from_json(&val).unwrap_err();
        assert_eq!(jerr.path, "format");
    }
}

#[allow(clippy::too_many_lines, reason = "checks every reader row of spec/model.md §8.12 verbatim")]
#[test]
fn owned_list_reader_rows() {
    let check = |list: &OwnedList, expected_path: &str, expected_off: usize, expected_msg: &str| {
        let (bytes, _) = raw_list(OwnedList::FORMAT, list);
        let e = decode(&bytes).expect_err("from_bytes accepted invalid list");
        assert_eq!((e.kind, e.offset), (ErrorKind::Malformed, expected_off), "{e}");
        assert_eq!(e.what, expected_msg);
        let j = OwnedList::from_json(&list.to_json()).expect_err("from_json accepted invalid list");
        assert_eq!(
            j,
            JsonFormError { path: expected_path.to_owned(), message: expected_msg.to_owned() }
        );
        let v_err = list.validate().expect_err("validate accepted invalid list");
        assert_eq!(v_err, format!("{expected_path}: {expected_msg}"));
    };

    // Row 1: empty file.
    let mut bad = sample_list();
    bad.file.clear();
    let (_, at) = raw_list(OwnedList::FORMAT, &bad);
    check(&bad, "file", at.file, "an owned list with an empty file");

    // Row 2: non-canonical file paths.
    for path in [&b"rel/a.h"[..], b"/a/./b.h", b"/a/../b.h", b"/a//b.h", b"/a/", b"/a\0b"] {
        let mut bad = sample_list();
        bad.file = path.to_vec();
        let (_, at) = raw_list(OwnedList::FORMAT, &bad);
        check(&bad, "file", at.file, "owned list file is not a canonical absolute path");
    }

    // Row 3: empty spaces.
    let bad = OwnedList { scheme: SCHEME, file: b"/s/a.h".to_vec(), spaces: Vec::new() };
    let (_, at) = raw_list(OwnedList::FORMAT, &bad);
    check(&bad, "spaces", at.spaces_list, "an owned list with no spaces");

    // Row 4: space kind != namespace.
    let mut bad = sample_list();
    bad.spaces[1].space.kind = KeyKind::Class;
    let (_, at) = raw_list(OwnedList::FORMAT, &bad);
    check(&bad, "spaces[1].space.kind", at.spaces[1].start, "space kind is not namespace");

    // Row 4: space key has a discriminator (WP-172 M1).
    let mut bad = sample_list();
    bad.spaces[0].space.disc = Some(d(0x07));
    let (_, at) = raw_list(OwnedList::FORMAT, &bad);
    check(&bad, "spaces[0].space.disc", at.spaces[0].start, "space key has a discriminator");

    // Row 4: space name is neither an identifier nor anonymous (WP-172 S1).
    let bad_names = [
        Name::Operator(1),
        Name::Constructor,
        Name::Destructor,
        Name::Conversion(d(0x01)),
        Name::LiteralOperator(b"u".to_vec()),
        Name::DeductionGuide,
        Name::Content,
        Name::Local(0),
        Name::UnnamedBy(Box::new(Name::Identifier(b"x".to_vec()))),
        Name::UnnamedOrdinal(0),
        Name::Property(0),
        Name::Order,
        Name::Parameter(0),
    ];
    for name in bad_names {
        let bad = OwnedList {
            scheme: SCHEME,
            file: b"/s/a.h".to_vec(),
            spaces: vec![Space {
                space: ns_key(Parent::Root, name),
                opened: true,
                wide: Vec::new(),
                local: Vec::new(),
            }],
        };
        let (_, at) = raw_list(OwnedList::FORMAT, &bad);
        check(
            &bad,
            "spaces[0].space.name",
            at.spaces[0].start,
            "space name is neither an identifier nor anonymous",
        );
    }

    // Row 4: spaces not strictly ascending by key id (swapped and duplicated).
    let mut bad = sample_list();
    bad.spaces.swap(0, 1);
    let (_, at) = raw_list(OwnedList::FORMAT, &bad);
    check(&bad, "spaces[1]", at.spaces[1].start, "spaces are not strictly ascending by key id");

    let mut bad = sample_list();
    let dup = bad.spaces[0].clone();
    bad.spaces.insert(1, dup);
    let (_, at) = raw_list(OwnedList::FORMAT, &bad);
    check(&bad, "spaces[1]", at.spaces[1].start, "spaces are not strictly ascending by key id");

    // Row 5: parent neither root nor a space of this list (missing Unit, CLinkage, Builtin).
    let orphan = ns_key(Parent::Unit(d(0x99)), Name::Identifier(b"orphan".to_vec()));
    for parent in [Parent::Unit(d(0x99)), Parent::CLinkage, Parent::Builtin] {
        let sp = Space {
            space: Key { parent, ..orphan.clone() },
            opened: true,
            wide: Vec::new(),
            local: Vec::new(),
        };
        let bad = OwnedList { scheme: SCHEME, file: b"/s/a.h".to_vec(), spaces: vec![sp] };
        let (_, at) = raw_list(OwnedList::FORMAT, &bad);
        check(
            &bad,
            "spaces[0].space.parent",
            at.spaces[0].start,
            "space parent is neither root nor a space of this list",
        );
    }

    // Row 6: wide entries not strictly ascending, line/col mismatch, name > 4096.
    let acme = ns_key(Parent::Root, Name::Identifier(b"acme".to_vec()));
    let e = |k: u8, line: u64, column: u64, name: &str| Entry {
        key: d(k),
        line,
        column,
        name: name.to_owned(),
    };
    let single = |wide: Vec<Entry>, local: Vec<Entry>| OwnedList {
        scheme: SCHEME,
        file: b"/s/a.h".to_vec(),
        spaces: vec![Space { space: acme.clone(), opened: true, wide, local }],
    };

    for wide in [vec![e(2, 1, 1, "b"), e(1, 2, 1, "a")], vec![e(1, 1, 1, "a"), e(1, 2, 1, "b")]] {
        let bad = single(wide, vec![]);
        let (_, at) = raw_list(OwnedList::FORMAT, &bad);
        check(
            &bad,
            "spaces[0].wide[1]",
            at.spaces[0].wide[1],
            "wide entries are not strictly ascending by key",
        );
    }
    for (line, col) in [(0, 1), (1, 0)] {
        let bad = single(vec![e(1, line, col, "a")], vec![]);
        let (_, at) = raw_list(OwnedList::FORMAT, &bad);
        check(
            &bad,
            "spaces[0].wide[0].line",
            at.spaces[0].wide_line[0],
            "line is 0 and column is not, or column is 0 and line is not",
        );
    }
    let exact_wide = single(vec![e(1, 1, 1, &"a".repeat(MESSAGE_MAX))], vec![]);
    assert_eq!(decode(&encode(&exact_wide)).unwrap(), exact_wide);
    let bad = single(vec![e(1, 1, 1, &"a".repeat(MESSAGE_MAX + 1))], vec![]);
    let (_, at) = raw_list(OwnedList::FORMAT, &bad);
    check(&bad, "spaces[0].wide[0].name", at.spaces[0].wide_name[0], "longer than 4096 bytes");

    // Row 7: local entries not strictly ascending, line/col mismatch, name > 4096.
    for local in [vec![e(2, 1, 1, "b"), e(1, 2, 1, "a")], vec![e(1, 1, 1, "a"), e(1, 2, 1, "b")]] {
        let bad = single(vec![], local);
        let (_, at) = raw_list(OwnedList::FORMAT, &bad);
        check(
            &bad,
            "spaces[0].local[1]",
            at.spaces[0].local[1],
            "local entries are not strictly ascending by key",
        );
    }
    for (line, col) in [(0, 2), (2, 0)] {
        let bad = single(vec![], vec![e(1, line, col, "a")]);
        let (_, at) = raw_list(OwnedList::FORMAT, &bad);
        check(
            &bad,
            "spaces[0].local[0].line",
            at.spaces[0].local_line[0],
            "line is 0 and column is not, or column is 0 and line is not",
        );
    }
    let bad = single(vec![], vec![e(1, 1, 1, &"b".repeat(MESSAGE_MAX + 1))]);
    let (_, at) = raw_list(OwnedList::FORMAT, &bad);
    check(&bad, "spaces[0].local[0].name", at.spaces[0].local_name[0], "longer than 4096 bytes");
}

#[test]
fn owned_list_wire_errors() {
    // Trailing byte.
    let mut bytes = encode(&sample_list());
    bytes.push(0x00);
    let err = decode(&bytes).unwrap_err();
    assert_eq!((err.kind, err.offset), (ErrorKind::Malformed, bytes.len() - 1));

    // Bad bool for `opened`.
    let mut enc = Encoder::new();
    enc.uv(1).uv(SCHEME).bytes(b"/a").count(1);
    ns_key(Parent::Root, Name::Identifier(b"a".to_vec())).encode(&mut enc);
    let bool_at = enc.as_bytes().len();
    enc.u8(2).count(0).count(0);
    let err = decode(enc.as_bytes()).unwrap_err();
    assert_eq!((err.kind, err.offset), (ErrorKind::Malformed, bool_at));
}

// ---------------------------------------------------------------------------
// Property round-trip & corruption sweep

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn range(&mut self, n: usize) -> usize {
        (self.next() as usize) % n
    }
}

fn gen_entries(rng: &mut Rng, max: usize) -> Vec<Entry> {
    let n = rng.range(max);
    let mut entries = Vec::with_capacity(n);
    for _ in 0..n {
        let key = d2(rng.next() as u8, (rng.next() >> 8) as u8);
        let (line, column) = if rng.range(5) == 0 {
            (0, 0)
        } else {
            (1 + (rng.next() % 10_000), 1 + (rng.next() % 200))
        };
        let name_len = rng.range(24);
        let name: String =
            (0..name_len).map(|_| (b'a' + (rng.next() % 26) as u8) as char).collect();
        entries.push(Entry { key, line, column, name });
    }
    entries.sort_by_key(|e| e.key);
    entries.dedup_by_key(|e| e.key);
    entries
}

fn gen_list(rng: &mut Rng) -> OwnedList {
    let segs = 1 + rng.range(4);
    let mut file = Vec::new();
    for _ in 0..segs {
        file.extend_from_slice(b"/");
        let len = 1 + rng.range(6);
        for _ in 0..len {
            file.push(b'a' + (rng.next() % 26) as u8);
        }
    }
    let mut keys: Vec<Key> = Vec::new();
    let count = 1 + rng.range(6);
    for _ in 0..count {
        let parent = if keys.is_empty() || rng.range(3) == 0 {
            Parent::Root
        } else {
            Parent::Unit(keys[rng.range(keys.len())].id())
        };
        let name = if rng.range(4) == 0 {
            Name::Anonymous
        } else {
            let len = 1 + rng.range(5);
            Name::Identifier((0..len).map(|_| b'a' + (rng.next() % 26) as u8).collect())
        };
        let k = ns_key(parent, name);
        if !keys.iter().any(|x| x.id() == k.id()) {
            keys.push(k);
        }
    }
    let mut spaces: Vec<Space> = keys
        .into_iter()
        .map(|space| Space {
            space,
            opened: rng.range(2) == 1,
            wide: gen_entries(rng, 5),
            local: gen_entries(rng, 5),
        })
        .collect();
    spaces.sort_by_key(|sp| sp.space.id());
    OwnedList { scheme: 1 + (rng.next() % 10), file, spaces }
}

#[test]
fn owned_list_property_round_trip() {
    let mut rng = Rng(0x51a9_c0de_0172_0001);
    for _ in 0..2000 {
        let list = gen_list(&mut rng);
        list.validate().unwrap();
        let bytes = encode(&list);
        assert_eq!(decode(&bytes).unwrap(), list);
        let json = list.to_json();
        let from_json = OwnedList::from_json(&json).unwrap();
        assert_eq!(from_json, list);
        assert_eq!(encode(&from_json), bytes);
    }
}

#[test]
fn owned_list_corruption_and_truncation_sweep() {
    let bytes = encode(&sample_list());
    // Every prefix is rejected without panicking.
    for len in 0..bytes.len() {
        let res = catch_unwind(AssertUnwindSafe(|| decode(&bytes[..len]))).unwrap();
        assert!(res.is_err(), "truncated prefix len={len} accepted");
    }
    // Single-byte corruptions never panic, and any accepted stream round-trips canonically.
    for i in 0..bytes.len() {
        for xor in [0x01u8, 0x80, 0xff] {
            let mut mutated = bytes.clone();
            mutated[i] ^= xor;
            let res = catch_unwind(AssertUnwindSafe(|| decode(&mutated))).unwrap();
            if let Ok(decoded) = res {
                assert_eq!(encode(&decoded), mutated, "non-canonical accept at byte {i}");
            }
        }
    }
    // Random inputs never panic.
    let mut rng = Rng(0xbad5_eed1_0172_0002);
    for _ in 0..2000 {
        let len = rng.range(128);
        let data: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        let res = catch_unwind(AssertUnwindSafe(|| decode(&data))).unwrap();
        if let Ok(decoded) = res {
            assert_eq!(encode(&decoded), data);
        }
    }
}

// ---------------------------------------------------------------------------
// Standalone Ownership v3 blob (spec/edits.md §2.1, spec/exec.md §5.2)

#[test]
fn ownership_v3_blob_round_trip_and_invariants() {
    let o1 = Ownership { owned: vec![b"/src".to_vec()], readonly: Vec::new(), rebuilt: Vec::new() };
    o1.validate().unwrap();
    let b1 = o1.to_bytes();
    assert_eq!(Ownership::from_bytes(&b1).unwrap(), o1);

    let o2 = Ownership {
        owned: vec![b"/a".to_vec(), b"/b".to_vec()],
        readonly: vec![b"/a/dep".to_vec()],
        rebuilt: vec![b"/build/gen".to_vec()],
    };
    o2.validate().unwrap();
    let b2 = o2.to_bytes();
    assert_eq!(Ownership::from_bytes(&b2).unwrap(), o2);

    // Trailing byte refused.
    let mut trailing = b1.clone();
    trailing.push(0);
    assert_eq!(Ownership::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);

    // Invariants: empty owned, non-canonical, unsorted, overlap, rebuilt = "/".
    let bad_cases = [
        (Ownership { owned: vec![], readonly: vec![], rebuilt: vec![] }, "owned is empty"),
        (
            Ownership { owned: vec![b"rel".to_vec()], readonly: vec![], rebuilt: vec![] },
            "not a canonical",
        ),
        (
            Ownership {
                owned: vec![b"/b".to_vec(), b"/a".to_vec()],
                readonly: vec![],
                rebuilt: vec![],
            },
            "owned is not strictly ascending",
        ),
        (
            Ownership {
                owned: vec![b"/a".to_vec()],
                readonly: vec![b"/a".to_vec()],
                rebuilt: vec![],
            },
            "readonly entry is also in owned",
        ),
        (
            Ownership {
                owned: vec![b"/a".to_vec()],
                readonly: vec![],
                rebuilt: vec![b"/".to_vec()],
            },
            "rebuilt entry is /",
        ),
        (
            Ownership {
                owned: vec![b"/a".to_vec()],
                readonly: vec![b"/b".to_vec()],
                rebuilt: vec![b"/b".to_vec()],
            },
            "rebuilt entry is also in readonly",
        ),
    ];
    for (bad, substr) in bad_cases {
        let mut e = Encoder::new();
        for list in [&bad.owned, &bad.readonly, &bad.rebuilt] {
            e.count(list.len());
            for p in list {
                e.bytes(p);
            }
        }
        let err = Ownership::from_bytes(e.as_bytes()).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Malformed);
        assert!(err.what.contains(substr), "expected `{substr}` in `{}`", err.what);
        assert!(bad.validate().unwrap_err().contains(substr));
    }
}

#[test]
fn existing_record_roundtrip_and_errors() {
    use slip_model::owned_lists::ExistingRecord;

    let rec = ExistingRecord {
        map_run: d(0xaa),
        files: d(0xbb),
        whole: 3,
        keys: 42,
        local: 17,
        lists: 99,
        observers: 12,
        skipped: 1,
    };
    let bytes = rec.to_bytes();
    assert_eq!(ExistingRecord::from_bytes(&bytes).unwrap(), rec);

    // Every strict prefix is truncated.
    for cut in 0..bytes.len() {
        assert!(ExistingRecord::from_bytes(&bytes[..cut]).is_err(), "cut {cut}");
    }
    // Trailing byte refused.
    let mut extra = bytes.clone();
    extra.push(0);
    assert_eq!(ExistingRecord::from_bytes(&extra).unwrap_err().kind, ErrorKind::Malformed);
    // Unsupported format version refused.
    let mut bad_ver = bytes;
    bad_ver[0] = 2;
    assert_eq!(
        ExistingRecord::from_bytes(&bad_ver).unwrap_err().kind,
        ErrorKind::UnsupportedVersion
    );
}
