//! Section 66 (`causes`) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §4 step 5 "Causes" and "What was not waived", §7.1;
//! work package WP-279): round trips in both forms, an ignorable id, and
//! every invariant in the value, the binary form and the JSON form, with
//! its path.

use slip_model::agreement::Binding;
use slip_model::container::{FIRST_IGNORABLE, Reader, Writer};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{dump, undump};
use slip_model::json::{self, Value};
use slip_model::names::Names;
use slip_model::verdict::{
    ByOutcome, Causes, Finding, FindingCause, FindingKind, NotWaived, Verdict, VerdictKind, Waived,
    WaivedTemplate,
};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};

const SECTION_ID: u64 = 66;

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

fn nw(rule: &str, cause: &str, kind: &str, keys: u64) -> NotWaived {
    NotWaived { rule: rule.into(), cause: cause.into(), kind: kind.into(), keys }
}

/// Finding 0 under the second name, finding 1 under the first; refused
/// under R3 and R5.
fn sample() -> Causes {
    Causes {
        names: vec![
            "unaccounted spelling/converted-argument".into(),
            "unaccounted substitution/unaccounted".into(),
        ],
        findings: vec![
            FindingCause { finding: 0, cause: 1 },
            FindingCause { finding: 1, cause: 0 },
        ],
        not_waived: vec![
            nw("r3", "unaccounted spelling/converted-argument", "alias", 1),
            nw("r3", "unaccounted spelling/decltype", "alias", 1),
            nw("r5", "digest.instantiated.unheld", "post", 3),
        ],
    }
}

fn verify_shard(causes: Option<Causes>) -> Shard {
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
        by_outcome: None,
        causes,
        blame: None,
        one_sided_derived: None,
        uncovered: None,
        fresh_name: None,
        fresh_names: None,
        line_edits: None,
        base_image: None,
    }
}

fn encode(c: &Causes) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(c.names.len());
    for n in &c.names {
        e.str(n);
    }
    e.count(c.findings.len());
    for f in &c.findings {
        e.uv(f.finding).uv(f.cause);
    }
    e.count(c.not_waived.len());
    for n in &c.not_waived {
        e.str(&n.rule).str(&n.cause).str(&n.kind).uv(n.keys);
    }
    e.into_bytes()
}

fn render(c: &Causes) -> Value {
    let o = |m: Vec<(&str, Value)>| {
        Value::Object(m.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    };
    let n = |v: u64| Value::Int(i128::from(v));
    o(vec![
        ("names", Value::Array(c.names.iter().map(|s| Value::Str(s.clone())).collect())),
        (
            "findings",
            Value::Array(
                c.findings
                    .iter()
                    .map(|f| o(vec![("finding", n(f.finding)), ("cause", n(f.cause))]))
                    .collect(),
            ),
        ),
        (
            "not_waived",
            Value::Array(
                c.not_waived
                    .iter()
                    .map(|w| {
                        o(vec![
                            ("rule", Value::Str(w.rule.clone())),
                            ("cause", Value::Str(w.cause.clone())),
                            ("kind", Value::Str(w.kind.clone())),
                            ("keys", n(w.keys)),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

/// The shard's binary and JSON forms with `s.causes` written as is,
/// past the writer's checks.
fn splice(s: &Shard) -> (Vec<u8>, Value) {
    let mut base = s.clone();
    let b = base.causes.take().expect("a section to splice");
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
    secs.push(("causes".to_owned(), render(&b)));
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
fn causes_is_an_ignorable_section() {
    const { assert!(SECTION_ID >= FIRST_IGNORABLE) };
}

#[test]
fn causes_round_trips_in_both_forms() {
    let s = verify_shard(Some(sample()));
    s.validate().unwrap();
    let bytes = s.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert_eq!(r.section(SECTION_ID).unwrap(), encode(&sample()).as_slice());
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"causes\""), "{text}");
    assert!(!text.contains("\"#66\""), "{text}");
    let v = json::parse(text.as_bytes()).unwrap();
    assert_eq!(undump(&v).unwrap(), bytes);
    assert_eq!(Shard::from_json(&v).unwrap(), s);
    assert_eq!(splice(&s).0, bytes);
    // Findings without a refusal, and a refusal without a listed cause.
    for c in [
        Causes { not_waived: Vec::new(), ..sample() },
        Causes { names: Vec::new(), findings: Vec::new(), ..sample() },
    ] {
        let s = verify_shard(Some(c));
        s.validate().unwrap();
        assert_eq!(Shard::from_bytes(&s.to_bytes()).unwrap(), s);
    }
}

#[test]
fn a_shard_without_causes_keeps_its_bytes() {
    let s = verify_shard(None);
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(r.ids().all(|id| id != SECTION_ID));
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
}

#[test]
fn causes_needs_a_verify_shard_with_a_mismatch() {
    let mut map = verify_shard(Some(sample()));
    map.phase = Phase::Map;
    assert!(map.validate().unwrap_err().contains("phase is not verify"));
    for kind in [VerdictKind::Verified, VerdictKind::Unverifiable] {
        let mut s =
            verify_shard(Some(Causes { names: Vec::new(), findings: Vec::new(), ..sample() }));
        s.verdict = Some(verdict(kind, 0));
        if kind == VerdictKind::Unverifiable {
            s.verdict.as_mut().unwrap().reason = "guard".into();
        }
        s.counters[0].value = 0;
        assert_invalid(&s, "sections.causes", "without a mismatch verdict");
    }
}

#[test]
fn causes_invariants() {
    let with = |f: &dyn Fn(&mut Causes)| {
        let mut c = sample();
        f(&mut c);
        verify_shard(Some(c))
    };
    assert_invalid(
        &with(&|c| {
            c.names.clear();
            c.findings.clear();
            c.not_waived.clear();
        }),
        "sections.causes",
        "an empty causes section",
    );
    assert_invalid(&with(&|c| c.names[0].clear()), "sections.causes.names[0]", "empty or longer");
    assert_invalid(
        &with(&|c| c.names[1] = "x".repeat(4097)),
        "sections.causes.names[1]",
        "empty or longer than 4096 bytes",
    );
    assert_invalid(
        &with(&|c| c.names.swap(0, 1)),
        "sections.causes.names[1]",
        "names are not strictly ascending",
    );
    assert_invalid(
        &with(&|c| c.findings.swap(0, 1)),
        "sections.causes.findings[1]",
        "findings are not strictly ascending",
    );
    assert_invalid(
        &with(&|c| c.findings[1].finding = 2),
        "sections.causes.findings[1]",
        "not a finding of the verdict",
    );
    assert_invalid(
        &with(&|c| c.findings[1].cause = 2),
        "sections.causes.findings[1]",
        "cause is not an index of names",
    );
    assert_invalid(
        &with(&|c| c.findings[1].cause = 1),
        "sections.causes.names[0]",
        "a name no finding names",
    );
    assert_invalid(
        &with(&|c| c.not_waived[0].rule = "r6".into()),
        "sections.causes.not_waived[0]",
        "an unknown rule",
    );
    assert_invalid(
        &with(&|c| c.not_waived[1].kind.clear()),
        "sections.causes.not_waived[1]",
        "an empty cause or kind",
    );
    assert_invalid(
        &with(&|c| c.not_waived[2].cause = "y".repeat(4097)),
        "sections.causes.not_waived[2]",
        "longer than 4096 bytes",
    );
    assert_invalid(
        &with(&|c| c.not_waived[2].keys = 0),
        "sections.causes.not_waived[2]",
        "keys is 0",
    );
    assert_invalid(
        &with(&|c| c.not_waived.swap(0, 1)),
        "sections.causes.not_waived[1]",
        "not strictly ascending by (rule, cause, kind)",
    );
    // A finding that is not indeterminate, or has no key.
    let mut s = verify_shard(Some(sample()));
    s.verdict.as_mut().unwrap().findings[0].kind = FindingKind::Indeterminate;
    s.verdict.as_mut().unwrap().findings[0].key = None;
    assert_invalid(&s, "sections.causes.findings[0]", "not an indeterminate finding with a key");
    let mut s = verify_shard(Some(sample()));
    s.verdict.as_mut().unwrap().findings[0].kind = FindingKind::DerivedChanged;
    assert_invalid(&s, "sections.causes.findings[0]", "not an indeterminate finding with a key");
    // `not_waived` says why the tier refused: never beside its section.
    let mut s = verify_shard(Some(sample()));
    s.by_outcome = Some(ByOutcome {
        keys: 3,
        waived: vec![Waived {
            cause: "substitution/unaccounted".into(),
            kind: "class".into(),
            keys: 3,
        }],
        templates: vec![WaivedTemplate { name: "std::vector".into(), keys: 3 }],
        templates_more: 0,
        nominations: Vec::new(),
    });
    let err = s.validate().unwrap_err();
    assert!(err.contains("not_waived beside a by_outcome section"), "{err}");
}

#[test]
fn causes_findings_without_not_waived_sit_beside_by_outcome() {
    let mut s = verify_shard(Some(Causes { not_waived: Vec::new(), ..sample() }));
    s.by_outcome = Some(ByOutcome {
        keys: 3,
        waived: vec![Waived {
            cause: "substitution/unaccounted".into(),
            kind: "class".into(),
            keys: 3,
        }],
        templates: vec![WaivedTemplate { name: "std::vector".into(), keys: 3 }],
        templates_more: 0,
        nominations: Vec::new(),
    });
    s.validate().unwrap();
    assert_eq!(Shard::from_bytes(&s.to_bytes()).unwrap(), s);
}
