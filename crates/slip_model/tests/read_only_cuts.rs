//! Section 48 (`read_only_cuts`) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §2.1, §9.3, §9.4): round trips in both forms, every
//! invariant in both forms, a shard without it unchanged in its bytes, and
//! a critical section id (< `FIRST_IGNORABLE`).

use slip_model::container::{FIRST_IGNORABLE, Reader, Writer};
use slip_model::formats::{JsonFormError, dump, undump};
use slip_model::json::{self, Value};
use slip_model::ownership::ReadOnlyCut;
use slip_model::wire::ErrorKind;
use slip_model::{Digest, Outcome, Phase, Shard, Status};

fn verify_shard(read_only_cuts: Option<Vec<ReadOnlyCut>>) -> Shard {
    Shard {
        observer: Digest([0x48; 32]),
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
        facts: None,
        consulted: None,
        cmdline_skipped: None,
        read_only_cuts,
    }
}

fn sample() -> Vec<ReadOnlyCut> {
    vec![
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
    ]
}

fn reseal(bytes: &[u8], payload: &[u8]) -> Vec<u8> {
    let r = Reader::open(bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    let ids: Vec<u64> = r.ids().collect();
    for id in ids {
        let p = if id == 48 { payload } else { r.section(id).unwrap() };
        w.section(id, p);
    }
    w.finish()
}

fn raw_read_only_cuts(entries: &[ReadOnlyCut]) -> Vec<u8> {
    let mut e = slip_model::wire::Encoder::new();
    e.count(entries.len());
    for x in entries {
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
    e.as_bytes().to_vec()
}

fn full_16(prefix: &str) -> Vec<Vec<u8>> {
    (0..ReadOnlyCut::FILES_MAX).map(|i| format!("{prefix}/f{i:02}.h").into_bytes()).collect()
}

#[test]
fn section_48_round_trips() {
    let cases = [
        sample(),
        vec![ReadOnlyCut {
            file: b"/vendor/dep.h".to_vec(),
            entered: Vec::new(),
            entered_more: 0,
            tainted: vec![b"/src/lib.h".to_vec()],
            tainted_more: 0,
        }],
        vec![ReadOnlyCut {
            file: b"/vendor/many.h".to_vec(),
            entered: full_16("/src/e"),
            entered_more: 3,
            tainted: full_16("/src/t"),
            tainted_more: 5,
        }],
    ];
    for entries in cases {
        let s = verify_shard(Some(entries));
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
            r.section(48).unwrap(),
            raw_read_only_cuts(s.read_only_cuts.as_deref().unwrap())
        );
    }
}

#[test]
fn section_48_absent_leaves_the_shard_unchanged() {
    let s = verify_shard(None);
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(r.section(48).is_none());
    let text = dump(&bytes).unwrap();
    assert!(!text.contains("read_only_cuts"), "{text}");
    const { assert!(48 < FIRST_IGNORABLE) };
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
    if let Some(cuts) = &bad.read_only_cuts {
        let arr: Vec<Value> = cuts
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
        if let Value::Object(root) = &mut v
            && let Some((_, Value::Object(secs))) = root.iter_mut().find(|(k, _)| k == "sections")
        {
            set_key(secs, "read_only_cuts", Value::Array(arr));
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
        let raw = raw_read_only_cuts(bad.read_only_cuts.as_deref().unwrap());
        let tampered = reseal(&base_bytes, &raw);
        let berr = Shard::from_bytes(&tampered).unwrap_err();
        assert_eq!(berr.kind, ErrorKind::Malformed, "binary err: {berr:?}");
        assert!(berr.what.contains(expected_msg), "binary msg: {berr:?}");
    }
}

#[test]
fn section_48_invariants() {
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
    check_rejected(verify_shard(Some(Vec::new())), "sections.read_only_cuts", "is empty");

    // More than 16 cutters.
    let many: Vec<ReadOnlyCut> = (0..17)
        .map(|i| ReadOnlyCut {
            file: format!("/v/c{i:02}.h").into_bytes(),
            entered: vec![b"/s/a.h".to_vec()],
            ..ReadOnlyCut::default()
        })
        .collect();
    check_rejected(verify_shard(Some(many)), "sections.read_only_cuts", "more than 16");

    // Non-ascending cutter files.
    let mut rev = sample();
    rev.reverse();
    check_rejected(verify_shard(Some(rev)), "sections.read_only_cuts[1]", "strictly ascending");

    // Non-canonical cutter file path.
    check_rejected(
        verify_shard(Some(vec![ReadOnlyCut {
            file: b"rel/a.h".to_vec(),
            entered: vec![b"/s/a.h".to_vec()],
            ..ReadOnlyCut::default()
        }])),
        "sections.read_only_cuts[0]",
        "canonical file path",
    );

    // Neither entered nor tainted.
    check_rejected(
        verify_shard(Some(vec![ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            ..ReadOnlyCut::default()
        }])),
        "sections.read_only_cuts[0]",
        "neither entered nor tainted",
    );
}

#[test]
fn section_48_invariants_file_lists() {
    // More than 16 entered.
    let mut ent17 = full_16("/s/e");
    ent17.push(b"/s/e/f99.h".to_vec());
    check_rejected(
        verify_shard(Some(vec![ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            entered: ent17,
            ..ReadOnlyCut::default()
        }])),
        "sections.read_only_cuts[0].entered",
        "more than 16 entered",
    );

    // Non-ascending entered.
    check_rejected(
        verify_shard(Some(vec![ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            entered: vec![b"/s/b.h".to_vec(), b"/s/a.h".to_vec()],
            ..ReadOnlyCut::default()
        }])),
        "sections.read_only_cuts[0].entered[1]",
        "entered is not strictly ascending",
    );

    // Non-canonical entered.
    check_rejected(
        verify_shard(Some(vec![ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            entered: vec![b"/s/../a.h".to_vec()],
            ..ReadOnlyCut::default()
        }])),
        "sections.read_only_cuts[0].entered[0]",
        "entered file is not a canonical",
    );

    // entered_more without 16 entered.
    check_rejected(
        verify_shard(Some(vec![ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            entered: vec![b"/s/a.h".to_vec()],
            entered_more: 1,
            ..ReadOnlyCut::default()
        }])),
        "sections.read_only_cuts[0].entered_more",
        "entered_more without 16",
    );

    // More than 16 tainted.
    let mut tnt17 = full_16("/s/t");
    tnt17.push(b"/s/t/f99.h".to_vec());
    check_rejected(
        verify_shard(Some(vec![ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            tainted: tnt17,
            ..ReadOnlyCut::default()
        }])),
        "sections.read_only_cuts[0].tainted",
        "more than 16 tainted",
    );

    // Non-ascending tainted.
    check_rejected(
        verify_shard(Some(vec![ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            tainted: vec![b"/s/b.h".to_vec(), b"/s/a.h".to_vec()],
            ..ReadOnlyCut::default()
        }])),
        "sections.read_only_cuts[0].tainted[1]",
        "tainted is not strictly ascending",
    );

    // Non-canonical tainted.
    check_rejected(
        verify_shard(Some(vec![ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            tainted: vec![b"rel.h".to_vec()],
            ..ReadOnlyCut::default()
        }])),
        "sections.read_only_cuts[0].tainted[0]",
        "tainted file is not a canonical",
    );

    // tainted_more without 16 tainted.
    check_rejected(
        verify_shard(Some(vec![ReadOnlyCut {
            file: b"/v/a.h".to_vec(),
            tainted: vec![b"/s/a.h".to_vec()],
            tainted_more: 1,
            ..ReadOnlyCut::default()
        }])),
        "sections.read_only_cuts[0].tainted_more",
        "tainted_more without 16",
    );
}
