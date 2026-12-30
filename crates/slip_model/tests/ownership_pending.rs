//! Section 44 (`ownership_pending`) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §2.1 rule (2), §9.3; work package WP-180 fix round 4,
//! MF-D1): round trips in both forms, every invariant in both forms, a
//! shard without it unchanged in its bytes, and a reader that predates it
//! refusing the shard (a critical section). Also the sections that name one
//! blob on either phase: 52, the pending opener evidence (WP-477), and 57,
//! the symbols (WP-713).

use slip_model::container::{FIRST_IGNORABLE, Reader, Writer};
use slip_model::formats::{JsonFormError, dump, undump};
use slip_model::json::{self, Value};
use slip_model::ownership::Pending;
use slip_model::wire::ErrorKind;
use slip_model::{Digest, Outcome, Phase, Shard, Status};

fn verify_shard(ownership_pending: Option<Pending>) -> Shard {
    Shard {
        observer: Digest([0x44; 32]),
        phase: Phase::Verify,
        round: 1,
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
        owned_lists: None,
        ownership_pending,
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

fn pending() -> Pending {
    Pending {
        causes: vec![
            "unsupported ownership/skipped-group-in-tainted-file".to_owned(),
            "unsupported ownership/skipped-group-reads-owned-macro".to_owned(),
        ],
        file: b"/src/dep/dep.h".to_vec(),
        line: 4,
        column: 1,
    }
}

/// `bytes` written again with section 44's payload replaced by `payload`
/// (the trailer recomputed).
fn reseal(bytes: &[u8], payload: &[u8]) -> Vec<u8> {
    let r = Reader::open(bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    let ids: Vec<u64> = r.ids().collect();
    for id in ids {
        let p = if id == 44 { payload } else { r.section(id).unwrap() };
        w.section(id, p);
    }
    w.finish()
}

fn raw_pending(p: &Pending) -> Vec<u8> {
    let mut e = slip_model::wire::Encoder::new();
    e.count(p.causes.len());
    for c in &p.causes {
        e.str(c);
    }
    e.bytes(&p.file).uv(p.line).uv(p.column);
    e.as_bytes().to_vec()
}

#[test]
fn section_44_round_trips() {
    for p in
        [pending(), Pending { causes: vec!["x".to_owned()], file: Vec::new(), line: 0, column: 0 }]
    {
        let s = verify_shard(Some(p));
        s.validate().unwrap();
        let bytes = s.to_bytes();
        assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
        let text = dump(&bytes).unwrap();
        let v = json::parse(text.as_bytes()).unwrap();
        assert_eq!(Shard::from_json(&v).unwrap(), s);
        assert_eq!(undump(&v).unwrap(), bytes);
        assert!(text.contains("\"ownership_pending\""), "{text}");
        // Its raw payload is the format's.
        let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
        assert_eq!(r.section(44).unwrap(), raw_pending(s.ownership_pending.as_ref().unwrap()));
    }
}

/// A shard without the finding has no section 44 and its bytes are what
/// they were before the section existed (the shard version is unchanged).
#[test]
fn section_44_absent_leaves_the_shard_unchanged() {
    let s = verify_shard(None);
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(r.ids().all(|id| id != 44));
    assert!(!dump(&bytes).unwrap().contains("ownership_pending"));
    let with = verify_shard(Some(pending())).to_bytes();
    let rw = Reader::open(&with, Shard::KIND, Shard::VERSION).unwrap();
    assert_eq!(rw.version(), r.version(), "no version change");
}

/// A reader that predates section 44 (it asks for every section but 44)
/// refuses the shard: "unknown critical section", so no older reader
/// takes a shard carrying the finding as one without it.
#[test]
fn section_44_is_critical_for_an_older_reader() {
    const { assert!(44 < FIRST_IGNORABLE) };
    let bytes = verify_shard(Some(pending())).to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let ids: Vec<u64> = r.ids().filter(|&id| id != 44).collect();
    for id in ids {
        let _ = r.section(id);
    }
    let err = r.finish().unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnknownSection, "{err}");
    assert_eq!(err.what, "unknown critical section");
}

#[test]
fn section_44_invariants() {
    let check = |s: &Shard, path: &str, what: &str| {
        assert_eq!(s.validate().unwrap_err(), format!("{path}: {what}"));
        let jerr = Shard::from_json(&s.to_json()).unwrap_err();
        assert_eq!(jerr, JsonFormError { path: path.into(), message: what.into() });
    };
    let base = verify_shard(Some(pending())).to_bytes();
    let wire = |p: &Pending, what: &str| {
        let err = Shard::from_bytes(&reseal(&base, &raw_pending(p))).unwrap_err();
        assert_eq!((err.kind, err.what), (ErrorKind::Malformed, what), "{err}");
    };

    // Phase map.
    let mut s = verify_shard(Some(pending()));
    s.phase = Phase::Map;
    s.round = 0;
    check(
        &s,
        "sections.ownership_pending",
        "an ownership_pending section in a shard whose phase is not verify",
    );
    // Status not ok.
    for status in [Status::Diagnosed, Status::Rejected, Status::Failed] {
        let mut s = verify_shard(Some(pending()));
        s.outcome = Outcome { status, errors: 1, warnings: 0, message: "e".to_owned() };
        check(
            &s,
            "sections.ownership_pending",
            "an ownership_pending section in a shard whose status is not ok",
        );
    }
    // No cause.
    let p = Pending { causes: Vec::new(), ..pending() };
    check(
        &verify_shard(Some(p.clone())),
        "sections.ownership_pending",
        "an ownership_pending section with no cause",
    );
    wire(&p, "an ownership_pending section with no cause");
    // An empty cause.
    let p = Pending { causes: vec![String::new(), "b".to_owned()], ..pending() };
    check(&verify_shard(Some(p.clone())), "sections.ownership_pending.causes[0]", "an empty cause");
    wire(&p, "an empty cause");
    // Too long.
    let p = Pending { causes: vec!["a".repeat(4097)], ..pending() };
    check(
        &verify_shard(Some(p.clone())),
        "sections.ownership_pending.causes[0]",
        "longer than 4096 bytes",
    );
    wire(&p, "longer than 4096 bytes");
    // Not ascending, and a duplicate.
    for causes in [vec!["b", "a"], vec!["a", "a"]] {
        let p = Pending { causes: causes.into_iter().map(str::to_owned).collect(), ..pending() };
        check(
            &verify_shard(Some(p.clone())),
            "sections.ownership_pending.causes[1]",
            "causes are not strictly ascending",
        );
        wire(&p, "causes are not strictly ascending");
    }
    // Line 0 iff column 0.
    for (line, column) in [(0, 3), (3, 0)] {
        let p = Pending { line, column, ..pending() };
        check(
            &verify_shard(Some(p.clone())),
            "sections.ownership_pending.line",
            "line is 0 and column is not, or column is 0 and line is not",
        );
        wire(&p, "line is 0 and column is not, or column is 0 and line is not");
    }
    // The JSON form refuses a missing member.
    let mut v = verify_shard(Some(pending())).to_json();
    let mut cut = false;
    if let Value::Object(top) = &mut v {
        for (k, sections) in top.iter_mut() {
            if let (true, Value::Object(sections)) = (k == "sections", sections) {
                for (k, p) in sections.iter_mut() {
                    if let (true, Value::Object(p)) = (k == "ownership_pending", p) {
                        p.retain(|(k, _)| k != "column");
                        cut = true;
                    }
                }
            }
        }
    }
    assert!(cut);
    assert!(Shard::from_json(&v).is_err());
}

/// The critical sections that hold the content id of one blob.
#[derive(Clone, Copy)]
struct Reference {
    id: u64,
    name: &'static str,
    field: fn(&mut Shard) -> &mut Option<Digest>,
}

const REFERENCES: [Reference; 2] = [
    Reference { id: 52, name: "pending_sites", field: |s| &mut s.pending_sites },
    Reference { id: 57, name: "symbols", field: |s| &mut s.symbols },
];

#[test]
fn a_blob_reference_round_trips_in_both_phases_and_is_critical() {
    for r in REFERENCES {
        round_trips(r);
    }
}

fn round_trips(Reference { id: section, name, field }: Reference) {
    assert!(section < FIRST_IGNORABLE);
    for phase in [Phase::Map, Phase::Verify] {
        let mut s = verify_shard((phase == Phase::Verify).then(pending));
        s.phase = phase;
        let old = s.to_bytes();
        assert!(!dump(&old).unwrap().contains(name));
        assert!(field(&mut Shard::from_bytes(&old).unwrap()).is_none());

        let id = Digest([0xab; 32]);
        *field(&mut s) = Some(id);
        s.validate().unwrap();
        let bytes = s.to_bytes();
        assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
        let text = dump(&bytes).unwrap();
        assert!(text.contains(&format!("\"{name}\"")));
        let json = json::parse(text.as_bytes()).unwrap();
        assert_eq!(Shard::from_json(&json).unwrap(), s);
        assert_eq!(undump(&json).unwrap(), bytes);
        let bad = json::parse(text.replace(&id.to_string(), "ab").as_bytes()).unwrap();
        assert_eq!(Shard::from_json(&bad).unwrap_err().path, format!("sections.{name}"));

        let reader = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
        assert_eq!(reader.section(section).unwrap(), &id.0);
        let older = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
        for n in older.ids().filter(|&n| n != section) {
            let _ = older.section(n);
        }
        assert_eq!(older.finish().unwrap_err().kind, ErrorKind::UnknownSection);
    }
}

/// Append a section without passing through the shard writer's validation.
fn with_section(s: &Shard, section: u64, payload: &[u8]) -> Vec<u8> {
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in r.ids() {
        w.section(id, r.section(id).unwrap());
    }
    w.section(section, payload);
    w.finish()
}

#[test]
fn a_blob_reference_requires_one_digest_and_success() {
    for r in REFERENCES {
        requires_one_digest_and_success(r);
    }
}

fn requires_one_digest_and_success(Reference { id: section, name, field }: Reference) {
    let base = verify_shard(None);
    for n in [0, 31, 33] {
        assert!(Shard::from_bytes(&with_section(&base, section, &vec![0xab; n])).is_err());
    }
    for phase in [Phase::Map, Phase::Verify] {
        for status in [Status::Diagnosed, Status::Rejected, Status::Failed] {
            let mut s = verify_shard(None);
            s.phase = phase;
            s.outcome = Outcome { status, errors: 1, warnings: 0, message: "e".to_owned() };
            let id = Digest([0xab; 32]);
            let bytes = with_section(&s, section, &id.0);
            let err = Shard::from_bytes(&bytes).unwrap_err();
            assert_eq!(err.kind, ErrorKind::Malformed);
            assert_eq!(err.offset, bytes.windows(32).position(|p| p == id.0).unwrap());
            *field(&mut s) = Some(id);
            let path = format!("sections.{name}");
            assert_eq!(s.validate().unwrap_err(), format!("{path}: {}", err.what));
            assert_eq!(Shard::from_json(&s.to_json()).unwrap_err().path, path);
        }
    }
}
