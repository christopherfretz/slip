//! Tests for the verify shard section `token_use` (id 36, WP-154 §5.5).

use std::collections::HashMap;

use slip_model::container::{TRAILER_LEN, Writer};
use slip_model::formats::{content_id, dump, undump};
use slip_model::hash::content_digest;
use slip_model::json::{self, Value};
use slip_model::token_use::{
    EntrySeen, FailedRow, Gone, Home, Missing, MissingWhy, TokenSeen, TokenUse,
};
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

fn shard_with(phase: Phase, status: Status, token_use: Option<TokenUse>) -> Shard {
    Shard {
        observer: d(0x33),
        phase,
        round: 1,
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
        existing_use: None,
        token_use,
        watched_rows: None,
    }
}

/// Independent encoder of `token_use` (section 36), returning the sealed shard
/// bytes and a map of JSON path -> byte offset inside the shard.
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
    if let Some(tu) = &s.token_use {
        let mut e = Encoder::new();
        let mut local = HashMap::new();
        local.insert("sections.token_use".to_owned(), 0usize);
        e.count(tu.tokens.len());
        for (i, tok) in tu.tokens.iter().enumerate() {
            local.insert(format!("sections.token_use.tokens[{i}]"), e.as_bytes().len());
            e.uv(tok.token);
            local.insert(format!("sections.token_use.tokens[{i}].entries"), e.as_bytes().len());
            e.count(tok.entries.len());
            for (j, entry) in tok.entries.iter().enumerate() {
                let p = format!("sections.token_use.tokens[{i}].entries[{j}]");
                e.uv(entry.rows).bool(entry.known);
                local.insert(format!("{p}.vanished"), e.as_bytes().len());
                e.count(entry.vanished.len());
                for (k, g) in entry.vanished.iter().enumerate() {
                    local.insert(format!("{p}.vanished[{k}]"), e.as_bytes().len());
                    e.digest(&g.spec).str(&g.name);
                }
                local.insert(format!("{p}.witnessed"), e.as_bytes().len());
                e.uv(entry.witnessed).uv(entry.unrowed);
                local.insert(format!("{p}.missing"), e.as_bytes().len());
                match &entry.missing {
                    None => {
                        e.u8(0);
                    }
                    Some(m) => {
                        e.u8(1);
                        local.insert(format!("{p}.missing.spec"), e.as_bytes().len());
                        match &m.spec {
                            None => e.u8(0),
                            Some(k) => e.u8(1).digest(k),
                        };
                        local.insert(format!("{p}.missing.spec_name"), e.as_bytes().len());
                        e.str(&m.spec_name);
                        local.insert(format!("{p}.missing.why"), e.as_bytes().len());
                        e.uv(m.why as u64);
                        local.insert(format!("{p}.missing.unit"), e.as_bytes().len());
                        match &m.unit {
                            None => e.u8(0),
                            Some(k) => e.u8(1).digest(k),
                        };
                        local.insert(format!("{p}.missing.unit_name"), e.as_bytes().len());
                        e.str(&m.unit_name);
                    }
                }
                e.str(&entry.context).count(entry.homes.len());
                for (k, h) in entry.homes.iter().enumerate() {
                    local.insert(format!("{p}.homes[{k}]"), e.as_bytes().len());
                    e.digest(&h.key).digest(&h.digest).uv(h.ordinal);
                }
                local.insert(format!("{p}.failed"), e.as_bytes().len());
                e.count(entry.failed.len());
                for f in &entry.failed {
                    match &f.spec {
                        None => e.u8(0),
                        Some(k) => e.u8(1).digest(k),
                    };
                    e.str(&f.spec_name);
                    match &f.found {
                        None => e.u8(0),
                        Some(k) => e.u8(1).digest(k),
                    };
                    e.str(&f.name);
                }
            }
        }
        let payload = e.into_bytes();
        w.section(36, &payload);
        let bytes = w.finish();
        // Find where section 36 payload starts: right before `end` + trailer.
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
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), *s);
    let text = dump(&bytes).unwrap();
    let v = parse(&text);
    assert_eq!(Shard::from_json(&v).unwrap(), *s);
    assert_eq!(undump(&v).unwrap(), bytes);
    assert_eq!(content_id(&bytes).unwrap().as_bytes(), &bytes[bytes.len() - 32..]);
}

fn vouched_entry() -> EntrySeen {
    EntrySeen {
        rows: 2,
        known: true,
        vanished: vec![],
        witnessed: 2,
        unrowed: 0,
        missing: None,
        context: String::new(),
        homes: vec![
            Home { key: d(0x10), digest: d(0x20), ordinal: 0 },
            Home { key: d(0x10), digest: d(0x21), ordinal: 1 },
        ],
        failed: vec![FailedRow {
            spec: Some(d(0x30)),
            spec_name: "c<X>".to_owned(),
            found: Some(d(0x31)),
            name: "X::h".to_owned(),
        }],
    }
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

// Round-trip of empty `token_use`, vouched, not-instantiated, and all six
// `MissingWhy` reasons with `known`, `vanished`, `unrowed`, `homes`, `failed`.
#[test]
fn token_use_round_trip_all_states_and_six_reasons() {
    // Empty `TokenUse` is valid.
    round_trip(&shard_with(Phase::Verify, Status::Ok, Some(TokenUse { tokens: vec![] })));

    let all_entries = vec![
        // 0: vouched
        vouched_entry(),
        // 1: not instantiated (known, 0 rows, no missing)
        EntrySeen {
            rows: 0,
            known: true,
            vanished: vec![],
            witnessed: 0,
            unrowed: 0,
            missing: None,
            context: String::new(),
            homes: vec![],
            failed: vec![],
        },
        // 2: RowVanished
        EntrySeen {
            rows: 1,
            known: true,
            vanished: vec![
                Gone { spec: d(0x41), name: "S<A>".to_owned() },
                Gone { spec: d(0x42), name: "S<B>".to_owned() },
            ],
            witnessed: 1,
            unrowed: 0,
            missing: Some(Missing {
                spec: Some(d(0x41)),
                spec_name: "S<A>".to_owned(),
                why: MissingWhy::RowVanished,
                unit: None,
                unit_name: String::new(),
            }),
            context: String::new(),
            homes: vec![],
            failed: vec![],
        },
        // 3: NoRow
        EntrySeen {
            rows: 0,
            known: true,
            vanished: vec![],
            witnessed: 0,
            unrowed: 2,
            missing: Some(Missing {
                spec: None,
                spec_name: String::new(),
                why: MissingWhy::NoRow,
                unit: Some(d(0x50)),
                unit_name: "c<X>".to_owned(),
            }),
            context: String::new(),
            homes: vec![],
            failed: vec![],
        },
        // 4: NoUnit
        EntrySeen {
            rows: 1,
            known: true,
            vanished: vec![],
            witnessed: 0,
            unrowed: 0,
            missing: Some(Missing {
                spec: None,
                spec_name: "(lambda)".to_owned(),
                why: MissingWhy::NoUnit,
                unit: None,
                unit_name: String::new(),
            }),
            context: "static_assert".to_owned(),
            homes: vec![],
            failed: vec![],
        },
        // 5: UnitNotMatched
        EntrySeen {
            rows: 2,
            known: true,
            vanished: vec![],
            witnessed: 1,
            unrowed: 0,
            missing: Some(Missing {
                spec: Some(d(0x60)),
                spec_name: "f<int>".to_owned(),
                why: MissingWhy::UnitNotMatched,
                unit: Some(d(0x61)),
                unit_name: "f<int>::<definition>".to_owned(),
            }),
            context: String::new(),
            homes: vec![],
            failed: vec![],
        },
        // 6: Ambiguous
        EntrySeen {
            rows: 2,
            known: false,
            vanished: vec![],
            witnessed: 1,
            unrowed: 0,
            missing: Some(Missing {
                spec: Some(d(0x70)),
                spec_name: "m<S>".to_owned(),
                why: MissingWhy::Ambiguous,
                unit: None,
                unit_name: String::new(),
            }),
            context: String::new(),
            homes: vec![],
            failed: vec![],
        },
        // 7: Unseated
        EntrySeen {
            rows: 0,
            known: false,
            vanished: vec![],
            witnessed: 0,
            unrowed: 0,
            missing: Some(Missing {
                spec: None,
                spec_name: String::new(),
                why: MissingWhy::Unseated,
                unit: None,
                unit_name: String::new(),
            }),
            context: String::new(),
            homes: vec![],
            failed: vec![],
        },
    ];
    let tu = TokenUse {
        tokens: vec![
            TokenSeen { token: 0, entries: all_entries },
            TokenSeen { token: 3, entries: vec![vouched_entry()] },
        ],
    };
    round_trip(&shard_with(Phase::Verify, Status::Ok, Some(tu)));
}

// Every invariant check of `token_use` (WP-154 §5.5), verified in binary (exact
// offset), JSON (exact path) and `validate()`.
#[test]
fn token_use_rejects_every_violation() {
    let base_tu = |entries: Vec<EntrySeen>| {
        shard_with(
            Phase::Verify,
            Status::Ok,
            Some(TokenUse { tokens: vec![TokenSeen { token: 0, entries }] }),
        )
    };

    // Phase / status.
    assert_rejected(
        &shard_with(Phase::Map, Status::Ok, Some(TokenUse::default())),
        "sections.token_use",
        "a token_use section in a shard whose phase is not verify",
    );
    assert_rejected(
        &shard_with(Phase::Verify, Status::Diagnosed, Some(TokenUse::default())),
        "sections.token_use",
        "a token_use section in a shard whose status is not ok",
    );

    // Unlisted MissingWhy values (0 and 7).
    let s = base_tu(vec![EntrySeen {
        rows: 1,
        known: true,
        vanished: vec![],
        witnessed: 0,
        unrowed: 0,
        missing: Some(Missing {
            spec: None,
            spec_name: "x".to_owned(),
            why: MissingWhy::NoUnit,
            unit: None,
            unit_name: String::new(),
        }),
        context: String::new(),
        homes: vec![],
        failed: vec![],
    }]);
    let (bytes, marks) = raw_shard_with_offsets(&s);
    let why_off = marks["sections.token_use.tokens[0].entries[0].missing.why"];
    for bad in [0u8, 7] {
        let e = Shard::from_bytes(&patch(&bytes, why_off, 1, bad)).unwrap_err();
        assert_eq!((e.kind, e.offset, e.what), (ErrorKind::Malformed, why_off, "unlisted MissingWhy value"));
    }

    // Tokens not strictly ascending (unsorted and duplicate).
    assert_rejected(
        &shard_with(
            Phase::Verify,
            Status::Ok,
            Some(TokenUse {
                tokens: vec![
                    TokenSeen { token: 2, entries: vec![vouched_entry()] },
                    TokenSeen { token: 1, entries: vec![vouched_entry()] },
                ],
            }),
        ),
        "sections.token_use.tokens[1]",
        "tokens are not strictly ascending by token",
    );
    assert_rejected(
        &shard_with(
            Phase::Verify,
            Status::Ok,
            Some(TokenUse {
                tokens: vec![
                    TokenSeen { token: 2, entries: vec![vouched_entry()] },
                    TokenSeen { token: 2, entries: vec![vouched_entry()] },
                ],
            }),
        ),
        "sections.token_use.tokens[1]",
        "tokens are not strictly ascending by token",
    );

    // Empty entries.
    assert_rejected(
        &base_tu(vec![]),
        "sections.token_use.tokens[0].entries",
        "a token has no entry",
    );

    // Vanished when known is false.
    assert_rejected(
        &base_tu(vec![EntrySeen {
            known: false,
            vanished: vec![Gone { spec: d(1), name: "S".to_owned() }],
            ..vouched_entry()
        }]),
        "sections.token_use.tokens[0].entries[0].vanished",
        "vanished is not empty when known is false",
    );

    // Vanished not strictly ascending.
    assert_rejected(
        &base_tu(vec![EntrySeen {
            known: true,
            vanished: vec![
                Gone { spec: d(2), name: "B".to_owned() },
                Gone { spec: d(1), name: "A".to_owned() },
            ],
            missing: Some(Missing {
                spec: Some(d(2)),
                spec_name: "B".to_owned(),
                why: MissingWhy::RowVanished,
                unit: None,
                unit_name: String::new(),
            }),
            ..vouched_entry()
        }]),
        "sections.token_use.tokens[0].entries[0].vanished[1]",
        "vanished is not strictly ascending",
    );

    // Witnessed > rows.
    assert_rejected(
        &base_tu(vec![EntrySeen { rows: 1, witnessed: 2, ..vouched_entry() }]),
        "sections.token_use.tokens[0].entries[0].witnessed",
        "witnessed is more than rows",
    );

    // Missing absent when outcome-only (vanished / unrowed / witnessed < rows / !known).
    assert_rejected(
        &base_tu(vec![EntrySeen {
            vanished: vec![Gone { spec: d(1), name: "S".to_owned() }],
            missing: None,
            ..vouched_entry()
        }]),
        "sections.token_use.tokens[0].entries[0].missing",
        "missing is absent for an outcome-only entry",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen { unrowed: 1, missing: None, ..vouched_entry() }]),
        "sections.token_use.tokens[0].entries[0].missing",
        "missing is absent for an outcome-only entry",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen { witnessed: 1, missing: None, ..vouched_entry() }]),
        "sections.token_use.tokens[0].entries[0].missing",
        "missing is absent for an outcome-only entry",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen { known: false, missing: None, ..vouched_entry() }]),
        "sections.token_use.tokens[0].entries[0].missing",
        "missing is absent for an outcome-only entry",
    );

    // Missing present when not outcome-only.
    assert_rejected(
        &base_tu(vec![EntrySeen {
            missing: Some(Missing {
                spec: None,
                spec_name: String::new(),
                why: MissingWhy::Unseated,
                unit: None,
                unit_name: String::new(),
            }),
            ..vouched_entry()
        }]),
        "sections.token_use.tokens[0].entries[0].missing",
        "missing is present for an entry that is not outcome-only",
    );

    // Missing.why mismatch for each priority level + sub-field checks.
    let m = |spec: Option<Digest>, spec_name: &str, why: MissingWhy, unit: Option<Digest>, unit_name: &str| {
        Some(Missing {
            spec,
            spec_name: spec_name.to_owned(),
            why,
            unit,
            unit_name: unit_name.to_owned(),
        })
    };
    let e0 = "sections.token_use.tokens[0].entries[0]";
    // RowVanished checks
    assert_rejected(
        &base_tu(vec![EntrySeen {
            vanished: vec![Gone { spec: d(1), name: "S".to_owned() }],
            missing: m(None, "", MissingWhy::NoRow, Some(d(2)), "u"),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.why"),
        "missing.why must be row_vanished",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            vanished: vec![Gone { spec: d(1), name: "S".to_owned() }],
            missing: m(None, "S", MissingWhy::RowVanished, None, ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.spec"),
        "missing.spec is absent for row_vanished",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            vanished: vec![Gone { spec: d(1), name: "S".to_owned() }],
            missing: m(Some(d(1)), "S", MissingWhy::RowVanished, Some(d(2)), ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.unit"),
        "missing.unit is present for row_vanished",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            vanished: vec![Gone { spec: d(1), name: "S".to_owned() }],
            missing: m(Some(d(1)), "S", MissingWhy::RowVanished, None, "u"),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.unit_name"),
        "missing.unit_name is not empty for row_vanished",
    );
    // NoRow checks
    assert_rejected(
        &base_tu(vec![EntrySeen {
            unrowed: 1,
            missing: m(None, "", MissingWhy::NoUnit, None, ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.why"),
        "missing.why must be no_row",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            unrowed: 1,
            missing: m(Some(d(1)), "", MissingWhy::NoRow, Some(d(2)), "u"),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.spec"),
        "missing.spec is present for no_row",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            unrowed: 1,
            missing: m(None, "S", MissingWhy::NoRow, Some(d(2)), "u"),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.spec_name"),
        "missing.spec_name is not empty for no_row",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            unrowed: 1,
            missing: m(None, "", MissingWhy::NoRow, None, ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.unit"),
        "missing.unit is absent for no_row",
    );
    // witnessed < rows checks
    assert_rejected(
        &base_tu(vec![EntrySeen {
            witnessed: 1,
            missing: m(None, "", MissingWhy::Unseated, None, ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.why"),
        "missing.why must be no_unit, unit_not_matched or ambiguous",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            witnessed: 1,
            missing: m(Some(d(1)), "S", MissingWhy::UnitNotMatched, None, ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.unit"),
        "missing.unit is absent for unit_not_matched",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            witnessed: 1,
            missing: m(Some(d(1)), "S", MissingWhy::NoUnit, Some(d(2)), ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.unit"),
        "missing.unit is present for no_unit or ambiguous",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            witnessed: 1,
            missing: m(Some(d(1)), "S", MissingWhy::Ambiguous, None, "u"),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.unit_name"),
        "missing.unit_name is not empty for no_unit or ambiguous",
    );
    // Unseated checks
    assert_rejected(
        &base_tu(vec![EntrySeen {
            known: false,
            missing: m(None, "", MissingWhy::NoUnit, None, ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.why"),
        "missing.why must be unseated",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            known: false,
            missing: m(Some(d(1)), "", MissingWhy::Unseated, None, ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.spec"),
        "missing.spec is present for unseated",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            known: false,
            missing: m(None, "S", MissingWhy::Unseated, None, ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.spec_name"),
        "missing.spec_name is not empty for unseated",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            known: false,
            missing: m(None, "", MissingWhy::Unseated, Some(d(1)), ""),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.unit"),
        "missing.unit is present for unseated",
    );
    assert_rejected(
        &base_tu(vec![EntrySeen {
            known: false,
            missing: m(None, "", MissingWhy::Unseated, None, "u"),
            ..vouched_entry()
        }]),
        &format!("{e0}.missing.unit_name"),
        "missing.unit_name is not empty for unseated",
    );

    // Homes not strictly ascending by (key, ordinal) (including duplicate key+ordinal with different digest).
    assert_rejected(
        &base_tu(vec![EntrySeen {
            homes: vec![
                Home { key: d(0x10), digest: d(0x20), ordinal: 1 },
                Home { key: d(0x10), digest: d(0x21), ordinal: 1 },
            ],
            ..vouched_entry()
        }]),
        &format!("{e0}.homes[1]"),
        "homes are not strictly ascending by (key, ordinal)",
    );

    // Failed more than rows.
    assert_rejected(
        &base_tu(vec![EntrySeen {
            rows: 0,
            witnessed: 0,
            failed: vec![FailedRow {
                spec: None,
                spec_name: "x".to_owned(),
                found: None,
                name: "y".to_owned(),
            }],
            ..vouched_entry()
        }]),
        &format!("{e0}.failed"),
        "failed has more entries than rows",
    );
}
