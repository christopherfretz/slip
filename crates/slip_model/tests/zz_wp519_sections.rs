//! Probe (review): sections 52 (`pending_sites`, critical) and 69
//! (`attempt_blame`, ignorable), the two sections whose merge left the
//! table's declared length behind, round trip together in one shard in
//! both forms, and their ids are distinct from every other section's.

use slip_model::agreement::Binding;
use slip_model::container::Reader;
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::formats::{dump, undump};
use slip_model::json;
use slip_model::names::Names;
use slip_model::verdict::{
    AttemptBlame, Blame, BlameClass, Finding, FindingKind, FindingName, Verdict, VerdictKind,
};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};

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
        pending_sites: None,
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

#[test]
fn zz_wp519_pending_sites_and_attempt_blame_round_trip_together() {
    let mut b = sample();
    b.names[1] = "holder/differs".into();
    b.attempts.push(AttemptBlame { finding: 1, holder: Some(d(3)), outer: None });
    let mut s = verify_shard(Some(b));
    s.pending_sites = Some(d(0x55));
    let bytes = s.to_bytes();
    let r = Reader::open(&bytes, Shard::KIND, Shard::VERSION).unwrap();
    let ids: Vec<u64> = r.ids().collect();
    for id in [52u64, 67, 69] {
        assert!(ids.contains(&id), "section {id} missing from {ids:?}");
    }
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len(), "duplicate section ids {ids:?}");
    assert_eq!(r.section(52).unwrap(), d(0x55).0.to_vec());
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let text = dump(&bytes).unwrap();
    let value = json::parse(text.as_bytes()).unwrap();
    let secs = value.get("sections").unwrap();
    assert!(secs.get("pending_sites").is_some(), "{text}");
    assert!(secs.get("attempt_blame").is_some(), "{text}");
    assert!(secs.get("#52").is_none() && secs.get("#69").is_none(), "{text}");
    assert_eq!(undump(&value).unwrap(), bytes);
    assert_eq!(Shard::from_json(&value).unwrap(), s);
}
