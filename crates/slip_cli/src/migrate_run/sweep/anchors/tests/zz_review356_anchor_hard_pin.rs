//! Review probe: the after-nomination path for a refused anchor with no
//! known opening members and no banked opening records the hard pin skip
//! and does not ask for a recheck.
use super::*;
use slip_reduce::ladder::{Piece, Proposal};

#[test]
fn zz_review356_unknown_opening_without_bank_hard_pins_and_does_not_recheck() {
    let path = b"/shared.h".to_vec();
    let reader = Digest([9; 32]);
    let key = Digest([3; 32]);
    let extent = (10, 32);
    let at = site(&path, 26, 32);
    let rule = MigrateRule::parse("legacy", "acme").unwrap();

    let mut table = Physical::default();
    table
        .directives
        .entry(path.clone())
        .or_default()
        .insert(extent, BTreeSet::from([(26, 32, key, false)]));
    let mut sweep = Sweep::default();
    sweep.proposals.add(Proposal {
        site: at.clone(),
        rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
        subjects: vec![],
        unit: vec![],
    });
    let mut p = sweep.finish(&Offers::default(), &ContestTally::default());
    p.survey
        .directives
        .insert((path.clone(), extent.0), BTreeSet::from([vec![b"legacy".to_vec()]]));
    let mut round_blame = blame::Round::default();
    round_blame.sites.insert(
        at.clone(),
        blame::Signals {
            readers: BTreeSet::from([reader]),
            helped: BTreeSet::new(),
            first: Some(true),
            vote: false,
        },
    );
    let current = ledger::Baseline {
        pins: BTreeSet::new(),
        chosen: BTreeMap::new(),
        rejected: BTreeSet::new(),
        accepted: BTreeSet::new(),
        base_readers: BTreeSet::new(),
        refuted: BTreeSet::new(),
        confirmed: BTreeSet::new(),
        overlay: Digest([0; 32]),
        verify_round: 1,
        score: (0, 0, 0, 0),
    };
    p.trace.ledger.audit.measure(None, &current, &mut round_blame, &p.ladders, &table);

    let cx = Context { table: &table, rule: &rule };
    assert!(
        !p.after_nomination(&at, cx, 1),
        "an unknown opening with no banked anchor must not schedule a recheck"
    );
    let req = &p.trials.requests[&at];
    assert!(!req.recheck);
    assert!(req.members.values().all(|keys| keys.is_empty()));
    let skipped: Vec<_> = req
        .skipped
        .iter()
        .map(|row| {
            (row.get("kind").and_then(Value::as_str), row.get("reason").and_then(Value::as_str))
        })
        .collect();
    assert_eq!(
        skipped,
        vec![
            (Some("namespace_anchor"), Some("opening_unknown")),
            (Some("hard_pin"), Some("opening_unknown"))
        ]
    );
}
