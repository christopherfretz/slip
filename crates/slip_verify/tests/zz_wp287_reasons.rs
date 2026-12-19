//! Review probes for WP-287 (`spec/verify.md` §4 step 3 "Why an attempt is
//! unproven"): the reason is the first that applies, pre-image first, and
//! for the first holder (in the feed's order) that is not the same.

use slip_model::Digest;
use slip_model::digests::{Group, GroupClass, Unit, group_digest};
use slip_model::relaxed::AttemptFeed;
use slip_verify::compare::{
    Comparison, Exemptions, HOLDER_DIFFERS, RelaxedContext, compare_groups_relaxed,
};

fn d(b: u8) -> Digest {
    Digest([b; 32])
}

fn group(class: GroupClass, mut units: Vec<Unit>) -> Group {
    units.sort_by_key(|u| (u.key, u.digest));
    let count = units.len() as u64;
    let indeterminate = units.iter().filter(|u| u.is_indeterminate()).count() as u64;
    let digest = group_digest(&units);
    Group { class, file: b"a.cpp".to_vec(), count, indeterminate, digest, units: Some(units) }
}

fn unit(key: u8, dig: u8, flags: u64) -> Unit {
    Unit { key: d(key), digest: d(dig), flags }
}

fn feed(key: u8, dig: u8, holders: Result<Vec<u8>, &'static str>) -> AttemptFeed {
    AttemptFeed {
        key: d(key),
        digest: d(dig),
        holders: holders.map(|h| h.into_iter().map(d).collect()),
        outers: Vec::new(),
    }
}

const ATTEMPT: u8 = 0xa0;
const CALLER: u8 = 0x10;
const OTHER: u8 = 0x12;

fn compare(
    declared: (Vec<Unit>, Vec<Unit>),
    derived: (Vec<Unit>, Vec<Unit>),
    pre_attempts: &[AttemptFeed],
    post_attempts: &[AttemptFeed],
) -> Comparison {
    let pre_d = group(GroupClass::Declared, declared.0);
    let post_d = group(GroupClass::Declared, declared.1);
    let pre_v = group(GroupClass::Derived, derived.0);
    let post_v = group(GroupClass::Derived, derived.1);
    let holds = |_: u64| false;
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &holds,
        pre_attempts,
        post_attempts,
    };
    compare_groups_relaxed(&[&pre_d, &pre_v], &[&post_d, &post_v], &Exemptions::none(), Some(&cx))
        .expect("comparison")
}

/// Both images have an unmatched attempt unit of the key, each with a
/// place that proves nothing, for different reasons: the pre-image's
/// reason is named (spec: "over the key's unmatched digests, pre-image
/// first").
#[test]
fn zz_wp287_the_pre_image_reason_comes_first() {
    let a = Unit::SUBSTITUTION_ATTEMPT;
    let c = compare(
        (vec![unit(CALLER, 5, 0)], vec![unit(CALLER, 5, 0)]),
        (vec![unit(ATTEMPT, 2, a)], vec![unit(ATTEMPT, 3, a)]),
        &[feed(ATTEMPT, 2, Err("place/unswept"))],
        &[feed(ATTEMPT, 3, Err("place/none"))],
    );
    assert_eq!(c.unproven, [(d(ATTEMPT), "place/unswept")], "{:?}", c.findings);
}

/// The feed names two holders: the first differs, the second is
/// indeterminate. The reason is the first holder's (`holder/differs`).
#[test]
fn zz_wp287_the_first_holder_that_is_not_the_same_names_the_reason() {
    let a = Unit::SUBSTITUTION_ATTEMPT;
    let ind = Unit::INDETERMINATE;
    let c = compare(
        (
            vec![unit(CALLER, 5, 0), unit(OTHER, 7, ind)],
            vec![unit(CALLER, 6, 0), unit(OTHER, 7, ind)],
        ),
        (vec![unit(ATTEMPT, 2, a)], vec![]),
        &[feed(ATTEMPT, 2, Ok(vec![CALLER, OTHER]))],
        &[],
    );
    assert_eq!(c.unproven, [(d(ATTEMPT), HOLDER_DIFFERS)], "{:?}", c.findings);
}
