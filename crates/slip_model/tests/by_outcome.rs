//! Section 49 (`by_outcome`) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §4 step 5, §7.1; work package WP-342): round trips in
//! both forms, a critical id, and every invariant in the value, the binary
//! form and the JSON form, with its path.

use slip_model::agreement::Binding;
use slip_model::container::{FIRST_IGNORABLE, Reader, Writer};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{dump, undump};
use slip_model::json::{self, Value};
use slip_model::names::Names;
use slip_model::verdict::{
    ByOutcome, Finding, FindingKind, Verdict, VerdictKind, Waived, WaivedTemplate,
};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};

const SECTION_ID: u64 = 49;

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn verdict(kind: VerdictKind, total: u64) -> Verdict {
    let findings = (0..total.min(2))
        .map(|i| Finding {
            kind: FindingKind::DerivedIndeterminate,
            key: Some(d(0x90 + i as u8)),
            file: b"/src/a.h".to_vec(),
            pre: Some(d(0x91)),
            post: Some(d(0x91)),
            name: String::new(),
            location: None,
        })
        .collect();
    Verdict {
        kind,
        pre: d(0x10),
        rules: d(0x20),
        reason: String::new(),
        only_pre: 0,
        only_post: 0,
        used: Vec::new(),
        total,
        findings,
    }
}

fn sample() -> ByOutcome {
    ByOutcome {
        keys: 3,
        waived: vec![
            Waived { cause: "substitution/diverged".into(), kind: "class".into(), keys: 1 },
            Waived { cause: "substitution/unaccounted".into(), kind: "class".into(), keys: 2 },
            Waived { cause: "substitution/unaccounted".into(), kind: "function".into(), keys: 1 },
        ],
        templates: vec![
            WaivedTemplate { name: "std::vector".into(), keys: 2 },
            WaivedTemplate { name: "llvm::SmallVector".into(), keys: 1 },
        ],
        templates_more: 0,
        nominations: Vec::new(),
    }
}

fn verify_shard(by_outcome: Option<ByOutcome>) -> Shard {
    Shard {
        observer: d(0x01),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters: vec![Counter { name: "verify.findings".to_owned(), value: 3 }],
        digests: Some(Digests {
            scheme: SCHEME,
            tu: tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        }),
        surplus: None,
        verdict: Some(verdict(VerdictKind::Mismatch, 3)),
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
        by_outcome,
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

fn encode(b: &ByOutcome) -> Vec<u8> {
    let mut e = Encoder::new();
    e.uv(b.keys);
    e.count(b.waived.len());
    for w in &b.waived {
        e.str(&w.cause).str(&w.kind).uv(w.keys);
    }
    e.count(b.templates.len());
    for t in &b.templates {
        e.str(&t.name).uv(t.keys);
    }
    e.uv(b.templates_more);
    e.into_bytes()
}

fn render(b: &ByOutcome) -> Value {
    let o = |m: Vec<(&str, Value)>| {
        Value::Object(m.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    };
    let n = |v: u64| Value::Int(i128::from(v));
    o(vec![
        ("keys", n(b.keys)),
        (
            "waived",
            Value::Array(
                b.waived
                    .iter()
                    .map(|w| {
                        o(vec![
                            ("cause", Value::Str(w.cause.clone())),
                            ("kind", Value::Str(w.kind.clone())),
                            ("keys", n(w.keys)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "templates",
            Value::Array(
                b.templates
                    .iter()
                    .map(|t| o(vec![("name", Value::Str(t.name.clone())), ("keys", n(t.keys))]))
                    .collect(),
            ),
        ),
        ("templates_more", n(b.templates_more)),
    ])
}

/// The shard's binary and JSON forms with `s.by_outcome` written as is,
/// past the writer's checks.
fn splice(s: &Shard) -> (Vec<u8>, Value) {
    let mut base = s.clone();
    let b = base.by_outcome.take().expect("a section to splice");
    let base_bin = base.to_bytes();
    let r = Reader::open(&base_bin, Shard::KIND, Shard::VERSION).unwrap();
    let mut ids: Vec<u64> = r.ids().collect();
    ids.push(SECTION_ID);
    ids.sort_unstable();
    let payload = encode(&b);
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in ids {
        if id == SECTION_ID {
            w.section(id, &payload);
        } else {
            w.section(id, r.section(id).unwrap());
        }
    }
    let mut json = base.to_json();
    let Value::Object(top) = &mut json else { unreachable!() };
    let Value::Object(secs) = &mut top.iter_mut().find(|(k, _)| k == "sections").unwrap().1 else {
        unreachable!()
    };
    secs.push(("by_outcome".to_owned(), render(&b)));
    (w.finish(), json)
}

fn assert_invalid(s: &Shard, path: &str, msg: &str) {
    let err = s.validate().expect_err("expected a validate error");
    assert!(err.contains(path) && err.contains(msg), "validate: {err}");
    let (bin, json) = splice(s);
    let berr = Shard::from_bytes(&bin).expect_err("expected a binary error");
    assert_eq!(berr.kind, ErrorKind::Malformed, "{berr:?}");
    assert!(berr.what.contains(msg), "binary: {berr:?}");
    assert!(berr.offset > 0 && berr.offset < bin.len(), "{berr:?}");
    let jerr = Shard::from_json(&json).expect_err("expected a JSON error");
    assert_eq!(jerr.path, path, "{jerr:?}");
    assert!(jerr.message.contains(msg), "{jerr:?}");
}

#[test]
fn by_outcome_is_a_critical_section() {
    const { assert!(SECTION_ID < FIRST_IGNORABLE) };
}

#[test]
fn by_outcome_round_trips_in_both_forms() {
    let s = verify_shard(Some(sample()));
    s.validate().unwrap();
    let bytes = s.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert_eq!(r.section(SECTION_ID).unwrap(), encode(&sample()).as_slice());
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"by_outcome\""), "{text}");
    let v = json::parse(text.as_bytes()).unwrap();
    assert_eq!(undump(&v).unwrap(), bytes);
    assert_eq!(Shard::from_json(&v).unwrap(), s);
    assert_eq!(splice(&s).0, bytes);
}

#[test]
fn a_shard_without_by_outcome_keeps_its_bytes() {
    let s = verify_shard(None);
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(r.ids().all(|id| id != SECTION_ID));
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
}

#[test]
fn by_outcome_needs_a_verify_shard_with_a_mismatch_of_its_keys() {
    let mut map = verify_shard(Some(sample()));
    map.phase = Phase::Map;
    assert!(map.validate().unwrap_err().contains("phase is not verify"));

    for kind in [VerdictKind::Verified, VerdictKind::Unverifiable] {
        let mut s = verify_shard(Some(sample()));
        s.verdict = Some(verdict(kind, 0));
        if kind == VerdictKind::Unverifiable {
            s.verdict.as_mut().unwrap().reason = "guard".into();
        }
        s.counters[0].value = 0;
        assert_invalid(&s, "sections.by_outcome", "without a mismatch verdict");
    }
    let mut s = verify_shard(Some(sample()));
    s.verdict = Some(verdict(VerdictKind::Mismatch, 4));
    s.counters[0].value = 4;
    assert_invalid(&s, "sections.by_outcome.keys", "not the verdict's total");
}

#[test]
fn by_outcome_invariants() {
    let with = |f: &dyn Fn(&mut ByOutcome)| {
        let mut b = sample();
        f(&mut b);
        verify_shard(Some(b))
    };
    assert_invalid(&with(&|b| b.waived.clear()), "sections.by_outcome", "no waived cause");
    assert_invalid(
        &with(&|b| b.waived[0].kind.clear()),
        "sections.by_outcome.waived[0]",
        "an empty cause or kind",
    );
    assert_invalid(
        &with(&|b| b.waived[1].cause = "x".repeat(4097)),
        "sections.by_outcome.waived[1]",
        "longer than 4096 bytes",
    );
    assert_invalid(
        &with(&|b| b.waived[2].keys = 4),
        "sections.by_outcome.waived[2]",
        "keys is 0 or more",
    );
    assert_invalid(
        &with(&|b| b.waived[0].keys = 0),
        "sections.by_outcome.waived[0]",
        "keys is 0 or more",
    );
    assert_invalid(
        &with(&|b| b.waived.swap(1, 2)),
        "sections.by_outcome.waived[2]",
        "not strictly ascending",
    );
    assert_invalid(
        &with(&|b| b.waived[1] = b.waived[0].clone()),
        "sections.by_outcome.waived[1]",
        "not strictly ascending",
    );
    assert_invalid(&with(&|b| b.templates.clear()), "sections.by_outcome", "templates is empty");
    assert_invalid(
        &with(&|b| {
            b.templates =
                (0..17).map(|i| WaivedTemplate { name: format!("t{i:02}"), keys: 1 }).collect();
        }),
        "sections.by_outcome",
        "more than 16 entries",
    );
    assert_invalid(
        &with(&|b| b.templates.swap(0, 1)),
        "sections.by_outcome.templates[1]",
        "not ordered by keys descending",
    );
    assert_invalid(
        &with(&|b| b.templates[1] = WaivedTemplate { name: "std::vector".into(), keys: 2 }),
        "sections.by_outcome.templates[1]",
        "not ordered by keys descending",
    );
    assert_invalid(
        &with(&|b| b.templates[0].keys = 9),
        "sections.by_outcome.templates[0]",
        "keys is 0 or more",
    );
    assert_invalid(
        &with(&|b| b.templates[1].name = "y".repeat(4097)),
        "sections.by_outcome.templates[1]",
        "longer than 4096 bytes",
    );
    assert_invalid(
        &with(&|b| b.templates_more = 1),
        "sections.by_outcome.templates_more",
        "templates is not full",
    );
    // A full list may say how many more templates there were.
    let full = with(&|b| {
        b.templates =
            (0..16).map(|i| WaivedTemplate { name: format!("t{i:02}"), keys: 1 }).collect();
        b.templates_more = 5;
    });
    full.validate().unwrap();
    assert_eq!(Shard::from_bytes(&full.to_bytes()).unwrap(), full);
}

#[test]
fn wp492_nomination_suffix_round_trips_and_rejects_incomplete_evidence() {
    use slip_model::verdict::{ClearedNomination, DirectiveSite};
    let mut b = sample();
    b.templates.truncate(1);
    b.templates[0].keys = 1;
    b.waived = vec![
        Waived { cause: "nomination/clear".into(), kind: "using_directive".into(), keys: 2 },
        Waived { cause: "substitution/diverged".into(), kind: "class".into(), keys: 1 },
    ];
    let site = DirectiveSite { file: vec![0xff], line: 3, column: 4 };
    b.nominations.push(ClearedNomination {
        removed: d(1),
        added: d(2),
        sites: vec![site.clone(), site],
    });
    let mut s = verify_shard(Some(b));
    s.verdict.as_mut().unwrap().findings.clear();
    let bytes = s.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let v = json::parse(dump(&bytes).unwrap().as_bytes()).unwrap();
    assert_eq!(undump(&v).unwrap(), bytes);
    // Equal keys are an alias, which the waived row does not count.
    let mut alias = s.clone();
    let n = &mut alias.by_outcome.as_mut().unwrap().nominations[0];
    n.added = n.removed;
    assert!(alias.validate().unwrap_err().contains("nomination pairs disagree"));
    assert!(Shard::from_json(&alias.to_json()).is_err());
    for mutate in [
        |n: &mut ClearedNomination| n.sites.clear(),
        |n: &mut ClearedNomination| n.sites[0].line = 0,
        |n: &mut ClearedNomination| n.sites[0].line = 4,
    ] {
        let mut invalid = s.clone();
        mutate(&mut invalid.by_outcome.as_mut().unwrap().nominations[0]);
        assert!(invalid.validate().unwrap_err().contains("nominations[0]"));
        assert!(Shard::from_json(&invalid.to_json()).is_err());
    }
    s.by_outcome.as_mut().unwrap().nominations.clear();
    assert!(s.validate().unwrap_err().contains("nomination pairs disagree"));
}

/// A cleared alias has one key, listed as both sides of the pair, and a waived row of
/// its own kind. It stands for one finding where a directive stands for two.
#[test]
fn a_cleared_alias_is_a_pair_of_equal_keys_with_its_own_row() {
    use slip_model::verdict::{ClearedNomination, DirectiveSite};
    let row =
        |kind: &str, keys| Waived { cause: "nomination/clear".into(), kind: kind.into(), keys };
    let cleared = |removed, added| ClearedNomination {
        removed: d(removed),
        added: d(added),
        sites: vec![DirectiveSite { file: b"a.h".to_vec(), line: 3, column: 4 }],
    };
    let mut b = sample();
    b.keys = 3;
    b.templates.clear();
    b.templates_more = 0;
    b.waived = vec![row("namespace_alias", 1), row("using_directive", 2)];
    b.nominations = vec![cleared(1, 1), cleared(2, 3)];
    let mut s = verify_shard(Some(b));
    s.verdict.as_mut().unwrap().findings.clear();
    s.validate().unwrap();
    assert_eq!(Shard::from_bytes(&s.to_bytes()).unwrap(), s);
    assert_eq!(Shard::from_json(&s.to_json()).unwrap(), s);

    let refused = |rows: &[(&str, u64)], pairs: &[(u8, u8)]| {
        let mut bad = s.clone();
        let b = bad.by_outcome.as_mut().unwrap();
        b.waived = rows.iter().map(|&(kind, keys)| row(kind, keys)).collect();
        b.nominations = pairs.iter().map(|&(x, y)| cleared(x, y)).collect();
        let why = bad.validate().unwrap_err();
        assert!(why.contains("nomination"), "{why}");
    };
    // The alias counted as a directive, twice, or not at all.
    refused(&[("using_directive", 3)], &[(1, 1), (2, 3)]);
    refused(&[("namespace_alias", 2), ("using_directive", 1)], &[(1, 1), (2, 3)]);
    refused(&[("using_directive", 2)], &[(1, 1), (2, 3)]);
    // A row with no alias, a kind of another name, and a key used twice.
    refused(&[("namespace_alias", 1), ("using_directive", 2)], &[(2, 3)]);
    refused(&[("namespace", 1), ("using_directive", 2)], &[(1, 1), (2, 3)]);
    refused(&[("namespace_alias", 1), ("using_directive", 2)], &[(1, 1), (2, 1)]);
}

/// One cleared alias is the whole section: a second waived row has no key left.
#[test]
fn a_section_of_a_cleared_alias_has_no_other_waived_row() {
    use slip_model::verdict::{ClearedNomination, DirectiveSite};
    let row = |cause: &str, kind: &str| Waived { cause: cause.into(), kind: kind.into(), keys: 1 };
    let mut b = sample();
    b.keys = 1;
    b.templates.clear();
    b.templates_more = 0;
    b.waived = vec![row("nomination/clear", "namespace_alias")];
    b.nominations = vec![ClearedNomination {
        removed: d(1),
        added: d(1),
        sites: vec![DirectiveSite { file: b"a.h".to_vec(), line: 3, column: 4 }],
    }];
    let mut s = verify_shard(Some(b));
    let verdict = s.verdict.as_mut().unwrap();
    verdict.findings.clear();
    verdict.total = 1;
    s.validate().unwrap();
    let waived = &mut s.by_outcome.as_mut().unwrap().waived;
    waived.push(row("substitution/diverged", "class"));
    let refused = s.validate().unwrap_err();
    assert!(refused.contains("other waivers beside a nomination-only census"), "{refused}");
}
