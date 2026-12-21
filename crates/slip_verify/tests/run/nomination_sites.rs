//! The uncapped section 49 census at the join of WP-291 and WP-492.

use super::{Counter, FindingKind, MAP_OK, Shard, State, finding, key, mismatch, state};
use slip_model::verdict::{ByOutcome, ClearedNomination, DirectiveSite, Waived, WaivedTemplate};
use slip_verify::run::{NOMINATIONS_CLEAR_COUNTER, NOMINATIONS_COUNTER, SITES_ACCEPTED_COUNTER};

fn outcome(pair: bool, site: bool) -> Shard {
    let mut findings = Vec::new();
    let mut waived = Vec::new();
    let mut nominations = Vec::new();
    if site {
        waived.push(Waived { cause: "declared_site".into(), kind: "d.h:2:3".into(), keys: 1 });
    }
    if pair {
        findings.push(finding(FindingKind::Removed, 1, "d.h", ""));
        findings.push(finding(FindingKind::Added, 2, "d.h", ""));
        nominations.push(ClearedNomination {
            removed: key(1),
            added: key(2),
            sites: vec![DirectiveSite { file: b"d.h".to_vec(), line: 7, column: 3 }],
        });
        waived.push(Waived {
            cause: "nomination/clear".into(),
            kind: "using_directive".into(),
            keys: 2,
        });
    }
    if site {
        findings.push(finding(FindingKind::DerivedChanged, 3, "d.h", ""));
    }
    findings.push(finding(FindingKind::DerivedIndeterminate, 4, "d.h", ""));
    waived.push(Waived { cause: "substitution/unaccounted".into(), kind: "class".into(), keys: 1 });
    let keys = findings.len() as u64;
    let mut shard = mismatch(1, findings);
    shard.by_outcome = Some(ByOutcome {
        keys,
        waived,
        templates: vec![WaivedTemplate { name: "Box".into(), keys: 1 + u64::from(site) }],
        templates_more: 0,
        nominations,
    });
    shard.counters.push(Counter { name: "verify.outcome.waived".into(), value: keys });
    if pair {
        for name in [NOMINATIONS_COUNTER, NOMINATIONS_CLEAR_COUNTER] {
            shard.counters.push(Counter { name: name.into(), value: 2 });
        }
    }
    if site {
        shard.counters.push(Counter { name: SITES_ACCEPTED_COUNTER.into(), value: 1 });
    }
    shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
    shard.validate().unwrap();
    shard
}

fn set(shard: &mut Shard, name: &str, value: u64) {
    shard.counters.iter_mut().find(|c| c.name == name).unwrap().value = value;
}

fn rejected(shard: &Shard) {
    shard.validate().expect("a well-formed section for the run fold to check");
    assert_eq!(state(Some(shard), MAP_OK), State::Failed);
}

#[test]
fn wp492_mixed_census_and_each_rule_alone() {
    for (pair, site) in [(true, false), (false, true), (true, true)] {
        let mut shard = outcome(pair, site);
        assert_eq!(state(Some(&shard), MAP_OK), State::Mismatch);
        shard.verdict.as_mut().unwrap().findings.clear();
        assert_eq!(state(Some(&shard), MAP_OK), State::Mismatch);
    }
}

#[test]
fn wp492_mixed_one_site_short() {
    let mut shard = outcome(true, true);
    set(&mut shard, SITES_ACCEPTED_COUNTER, 0);
    rejected(&shard);

    // Preserve the waived total and all pair counts. A direct change
    // hidden by truncation cannot fill the declared site's slot.
    let mut shard = outcome(true, true);
    shard.verdict.as_mut().unwrap().findings.truncate(2);
    set(&mut shard, "verify.findings.derived_changed", 0);
    set(&mut shard, "verify.findings.changed", 1);
    rejected(&shard);
}

#[test]
fn wp492_mixed_truncated_pair_requires_each_side() {
    for missing in ["removed", "added"] {
        let mut shard = outcome(true, true);
        shard.verdict.as_mut().unwrap().findings.clear();
        set(&mut shard, &format!("verify.findings.{missing}"), 0);
        set(&mut shard, "verify.findings.changed", 1);
        rejected(&shard);
    }
}

#[test]
fn wp492_mixed_one_pair_short() {
    let mut shard = outcome(true, true);
    shard.verdict.as_mut().unwrap().findings.clear();
    let section = shard.by_outcome.as_mut().unwrap();
    section.nominations.clear();
    section.waived.retain(|w| w.cause != "nomination/clear");
    section.waived[1].keys += 2;
    section.templates[0].keys += 2;
    shard
        .counters
        .retain(|c| !matches!(c.name.as_str(), NOMINATIONS_CLEAR_COUNTER | NOMINATIONS_COUNTER));
    rejected(&shard);
}

#[test]
fn wp492_mixed_site_key_cannot_be_a_pair_side_or_the_reverse() {
    for (kind, wrong_key) in [(FindingKind::Removed, 3), (FindingKind::DerivedChanged, 1)] {
        let mut shard = outcome(true, true);
        let findings = &mut shard.verdict.as_mut().unwrap().findings;
        findings.retain(|f| f.kind == kind);
        findings[0].key = Some(key(wrong_key));
        rejected(&shard);
    }
}

#[test]
fn wp492_mixed_fold_rejects_overflow_before_matching_a_pair() {
    let mut shard = outcome(true, true);
    shard.verdict.as_mut().unwrap().findings.clear();
    set(&mut shard, "verify.findings.derived_indeterminate", u64::MAX);
    rejected(&shard);
}
