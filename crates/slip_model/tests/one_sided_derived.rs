//! Section 68 (`one_sided_derived`, ignorable) of a verify shard: binary and
//! JSON round-trips, ignorable framing, and every format invariant.

use slip_model::container::{Reader, Writer};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{dump, undump};
use slip_model::json::parse;
use slip_model::names::Names;
use slip_model::verdict::{
    OneSidedDerived, OneSidedDerivedSection, OneSidedSide, Verdict, VerdictKind,
};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Binding, Counter, Digest, Outcome, Phase, Shard, Status};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn entry(
    side: OneSidedSide,
    key: u8,
    file: &[u8],
    name: &str,
    site_file: &[u8],
    line: u64,
    column: u64,
) -> OneSidedDerived {
    OneSidedDerived {
        side,
        key: d(key),
        file: file.to_vec(),
        name: name.to_owned(),
        site_file: site_file.to_vec(),
        line,
        column,
    }
}

fn verify_shard(
    only_pre: u64,
    only_post: u64,
    one_sided_derived: Option<OneSidedDerivedSection>,
) -> Shard {
    Shard {
        observer: d(0x01),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters: vec![
            Counter { name: "verify.derived.only_post".to_owned(), value: only_post },
            Counter { name: "verify.derived.only_pre".to_owned(), value: only_pre },
        ],
        digests: Some(Digests {
            scheme: SCHEME,
            tu: tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        }),
        verdict: Some(Verdict {
            kind: VerdictKind::Verified,
            pre: d(0x03),
            rules: d(0x04),
            reason: String::new(),
            only_pre,
            only_post,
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
        one_sided_derived,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    }
}

fn sample_section() -> OneSidedDerivedSection {
    OneSidedDerivedSection {
        entries: vec![
            entry(OneSidedSide::Pre, 0x10, b"/src/a.cpp", "PreOnly<int>", b"/src/a.h", 12, 5),
            entry(OneSidedSide::Post, 0x20, b"/src/a.cpp", "PostOnly<int>", b"/src/b.h", 34, 9),
        ],
    }
}

#[test]
fn section_68_round_trips_binary_and_json() {
    let s = verify_shard(1, 1, Some(sample_section()));
    let bytes = s.to_bytes();
    let decoded = Shard::from_bytes(&bytes).unwrap();
    assert_eq!(decoded, s);

    let json = s.to_json();
    let from_json = Shard::from_json(&json).unwrap();
    assert_eq!(from_json, s);

    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"one_sided_derived\""), "{text}");
    assert!(text.contains("\"only_pre\""), "{text}");
    assert!(text.contains("\"only_post\""), "{text}");
    assert_eq!(undump(&parse(text.as_bytes()).unwrap()).unwrap(), bytes);
}

#[test]
fn section_68_is_ignorable_and_absent_leaves_shard_unchanged() {
    let with = verify_shard(1, 1, Some(sample_section()));
    let without = verify_shard(1, 1, None);
    let with_bytes = with.to_bytes();
    let r = Reader::open(&with_bytes, Shard::KIND, Shard::VERSION).unwrap();
    let ids: Vec<u64> = r.ids().collect();
    assert!(ids.contains(&68), "expected section 68 in {ids:?}");

    // Stripping section 68 produces the exact shard without it.
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in ids.into_iter().filter(|&id| id != 68) {
        w.section(id, r.section(id).unwrap());
    }
    let stripped = w.finish();
    assert_eq!(stripped, without.to_bytes());
    assert_eq!(Shard::from_bytes(&stripped).unwrap(), without);
}

#[test]
fn section_68_shard_context_invariants() {
    let one = || {
        Some(OneSidedDerivedSection {
            entries: vec![entry(OneSidedSide::Pre, 1, b"/a.cpp", "A", b"/a.cpp", 1, 1)],
        })
    };

    let mut bad_phase = verify_shard(1, 0, one());
    bad_phase.phase = Phase::Map;
    bad_phase.verdict = None;
    bad_phase.binding = None;
    assert!(bad_phase.validate().unwrap_err().contains("one_sided_derived"));

    let mut bad_status = verify_shard(1, 0, one());
    bad_status.outcome.status = Status::Diagnosed;
    bad_status.outcome.message = "err".to_owned();
    bad_status.digests = None;
    bad_status.names = None;
    bad_status.verdict = None;
    assert!(bad_status.validate().unwrap_err().contains("one_sided_derived"));

    let mut no_verdict = verify_shard(1, 0, one());
    no_verdict.verdict = None;
    assert!(no_verdict.validate().unwrap_err().contains("no verdict"));

    let mut unv = verify_shard(0, 0, one());
    unv.verdict.as_mut().unwrap().kind = VerdictKind::Unverifiable;
    unv.verdict.as_mut().unwrap().reason = "why".to_owned();
    assert!(unv.validate().unwrap_err().contains("neither verified nor mismatch"));
}

#[test]
fn section_68_entry_invariants() {
    let empty = verify_shard(1, 0, Some(OneSidedDerivedSection { entries: vec![] }));
    assert!(empty.validate().unwrap_err().contains("is empty"));

    let unsorted = verify_shard(
        1,
        1,
        Some(OneSidedDerivedSection {
            entries: vec![
                entry(OneSidedSide::Post, 1, b"/a.cpp", "B", b"/a.cpp", 1, 1),
                entry(OneSidedSide::Pre, 2, b"/a.cpp", "A", b"/a.cpp", 1, 1),
            ],
        }),
    );
    assert!(unsorted.validate().unwrap_err().contains("strictly ascending"));

    let duplicate = verify_shard(
        2,
        0,
        Some(OneSidedDerivedSection {
            entries: vec![
                entry(OneSidedSide::Pre, 1, b"/a.cpp", "A", b"/a.cpp", 1, 1),
                entry(OneSidedSide::Pre, 1, b"/a.cpp", "A", b"/a.cpp", 1, 1),
            ],
        }),
    );
    assert!(duplicate.validate().unwrap_err().contains("strictly ascending"));

    let long_name = verify_shard(
        1,
        0,
        Some(OneSidedDerivedSection {
            entries: vec![entry(
                OneSidedSide::Pre,
                1,
                b"/a.cpp",
                &"x".repeat(4097),
                b"/a.cpp",
                1,
                1,
            )],
        }),
    );
    assert!(long_name.validate().unwrap_err().contains("longer than 4096"));

    for (line, col) in [(1, 0), (0, 1)] {
        let bad_loc = verify_shard(
            1,
            0,
            Some(OneSidedDerivedSection {
                entries: vec![entry(OneSidedSide::Pre, 1, b"/a.cpp", "A", b"/a.cpp", line, col)],
            }),
        );
        assert!(bad_loc.validate().unwrap_err().contains("line and column"));
    }

    let too_many_pre = verify_shard(
        0,
        1,
        Some(OneSidedDerivedSection {
            entries: vec![entry(OneSidedSide::Pre, 1, b"/a.cpp", "A", b"/a.cpp", 1, 1)],
        }),
    );
    assert!(too_many_pre.validate().unwrap_err().contains("more only_pre"));

    let too_many_post = verify_shard(
        1,
        0,
        Some(OneSidedDerivedSection {
            entries: vec![entry(OneSidedSide::Post, 1, b"/a.cpp", "B", b"/a.cpp", 1, 1)],
        }),
    );
    assert!(too_many_post.validate().unwrap_err().contains("more only_post"));

    // Unlisted side tag rejected at binary decode.
    let base = verify_shard(1, 0, None).to_bytes();
    let r = Reader::open(&base, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in r.ids() {
        w.section(id, r.section(id).unwrap());
    }
    let mut enc = Encoder::new();
    enc.count(1).uv(9).digest(&d(1)).bytes(b"/a.cpp").str("A").bytes(b"/a.cpp").uv(1).uv(1);
    w.section(68, enc.as_bytes());
    let err = Shard::from_bytes(&w.finish()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
}
