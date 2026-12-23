//! Section 53 (`start_up`) of a shard (`spec/landed/model/WP-674.md`): round
//! trips in both forms and both phases, a critical id, a section of another
//! version, and every invariant in the value, the binary and the JSON form.

use slip_model::agreement::Binding;
use slip_model::container::{FIRST_IGNORABLE, Reader, Writer};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{dump, undump};
use slip_model::json;
use slip_model::names::Names;
use slip_model::start_up::{StartInit, StartUp, StartVar, StartWhy, Starts, Unproven};
use slip_model::verdict::{ByOutcome, Finding, FindingKind, Verdict, VerdictKind};
use slip_model::verdict::{Waived, WaivedTemplate};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};

const ID: u64 = 53;

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn finding(kind: FindingKind, key: u8) -> Finding {
    Finding {
        kind,
        key: Some(d(key)),
        file: Vec::new(),
        pre: None,
        post: None,
        name: "acme::X<int>::m".into(),
        location: None,
    }
}

/// `findings` in a `mismatch` verdict with that total, or `verified`.
fn verdict(findings: Vec<Finding>, total: u64) -> Verdict {
    Verdict {
        kind: if total == 0 { VerdictKind::Verified } else { VerdictKind::Mismatch },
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

fn shard(phase: Phase, start_up: Option<StartUp>, verdict: Option<Verdict>) -> Shard {
    let verify = phase == Phase::Verify;
    Shard {
        observer: d(1),
        phase,
        round: u64::from(verify),
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters: vec![Counter { name: "verify.findings".to_owned(), value: 0 }],
        digests: Some(Digests {
            scheme: SCHEME,
            tu: tu_digest(&[]),
            groups: Vec::new(),
            alt: None,
        }),
        surplus: None,
        verdict,
        edits: None,
        binding: verify.then_some(Binding { overlay: None, declared: d(2), pre: 0 }),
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
        start_up,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        token_homes: None,
        by_outcome: None,
        causes: None,
        blame: None,
        one_sided_derived: None,
        base_image: None,
    }
}

fn var(key: Option<u8>, mapped: Option<u8>, name: &str, init: StartInit) -> StartVar {
    StartVar {
        key: key.map(d),
        mapped: mapped.map(d),
        name: name.into(),
        instantiated: init == StartInit::Runs,
        init,
    }
}

/// The lists of a map shard.
fn list() -> Starts {
    use StartInit::*;
    Starts {
        starts: vec![
            var(None, None, "a", Runs),
            var(None, None, "a", Runs),
            var(Some(1), None, "z", Constant),
            var(Some(2), None, "b", Early),
        ],
        locals: vec![var(Some(3), None, "f()::x", Constant)],
        why: None,
    }
}

/// The same in a verify shard, with `why`.
fn compared(why: Option<Unproven>) -> Starts {
    let mut out = Starts { why, ..list() };
    for v in out.starts.iter_mut().chain(&mut out.locals) {
        v.mapped = v.key.map(|k| Digest([k.0[0] + 0x40; 32]));
    }
    out
}

fn unproven(findings: u64) -> Option<Unproven> {
    Some(Unproven { why: StartWhy::OrderSensitive, findings })
}

/// The payload of `s`, written by hand from the layout of the specification.
fn payload(s: &StartUp) -> Vec<u8> {
    let mut e = Encoder::new();
    let list = match s {
        StartUp::Other { version, payload } => {
            e.uv(*version).raw(payload);
            return e.into_bytes();
        }
        StartUp::NoAnswer(reason) => {
            e.uv(1).u8(1).str(reason);
            return e.into_bytes();
        }
        StartUp::List(list) => list,
    };
    e.uv(1).u8(0);
    for vars in [&list.starts, &list.locals] {
        e.count(vars.len());
        for v in vars {
            for key in [v.key, v.mapped] {
                e.u8(u8::from(key.is_some())).raw(key.as_ref().map_or(&[], |k| &k.0));
            }
            e.str(&v.name).u8(u8::from(v.instantiated)).uv(v.init as u64);
        }
    }
    e.u8(u8::from(list.why.is_some()));
    if let Some(u) = list.why {
        e.uv(u.why as u64).uv(u.findings);
    }
    e.into_bytes()
}

/// `s` with `payload` as its section 53, whatever that is.
fn sealed(s: &Shard, payload: &[u8]) -> Vec<u8> {
    let bytes = Shard { start_up: None, ..s.clone() }.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let mut w = Writer::new(Shard::KIND, Shard::VERSION);
    for id in r.ids() {
        w.section(id, r.section(id).unwrap());
    }
    w.section(ID, payload);
    w.finish()
}

fn round_trip(s: &Shard) {
    s.validate().unwrap();
    let bytes = s.to_bytes();
    assert_eq!(&Shard::from_bytes(&bytes).unwrap(), s);
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    assert_eq!(r.section(ID).unwrap(), payload(s.start_up.as_ref().unwrap()));
    let text = dump(&bytes).unwrap();
    let v = json::parse(text.as_bytes()).unwrap();
    assert_eq!(&Shard::from_json(&v).unwrap(), s);
    assert_eq!(undump(&v).unwrap(), bytes);
}

/// `s` breaks an invariant at `path` in all three forms.
fn refused(s: &Shard, path: &str, what: &str) {
    assert_eq!(s.validate().unwrap_err(), format!("{path}: {what}"));
    let json = Shard::from_json(&s.to_json()).unwrap_err();
    assert_eq!((json.path.as_str(), json.message.as_str()), (path, what));
    // The other sections of a shard that is refused for its start-up are
    // written with a start-up that is not.
    let clean = Shard {
        verdict: s.verdict.clone().map(|v| Verdict {
            findings: v.findings.into_iter().filter(|f| f.kind != FindingKind::StartUp).collect(),
            ..v
        }),
        start_up: None,
        ..s.clone()
    };
    if clean.verdict == s.verdict {
        let e = Shard::from_bytes(&sealed(&clean, &payload(s.start_up.as_ref().unwrap())));
        let e = e.unwrap_err();
        assert_eq!((e.kind, e.what), (ErrorKind::Malformed, what), "{e}");
    }
}

#[test]
fn round_trips_in_both_phases() {
    for start_up in [
        StartUp::List(Starts::default()),
        StartUp::List(list()),
        StartUp::NoAnswer("the unit has errors".into()),
        StartUp::Other { version: 2, payload: Vec::new() },
        StartUp::Other { version: 1 << 40, payload: vec![0xff, 0, 7] },
    ] {
        round_trip(&shard(Phase::Map, Some(start_up), None));
    }
    round_trip(&shard(
        Phase::Verify,
        Some(StartUp::List(compared(None))),
        Some(verdict(Vec::new(), 0)),
    ));
    for why in [StartWhy::OrderSensitive, StartWhy::OneImageOnly, StartWhy::NoLongerConstant] {
        let start_up = StartUp::List(compared(Some(Unproven { why, findings: 2 })));
        let listed = vec![finding(FindingKind::StartUp, 1), finding(FindingKind::StartUp, 2)];
        let s = shard(Phase::Verify, Some(start_up.clone()), Some(verdict(listed, 5)));
        assert_eq!(s.start_up_findings(), 2);
        round_trip(&s);
        // The verdict lists what its limit admits, and here none.
        round_trip(&shard(Phase::Verify, Some(start_up), Some(verdict(Vec::new(), 2))));
    }
}

/// A shard that does not have the section says that nothing is known, and no
/// reader makes an empty list of it.
#[test]
fn a_shard_without_the_section_has_no_list() {
    for phase in [Phase::Map, Phase::Verify] {
        let s = shard(phase, None, None);
        let bytes = s.to_bytes();
        let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
        assert!(r.ids().all(|id| id != ID));
        assert_eq!(Shard::from_bytes(&bytes).unwrap().start_up, None);
        assert!(!dump(&bytes).unwrap().contains("start_up"));
        let empty = shard(phase, Some(StartUp::List(Starts::default())), None);
        assert_ne!(empty.to_bytes(), bytes);
    }
}

#[test]
fn an_older_reader_refuses_the_shard() {
    const { assert!(ID < FIRST_IGNORABLE) };
    let bytes = shard(Phase::Map, Some(StartUp::List(list())), None).to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    for id in r.ids().filter(|&id| id != ID) {
        let _ = r.section(id);
    }
    assert_eq!(r.finish().unwrap_err().kind, ErrorKind::UnknownSection);
}

/// A payload of another version is kept as it is, whatever it holds; one of
/// this build's version that cannot be read is malformed.
#[test]
fn another_version_is_kept_and_a_bad_payload_refused() {
    let s = shard(Phase::Map, None, None);
    let own = payload(&StartUp::List(list()));
    let mut newer = own.clone();
    newer[0] = 2;
    newer.push(9);
    let read = Shard::from_bytes(&sealed(&s, &newer)).unwrap();
    assert_eq!(read.start_up, Some(StartUp::Other { version: 2, payload: newer[1..].to_vec() }));
    assert_eq!(read.to_bytes(), sealed(&s, &newer));

    let bad = |payload: &[u8], kind: ErrorKind| {
        assert_eq!(Shard::from_bytes(&sealed(&s, payload)).unwrap_err().kind, kind, "{payload:?}");
    };
    bad(&[], ErrorKind::Truncated);
    bad(&[1, 2], ErrorKind::Malformed);
    bad(&own[..own.len() - 1], ErrorKind::Truncated);
    bad(&[&own[..], &[0]].concat(), ErrorKind::Malformed);
    let one = |init: u8| [&[1, 0, 1, 0, 0, 1, b'a', 1, init][..], &[0, 0]].concat();
    assert!(Shard::from_bytes(&sealed(&s, &one(2))).is_ok());
    bad(&one(3), ErrorKind::Malformed);
}

#[test]
fn invariants() {
    let map = |x: StartUp| shard(Phase::Map, Some(x), None);
    let verify = |x: Starts, v: Verdict| shard(Phase::Verify, Some(StartUp::List(x)), Some(v));
    let long = "a".repeat(4097);

    for status in [Status::Diagnosed, Status::Rejected, Status::Failed] {
        let mut s = map(StartUp::List(list()));
        s.outcome = Outcome { status, errors: 1, warnings: 0, message: "e".into() };
        (s.digests, s.names, s.inputs) = (None, None, None);
        s.counters.clear();
        refused(&s, "sections.start_up", "a start_up section in a shard whose status is not ok");
    }
    let other = map(StartUp::Other { version: 1, payload: vec![0, 0, 0, 0] });
    let what = "a payload not read is of this build's version";
    assert_eq!(other.validate().unwrap_err(), format!("sections.start_up.version: {what}"));
    assert_eq!(Shard::from_json(&other.to_json()).unwrap_err().message, what);

    refused(
        &map(StartUp::NoAnswer(String::new())),
        "sections.start_up.reason",
        "no answer and no reason",
    );
    refused(
        &map(StartUp::NoAnswer(long.clone())),
        "sections.start_up.reason",
        "longer than 4096 bytes",
    );

    let with = |f: &dyn Fn(&mut Starts)| {
        let mut x = list();
        f(&mut x);
        map(StartUp::List(x))
    };
    refused(
        &with(&|x| x.starts[3].name = long.clone()),
        "sections.start_up.starts[3]",
        "longer than 4096 bytes",
    );
    refused(
        &with(&|x| x.locals[0].mapped = Some(d(9))),
        "sections.start_up.locals[0]",
        "a key under rules in a map shard",
    );
    refused(
        &with(&|x| x.starts.swap(1, 2)),
        "sections.start_up.starts[2]",
        "variables are not ascending",
    );
    refused(
        &with(&|x| x.why = unproven(1)),
        "sections.start_up.why",
        "why in a shard whose phase is not verify",
    );

    let none = || verdict(Vec::new(), 0);
    refused(&verify(list(), none()), "sections.start_up.starts[2]", "one key without the other");
    refused(
        &verify(compared(unproven(0)), verdict(Vec::new(), 1)),
        "sections.start_up.why",
        "why without a finding",
    );
    let uncounted = "findings that the verdict's total does not count";
    refused(&verify(compared(unproven(1)), none()), "sections.start_up.why", uncounted);
    refused(
        &verify(compared(unproven(3)), verdict(Vec::new(), 2)),
        "sections.start_up.why",
        uncounted,
    );
    let s = Shard { verdict: None, ..verify(compared(unproven(1)), none()) };
    refused(&s, "sections.start_up.why", uncounted);
    let two = vec![finding(FindingKind::StartUp, 1), finding(FindingKind::StartUp, 2)];
    refused(
        &verify(compared(unproven(1)), verdict(two.clone(), 2)),
        "sections.start_up.why",
        "the verdict lists more start_up findings",
    );

    // A finding whose reason is not there, in every way it can be missing.
    let what = "a start_up finding and no reason in a start_up section";
    for x in [
        None,
        Some(StartUp::List(compared(None))),
        Some(StartUp::NoAnswer("x".into())),
        Some(StartUp::Other { version: 2, payload: Vec::new() }),
    ] {
        let s = shard(Phase::Verify, x, Some(verdict(two.clone(), 2)));
        assert_eq!(s.validate().unwrap_err(), format!("sections.verdict.findings[0]: {what}"));
        assert_eq!(Shard::from_json(&s.to_json()).unwrap_err().message, what);
    }
    // The finding is of no unit, so it has no unit's digest.
    let mut v = verdict(two, 2);
    v.findings[1].post = Some(d(5));
    let e = verify(compared(unproven(2)), v).validate().unwrap_err();
    assert_eq!(e, "sections.verdict.findings[1]: a start_up finding has a unit's digest");
}

/// Section 49 waives every finding but those of start-up, which it does not
/// count.
#[test]
fn the_outcome_tier_does_not_count_start_up() {
    let tier = |keys, total, start_up| {
        let b = ByOutcome {
            keys,
            waived: vec![Waived {
                cause: "substitution/diverged".into(),
                kind: "class".into(),
                keys,
            }],
            templates: vec![WaivedTemplate { name: "std::vector".into(), keys }],
            templates_more: 0,
            nominations: Vec::new(),
        };
        let x = StartUp::List(compared(unproven(start_up).filter(|u| u.findings != 0)));
        Shard {
            by_outcome: Some(b),
            ..shard(Phase::Verify, Some(x), Some(verdict(Vec::new(), total)))
        }
    };
    for (keys, total, start_up) in [(3, 3, 0), (3, 5, 2)] {
        round_trip(&tier(keys, total, start_up));
    }
    for (keys, total, start_up) in [(3, 5, 0), (5, 5, 2), (3, 3, 2), (4, 5, 2)] {
        assert_eq!(
            tier(keys, total, start_up).validate().unwrap_err(),
            "sections.by_outcome.keys: keys is not the verdict's total less its start_up findings"
        );
    }
}
