//! Section 67 (`blame`) of a verify shard (`spec/model.md` §8;
//! `spec/verify.md` §4 step 5 "Blame", §7.1; work package WP-287): round
//! trips in both forms, an ignorable id, and every invariant in the
//! value, the binary form and the JSON form, with its path.

use slip_model::agreement::Binding;
use slip_model::container::{FIRST_IGNORABLE, Reader, Writer};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{dump, undump};
use slip_model::json::{self, Value};
use slip_model::names::Names;
use slip_model::verdict::{
    Blame, BlameClass, Finding, FindingKind, FindingName, Verdict, VerdictKind,
};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};

const SECTION_ID: u64 = 67;

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

/// Three listed findings: `changed`, `derived_changed`, `indeterminate`.
fn verdict(kind: VerdictKind, total: u64) -> Verdict {
    let kinds = [FindingKind::Changed, FindingKind::DerivedChanged, FindingKind::Indeterminate];
    let findings = (0..total.min(3))
        .map(|i| Finding {
            kind: kinds[i as usize],
            key: Some(d(0x90 + i as u8)),
            file: b"/src/a.h".to_vec(),
            pre: Some(d(0x91)),
            post: Some(d(0x92)),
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

/// Finding 0's field `CallExpr`; finding 1 a `rows` field and the reason
/// `place/unswept`; four determinate findings in all.
fn sample() -> Blame {
    Blame {
        attempts: Vec::new(),
        names: vec!["CallExpr".into(), "place/unswept".into(), "rows".into()],
        fields: vec![FindingName { finding: 0, name: 0 }, FindingName { finding: 1, name: 2 }],
        reasons: vec![FindingName { finding: 1, name: 1 }],
        classes: vec![
            BlameClass { class: "changed CallExpr".into(), keys: 3 },
            BlameClass { class: "derived_changed place/unswept".into(), keys: 1 },
        ],
    }
}

fn verify_shard(blame: Option<Blame>) -> Shard {
    Shard {
        observer: d(0x01),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters: vec![Counter { name: "verify.findings".to_owned(), value: 5 }],
        digests: Some(Digests {
            scheme: SCHEME,
            tu: tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        }),
        surplus: None,
        verdict: Some(verdict(VerdictKind::Mismatch, 5)),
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
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame,
        one_sided_derived: None,
    }
}

fn encode(b: &Blame) -> Vec<u8> {
    let mut e = Encoder::new();
    e.count(b.names.len());
    for n in &b.names {
        e.str(n);
    }
    for list in [&b.fields, &b.reasons] {
        e.count(list.len());
        for f in list {
            e.uv(f.finding).uv(f.name);
        }
    }
    e.count(b.classes.len());
    for c in &b.classes {
        e.str(&c.class).uv(c.keys);
    }
    e.into_bytes()
}

fn render(b: &Blame) -> Value {
    let o = |m: Vec<(&str, Value)>| {
        Value::Object(m.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    };
    let n = |v: u64| Value::Int(i128::from(v));
    let named = |l: &[FindingName]| {
        Value::Array(
            l.iter().map(|f| o(vec![("finding", n(f.finding)), ("name", n(f.name))])).collect(),
        )
    };
    o(vec![
        ("names", Value::Array(b.names.iter().map(|s| Value::Str(s.clone())).collect())),
        ("fields", named(&b.fields)),
        ("reasons", named(&b.reasons)),
        (
            "classes",
            Value::Array(
                b.classes
                    .iter()
                    .map(|c| o(vec![("class", Value::Str(c.class.clone())), ("keys", n(c.keys))]))
                    .collect(),
            ),
        ),
    ])
}

/// The shard's binary and JSON forms with `s.blame` written as is, past
/// the writer's checks.
fn splice(s: &Shard) -> (Vec<u8>, Value) {
    let mut base = s.clone();
    let b = base.blame.take().expect("a section to splice");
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
    secs.push(("blame".to_owned(), render(&b)));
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
fn blame_is_an_ignorable_section() {
    const { assert!(SECTION_ID >= FIRST_IGNORABLE) };
}

#[test]
fn blame_round_trips_in_both_forms() {
    let s = verify_shard(Some(sample()));
    s.validate().unwrap();
    let bytes = s.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert_eq!(r.section(SECTION_ID).unwrap(), encode(&sample()).as_slice());
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"blame\""), "{text}");
    assert!(!text.contains("\"#67\""), "{text}");
    let v = json::parse(text.as_bytes()).unwrap();
    assert_eq!(undump(&v).unwrap(), bytes);
    assert_eq!(Shard::from_json(&v).unwrap(), s);
    assert_eq!(splice(&s).0, bytes);
    // Classes alone: every determinate finding beyond the listed ones.
    let s = verify_shard(Some(Blame {
        names: Vec::new(),
        fields: Vec::new(),
        reasons: Vec::new(),
        ..sample()
    }));
    s.validate().unwrap();
    assert_eq!(Shard::from_bytes(&s.to_bytes()).unwrap(), s);
}

#[test]
fn a_shard_without_blame_keeps_its_bytes() {
    let s = verify_shard(None);
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert!(r.ids().all(|id| id != SECTION_ID));
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
}

#[test]
fn blame_needs_a_verify_shard_with_a_mismatch() {
    let mut map = verify_shard(Some(sample()));
    map.phase = Phase::Map;
    assert!(map.validate().unwrap_err().contains("phase is not verify"));
    for kind in [VerdictKind::Verified, VerdictKind::Unverifiable] {
        let mut s = verify_shard(Some(Blame {
            names: Vec::new(),
            fields: Vec::new(),
            reasons: Vec::new(),
            ..sample()
        }));
        s.verdict = Some(verdict(kind, 0));
        if kind == VerdictKind::Unverifiable {
            s.verdict.as_mut().unwrap().reason = "guard".into();
        }
        s.counters[0].value = 0;
        assert_invalid(&s, "sections.blame", "without a mismatch verdict");
    }
}

#[test]
fn blame_invariants() {
    let with = |f: &dyn Fn(&mut Blame)| {
        let mut b = sample();
        f(&mut b);
        verify_shard(Some(b))
    };
    assert_invalid(&with(&|b| b.classes.clear()), "sections.blame", "without classes");
    assert_invalid(&with(&|b| b.names[0].clear()), "sections.blame.names[0]", "empty or longer");
    assert_invalid(
        &with(&|b| b.names[1] = "x".repeat(4097)),
        "sections.blame.names[1]",
        "empty or longer than 4096 bytes",
    );
    assert_invalid(
        &with(&|b| b.names.swap(0, 1)),
        "sections.blame.names[1]",
        "names are not strictly ascending",
    );
    assert_invalid(
        &with(&|b| b.fields.swap(0, 1)),
        "sections.blame.fields[1]",
        "not strictly ascending by finding",
    );
    assert_invalid(
        &with(&|b| b.fields[1].finding = 7),
        "sections.blame.fields[1]",
        "not a finding of the verdict",
    );
    // The third listed finding is indeterminate: it has no field.
    assert_invalid(
        &with(&|b| b.fields[1].finding = 2),
        "sections.blame.fields[1]",
        "a finding of another kind",
    );
    assert_invalid(
        &with(&|b| b.fields[0].name = 3),
        "sections.blame.fields[0]",
        "name is not an index of names",
    );
    // A reason is a `derived_changed` finding's.
    assert_invalid(
        &with(&|b| b.reasons[0].finding = 0),
        "sections.blame.reasons[0]",
        "a finding of another kind",
    );
    assert_invalid(&with(&|b| b.reasons.clear()), "sections.blame.names[1]", "a name no entry");
    assert_invalid(&with(&|b| b.classes[0].keys = 0), "sections.blame.classes[0]", "keys is 0");
    assert_invalid(
        &with(&|b| b.classes[1].class.clear()),
        "sections.blame.classes[1]",
        "empty or longer",
    );
    assert_invalid(
        &with(&|b| b.classes.swap(0, 1)),
        "sections.blame.classes[1]",
        "classes are not strictly ascending",
    );
}

fn attempt() -> slip_model::verdict::AttemptBlame {
    slip_model::verdict::AttemptBlame {
        key: d(3),
        kind: "Deduction".into(),
        pre: true,
        unplaced: None,
        place_refused: false,
        places: vec!["foo.h:2:5".into(), "outer key".into()],
        failure: Some("NoViableCallee".into()),
        diagnostic: Some("err_no_matching_function".into()),
    }
}

#[test]
fn wp494_attempts_round_trip_with_or_without_a_finding() {
    for mismatch in [false, true] {
        let mut b = if mismatch { sample() } else { Blame::default() };
        let mut post = attempt();
        post.pre = false;
        post.place_refused = mismatch;
        post.unplaced = Some("unrecorded-selection".into());
        post.places.clear();
        post.failure = None;
        post.diagnostic = None;
        b.attempts = vec![attempt(), post];
        let mut s = verify_shard(Some(b.clone()));
        if !mismatch {
            s.verdict = Some(verdict(VerdictKind::Verified, 0));
            s.counters[0].value = 0;
        }
        let bytes = s.to_bytes();
        let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
        assert_eq!(r.section(67), mismatch.then(|| encode(&b)).as_deref());
        assert!(r.section(69).is_none());
        let mut e = Encoder::new();
        e.count(2)
            .digest(&d(3))
            .str("Deduction")
            .bool(true)
            .bool(false)
            .u8(0)
            .u8(1)
            .str("NoViableCallee")
            .u8(1)
            .str("err_no_matching_function")
            .count(2)
            .str("foo.h:2:5")
            .str("outer key");
        e.digest(&d(3))
            .str("Deduction")
            .bool(false)
            .bool(mismatch)
            .u8(1)
            .str("unrecorded-selection")
            .u8(0)
            .u8(0)
            .count(0);
        assert_eq!(r.section(70).unwrap(), e.into_bytes());
        assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
        let value = json::parse(dump(&bytes).unwrap().as_bytes()).unwrap();
        let detail =
            value.get("sections").unwrap().get("attempt_blame").unwrap().as_array().unwrap();
        assert_eq!(detail.len(), 2);
        assert_eq!(detail[0].get("pre"), Some(&Value::Bool(true)));
        assert_eq!(detail[1].get("unplaced").unwrap().as_str(), Some("unrecorded-selection"));
        assert_eq!(undump(&value).unwrap(), bytes);
        assert_eq!(Shard::from_json(&value).unwrap(), s);
    }
}

#[test]
fn wp494_attempt_section_requires_records_and_named_kinds_and_reasons() {
    let mut s = verify_shard(None);
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in r.ids() {
        w.section(id, r.section(id).unwrap());
    }
    w.section(70, &[0]);
    assert!(Shard::from_bytes(&w.finish()).unwrap_err().what.contains("empty attempt_blame"));
    let mut invalid = attempt();
    invalid.place_refused = true;
    s.blame = Some(Blame { attempts: vec![invalid], ..Blame::default() });
    assert!(s.validate().unwrap_err().contains("without Kiln's reason"));
    for empty_kind in [false, true] {
        let mut a = attempt();
        if empty_kind {
            a.kind.clear();
        } else {
            a.unplaced = Some(String::new());
        }
        s.blame = Some(Blame { attempts: vec![a], ..Blame::default() });
        assert!(s.validate().unwrap_err().contains("sections.attempt_blame[0]"));
    }
}
