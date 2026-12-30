//! Section 64 (`read_only_cuts`, ignorable) of a verify shard (`spec/model.md`
//! §8; `spec/verify.md` §9.3, §9.4): round trips in both forms, every
//! invariant in both forms, a shard without it unchanged in its bytes, and the
//! ignorable section contract (`ID >= FIRST_IGNORABLE`, skipped by an older
//! reader, coexisting with unknown ignorable sections).

use slip_model::container::{FIRST_IGNORABLE, Reader, Writer};
use slip_model::formats::{JsonFormError, dump, undump};
use slip_model::json::{self, Value};
use slip_model::ownership::{ReadOnlyCut, ReadOnlyCuts};
use slip_model::wire::ErrorKind;
use slip_model::{Digest, Outcome, Phase, Shard, Status};

const SECTION_ID: u64 = 64;

fn verify_shard(read_only_cuts: Option<ReadOnlyCuts>) -> Shard {
    Shard {
        observer: Digest([0x64; 32]),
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
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pending_sites: None,
        differing_rows: None,
        outcome_digest: None,
        spelling_answers: None,
        symbols: None,
        facts: None,
        consulted: None,
        cmdline_skipped: None,
        pins: None,
        read_only_cuts,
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

fn sample() -> ReadOnlyCuts {
    ReadOnlyCuts {
        cuts: vec![
            ReadOnlyCut {
                file: b"/vendor/gtest/gtest-printers.h".to_vec(),
                entered: vec![b"/src/gtest/internal/custom/gtest-printers.h".to_vec()],
                entered_more: 0,
                tainted: vec![
                    b"/src/llvm/ADT/STLForwardCompat.h".to_vec(),
                    b"/src/llvm/ADT/bit.h".to_vec(),
                ],
                tainted_more: 0,
            },
            ReadOnlyCut {
                file: b"/vendor/gtest/internal/gtest-port.h".to_vec(),
                entered: vec![b"/src/gtest/internal/custom/gtest-port.h".to_vec()],
                entered_more: 0,
                tainted: Vec::new(),
                tainted_more: 0,
            },
        ],
        cuts_more: 0,
    }
}

fn reseal(bytes: &[u8], payload: &[u8]) -> Vec<u8> {
    let r = Reader::open(bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    let ids: Vec<u64> = r.ids().collect();
    for id in ids {
        let p = if id == SECTION_ID { payload } else { r.section(id).unwrap() };
        w.section(id, p);
    }
    w.finish()
}

fn raw_read_only_cuts(section: &ReadOnlyCuts) -> Vec<u8> {
    let mut e = slip_model::wire::Encoder::new();
    e.count(section.cuts.len());
    for x in &section.cuts {
        e.bytes(&x.file);
        e.count(x.entered.len());
        for f in &x.entered {
            e.bytes(f);
        }
        e.uv(x.entered_more);
        e.count(x.tainted.len());
        for f in &x.tainted {
            e.bytes(f);
        }
        e.uv(x.tainted_more);
    }
    e.uv(section.cuts_more);
    e.as_bytes().to_vec()
}

fn full_16(prefix: &str) -> Vec<Vec<u8>> {
    (0..ReadOnlyCut::FILES_MAX).map(|i| format!("{prefix}/f{i:02}.h").into_bytes()).collect()
}

fn full_16_cuts(cuts_more: u64) -> ReadOnlyCuts {
    let cuts = (0..ReadOnlyCut::CUTS_MAX)
        .map(|i| ReadOnlyCut {
            file: format!("/v/c{i:02}.h").into_bytes(),
            entered: vec![b"/s/a.h".to_vec()],
            ..ReadOnlyCut::default()
        })
        .collect();
    ReadOnlyCuts { cuts, cuts_more }
}

#[test]
fn section_64_round_trips() {
    let cases = [
        sample(),
        ReadOnlyCuts {
            cuts: vec![ReadOnlyCut {
                file: b"/vendor/dep.h".to_vec(),
                entered: Vec::new(),
                entered_more: 0,
                tainted: vec![b"/src/lib.h".to_vec()],
                tainted_more: 0,
            }],
            cuts_more: 0,
        },
        ReadOnlyCuts {
            cuts: vec![ReadOnlyCut {
                file: b"/vendor/many.h".to_vec(),
                entered: full_16("/src/e"),
                entered_more: 3,
                tainted: full_16("/src/t"),
                tainted_more: 5,
            }],
            cuts_more: 0,
        },
        full_16_cuts(7),
    ];
    for section in cases {
        let s = verify_shard(Some(section));
        s.validate().unwrap();
        let bytes = s.to_bytes();
        assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
        let text = dump(&bytes).unwrap();
        let v = json::parse(text.as_bytes()).unwrap();
        assert_eq!(Shard::from_json(&v).unwrap(), s);
        assert_eq!(undump(&v).unwrap(), bytes);
        assert!(text.contains("\"read_only_cuts\""), "{text}");
        let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
        assert_eq!(
            r.section(SECTION_ID).unwrap(),
            raw_read_only_cuts(s.read_only_cuts.as_ref().unwrap())
        );
    }
}

#[test]
fn section_64_ignorable_contract_and_unknown_extras() {
    // Must be an ignorable section id (>= FIRST_IGNORABLE = 64).
    const { assert!(SECTION_ID >= FIRST_IGNORABLE) };

    // Absent section leaves shard without section 64.
    let absent = verify_shard(None);
    let absent_bytes = absent.to_bytes();
    let r = Reader::open(&absent_bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(r.section(SECTION_ID).is_none());
    let text = dump(&absent_bytes).unwrap();
    assert!(!text.contains("read_only_cuts"), "{text}");

    // Older-reader contract: a reader that only requests critical sections (1, 2, 4)
    // and never asks for section 64 succeeds on `finish()` (skipping section 64).
    let s = verify_shard(Some(sample()));
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(r.section(1).is_some());
    assert!(r.section(2).is_some());
    assert!(r.section(4).is_some());
    assert!(
        r.ids().any(|id| id >= FIRST_IGNORABLE && id == SECTION_ID),
        "section 64 must be present as an ignorable section"
    );
    r.finish().expect("older reader that does not know section 64 must skip it");

    // Coexistence with an unknown ignorable section (#73): dump -> undump preserves both,
    // and Shard::from_bytes decodes section 64 while skipping #73.
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in r.ids() {
        w.section(id, r.section(id).unwrap());
    }
    w.section(73, b"\x00\xffextra");
    let with_extra = w.finish();
    assert_eq!(Shard::from_bytes(&with_extra).unwrap(), s);
    let dumped = dump(&with_extra).unwrap();
    assert!(dumped.contains("\"read_only_cuts\""), "{dumped}");
    assert!(dumped.contains("\"#73\""), "{dumped}");
    assert!(!dumped.contains("\"#64\""), "known ignorable section 64 must not be rendered as #64");
    let parsed = json::parse(dumped.as_bytes()).unwrap();
    assert_eq!(undump(&parsed).unwrap(), with_extra);
    assert_eq!(Shard::from_json(&parsed).unwrap(), s);

    // JSON rejects `"#64"` on SHRD because 64 is a known section.
    let mut bad_json = absent.to_json();
    if let Value::Object(root) = &mut bad_json
        && let Some((_, Value::Object(secs))) = root.iter_mut().find(|(k, _)| k == "sections")
    {
        secs.push((
            "#64".to_owned(),
            Value::Object(vec![("hex".to_owned(), Value::Str(String::new()))]),
        ));
    }
    let err = Shard::from_json(&bad_json).unwrap_err();
    assert_eq!(err.path, "sections.#64");
    assert!(err.message.contains("unknown member"), "{err:?}");
}

fn set_key(entries: &mut Vec<(String, Value)>, key: &str, val: Value) {
    if let Some((_, slot)) = entries.iter_mut().find(|(k, _)| k == key) {
        *slot = val;
    } else {
        entries.push((key.to_owned(), val));
    }
}

#[allow(clippy::needless_pass_by_value, reason = "callers construct temporary Shards inline")]
fn check_rejected(bad: Shard, expected_path: &str, expected_msg: &str) {
    let err = bad.validate().unwrap_err();
    assert!(err.contains(expected_msg), "validate: got `{err}`, want `{expected_msg}`");

    // JSON rejection at exact path.
    let good = verify_shard(Some(sample()));
    let mut v = good.to_json();
    if let Some(section) = &bad.read_only_cuts {
        let arr: Vec<Value> = section
            .cuts
            .iter()
            .map(|c| {
                Value::Object(vec![
                    ("file".to_owned(), Value::Str(String::from_utf8(c.file.clone()).unwrap())),
                    (
                        "entered".to_owned(),
                        Value::Array(
                            c.entered
                                .iter()
                                .map(|f| Value::Str(String::from_utf8(f.clone()).unwrap()))
                                .collect(),
                        ),
                    ),
                    ("entered_more".to_owned(), Value::Int(i128::from(c.entered_more))),
                    (
                        "tainted".to_owned(),
                        Value::Array(
                            c.tainted
                                .iter()
                                .map(|f| Value::Str(String::from_utf8(f.clone()).unwrap()))
                                .collect(),
                        ),
                    ),
                    ("tainted_more".to_owned(), Value::Int(i128::from(c.tainted_more))),
                ])
            })
            .collect();
        let obj = Value::Object(vec![
            ("cuts".to_owned(), Value::Array(arr)),
            ("cuts_more".to_owned(), Value::Int(i128::from(section.cuts_more))),
        ]);
        if let Value::Object(root) = &mut v
            && let Some((_, Value::Object(secs))) = root.iter_mut().find(|(k, _)| k == "sections")
        {
            set_key(secs, "read_only_cuts", obj);
            if bad.phase != Phase::Verify
                && let Some((_, Value::Object(hdr))) = secs.iter_mut().find(|(k, _)| k == "header")
            {
                set_key(hdr, "phase", Value::Str("map".to_owned()));
            }
            if bad.outcome.status != Status::Ok
                && let Some((_, Value::Object(out))) = secs.iter_mut().find(|(k, _)| k == "outcome")
            {
                set_key(out, "status", Value::Str("diagnosed".to_owned()));
                set_key(out, "errors", Value::Int(1));
                set_key(out, "message", Value::Str("err".to_owned()));
            }
        }
        let jerr: JsonFormError = Shard::from_json(&v).unwrap_err();
        assert_eq!(jerr.path, expected_path, "json path mismatch: {jerr:?}");
        assert!(jerr.message.contains(expected_msg), "json msg: {jerr:?}");
    }

    // Binary rejection when phase/status match the base shard.
    if bad.phase == Phase::Verify && bad.outcome.status == Status::Ok {
        let base_bytes = good.to_bytes();
        let raw = raw_read_only_cuts(bad.read_only_cuts.as_ref().unwrap());
        let tampered = reseal(&base_bytes, &raw);
        let berr = Shard::from_bytes(&tampered).unwrap_err();
        assert_eq!(berr.kind, ErrorKind::Malformed, "binary err: {berr:?}");
        assert!(berr.what.contains(expected_msg), "binary msg: {berr:?}");
    }
}

#[test]
fn section_64_invariants() {
    // Wrong phase.
    let mut s = verify_shard(Some(sample()));
    s.phase = Phase::Map;
    check_rejected(s, "sections.read_only_cuts", "phase is not verify");

    // Non-ok status.
    let mut s = verify_shard(Some(sample()));
    s.outcome =
        Outcome { status: Status::Diagnosed, errors: 1, warnings: 0, message: "err".into() };
    check_rejected(s, "sections.read_only_cuts", "status is not ok");

    // Empty list.
    check_rejected(
        verify_shard(Some(ReadOnlyCuts::default())),
        "sections.read_only_cuts.cuts",
        "is empty",
    );

    // More than 16 cutters.
    let many: Vec<ReadOnlyCut> = (0..17)
        .map(|i| ReadOnlyCut {
            file: format!("/v/c{i:02}.h").into_bytes(),
            entered: vec![b"/s/a.h".to_vec()],
            ..ReadOnlyCut::default()
        })
        .collect();
    check_rejected(
        verify_shard(Some(ReadOnlyCuts { cuts: many, cuts_more: 0 })),
        "sections.read_only_cuts.cuts",
        "more than 16",
    );

    // Non-ascending cutter files.
    let mut rev = sample();
    rev.cuts.reverse();
    check_rejected(
        verify_shard(Some(rev)),
        "sections.read_only_cuts.cuts[1]",
        "strictly ascending",
    );

    // Non-canonical cutter file path.
    check_rejected(
        verify_shard(Some(ReadOnlyCuts {
            cuts: vec![ReadOnlyCut {
                file: b"rel/a.h".to_vec(),
                entered: vec![b"/s/a.h".to_vec()],
                ..ReadOnlyCut::default()
            }],
            cuts_more: 0,
        })),
        "sections.read_only_cuts.cuts[0]",
        "canonical file path",
    );

    // Neither entered nor tainted.
    check_rejected(
        verify_shard(Some(ReadOnlyCuts {
            cuts: vec![ReadOnlyCut { file: b"/v/a.h".to_vec(), ..ReadOnlyCut::default() }],
            cuts_more: 0,
        })),
        "sections.read_only_cuts.cuts[0]",
        "neither entered nor tainted",
    );

    // cuts_more without 16 cutters.
    let mut bad_more = sample();
    bad_more.cuts_more = 1;
    check_rejected(
        verify_shard(Some(bad_more)),
        "sections.read_only_cuts.cuts_more",
        "cuts_more without 16",
    );
}

#[test]
fn section_64_invariants_file_lists() {
    let one = |cut: ReadOnlyCut| verify_shard(Some(ReadOnlyCuts { cuts: vec![cut], cuts_more: 0 }));

    // More than 16 entered.
    let mut ent17 = full_16("/s/e");
    ent17.push(b"/s/e/f99.h".to_vec());
    check_rejected(
        one(ReadOnlyCut { file: b"/v/a.h".to_vec(), entered: ent17, ..ReadOnlyCut::default() }),
        "sections.read_only_cuts.cuts[0].entered",
        "more than 16 entered",
    );

    // Non-ascending entered.
    check_rejected(
        one(ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            entered: vec![b"/s/b.h".to_vec(), b"/s/a.h".to_vec()],
            ..ReadOnlyCut::default()
        }),
        "sections.read_only_cuts.cuts[0].entered[1]",
        "entered is not strictly ascending",
    );

    // Non-canonical entered.
    check_rejected(
        one(ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            entered: vec![b"/s/../a.h".to_vec()],
            ..ReadOnlyCut::default()
        }),
        "sections.read_only_cuts.cuts[0].entered[0]",
        "entered file is not a canonical",
    );

    // entered_more without 16 entered.
    check_rejected(
        one(ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            entered: vec![b"/s/a.h".to_vec()],
            entered_more: 1,
            ..ReadOnlyCut::default()
        }),
        "sections.read_only_cuts.cuts[0].entered_more",
        "entered_more without 16",
    );

    // More than 16 tainted.
    let mut tnt17 = full_16("/s/t");
    tnt17.push(b"/s/t/f99.h".to_vec());
    check_rejected(
        one(ReadOnlyCut { file: b"/v/a.h".to_vec(), tainted: tnt17, ..ReadOnlyCut::default() }),
        "sections.read_only_cuts.cuts[0].tainted",
        "more than 16 tainted",
    );

    // Non-ascending tainted.
    check_rejected(
        one(ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            tainted: vec![b"/s/b.h".to_vec(), b"/s/a.h".to_vec()],
            ..ReadOnlyCut::default()
        }),
        "sections.read_only_cuts.cuts[0].tainted[1]",
        "tainted is not strictly ascending",
    );

    // Non-canonical tainted.
    check_rejected(
        one(ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            tainted: vec![b"rel.h".to_vec()],
            ..ReadOnlyCut::default()
        }),
        "sections.read_only_cuts.cuts[0].tainted[0]",
        "tainted file is not a canonical",
    );

    // tainted_more without 16 tainted.
    check_rejected(
        one(ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            tainted: vec![b"/s/a.h".to_vec()],
            tainted_more: 1,
            ..ReadOnlyCut::default()
        }),
        "sections.read_only_cuts.cuts[0].tainted_more",
        "tainted_more without 16",
    );
}
