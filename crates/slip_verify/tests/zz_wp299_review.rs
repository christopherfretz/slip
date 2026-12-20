//! Review probes for WP-299: what reaches `Comparison::indeterminate_attempts`.

use slip_model::Digest;
use slip_model::digests::{Group, GroupClass, Unit, group_digest};
use slip_model::relaxed::AttemptFeed;
use slip_verify::compare::{Comparison, Exemptions, RelaxedContext, compare_groups_relaxed};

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

fn lost(key: u8, dig: u8) -> Unit {
    Unit { key: d(key), digest: d(dig), flags: Unit::INDETERMINATE | Unit::SUBSTITUTION_ATTEMPT }
}

fn feed(key: u8, dig: u8, holders: Vec<u8>, outers: Vec<u8>) -> AttemptFeed {
    AttemptFeed {
        key: d(key),
        digest: d(dig),
        holders: Ok(holders.into_iter().map(d).collect()),
        outers: outers.into_iter().map(d).collect(),
    }
}

const ATTEMPT: u8 = 0xa0;
const CALLER: u8 = 0x10;
const OUTER: u8 = 0xb0;

fn run(
    declared: (Vec<Unit>, Vec<Unit>),
    derived: (Vec<Unit>, Vec<Unit>),
    pre_attempts: &[AttemptFeed],
    namespace_rule: bool,
) -> Comparison {
    let pre_d = group(GroupClass::Declared, b"a.cpp", declared.0);
    let post_d = group(GroupClass::Declared, b"a.cpp", declared.1);
    let pre_v = group(GroupClass::Derived, b"a.cpp", derived.0);
    let post_v = group(GroupClass::Derived, b"a.cpp", derived.1);
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: namespace_rule,
        namespace_rule_used: namespace_rule,
        closed_world: None,
        claim_holds: &|_| false,
        pre_attempts,
        post_attempts: &[],
    };
    compare_groups_relaxed(&[&pre_d, &pre_v], &[&post_d, &post_v], &Exemptions::none(), Some(&cx))
        .expect("comparison")
}

/// The right shape, under a namespace rule: listed (control).
#[test]
fn zz_wp299_control_listed() {
    let c = run(
        (vec![unit(CALLER, 5)], vec![unit(CALLER, 5)]),
        (vec![lost(ATTEMPT, 2)], vec![]),
        &[feed(ATTEMPT, 2, vec![CALLER], vec![])],
        true,
    );
    assert_eq!(c.indeterminate_attempts, [d(ATTEMPT)]);
}

/// Attack (1): a step 2r context WITHOUT a namespace rule decides no
/// attempt (WP-285 `discharge`): the lost key must not be listed.
#[test]
fn zz_wp299_no_namespace_rule_not_listed() {
    let c = run(
        (vec![unit(CALLER, 5)], vec![unit(CALLER, 5)]),
        (vec![lost(ATTEMPT, 2)], vec![]),
        &[feed(ATTEMPT, 2, vec![CALLER], vec![])],
        false,
    );
    assert!(c.indeterminate_attempts.is_empty(), "{:?}", c.indeterminate_attempts);
}

/// Attack (1): a holder that is indeterminate in both images, same digest,
/// is not evidence: not listed.
#[test]
fn zz_wp299_indeterminate_holder_not_listed() {
    let h = Unit { key: d(CALLER), digest: d(5), flags: Unit::INDETERMINATE };
    let c = run(
        (vec![h], vec![h]),
        (vec![lost(ATTEMPT, 2)], vec![]),
        &[feed(ATTEMPT, 2, vec![CALLER], vec![])],
        true,
    );
    assert!(c.indeterminate_attempts.is_empty(), "{:?}", c.indeterminate_attempts);
}

/// WP-391 chain for a lost key: an outer that differs proves nothing (not
/// listed); an outer the same in both images proves (listed).
#[test]
fn zz_wp299_outer_decides() {
    let feeds = [feed(ATTEMPT, 2, vec![], vec![OUTER])];
    let c = run(
        (vec![unit(CALLER, 5)], vec![unit(CALLER, 5)]),
        (vec![lost(ATTEMPT, 2), unit(OUTER, 7)], vec![unit(OUTER, 8)]),
        &feeds,
        true,
    );
    assert!(c.indeterminate_attempts.is_empty(), "differing outer: {:?}", c.indeterminate_attempts);
    let c = run(
        (vec![unit(CALLER, 5)], vec![unit(CALLER, 5)]),
        (vec![lost(ATTEMPT, 2), unit(OUTER, 7)], vec![unit(OUTER, 7)]),
        &feeds,
        true,
    );
    assert_eq!(c.indeterminate_attempts, [d(ATTEMPT)], "equal outer");
}

/// A lost key whose outer is ITSELF a one-sided indeterminate non-attempt
/// unit with no feed: not proven, not listed.
#[test]
fn zz_wp299_indeterminate_non_attempt_outer_not_listed() {
    let o = Unit { key: d(OUTER), digest: d(7), flags: Unit::INDETERMINATE };
    let c = run(
        (vec![unit(CALLER, 5)], vec![unit(CALLER, 5)]),
        (vec![lost(ATTEMPT, 2), o], vec![]),
        &[feed(ATTEMPT, 2, vec![], vec![OUTER])],
        true,
    );
    assert!(c.indeterminate_attempts.is_empty(), "{:?}", c.indeterminate_attempts);
}
