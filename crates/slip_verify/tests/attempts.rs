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
    let image = |feeds: &[AttemptFeed]| {
        group(
            GroupClass::Derived,
            b"lib.h",
            feeds.iter().map(|f| Unit { key: f.key, digest: f.digest, flags: 0 }).collect(),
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
        pre_attempts: left,
        post_attempts: right,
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
    assert!(compare(&[evidence.clone()], &[]).findings.is_empty());
    for a in [selected, unknown] {
        for c in [
            compare(&[a.clone()], &[]),
            compare(&[], &[a.clone()]),
            compare(&[evidence.clone()], &[a.clone()]),
            compare(&[a], &[evidence.clone()]),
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
