//! Tests for the verify shard section `token_use` (id 36, WP-154 §5.5).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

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
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use,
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
        one_sided_derived: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    }
}

/// Independent encoder of `token_use` (section 36), returning the sealed shard
/// bytes and a map of JSON path -> byte offset inside the shard.
fn raw_shard_with_offsets(shard: &Shard) -> (Vec<u8>, HashMap<String, usize>) {
    let mut header = Encoder::new();
    header.digest(&shard.observer).uv(shard.phase as u64).uv(shard.round);
    let mut outcome = Encoder::new();
    outcome
        .uv(shard.outcome.status as u64)
        .uv(shard.outcome.errors)
        .uv(shard.outcome.warnings)
        .str(&shard.outcome.message);
    let mut counters = Encoder::new();
    counters.count(shard.counters.len());
    for counter in &shard.counters {
        counters.str(&counter.name).uv(counter.value);
    }
    let mut writer = Writer::new(*b"SHRD", Shard::VERSION);
    writer.section(1, &header.into_bytes());
    writer.section(2, &outcome.into_bytes());
    writer.section(4, &counters.into_bytes());

    let mut marks = HashMap::new();
    if let Some(tu) = &shard.token_use {
        let mut enc = Encoder::new();
        let mut local = HashMap::new();
        local.insert("sections.token_use".to_owned(), 0usize);
        enc.count(tu.tokens.len());
        for (ti, tok) in tu.tokens.iter().enumerate() {
            local.insert(format!("sections.token_use.tokens[{ti}]"), enc.as_bytes().len());
            enc.uv(tok.token);
            local.insert(format!("sections.token_use.tokens[{ti}].entries"), enc.as_bytes().len());
            enc.count(tok.entries.len());
            for (ei, entry) in tok.entries.iter().enumerate() {
                let prefix = format!("sections.token_use.tokens[{ti}].entries[{ei}]");
                enc.uv(entry.rows).bool(entry.known);
                local.insert(format!("{prefix}.vanished"), enc.as_bytes().len());
                enc.count(entry.vanished.len());
                for (vi, gone) in entry.vanished.iter().enumerate() {
                    local.insert(format!("{prefix}.vanished[{vi}]"), enc.as_bytes().len());
                    enc.digest(&gone.spec).str(&gone.name);
                }
                local.insert(format!("{prefix}.witnessed"), enc.as_bytes().len());
                enc.uv(entry.witnessed).uv(entry.unrowed);
                local.insert(format!("{prefix}.missing"), enc.as_bytes().len());
                match &entry.missing {
                    None => {
                        enc.u8(0);
                    }
                    Some(missing) => {
                        enc.u8(1);
                        local.insert(format!("{prefix}.missing.spec"), enc.as_bytes().len());
                        match &missing.spec {
                            None => enc.u8(0),
                            Some(key) => enc.u8(1).digest(key),
                        };
                        local.insert(format!("{prefix}.missing.spec_name"), enc.as_bytes().len());
                        enc.str(&missing.spec_name);
                        local.insert(format!("{prefix}.missing.why"), enc.as_bytes().len());
                        enc.uv(missing.why as u64);
                        local.insert(format!("{prefix}.missing.unit"), enc.as_bytes().len());
                        match &missing.unit {
                            None => enc.u8(0),
                            Some(key) => enc.u8(1).digest(key),
                        };
                        local.insert(format!("{prefix}.missing.unit_name"), enc.as_bytes().len());
                        enc.str(&missing.unit_name);
                    }
                }
                enc.str(&entry.context).count(entry.homes.len());
                for (hi, home) in entry.homes.iter().enumerate() {
                    local.insert(format!("{prefix}.homes[{hi}]"), enc.as_bytes().len());
                    enc.digest(&home.key).digest(&home.digest).uv(home.ordinal);
                }
                local.insert(format!("{prefix}.failed"), enc.as_bytes().len());
                enc.count(entry.failed.len());
                for failed in &entry.failed {
                    match &failed.spec {
                        None => enc.u8(0),
                        Some(key) => enc.u8(1).digest(key),
                    };
                    enc.str(&failed.spec_name);
                    match &failed.found {
                        None => enc.u8(0),
                        Some(key) => enc.u8(1).digest(key),
                    };
                    enc.str(&failed.name);
                }
            }
        }
        let payload = enc.into_bytes();
        writer.section(36, &payload);
        let bytes = writer.finish();
        // Find where section 36 payload starts: right before `end` + trailer.
        let base = bytes.len() - TRAILER_LEN - 1 - payload.len();
        for (path, off) in local {
            marks.insert(path, base + off);
        }
        return (bytes, marks);
    }
    (writer.finish(), marks)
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
#[allow(
    clippy::too_many_lines,
    reason = "builds all eight EntrySeen states and six MissingWhy variants"
)]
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
    let s = shard_with(Phase::Verify, Status::Ok, Some(tu));
    round_trip(&s);

    // WP-154 FR1 (SF4): pin verify shard golden with section 36 `token_use`.
    let bytes = s.to_bytes();
    let text = dump(&bytes).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/shard-token-use.json");
    if std::env::var_os("SLIP_BLESS").is_some() {
        fs::write(&path, &text).unwrap();
    } else {
        let expected = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}; run with SLIP_BLESS=1 to create", path.display()));
        assert_eq!(
            text, expected,
            "shard-token-use.json differs from its golden; SLIP_BLESS=1 rewrites it"
        );
    }
    assert_eq!(undump(&parse(&text)).unwrap(), bytes);
    assert_eq!(Shard::from_json(&parse(&text)).unwrap(), s);
}

// Every invariant check of `token_use` (WP-154 §5.5), verified in binary (exact
// offset), JSON (exact path) and `validate()`.
#[test]
#[allow(clippy::too_many_lines, reason = "one assertion per invariant row of token_use")]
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
        assert_eq!(
            (e.kind, e.offset, e.what),
            (ErrorKind::Malformed, why_off, "unlisted MissingWhy value")
        );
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
    let m = |spec: Option<Digest>,
             spec_name: &str,
             why: MissingWhy,
             unit: Option<Digest>,
             unit_name: &str| {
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
