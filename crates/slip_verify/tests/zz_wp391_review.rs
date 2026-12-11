//! Review probes for WP-391 (nested attempts proven through Kiln's
//! `subst:<outer key>` chain). Hand-made feeds, as in `attempts.rs`.

use slip_model::Digest;
use slip_model::digests::{Group, GroupClass, Unit, group_digest};
use slip_model::relaxed::AttemptFeed;
use slip_model::verdict::FindingKind;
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

fn attempt(key: u8, dig: u8) -> Unit {
    Unit { key: d(key), digest: d(dig), flags: Unit::SUBSTITUTION_ATTEMPT }
}

fn feed(key: u8, dig: u8, holders: &[u8], outers: &[u8]) -> AttemptFeed {
    AttemptFeed {
        key: d(key),
        digest: d(dig),
        holders: Ok(holders.iter().copied().map(d).collect()),
        outers: outers.iter().copied().map(d).collect(),
    }
}

const CALLER: u8 = 0x10;

fn run(
    (pre_caller, post_caller): (u8, u8),
    pre_v: Vec<Unit>,
    post_v: Vec<Unit>,
    pre_attempts: &[AttemptFeed],
    post_attempts: &[AttemptFeed],
) -> Comparison {
    let pre_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, pre_caller)]);
    let post_d = group(GroupClass::Declared, b"a.cpp", vec![unit(CALLER, post_caller)]);
    let pre_v = group(GroupClass::Derived, b"a.cpp", pre_v);
    let post_v = group(GroupClass::Derived, b"a.cpp", post_v);
    let holds = |_: u64| false;
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        claim_holds: &holds,
        pre_attempts,
        post_attempts,
    };
    compare_groups_relaxed(&[&pre_d, &pre_v], &[&post_d, &post_v], &Exemptions::none(), Some(&cx))
        .expect("comparison")
}

fn changed(c: &Comparison) -> Vec<Digest> {
    let mut v: Vec<Digest> = c
        .findings
        .iter()
        .filter(|f| f.kind == FindingKind::DerivedChanged)
        .filter_map(|f| f.key)
        .collect();
    v.sort_unstable();
    v
}

fn sorted(mut f: Vec<AttemptFeed>) -> Vec<AttemptFeed> {
    f.sort_by_key(|f| (f.key, f.digest));
    f
}

/// The chain with its keys in DESCENDING order up the chain (the outer key
/// is the largest): the fixed point must still reach every link.
#[test]
fn zz_wp391_chain_in_descending_key_order_is_proven() {
    let (inner, nested, outer) = (0xc0, 0xc1, 0xc2);
    let feeds = sorted(vec![
        feed(outer, 1, &[CALLER], &[]),
        feed(nested, 2, &[], &[outer]),
        feed(inner, 3, &[], &[nested]),
    ]);
    let units = vec![attempt(outer, 1), attempt(nested, 2), attempt(inner, 3)];
    let c = run((5, 5), units, vec![], &feeds, &[]);
    assert!(c.findings.is_empty(), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 3);
}

/// Same, with the caller changed: nothing in the chain is proven.
#[test]
fn zz_wp391_chain_in_descending_key_order_caller_changed() {
    let (inner, nested, outer) = (0xc0, 0xc1, 0xc2);
    let feeds = sorted(vec![
        feed(outer, 1, &[CALLER], &[]),
        feed(nested, 2, &[], &[outer]),
        feed(inner, 3, &[], &[nested]),
    ]);
    let units = vec![attempt(outer, 1), attempt(nested, 2), attempt(inner, 3)];
    let c = run((5, 6), units, vec![], &feeds, &[]);
    assert_eq!(changed(&c), [d(inner), d(nested), d(outer)], "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 0);
}

/// An outer the same in both images, but the nested key is an attempt in
/// pre and a substitution that SUCCEEDED in post: not an attempt on both
/// sides, so it stays a finding.
#[test]
fn zz_wp391_nested_failed_vs_succeeded_under_equal_outer_is_a_finding() {
    let (nested, outer) = (0xd1, 0xd0);
    let c = run(
        (5, 5),
        vec![unit(outer, 1), attempt(nested, 2)],
        vec![unit(outer, 1), unit(nested, 3)],
        &[feed(nested, 2, &[], &[outer])],
        &[feed(nested, 3, &[], &[outer])],
    );
    assert_eq!(changed(&c), [d(nested)], "{:?}", c.findings);
}

/// A non-attempt outer lost on one side whose feed proves, but a SECOND
/// unit of the same outer key is on both sides and differs: not lost on one
/// side, so the nested key stays a finding.
#[test]
fn zz_wp391_outer_partly_lost_is_not_lost_on_one_side() {
    let (nested, outer) = (0xe1, 0xe0);
    let c = run(
        (5, 5),
        vec![unit(outer, 1), unit(outer, 7), attempt(nested, 2)],
        vec![unit(outer, 8)],
        &sorted(vec![feed(outer, 1, &[CALLER], &[]), feed(nested, 2, &[], &[outer])]),
        &[],
    );
    assert!(changed(&c).contains(&d(nested)), "{:?}", c.findings);
}

/// Diamond: the nested key has two outers; one proven through a chain in
/// descending key order, the other equal in both images.
#[test]
fn zz_wp391_diamond_one_chain_reversed() {
    let (nested, mid, equal_outer, top) = (0xf0, 0xf1, 0xf2, 0xf3);
    let pre_feeds = sorted(vec![
        feed(top, 1, &[CALLER], &[]),
        feed(mid, 2, &[], &[top]),
        feed(nested, 3, &[], &[mid, equal_outer]),
    ]);
    let pre = vec![attempt(top, 1), unit(mid, 2), attempt(nested, 3), unit(equal_outer, 9)];
    let post = vec![unit(equal_outer, 9)];
    let c = run((5, 5), pre.clone(), post, &pre_feeds, &[]);
    assert!(c.findings.is_empty(), "{:?}", c.findings);
    assert_eq!(c.relaxed_stats.attempts_accepted, 2);
    // The "equal" outer differs: the nested key is not proven, `top` still is.
    let c = run((5, 5), pre, vec![unit(equal_outer, 8)], &pre_feeds, &[]);
    assert!(changed(&c).contains(&d(nested)), "{:?}", c.findings);
    assert!(!changed(&c).contains(&d(top)), "{:?}", c.findings);
}

/// Cost: a 2000-link chain in descending key order (worst case for the
/// fixed point's passes) completes; prints the time.
#[test]
fn zz_wp391_long_chain_cost() {
    // Keys are full 32-byte digests here, ordered by first byte pair.
    fn k(i: u32) -> Digest {
        let mut b = [0u8; 32];
        b[0..4].copy_from_slice(&(u32::MAX - i).to_be_bytes());
        Digest(b)
    }
    let n = 2000u32;
    let mut pre = vec![Unit { key: k(0), digest: d(1), flags: Unit::SUBSTITUTION_ATTEMPT }];
    let mut feeds = vec![AttemptFeed { key: k(0), digest: d(1), holders: Ok(vec![d(CALLER)]), outers: vec![] }];
    for i in 1..n {
        pre.push(Unit { key: k(i), digest: d(2), flags: Unit::SUBSTITUTION_ATTEMPT });
        feeds.push(AttemptFeed { key: k(i), digest: d(2), holders: Ok(vec![]), outers: vec![k(i - 1)] });
    }
    let feeds = sorted(feeds);
    let t = std::time::Instant::now();
    let c = run((5, 5), pre, vec![], &feeds, &[]);
    eprintln!("zz long chain n={n}: {:?}", t.elapsed());
    assert!(c.findings.is_empty(), "{} findings", c.findings.len());
    assert_eq!(c.relaxed_stats.attempts_accepted, u64::from(n));
}
