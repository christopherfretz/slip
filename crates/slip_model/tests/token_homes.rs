//! Tests for the verify shard section `token_homes` (id 39, WP-294,
//! `spec/model.md` §8.14).

use std::collections::HashMap;

use slip_model::container::{TRAILER_LEN, Writer};
use slip_model::formats::{content_id, dump, undump};
use slip_model::json;
use slip_model::token_homes::{EntryHomes, TokenHomes};
use slip_model::token_use::Home;
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Digest, Outcome, Phase, Shard, Status};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn shard_with(phase: Phase, status: Status, token_homes: Option<Vec<TokenHomes>>) -> Shard {
    Shard {
        observer: d(0x33),
        phase,
        round: 1,
        outcome: if status == Status::Ok {
            Outcome { status, errors: 0, warnings: 0, message: String::new() }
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
        token_homes,
        base_image: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
    }
}

fn home(k: u8, g: u8, ordinal: u64) -> Home {
    Home { key: d(k), digest: d(g), ordinal }
}

fn sample() -> Vec<TokenHomes> {
    vec![
        TokenHomes {
            token: 0,
            entries: vec![
                EntryHomes { rows: 2, complete: true, homes: vec![home(1, 2, 0), home(1, 3, 0)] },
                EntryHomes { rows: 0, complete: false, homes: vec![] },
            ],
        },
        TokenHomes {
            token: 3,
            entries: vec![EntryHomes {
                rows: 0,
                complete: true,
                homes: vec![home(1, 2, 0), home(1, 2, 1), home(4, 0, 0)],
            }],
        },
    ]
}

/// An independent encoder of a shard with section 39 only: the sealed
/// bytes and each JSON path's byte offset.
fn raw(shard: &Shard) -> (Vec<u8>, HashMap<String, usize>) {
    let mut header = Encoder::new();
    header.digest(&shard.observer).uv(shard.phase as u64).uv(shard.round);
    let mut outcome = Encoder::new();
    outcome
        .uv(shard.outcome.status as u64)
        .uv(shard.outcome.errors)
        .uv(shard.outcome.warnings)
        .str(&shard.outcome.message);
    let mut counters = Encoder::new();
    counters.count(0);
    let mut writer = Writer::new(*b"SHRD", Shard::VERSION);
    writer.section(1, &header.into_bytes());
    writer.section(2, &outcome.into_bytes());
    writer.section(4, &counters.into_bytes());
    let t = shard.token_homes.as_ref().unwrap();
    let mut enc = Encoder::new();
    let mut local = HashMap::new();
    local.insert("sections.token_homes".to_owned(), 0usize);
    enc.count(t.len());
    for (i, tok) in t.iter().enumerate() {
        local.insert(format!("sections.token_homes[{i}]"), enc.as_bytes().len());
        enc.uv(tok.token);
        local.insert(format!("sections.token_homes[{i}].entries"), enc.as_bytes().len());
        enc.count(tok.entries.len());
        for (j, e) in tok.entries.iter().enumerate() {
            enc.uv(e.rows).bool(e.complete).count(e.homes.len());
            for (k, h) in e.homes.iter().enumerate() {
                local.insert(
                    format!("sections.token_homes[{i}].entries[{j}].homes[{k}]"),
                    enc.as_bytes().len(),
                );
                enc.digest(&h.key).digest(&h.digest).uv(h.ordinal);
            }
        }
    }
    let payload = enc.into_bytes();
    writer.section(39, &payload);
    let bytes = writer.finish();
    let base = bytes.len() - TRAILER_LEN - 1 - payload.len();
    (bytes, local.into_iter().map(|(p, o)| (p, base + o)).collect())
}

fn assert_rejected(s: &Shard, path: &str, want: &str) {
    let err = s.validate().expect_err(want);
    assert!(err.contains(path) && err.contains(want), "validate: {err}");
    let (bytes, marks) = raw(s);
    let off = *marks.get(path).unwrap_or_else(|| panic!("no mark for {path}"));
    let e = Shard::from_bytes(&bytes).expect_err(want);
    assert_eq!((e.kind, e.offset, e.what), (ErrorKind::Malformed, off, want), "binary: {path}");
    let je = Shard::from_json(&s.to_json()).expect_err(want);
    assert_eq!((je.path.as_str(), je.message.as_str()), (path, want), "json: {path}");
}

// Round trip in binary and JSON, against the independent encoder.
#[test]
fn token_homes_round_trip() {
    let s = shard_with(Phase::Verify, Status::Ok, Some(sample()));
    s.validate().unwrap();
    let bytes = s.to_bytes();
    assert_eq!(bytes, raw(&s).0, "to_bytes agrees with the independent encoder");
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let v = json::parse(dump(&bytes).unwrap().as_bytes()).unwrap();
    assert_eq!(Shard::from_json(&v).unwrap(), s);
    assert_eq!(undump(&v).unwrap(), bytes);
    assert_eq!(content_id(&bytes).unwrap().as_bytes(), &bytes[bytes.len() - 32..]);
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"token_homes\""), "{text}");
}

// Every invariant of §8.14, in binary (the offset named) and JSON (the
// path named).
#[test]
fn token_homes_rejects_every_violation() {
    assert_rejected(
        &shard_with(Phase::Map, Status::Ok, Some(sample())),
        "sections.token_homes",
        "a token_homes section in a shard whose phase is not verify",
    );
    assert_rejected(
        &shard_with(Phase::Verify, Status::Failed, Some(sample())),
        "sections.token_homes",
        "a token_homes section in a shard whose status is not ok",
    );
    assert_rejected(
        &shard_with(Phase::Verify, Status::Ok, Some(vec![])),
        "sections.token_homes",
        "an empty token_homes",
    );
    let mut t = sample();
    t[1].token = 0;
    assert_rejected(
        &shard_with(Phase::Verify, Status::Ok, Some(t)),
        "sections.token_homes[1]",
        "tokens are not strictly ascending by token",
    );
    let mut t = sample();
    t[1].entries.clear();
    assert_rejected(
        &shard_with(Phase::Verify, Status::Ok, Some(t)),
        "sections.token_homes[1].entries",
        "a token has no entry",
    );
    // Equal homes, and each of key, digest and ordinal out of order.
    for (a, b) in [
        (home(1, 2, 0), home(1, 2, 0)),
        (home(2, 0, 0), home(1, 9, 9)),
        (home(1, 3, 0), home(1, 2, 9)),
        (home(1, 2, 1), home(1, 2, 0)),
    ] {
        let mut t = sample();
        t[1].entries[0].homes = vec![a, b];
        assert_rejected(
            &shard_with(Phase::Verify, Status::Ok, Some(t)),
            "sections.token_homes[1].entries[0].homes[1]",
            "homes are not strictly ascending by (key, digest, ordinal)",
        );
    }
}
