//! Review probe (WP-285 C1): a failed attempt on BOTH sides with differing
//! digests (the `(false, false)` arm of `compare_derived`), beside a
//! changed string literal G-str accepts, and the holder equal. Under a
//! namespace rule the attempt may be discharged; without one it must stay
//! a `derived_changed` finding with `attempt/no-context`.

use slip_model::Digest;
use slip_model::digests::{Group, GroupClass, Unit, group_digest};
use slip_model::relaxed::{AttemptFeed, RelaxedSite, RelaxedUnit, SiteKind};
use slip_model::verdict::FindingKind;
use slip_verify::compare::{Exemptions, RelaxedContext, compare_groups_relaxed};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn group(class: GroupClass, file: &[u8], mut units: Vec<Unit>) -> Group {
    units.sort_by_key(|u| (u.key, u.digest));
    let count = units.len() as u64;
    let indeterminate = units.iter().filter(|u| u.is_indeterminate()).count() as u64;
    let digest = group_digest(&units);
    Group { class, file: file.to_vec(), count, indeterminate, digest, units: Some(units) }
}

fn unit(key: u8, dig: u8) -> Unit {
    Unit { key: d(key), digest: d(dig), flags: 0 }
}

fn attempt(key: u8, dig: u8) -> Unit {
    Unit { key: d(key), digest: d(dig), flags: Unit::SUBSTITUTION_ATTEMPT }
}

fn feed(key: u8, dig: u8, holders: Vec<u8>) -> AttemptFeed {
    AttemptFeed {
        key: d(key),
        digest: d(dig),
        holders: Ok(holders.into_iter().map(d).collect()),
        outers: Vec::new(),
    }
}

const ATTEMPT: u8 = 0xa0;
const CALLER: u8 = 0x10;
const HOLDER: u8 = 0x20;

#[test]
fn zz_wp285_two_sided_attempt_is_not_discharged_without_a_namespace_rule() {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 5), unit(HOLDER, 9)]);
    let post_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, 6), unit(HOLDER, 9)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 2)]);
    let post_v = group(GroupClass::Derived, b"a.cpp", vec![attempt(ATTEMPT, 3)]);
    let caller = |strict, payload| RelaxedUnit {
        class: GroupClass::Declared,
        key: d(CALLER),
        digest: d(strict),
        relaxed: d(7),
        frame: d(8),
        sites: vec![RelaxedSite {
            kind: SiteKind::String,
            payload: d(payload),
            keep: false,
            rows: 0,
            hider: false,
            clear: false,
            hider_refs: vec![],
            elems: vec![],
            main: true,
            marks: vec![0],
        }],
        name: "caller()".into(),
    };
    let pre_feeds = [feed(ATTEMPT, 2, vec![HOLDER])];
    let post_feeds = [feed(ATTEMPT, 3, vec![HOLDER])];
    let pre = [caller(5, 3)];
    let post = [caller(6, 4)];
    let compare = |has_namespace_rule: bool| {
        let cx = RelaxedContext {
            pre: &pre,
            post: &post,
            pre_alternates: &[],
            has_namespace_rule,
            namespace_rule_used: has_namespace_rule,
            closed_world: None,
            claim_holds: &|claim| claim == 0,
            pre_attempts: &pre_feeds,
            post_attempts: &post_feeds,
        };
        compare_groups_relaxed(
            &[&pre_d, &pre_v],
            &[&post_d, &post_v],
            &Exemptions::none(),
            Some(&cx),
        )
        .expect("comparison")
    };
    let finding = |c: &slip_verify::compare::Comparison| {
        c.findings.iter().any(|f| f.kind == FindingKind::DerivedChanged && f.key == Some(d(ATTEMPT)))
    };
    let with = compare(true);
    eprintln!("with ns rule: findings {:?} attempts_accepted {}", with.findings, with.relaxed_stats.attempts_accepted);
    assert!(with.findings.is_empty(), "control: under a namespace rule the attempt is discharged: {:?}", with.findings);
    let without = compare(false);
    assert_eq!(without.accepted.len(), 1, "{:?}", without.findings);
    assert!(finding(&without), "without a namespace rule the two-sided attempt stays a finding: {:?}", without.findings);
    assert_eq!(without.relaxed_stats.attempts_accepted, 0);
}
