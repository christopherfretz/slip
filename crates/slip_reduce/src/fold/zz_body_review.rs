//! Review probes for WP-468 (round 1): fail-closed arms of the join that no
//! package test reaches.
use super::body::Bodies;
use super::{Derived, FoldOptions, Wraps, macro_openings};
use slip_model::{
    Digest,
    migrate::{
        MigrateRule, ReadInstance, ReadingFact,
        body::{BodyUse, Delivery},
    },
    transform::Ownership,
};
use std::collections::{BTreeMap, BTreeSet};

fn use_at(path: &[u8], delivery: Delivery) -> BodyUse {
    BodyUse {
        lo: 22,
        hi: 28,
        name: "DECL".into(),
        invocation: path.to_vec(),
        offset: 8,
        line: 2,
        column: 3,
        names: BTreeSet::new(),
        delivery,
    }
}

fn join(rule: MigrateRule, rows: &[Vec<BodyUse>]) -> Bodies {
    let file = b"/src/defs.h";
    let mut facts = macro_openings::Facts::default();
    let mut bodies = Bodies::default();
    let ownership = Ownership {
        owned: vec![b"/src".to_vec()],
        readonly: vec![b"/dep".to_vec()],
        rebuilt: vec![b"/gen".to_vec()],
    };
    let options = FoldOptions::new(rule, ownership, Wraps::Wired, Derived::Unwired);
    let mut groups = vec![];
    for i in 0..rows.len() {
        facts.reading(file, i as u32, i);
        groups.push((
            ReadingFact { instances: vec![ReadInstance::default()], ..ReadingFact::default() },
            i as u32,
        ));
    }
    for (i, uses) in rows.iter().enumerate() {
        bodies.read(file, i as u32, uses.clone());
    }
    bodies.join(&options, &BTreeMap::from([(file.to_vec(), groups)]), &facts, |_| true);
    bodies
}

fn one() -> MigrateRule {
    MigrateRule { from: vec![b"legacy".to_vec()], to: vec![b"acme".to_vec()] }
}

fn opening(path: &[u8], k: u8) -> BodyUse {
    use_at(path, Delivery::Opening(BTreeSet::from([Digest([k; 32])])))
}

#[test]
fn zz_wp468_opening_beside_a_begin_expansion_is_not_written() {
    let b = join(one(), &[vec![opening(b"/src/a", 1)], vec![use_at(b"/src/b", Delivery::Begin)]]);
    let body = b.sites.values().next().unwrap();
    assert_eq!(body.reason.as_deref(), Some("separate_end"), "{body:?}");
    assert!(b.openings.is_empty());
}

#[test]
fn zz_wp468_generated_invocation_is_not_written() {
    let b = join(one(), &[vec![opening(b"/src/a", 1)], vec![opening(b"/gen/b", 2)]]);
    let body = b.sites.values().next().unwrap();
    assert_eq!(body.reason.as_deref(), Some("generated_invocation"), "{body:?}");
    assert!(b.openings.is_empty());
}

#[test]
fn zz_wp468_multi_component_rule_is_not_written() {
    let rule = MigrateRule { from: vec![b"legacy".to_vec()], to: vec![b"acme".to_vec(), b"v2".to_vec()] };
    let b = join(rule, &[vec![opening(b"/src/a", 1)]]);
    let body = b.sites.values().next().unwrap();
    assert_eq!(body.reason.as_deref(), Some("multi_component_rule"), "{body:?}");
    assert!(b.openings.is_empty());
}
