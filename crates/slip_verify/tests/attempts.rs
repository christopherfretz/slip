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
        census: ("partial_match", "pick".into()),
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
    by_outcome(&compare(std::slice::from_ref(&evidence), &[]));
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
    by_outcome(&compare(std::slice::from_ref(&before), std::slice::from_ref(&after)));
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

fn by_outcome(c: &Comparison) {
    use slip_verify::outcome::{Image, PRECONDITIONS, by_outcome, not_waived};
    assert_eq!(c.findings.len(), 1);
    assert_eq!(c.findings[0].kind, FindingKind::DerivedChanged);
    let counters = PRECONDITIONS.map(|name| slip_model::Counter { name: name.into(), value: 0 });
    let image = Image { keys: &[], groups: &[], counters: &counters };
    let tier = by_outcome(&c.findings, &image, &image, 0, &c.equal_outcomes).unwrap();
    assert_eq!(tier.keys, 1);
    assert_eq!(tier.waived[0].cause, "substitution/attempts");
    assert_eq!(tier.waived[0].kind, "partial_match");
    assert_eq!(tier.templates[0].name, "pick");
    assert!(not_waived(&c.findings, &image, &image, 0, &c.equal_outcomes).is_empty());
    assert!(by_outcome(&c.findings, &image, &image, 0, &[]).is_err());
    let gap = Image { counters: &[], ..image };
    assert!(by_outcome(&c.findings, &gap, &image, 0, &c.equal_outcomes).is_err());
    let mut other = c.findings.clone();
    other[0].kind = FindingKind::DerivedIndeterminate;
    assert!(by_outcome(&other, &image, &image, 0, &c.equal_outcomes).is_err());
    assert!(!not_waived(&other, &image, &image, 0, &c.equal_outcomes).is_empty());
    other[0].kind = FindingKind::DerivedChanged;
    other[0].key = Some(d(99));
    assert!(by_outcome(&other, &image, &image, 0, &c.equal_outcomes).is_err());
}

#[test]
fn unplaced_occurrences_require_a_strict_counterpart() {
    let mut record = feed(1, true);
    let one = std::slice::from_ref(&record);
    let c = compare(one, one);
    assert!(c.findings.is_empty());
    assert!(c.equal_outcomes.is_empty());
    record.unplaced = Some("UnsweptHook".into());
    let one = std::slice::from_ref(&record);
    assert!(compare(one, one).findings.is_empty());
    let mut changed = record.clone();
    changed.digest = d(2);
    let two = std::slice::from_ref(&changed);
    wp494_change(&compare(one, two));
    wp494_change(&compare(two, one));
    let mut complete = record.clone();
    complete.unplaced = None;
    by_outcome(&compare(std::slice::from_ref(&complete), &[feed(2, true)]));
    // Identical strict occurrences may come from distinct groups.
    let here = [complete, record];
    let there = [feed(1, true)];
    assert!(!slip_verify::compare::place_refused(&here, 0, &there));
    assert!(!slip_verify::compare::place_refused(&here, 1, &there));
    let mut third = feed(2, true);
    third.unplaced = Some("ClassDefinition".into());
    let more = [feed(1, true), third];
    assert!(slip_verify::compare::place_refused(&more, 1, &here));
}

// Give each occurrence its own file group. The same strict digest can
// legitimately occur once in each of two headers.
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
    let p: Vec<_> = pre.iter().collect();
    let q: Vec<_> = post.iter().collect();
    compare_groups_relaxed(&p, &q, &Exemptions::none(), Some(&cx)).unwrap()
}

#[test]
fn wp494_each_unplaced_occurrence_needs_its_own_strict_counterpart() {
    let mut x = feed(1, true);
    x.unplaced = Some("UnrecordedSelection".into());
    let twice = [x.clone(), x.clone()];
    let same = compare_split(&twice, &twice);
    assert!(same.findings.is_empty());
    assert!(same.equal_outcomes.is_empty());

    // The mapped outcomes still agree, but one complete occurrence with
    // a different digest cannot stand in for the second unplaced one.
    let once = [x, feed(2, true)];
    let both = [compare_split(&twice, &once), compare_split(&once, &twice)];
    for c in &both {
        assert_eq!(c.findings.len(), 1);
        assert_eq!(c.findings[0].kind, FindingKind::DerivedChanged);
    }
    assert_eq!(both.each_ref().map(|c| c.equal_outcomes.len()), [0, 0]);
}

fn wp494_change(c: &Comparison) {
    assert!(c.equal_outcomes.is_empty());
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
    by_outcome(&compare(&[a, b.clone()], &[b, after]));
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
    by_outcome(&compare(p, q));
    by_outcome(&compare(&[], q));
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
        by_outcome(&compare(&group, std::slice::from_ref(&b)));
        wp494_change(&compare(&group, std::slice::from_ref(&changed)));
    }
    let mut unplaced = feed(4, true);
    unplaced.unplaced = Some("ClassDefinition".into());
    wp494_change(&compare(&[b], std::slice::from_ref(&unplaced)));
    wp494_change(&compare(&[changed], &[unplaced]));
    let mut extra = feed(3, false);
    extra.failure = Some("Missing".into());
    extra.diagnostic = Some("unknown name".into());
    extra.places.push("x.h:4".into());
    by_outcome(&compare(&[a], &[extra]));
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
