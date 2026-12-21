//! WP-494. Construct the role answers independently of Kiln's corpus.
use slip_model::Digest;
use slip_model::digests::{Group, GroupClass, Unit, group_digest};
use slip_model::relaxed::{AttemptFeed, OutcomeRow, SubstitutionOutcome};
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
fn feed(digest: u8, selected: bool) -> AttemptFeed {
    let row = |tag| OutcomeRow {
        lo: Some((b"lib.h".to_vec(), 5)),
        hi: Some((b"lib.h".to_vec(), 8)),
        directive: None,
        payload: d(tag),
    };
    AttemptFeed {
        key: d(42),
        digest: d(digest),
        kind: "PartialMatch".to_owned(),
        outcome: selected.then(|| SubstitutionOutcome {
            head: d(3),
            failure: None,
            rows: vec![row(1), row(2)],
            incomplete: false,
        }),
        unplaced: None,
        places: vec![],
        failure: None,
        diagnostic: None,
    }
}

fn compare(left: &[AttemptFeed], right: &[AttemptFeed]) -> Comparison {
    compare_bound(left, right, left, right)
}
fn compare_bound(
    left: &[AttemptFeed],
    right: &[AttemptFeed],
    pre_feed: &[AttemptFeed],
    post_feed: &[AttemptFeed],
) -> Comparison {
    compare_flags(left, right, pre_feed, post_feed, 0)
}
fn compare_flags(
    left: &[AttemptFeed],
    right: &[AttemptFeed],
    pre_feed: &[AttemptFeed],
    post_feed: &[AttemptFeed],
    flags: u64,
) -> Comparison {
    let image = |feeds: &[AttemptFeed]| {
        group(
            GroupClass::Derived,
            b"lib.h",
            feeds.iter().map(|f| Unit { key: f.key, digest: f.digest, flags }).collect(),
        )
    };
    let pre = image(left);
    let post = image(right);
    let cx = RelaxedContext {
        pre: &[],
        post: &[],
        pre_alternates: &[],
        has_namespace_rule: true,
        namespace_rule_used: true,
        closed_world: None,
        claim_holds: &|_| false,
        pre_attempts: pre_feed,
        post_attempts: post_feed,
    };
    let groups = |g| if g { vec![] } else { vec![&pre] };
    let q = if right.is_empty() { vec![] } else { vec![&post] };
    compare_groups_relaxed(&groups(left.is_empty()), &q, &Exemptions::none(), Some(&cx)).unwrap()
}
#[test]
fn one_sided_evidence_never_excuses_a_produced_or_unplaced_key() {
    let evidence = feed(1, false);
    let selected = feed(2, true);
    let mut unknown = selected.clone();
    unknown.unplaced = Some("ClassDefinition".to_owned());
    assert!(compare(std::slice::from_ref(&evidence), &[]).findings.is_empty());
    for a in [selected, unknown] {
        for c in [
            compare(std::slice::from_ref(&a), &[]),
            compare(&[], std::slice::from_ref(&a)),
            compare(std::slice::from_ref(&evidence), std::slice::from_ref(&a)),
            compare(&[a], std::slice::from_ref(&evidence)),
        ] {
            assert_eq!(c.findings.len(), 1);
            assert_eq!(c.findings[0].kind, FindingKind::DerivedChanged);
        }
    }
}
#[test]
fn selected_rows_keep_multiplicity_position_and_recorded_tie_order() {
    let before = feed(1, true);
    let after = feed(2, true);
    assert!(
        compare(std::slice::from_ref(&before), std::slice::from_ref(&after)).findings.is_empty()
    );
    for n in 0..8 {
        let mut twin = after.clone();
        let o = twin.outcome.as_mut().unwrap();
        match n {
            0 => o.head = d(4),
            1 => o.failure = Some((b"file".to_vec(), 6)),
            2 => o.rows.reverse(),
            3 => o.rows.truncate(1),
            4 => o.rows[0].lo.as_mut().unwrap().0 = b"other.h".to_vec(),
            5 => o.rows[0].hi.as_mut().unwrap().1 += 1,
            6 => o.rows[0].directive = o.rows[1].lo.clone(),
            _ => o.rows[0].payload = d(99),
        }
        assert_eq!(
            compare(std::slice::from_ref(&before), &[twin]).findings[0].kind,
            FindingKind::DerivedChanged
        );
    }
}

fn wp494_change(c: &Comparison) {
    assert_eq!(c.findings.len(), 1);
    assert_eq!(c.findings[0].kind, FindingKind::DerivedChanged);
}

#[test]
fn points_keep_both_file_and_offset() {
    let mut before = feed(1, true);
    let o = before.outcome.as_mut().unwrap();
    o.failure = Some((b"failure.h".to_vec(), 8));
    o.rows[0].directive = Some((b"directive.h".to_vec(), 6));
    for n in 0..8 {
        let mut after = before.clone();
        after.digest = d(2);
        let o = after.outcome.as_mut().unwrap();
        let point = match n / 2 {
            0 => &mut o.failure,
            1 => &mut o.rows[0].lo,
            2 => &mut o.rows[0].hi,
            _ => &mut o.rows[0].directive,
        };
        let (file, offset) = point.as_mut().unwrap();
        if n % 2 == 0 {
            file.push(b'x');
        } else {
            *offset += 1;
        }
        wp494_change(&compare(std::slice::from_ref(&before), &[after]));
    }
}

#[test]
fn duplicate_rows_and_duplicate_outcomes_are_significant() {
    let before = feed(1, true);
    let after = feed(2, true);
    let mut more = after.clone();
    let rows = &mut more.outcome.as_mut().unwrap().rows;
    rows.push(rows[1].clone());
    wp494_change(&compare(std::slice::from_ref(&before), &[more]));
    wp494_change(&compare(&[before], &[after, feed(3, true)]));
}

#[test]
fn selected_occurrences_are_a_multiset_even_when_evidence_reorders_them() {
    let mut a = feed(1, true);
    let b = feed(2, true);
    a.outcome.as_mut().unwrap().head = d(4);
    let mut after = a.clone();
    after.digest = d(3);
    assert!(compare(&[a, b.clone()], &[b, after]).findings.is_empty());
}

#[test]
fn incomplete_outcomes_still_compare_the_full_digest() {
    let mut before = feed(1, true);
    let mut after = feed(2, true);
    before.outcome.as_mut().unwrap().incomplete = true;
    wp494_change(&compare(std::slice::from_ref(&before), std::slice::from_ref(&after)));
    after.outcome.as_mut().unwrap().incomplete = true;
    wp494_change(&compare(&[before], &[after]));
}

#[test]
fn missing_or_stale_membership_is_not_evidence() {
    let a = feed(1, false);
    let b = feed(2, false);
    let mut other = feed(2, false);
    other.key = d(43);
    let (p, q) = (std::slice::from_ref(&a), std::slice::from_ref(&b));
    assert!(compare(p, q).findings.is_empty());
    assert!(compare(&[], q).findings.is_empty());
    for stale in [
        compare_bound(p, q, &[], &[]),
        compare_bound(p, q, q, q),
        compare_bound(p, q, p, p),
        compare_bound(p, q, &[], q),
        compare_bound(p, q, p, &[]),
        compare_bound(p, q, p, &[other]),
    ] {
        wp494_change(&stale);
    }
}

#[test]
fn each_occurrence_uses_its_own_membership() {
    let a = feed(1, false);
    let b = feed(2, true);
    let mut changed = feed(3, true);
    changed.outcome.as_mut().unwrap().head = d(30);
    for group in [[a.clone(), b.clone()], [b.clone(), feed(3, false)]] {
        assert!(compare(&group, std::slice::from_ref(&b)).findings.is_empty());
        wp494_change(&compare(&group, std::slice::from_ref(&changed)));
    }
    let mut unplaced = feed(4, true);
    unplaced.unplaced = Some("ClassDefinition".into());
    assert!(compare(&[b], std::slice::from_ref(&unplaced)).findings.is_empty());
    wp494_change(&compare(&[changed], &[unplaced]));
    let mut extra = feed(3, false);
    extra.failure = Some("Missing".into());
    extra.diagnostic = Some("unknown name".into());
    extra.places.push("x.h:4".into());
    assert!(compare(&[a], &[extra]).findings.is_empty());
}

#[test]
fn missing_roles_keep_raw_attempts_and_indeterminate_findings() {
    let a = feed(1, false);
    let b = feed(2, false);
    let p = std::slice::from_ref(&a);
    let q = std::slice::from_ref(&b);
    for (left, right) in [(p, &[][..]), (&[][..], q), (p, q)] {
        wp494_change(&compare_flags(left, right, &[], &[], Unit::SUBSTITUTION_ATTEMPT));
    }
    let result = compare_flags(p, q, &[], &[], Unit::SUBSTITUTION_ATTEMPT | Unit::INDETERMINATE);
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].kind, FindingKind::DerivedIndeterminate);
    assert!(result.equal_outcomes.is_empty());
}
