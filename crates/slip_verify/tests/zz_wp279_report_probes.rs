//! Review probes (WP-279 round 1): the report's per-group `cause` and the
//! `causes` table's `observers` column (spec/verify.md §7.1).
#![allow(dead_code, unused_imports)]
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use slip_model::declared::{Declared, ExistingLocal};
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::json::{self, Value};
use slip_model::keys::{KeyKind, Name, Parent, Rule};
use slip_model::names::{NameNote, Names, NamesEntry};
use slip_model::transform::Ownership;
use slip_model::verdict::{
    Causes, Finding, FindingCause, FindingKind, NotWaived, Site, Verdict, VerdictKind, Where,
};
use slip_model::{Binding, Counter, Digest, ExistingUse, Outcome, Phase, RuleUse, Shard, Status};
use slip_verify::run::{Header, MapShard, Report, RunVerdict, State, run_verdict, state};
fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn key(n: u8) -> Digest {
    let mut b = [0u8; 32];
    b[0] = 0x10;
    b[1] = n;
    Digest(b)
}

const ROUND: u64 = 1;

/// The binding of the run of `header` (§9.1, §9.3): no overlay, its
/// declared changes, pre round 0. Every shard a worker writes has it
/// (WP-114: also in a run with a tree image and no rule).
const BINDING: Binding = Binding { overlay: None, declared: Digest([0x02; 32]), pre: 0 };

/// The eight counters of §7.2 by kind (WP-155 added `derived_only_pre`
/// and `derived_only_post`, last), and `verify.findings`, sorted.
fn counters_all(by_kind: [u64; 8]) -> Vec<Counter> {
    let names = [
        "verify.findings.changed",
        "verify.findings.removed",
        "verify.findings.added",
        "verify.findings.indeterminate",
        "verify.findings.derived_changed",
        "verify.findings.derived_indeterminate",
        "verify.findings.derived_only_pre",
        "verify.findings.derived_only_post",
    ];
    let mut v: Vec<Counter> = names
        .iter()
        .zip(by_kind)
        .map(|(n, value)| Counter { name: (*n).to_owned(), value })
        .collect();
    v.push(Counter { name: "verify.findings".to_owned(), value: by_kind.iter().sum() });
    v.sort();
    v
}

fn outcome(status: Status, message: &str) -> Outcome {
    let errors = u64::from(status != Status::Ok);
    Outcome { status, errors, warnings: 0, message: message.to_owned() }
}

fn empty_digests() -> Digests {
    Digests { scheme: SCHEME, tu: tu_digest(&[]), groups: vec![], alt: None }
}

/// A verify shard of observer `obs` with status `ok` and `verdict`, with
/// the counters its findings' kinds give when `by_kind` is `None`.
fn ok_shard(obs: u8, verdict: Verdict, by_kind: Option<[u64; 6]>) -> Shard {
    let by_kind = by_kind.map(|six| {
        let mut all = [0; 8];
        all[..6].copy_from_slice(&six);
        all
    });
    ok_shard_all(obs, verdict, by_kind)
}

/// [`ok_shard`] with the eight counters by kind (WP-155 added
/// `derived_only_pre` and `derived_only_post`, last).
fn ok_shard_all(obs: u8, verdict: Verdict, by_kind: Option<[u64; 8]>) -> Shard {
    let by_kind = by_kind.unwrap_or_else(|| {
        let mut c = [0u64; 8];
        for f in &verdict.findings {
            c[f.kind as usize] += 1;
        }
        c
    });
    let s = Shard {
        observer: d(obs),
        phase: Phase::Verify,
        round: ROUND,
        outcome: outcome(Status::Ok, ""),
        inputs: Some(vec![]),
        counters: counters_all(by_kind),
        digests: Some(empty_digests()),
        verdict: Some(verdict),
        edits: None,
        binding: Some(BINDING),
        rule_use: None,
        spellings: None,
        names: Some(Names::default()),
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
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        by_outcome: None,
        causes: None,
    };
    s.validate().expect("a valid shard");
    s
}

/// A verify shard whose parse ended with `status` (not `ok`).
fn unparsed_shard(obs: u8, status: Status, message: &str) -> Shard {
    let failed = status == Status::Failed;
    let s = Shard {
        observer: d(obs),
        phase: Phase::Verify,
        round: ROUND,
        outcome: outcome(status, message),
        inputs: if failed { None } else { Some(vec![]) },
        counters: if failed {
            vec![]
        } else {
            vec![Counter { name: "pp.tokens".to_owned(), value: 3 }]
        },
        digests: None,
        verdict: None,
        edits: None,
        binding: (!failed).then_some(BINDING),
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
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        by_outcome: None,
        causes: None,
    };
    s.validate().expect("a valid shard");
    s
}

fn verified_verdict(used: &[u8]) -> Verdict {
    Verdict {
        kind: VerdictKind::Verified,
        pre: d(0x70),
        // The header's rules (`header`): a verdict under other rules is not
        // this run's.
        rules: d(0x03),
        reason: String::new(),
        only_pre: 0,
        only_post: 0,
        used: used.iter().map(|&n| key(n)).collect(),
        total: 0,
        findings: vec![],
    }
}

fn mismatch_verdict(total: u64, findings: Vec<Finding>, used: &[u8]) -> Verdict {
    Verdict { kind: VerdictKind::Mismatch, total, findings, ..verified_verdict(used) }
}

fn unverifiable_verdict(reason: &str) -> Verdict {
    Verdict {
        kind: VerdictKind::Unverifiable,
        reason: reason.to_owned(),
        pre: Digest([0; 32]),
        ..verified_verdict(&[])
    }
}

fn finding(kind: FindingKind, k: u8, file: &str, name: &str) -> Finding {
    Finding {
        kind,
        key: Some(key(k)),
        file: file.as_bytes().to_vec(),
        pre: if kind == FindingKind::Added { None } else { Some(d(0xa0_u8.wrapping_add(k))) },
        post: if kind == FindingKind::Removed { None } else { Some(d(0xb0_u8.wrapping_add(k))) },
        name: name.to_owned(),
        location: None,
    }
}

fn verified(obs: u8) -> Shard {
    ok_shard(obs, verified_verdict(&[]), None)
}

fn mismatch(obs: u8, findings: Vec<Finding>) -> Shard {
    let total = findings.len() as u64;
    ok_shard(obs, mismatch_verdict(total, findings, &[]), None)
}

fn unverifiable(obs: u8) -> Shard {
    ok_shard(obs, unverifiable_verdict("pre-image: no map shard"), None)
}

fn header(image: Vec<(Vec<u8>, Vec<u8>)>, plan_observers: u64) -> Header {
    Header {
        plan: d(0x01),
        round: ROUND,
        declared: d(0x02),
        rules: d(0x03),
        image,
        limit: 64,
        locate: 16,
        plan_observers,
        run: b"/store/runs/0001.run".to_vec(),
    }
}

fn declared(changed: &[u8], created: &[u8], removed: &[u8]) -> Declared {
    let keys = |l: &[u8]| l.iter().map(|&n| key(n)).collect::<Vec<_>>();
    Declared::new(vec![], keys(changed), keys(created), keys(removed)).unwrap()
}

/// The map shard every verdict of these tests names (`verified_verdict`'s
/// `pre`), with `status`.
const fn map_of(status: Status) -> MapShard {
    MapShard::Read { status, id: Digest([0x70; 32]) }
}

/// An `ok` map shard, the one the verdicts name.
const MAP_OK: Option<MapShard> = Some(map_of(Status::Ok));


fn causes_of(names: &[&str], findings: &[(u64, u64)]) -> Causes {
    Causes {
        names: names.iter().map(|n| (*n).to_owned()).collect(),
        findings: findings.iter().map(|&(finding, cause)| FindingCause { finding, cause }).collect(),
        not_waived: vec![],
    }
}

/// §7.1: a group's `cause` is the one the shard of its SHOWN finding names.
/// Observer 1 lists key 1 with no name (cause A); observer 2 lists it with
/// a name (cause B), so the group shows observer 2's finding: cause B.
#[test]
fn zz279_group_cause_follows_the_shown_finding() {
    use FindingKind::*;
    let mut r = Report::new(header(vec![], 2), &Declared::none());
    let mut one = mismatch(1, vec![finding(DerivedIndeterminate, 1, "/a.h", "")]);
    one.causes = Some(causes_of(&["A"], &[(0, 0)]));
    one.validate().expect("a valid shard");
    r.add(&d(1), b"/1.cpp", Some(&one), MAP_OK);
    let mut two = mismatch(2, vec![finding(DerivedIndeterminate, 1, "/a.h", "named")]);
    two.causes = Some(causes_of(&["B"], &[(0, 0)]));
    two.validate().expect("a valid shard");
    r.add(&d(2), b"/2.cpp", Some(&two), MAP_OK);
    let j = r.to_json();
    let groups = j.get("findings").unwrap().get("groups").unwrap().as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].get("name").unwrap().as_str(), Some("named"));
    assert_eq!(groups[0].get("cause"), Some(&Value::Str("B".into())), "{groups:?}");
}

/// §7.1: `observers` counts observers, not findings: one observer listing
/// two findings of cause A is one observer.
#[test]
fn zz279_cause_observers_count_observers_not_findings() {
    use FindingKind::*;
    let mut r = Report::new(header(vec![], 1), &Declared::none());
    let mut one = mismatch(
        1,
        vec![
            finding(DerivedIndeterminate, 1, "/a.h", "one"),
            finding(DerivedIndeterminate, 2, "/a.h", "two"),
        ],
    );
    one.causes = Some(causes_of(&["A"], &[(0, 0), (1, 0)]));
    one.validate().expect("a valid shard");
    r.add(&d(1), b"/1.cpp", Some(&one), MAP_OK);
    let j = r.to_json();
    let rows = j.get("causes").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get("groups").unwrap().as_u64(), Some(2));
    assert_eq!(rows[0].get("observers").unwrap().as_u64(), Some(1), "{rows:?}");
}
