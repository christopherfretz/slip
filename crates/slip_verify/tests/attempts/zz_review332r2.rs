//! Review probes for WP-494 round 2: unplaced occurrences and multiplicity.
use super::*;

// Each feed becomes its own group (file f<i>.h), so identical strict
// occurrences can repeat across groups as in a real image.
fn compare_split(left: &[AttemptFeed], right: &[AttemptFeed]) -> Comparison {
    let image = |feeds: &[AttemptFeed]| -> Vec<Group> {
        feeds
            .iter()
            .enumerate()
            .map(|(i, f)| {
                group(
                    GroupClass::Derived,
                    format!("f{i}.h").as_bytes(),
                    vec![Unit { key: f.key, digest: f.digest, flags: 0 }],
                )
            })
            .collect()
    };
    let (pre, post) = (image(left), image(right));
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &|_| false,
        pre_attempts: left,
        post_attempts: right,
    };
    let p: Vec<&Group> = pre.iter().collect();
    let q: Vec<&Group> = post.iter().collect();
    compare_groups_relaxed(&p, &q, &Exemptions::none(), Some(&cx)).unwrap()
}

// Two identical unplaced occurrences on one side; on the other one of them
// plus a complete occurrence with another strict digest but the same mapped
// outcome. The outcomes agree as a multiset; the second unplaced occurrence
// has no strict counterpart, so the key must be refused (no equality record).
#[test]
fn zz_review332r2_unplaced_multiplicity_needs_a_counterpart_each() {
    let mut x = feed(1, true);
    x.unplaced = Some("UnrecordedSelection".into());
    let y = feed(2, true);
    // Control: identical images verify.
    let same = compare_split(&[x.clone(), x.clone()], &[x.clone(), x.clone()]);
    eprintln!("MULT control: findings {:?}", same.findings.iter().map(|f| f.kind).collect::<Vec<_>>());
    for (l, r) in [
        (vec![x.clone(), x.clone()], vec![x.clone(), y.clone()]),
        (vec![x.clone(), y.clone()], vec![x.clone(), x.clone()]),
    ] {
        let c = compare_split(&l, &r);
        eprintln!(
            "MULT: findings {:?} equal_outcomes {}",
            c.findings.iter().map(|f| f.kind).collect::<Vec<_>>(),
            c.equal_outcomes.len()
        );
        assert_eq!(c.findings.len(), 1);
        assert_eq!(c.findings[0].kind, FindingKind::DerivedChanged);
        assert!(
            c.equal_outcomes.is_empty(),
            "unplaced occurrence without a strict counterpart got an equality record"
        );
    }
}
